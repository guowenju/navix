//! 抓取站点信息供 Web 表单预览，所有请求均与用户会话隔离。

use super::navigation_service::{
    WEBSITE_ICON_MAX_BYTES, binary_icon_extension, validate_website_icon,
};
use crate::error::{ApiError, ApiResult};
use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::{Client, StatusCode, header, redirect};
use serde::Serialize;
use shared_rs::metadata::{allow_403_for, find_meta_refresh_url, parse_metadata_from_body};
use std::{net::IpAddr, time::Duration};
use tokio::time::{Instant, timeout, timeout_at};
use url::Url;

const HTML_LIMIT: usize = 2 * 1024 * 1024;

/// 标题和图标分别可用，缺少图标时保留标题。
#[derive(Serialize)]
pub struct SiteMetadata {
    title: Option<String>,
    icon: Option<PreviewIcon>,
}

/// 可转换为浏览器 File 的图标内容。
#[derive(Serialize)]
struct PreviewIcon {
    filename: String,
    mime_type: &'static str,
    base64: String,
}

/// 允许普通局域网和公网地址，排除本机回环、链路本地及云平台特殊地址。
fn allowed_ip(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => {
            let octets = v4.octets();
            octets[0] != 0
                && octets[0] < 224
                && !v4.is_loopback()
                && !v4.is_link_local()
                && !matches!(octets, [100, 100, 100, 200] | [168, 63, 129, 16])
        }
        IpAddr::V6(v6) => {
            let segments = v6.segments();
            !v6.is_loopback()
                && !v6.is_unspecified()
                && !v6.is_unicast_link_local()
                && !v6.is_multicast()
                && segments[0] != 0
                && !matches!(
                    segments,
                    [0xfd00, 0xec2, 0, 0, 0, 0, 0, 0x254] | [0x64, 0xff9b, ..]
                )
        }
    }
}

/// 单跳结果，所有后续目标都重新校验。
enum Hop {
    Redirect(Url),
    Body(Vec<u8>),
}

/// 固定本次解析出的地址，保留原主机名用于 HTTP Host 和 TLS。
async fn request(url: &Url, page: bool) -> anyhow::Result<Hop> {
    anyhow::ensure!(
        matches!(url.scheme(), "http" | "https")
            && url.username().is_empty()
            && url.password().is_none()
    );
    let host = url.host().ok_or_else(|| anyhow::anyhow!("missing host"))?;
    let mut builder = Client::builder()
        .no_proxy()
        .redirect(redirect::Policy::none())
        .tls_danger_accept_invalid_certs(true)
        .tls_danger_accept_invalid_hostnames(true);
    match host {
        url::Host::Domain(domain) => {
            let port = url.port_or_known_default().unwrap();
            let addresses: Vec<_> = tokio::net::lookup_host((domain, port)).await?.collect();
            anyhow::ensure!(
                !addresses.is_empty() && addresses.iter().all(|addr| allowed_ip(addr.ip()))
            );
            builder = builder.resolve_to_addrs(domain, &addresses);
        }
        url::Host::Ipv4(ip) => anyhow::ensure!(allowed_ip(ip.into())),
        url::Host::Ipv6(ip) => anyhow::ensure!(allowed_ip(ip.into())),
    }
    let mut response = builder.build()?.get(url.clone()).send().await?;
    let status = response.status();
    if status.is_redirection() {
        let location = response
            .headers()
            .get(header::LOCATION)
            .ok_or_else(|| anyhow::anyhow!("missing location"))?
            .to_str()?;
        return Ok(Hop::Redirect(url.join(location)?));
    }
    anyhow::ensure!(
        status.is_success()
            || (page && status == StatusCode::FORBIDDEN && allow_403_for(url.as_str()))
    );
    let limit = if page {
        HTML_LIMIT
    } else {
        WEBSITE_ICON_MAX_BYTES
    };
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        anyhow::ensure!(bytes.len() + chunk.len() <= limit);
        bytes.extend_from_slice(&chunk);
    }
    Ok(Hop::Body(bytes))
}

/// 网页的 HTTP 和 HTML 跳转共用次数限制，图标只跟随 HTTP 跳转。
async fn download(mut url: Url, page: bool) -> anyhow::Result<(Url, Vec<u8>)> {
    for _ in 0..=5 {
        match timeout(Duration::from_secs(5), request(&url, page)).await?? {
            Hop::Redirect(next) => url = next,
            Hop::Body(bytes) => {
                if page
                    && let Some(next) =
                        find_meta_refresh_url(&String::from_utf8_lossy(&bytes), url.as_str())
                {
                    url = Url::parse(&next)?;
                    continue;
                }
                return Ok((url, bytes));
            }
        }
    }
    anyhow::bail!("too many redirects")
}

/// 根据实际文件内容确定格式，忽略远端提供的文件名。
fn preview(bytes: Vec<u8>) -> Option<PreviewIcon> {
    let extension = binary_icon_extension(&bytes).unwrap_or("svg");
    let mime_type = match extension {
        "ico" => "image/x-icon",
        _ => mime_guess::from_ext(extension).first_raw()?,
    };
    let filename = format!("favicon.{extension}");
    let icon = validate_website_icon(&filename, bytes).ok()?;
    Some(PreviewIcon {
        filename,
        mime_type,
        base64: STANDARD.encode(icon.bytes),
    })
}

/// 网页读取失败时报告错误，图标超时或无效时返回部分结果。
pub async fn fetch(input: &str) -> ApiResult<SiteMetadata> {
    let deadline = Instant::now() + Duration::from_secs(15);
    let url = Url::parse(input).map_err(|_| ApiError::BadRequest("Invalid URL".into()))?;
    let (final_url, body) = timeout_at(deadline, download(url, true))
        .await
        .ok()
        .and_then(Result::ok)
        .ok_or_else(|| ApiError::BadRequest("Failed to fetch website".into()))?;
    let (title, favicon) =
        parse_metadata_from_body(&String::from_utf8_lossy(&body), final_url.as_str());
    let icon = if let Some(url) = favicon.and_then(|value| Url::parse(&value).ok()) {
        timeout_at(deadline, download(url, false))
            .await
            .ok()
            .and_then(Result::ok)
            .and_then(|(_, bytes)| preview(bytes))
    } else {
        None
    };
    Ok(SiteMetadata { title, icon })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 验证普通内网、特殊地址和映射地址采用一致的限制。
    #[test]
    fn target_policy() {
        for ip in ["192.168.1.1", "10.0.0.2", "fd12::1", "1.1.1.1"] {
            assert!(allowed_ip(ip.parse().unwrap()));
        }
        for ip in [
            "127.0.0.1",
            "::1",
            "::ffff:127.0.0.1",
            "169.254.169.254",
            "fe80::1",
            "fd00:ec2::254",
            "100.100.100.200",
        ] {
            assert!(!allowed_ip(ip.parse().unwrap()));
        }
    }

    /// 图标地址返回错误页面时忽略图标。
    #[test]
    fn preview_checks_content() {
        assert!(preview(b"<html>error</html>".to_vec()).is_none());
        assert_eq!(
            preview(b"<svg></svg>".to_vec()).unwrap().filename,
            "favicon.svg"
        );
    }
}
