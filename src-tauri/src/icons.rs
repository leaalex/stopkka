use std::io::Read;
use std::path::Path;
use std::time::Duration;

use base64::Engine;
use image::ImageFormat;
use tauri::Url;

pub fn data_url(png: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    )
}

pub fn ensure(dir: &Path, id: &str, page_url: &str) -> Option<Vec<u8>> {
    let _ = std::fs::create_dir_all(dir);
    let image_path = dir.join(format!("{id}.png"));
    let source_path = dir.join(format!("{id}.url"));
    if let Ok(source) = std::fs::read_to_string(&source_path) {
        if source == page_url {
            if let Ok(bytes) = std::fs::read(&image_path) {
                return Some(bytes);
            }
        }
    }
    let png = fetch(page_url)?;
    let _ = std::fs::write(&image_path, &png);
    let _ = std::fs::write(&source_path, page_url);
    Some(png)
}

fn fetch(page_url: &str) -> Option<Vec<u8>> {
    let page = Url::parse(page_url).ok()?;
    let origin = format!("{}://{}", page.scheme(), page.host_str()?);
    let mut candidates = vec![format!("{origin}/favicon.ico")];
    if let Some(html) = get_text(page_url) {
        for href in icon_hrefs(&html) {
            if let Some(absolute) = page.join(&href).ok() {
                candidates.push(absolute.to_string());
            }
        }
    }
    for candidate in candidates {
        if let Some(bytes) = get_bytes(&candidate) {
            if let Some(png) = to_png(&bytes) {
                return Some(png);
            }
        }
    }
    None
}

fn icon_hrefs(html: &str) -> Vec<String> {
    let mut found = Vec::new();
    let lower = html.to_ascii_lowercase();
    let mut start = 0;
    while let Some(offset) = lower[start..].find("<link") {
        let tag_start = start + offset;
        let tag_end = lower[tag_start..]
            .find('>')
            .map(|index| tag_start + index)
            .unwrap_or(html.len());
        let tag = &html[tag_start..=tag_end.min(html.len().saturating_sub(1))];
        let tag_lower = tag.to_ascii_lowercase();
        if tag_lower.contains("icon") {
            if let Some(href) = attr(tag, "href") {
                let priority = if tag_lower.contains("apple-touch-icon") {
                    0
                } else {
                    1
                };
                found.push((priority, href));
            }
        }
        start = tag_end.saturating_add(1);
        if start >= html.len() || found.len() >= 8 {
            break;
        }
    }
    found.sort_by_key(|(priority, _)| *priority);
    found.into_iter().map(|(_, href)| href).collect()
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let key = format!("{name}=");
    let index = lower.find(&key)? + key.len();
    let rest = tag[index..].trim_start();
    let quote = rest.chars().next()?;
    if quote == '"' || quote == '\'' {
        let value = rest[1..].split(quote).next()?;
        Some(value.to_string())
    } else {
        Some(
            rest.split_whitespace()
                .next()?
                .trim_end_matches('>')
                .to_string(),
        )
    }
}

fn get_bytes(url: &str) -> Option<Vec<u8>> {
    let response = agent().get(url).call().ok()?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(1_000_000)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.is_empty() { None } else { Some(bytes) }
}

fn get_text(url: &str) -> Option<String> {
    let bytes = get_bytes(url)?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(4))
        .timeout_read(Duration::from_secs(4))
        .build()
}

fn to_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let image = image::load_from_memory(bytes).ok()?;
    let image = image.resize(128, 128, image::imageops::FilterType::Lanczos3);
    let mut png = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut png), ImageFormat::Png)
        .ok()?;
    Some(png)
}
