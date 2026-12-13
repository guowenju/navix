use crate::utils::storage;
use log::{info, warn};
use sha2::{Digest, Sha256};
use shared_rs::metadata::{
    allow_403_for, find_meta_refresh_url, parse_metadata_from_body, resolve_redirect_url,
};
use std::fs::{self, create_dir_all};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::AppHandle;
use tauri_plugin_http::reqwest::{Client, ClientBuilder, StatusCode, header};
use url::Url;

/// 定义了要返回给前端的网站元数据结构
#[derive(serde::Serialize)]
pub struct WebsiteMetadata {
    title: Option<String>,
    local_icon_path: Option<String>,
}

/// 从给定的 URL 抓取网站标题和可选图标。
#[tauri::command]
pub async fn fetch_website_metadata(
    app: AppHandle,
    url: String,
) -> Result<WebsiteMetadata, String> {
    let icons_dir = storage::root_dir(&app).join("icons");
    let http_client = metadata_client().build().map_err(|e| e.to_string())?;
    fetch_metadata(&http_client, &url, &icons_dir).await
}

/// 网页和图标共用独立请求配置，避免站点根据业务客户端的 User-Agent 返回无标题的跳转页。
fn metadata_client() -> ClientBuilder {
    Client::builder()
        // 部分站点会根据自动生成的 Referer 返回无标题的中间页。
        .referer(false)
        .timeout(Duration::from_secs(30))
        .danger_accept_invalid_certs(true)
}

/// 读取网页元数据，图标缺失或下载失败时仍返回已解析的标题。
async fn fetch_metadata(
    http_client: &Client,
    url: &str,
    icons_dir: &Path,
) -> Result<WebsiteMetadata, String> {
    info!("Fetching metadata for URL: {url}");

    let (final_url, body) = fetch_body_with_redirects(http_client, url).await?;

    // 调用同步函数来处理HTML解析，获取线程安全的数据。
    let (title, favicon_url) = parse_metadata_from_body(&body, &final_url);

    let local_icon_path = if let Some(fav_url) = favicon_url {
        info!("Found favicon URL: {fav_url}");
        match download_favicon(icons_dir, http_client, &fav_url).await {
            Ok(file_name) => {
                info!("Successfully downloaded favicon to: {file_name:?}");
                Some(file_name)
            }
            Err(e) => {
                warn!("Failed to download favicon from {fav_url}: {e}");
                None
            }
        }
    } else {
        info!("No favicon URL found for {url}");
        None
    };

    Ok(WebsiteMetadata {
        title,
        local_icon_path,
    })
}

/// 请求URL并处理HTTP 3xx与HTML meta refresh重定向。
async fn fetch_body_with_redirects(
    http_client: &Client,
    initial_url: &str,
) -> Result<(String, String), String> {
    let mut current_url = initial_url.to_string();
    let mut redirect_count = 0usize;
    let max_redirects = 5usize;

    loop {
        if redirect_count > max_redirects {
            return Err(format!(
                "Too many redirects (>{max_redirects}) for {initial_url}"
            ));
        }

        let response = http_client
            .get(&current_url)
            .timeout(Duration::from_secs(5))
            .send()
            .await
            .map_err(|e| format!("Request failed for {current_url}: {e}"))?;

        current_url = response.url().to_string();
        let status = response.status();

        if status.is_redirection() {
            if let Some(location) = response.headers().get(header::LOCATION)
                && let Ok(location) = location.to_str()
                && let Some(next_url) = resolve_redirect_url(&current_url, location)
            {
                warn!(
                    "HTTP redirect {} -> {} (status {})",
                    current_url, next_url, status
                );
                current_url = next_url;
                redirect_count += 1;
                continue;
            }

            return Err(format!(
                "Redirect status without valid Location header: {}",
                status
            ));
        }

        if status.is_success() {
            // OK
        } else if status == StatusCode::FORBIDDEN && allow_403_for(&current_url) {
            // 特定 URL 允许 403
            warn!("Received 403 but allowed by policy {current_url}");
        } else {
            return Err(format!("Request failed with status: {}", status));
        }

        let body = response.text().await.map_err(|e| e.to_string())?;

        if let Some(meta_refresh_url) = find_meta_refresh_url(&body, &current_url) {
            warn!(
                "Meta refresh redirect {} -> {}",
                current_url, meta_refresh_url
            );
            current_url = meta_refresh_url;
            redirect_count += 1;
            continue;
        }

        return Ok((current_url, body));
    }
}

/// 下载`favicon`并保存到本地
async fn download_favicon(
    icons_dir: &Path,
    http_client: &Client,
    url: &str,
) -> Result<String, String> {
    let response = http_client
        .get(url)
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if !response.status().is_success() {
        return Err(format!(
            "Favicon request failed with status {}",
            response.status()
        ));
    }

    let headers = response.headers().clone();
    let bytes = response.bytes().await.map_err(|e| e.to_string())?;

    // 基于图片内容进行哈希
    let mut hasher = Sha256::new();
    hasher.update(&bytes); // 对下载的字节内容进行哈希
    let result = hasher.finalize();
    let hash_hex = hex::encode(result);

    // 推断文件扩展名
    let extension = get_extension_from_headers(headers)
        .or_else(|| get_extension_from_url(url))
        .unwrap_or("png");

    let file_name = format!("{}.{}", &hash_hex[..16], extension);

    // 保存文件
    if !icons_dir.exists() {
        create_dir_all(icons_dir).map_err(|e| e.to_string())?;
    }

    let file_path = icons_dir.join(&file_name);

    // 如果文件已存在，则跳过写入，节省磁盘IO
    if !file_path.exists() {
        fs::write(&file_path, &bytes).map_err(|e| e.to_string())?;
        info!("Saved new icon: {file_name}");
    } else {
        info!("Icon already exists, skipping write: {file_name}");
    }

    Ok(file_name)
}

/// 从HTTP响应头中推断文件扩展名
fn get_extension_from_headers(headers: header::HeaderMap) -> Option<&'static str> {
    if let Some(content_type) = headers.get(header::CONTENT_TYPE)
        && let Ok(ct) = content_type.to_str()
    {
        return match ct {
            ct if ct.contains("image/png") => Some("png"),
            ct if ct.contains("image/x-icon") | ct.contains("image/vnd.microsoft.icon") => {
                Some("ico")
            }
            ct if ct.contains("image/svg+xml") => Some("svg"),
            ct if ct.contains("image/jpeg") => Some("jpg"),
            ct if ct.contains("image/gif") => Some("gif"),
            _ => None,
        };
    }
    None
}

/// 从URL路径中推断文件扩展名
fn get_extension_from_url(url: &str) -> Option<&'static str> {
    let path = Url::parse(url).ok()?.path().to_lowercase();
    if path.ends_with(".png") {
        Some("png")
    } else if path.ends_with(".ico") {
        Some("ico")
    } else if path.ends_with(".svg") {
        Some("svg")
    } else if path.ends_with(".jpg") || path.ends_with(".jpeg") {
        Some("jpg")
    } else if path.ends_with(".gif") {
        Some("gif")
    } else {
        None
    }
}

/// 保存用户上传的图标文件到应用的图标目录。
///
/// 该函数会读取给定路径的文件内容，计算其 SHA256 哈希值，
/// 并使用哈希值和原始扩展名重命名后保存。
/// 这可以防止文件名冲突和重复存储相同内容的图片。
#[tauri::command]
pub async fn save_uploaded_icon(app: AppHandle, path: PathBuf) -> Result<String, String> {
    info!("Processing uploaded icon: {path:?}");

    // 读取文件内容
    let bytes = fs::read(&path).map_err(|e| format!("Failed to read uploaded file: {e}"))?;

    // 计算文件内容的哈希值
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let result = hasher.finalize();
    let hash_hex = hex::encode(result);

    // 从原始路径获取文件扩展名
    let extension = path
        .extension()
        .and_then(std::ffi::OsStr::to_str)
        .unwrap_or("png") // 如果没有扩展名则默认为 png
        .to_lowercase();

    let file_name = format!("{}.{}", &hash_hex[..16], extension);

    // 4. 获取应用图标目录的路径
    let icons_dir = storage::root_dir(&app).join("icons");
    if !icons_dir.exists() {
        create_dir_all(&icons_dir).map_err(|e| e.to_string())?;
    }

    let file_path = icons_dir.join(&file_name);

    // 如果文件不存在，则写入文件
    if !file_path.exists() {
        fs::write(&file_path, &bytes).map_err(|e| e.to_string())?;
        info!("Saved new uploaded icon: {file_name}");
    } else {
        info!("Uploaded icon already exists, skipping write: {file_name}");
    }

    // 只返回文件名字符串
    Ok(file_name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    /// 验证跳转时不发送来源信息，图标缺失时仍能获取最终页面标题。
    #[tokio::test]
    async fn missing_favicon_preserves_title() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for (expected_path, status, body) in [
                ("/", "302 Found\r\nLocation: /docs/", ""),
                ("/docs/", "200 OK", "<title>个人文档空间 · Docs</title>"),
                ("/favicon.ico", "404 Not Found", ""),
                ("/missing", "404 Not Found", ""),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut lines = BufReader::new(&mut stream).lines();
                let request = lines.next().unwrap().unwrap();
                assert_eq!(request.split_whitespace().nth(1), Some(expected_path));
                for line in lines {
                    let line = line.unwrap();
                    if line.is_empty() {
                        break;
                    }
                    let header = line.to_ascii_lowercase();
                    assert!(!header.starts_with("user-agent:"));
                    assert!(!header.starts_with("referer:"));
                }
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
        });
        let client = metadata_client()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();

        let metadata = fetch_metadata(&client, &base_url, Path::new(""))
            .await
            .unwrap();
        assert_eq!(metadata.title.as_deref(), Some("个人文档空间 · Docs"));
        assert_eq!(metadata.local_icon_path, None);

        let result = fetch_metadata(&client, &format!("{base_url}/missing"), Path::new("")).await;
        assert!(matches!(result, Err(error) if error.contains("404 Not Found")));
        server.join().unwrap();
    }
}
