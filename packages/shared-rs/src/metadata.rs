//! 桌面端和服务端共用的站点信息解析规则。
use scraper::{Html, Selector};
use url::Url;

/// 在同步作用域中解析标题和图标，避免跨 await 持有 HTML 文档。
pub fn parse_metadata_from_body(body: &str, base_url: &str) -> (Option<String>, Option<String>) {
    let document = Html::parse_document(body);
    let title_selector = Selector::parse("title").unwrap();
    let title = document.select(&title_selector).next().and_then(|element| {
        let text = element.text().collect::<String>();
        let title = text.trim();
        if title.is_empty() {
            Url::parse(base_url).ok()?.host_str().map(str::to_owned)
        } else {
            Some(title.to_owned())
        }
    });
    (title, find_favicon_url(&document, base_url))
}

/// 解析绝对或相对跳转地址。
pub fn resolve_redirect_url(base_url: &str, location: &str) -> Option<String> {
    let trimmed = location.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(url) = Url::parse(trimmed) {
        return Some(url.to_string());
    }
    let base = Url::parse(base_url).ok()?;
    base.join(trimmed).ok().map(|url| url.to_string())
}

/// 查找HTML中的`<meta http-equiv="refresh" ...>`重定向URL。
pub fn find_meta_refresh_url(body: &str, base_url: &str) -> Option<String> {
    let document = Html::parse_document(body);
    let selector = Selector::parse("meta[http-equiv]").ok()?;

    for element in document.select(&selector) {
        let equiv = element.value().attr("http-equiv").unwrap_or("");
        if !equiv.eq_ignore_ascii_case("refresh") {
            continue;
        }

        let content = element.value().attr("content").unwrap_or("").trim();
        if content.is_empty() {
            continue;
        }

        if let Some(url_part) = extract_refresh_url(content)
            && let Some(resolved) = resolve_redirect_url(base_url, &url_part)
        {
            return Some(resolved);
        }
    }

    None
}

/// 从刷新指令中提取目标地址。
fn extract_refresh_url(content: &str) -> Option<String> {
    let lower = content.to_ascii_lowercase();
    let pos = lower.find("url=")?;
    let after = &content[pos + 4..];
    let trimmed = after.trim().trim_matches('"').trim_matches('\'');
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// LuCI 在未登录时也可能返回可用的页面标题。
pub fn allow_403_for(url: &str) -> bool {
    let Ok(url) = Url::parse(url) else {
        return false;
    };
    let path = url.path();
    matches!(path, "/cgi-bin/luci/" | "/cgi-bin/luci/admin/status")
}

/// 在HTML文档中查找最合适的`favicon URL`
fn find_favicon_url(document: &Html, base_url_str: &str) -> Option<String> {
    let base_url = Url::parse(base_url_str).ok()?;

    let selectors = [
        "link[rel='icon']",
        "link[rel='apple-touch-icon']",
        "link[rel='shortcut icon']",
    ];

    for selector in selectors.iter() {
        if let Some(element) = document.select(&Selector::parse(selector).unwrap()).next()
            && let Some(href) = element.value().attr("href")
            && !href.trim().is_empty()
            && let Ok(absolute_url) = base_url.join(href.trim())
        {
            return Some(absolute_url.to_string());
        }
    }

    // Fallback to /favicon.ico
    base_url
        .join("/favicon.ico")
        .ok()
        .map(|url| url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 验证标题实体、图标优先级、跳转和缺省值。
    #[test]
    fn resolves_site_metadata() {
        let url = "https://docs.example:9999/a/index.html";
        let html = r#"<title> A &amp; B </title><link rel="apple-touch-icon" href="/apple.png"><link rel="icon" href="logo.png">"#;
        let (title, icon) = parse_metadata_from_body(html, url);
        assert_eq!(title.as_deref(), Some("A & B"));
        assert_eq!(
            icon.as_deref(),
            Some("https://docs.example:9999/a/logo.png")
        );
        let (title, icon) = parse_metadata_from_body("<title> </title>", url);
        assert_eq!(title.as_deref(), Some("docs.example"));
        assert_eq!(
            icon.as_deref(),
            Some("https://docs.example:9999/favicon.ico")
        );
        assert_eq!(parse_metadata_from_body("", url).0, None);
        assert_eq!(
            find_meta_refresh_url(
                r#"<meta http-equiv="refresh" content="0; URL=../home">"#,
                url
            )
            .as_deref(),
            Some("https://docs.example:9999/home")
        );
        assert!(allow_403_for("http://router/cgi-bin/luci/"));
        assert!(!allow_403_for(url));
    }
}
