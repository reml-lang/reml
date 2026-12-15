//! Pure operations on remote URLs, query strings, and paths relative to the cache.
use std::path::{Component, Path, PathBuf};

pub(super) fn sanitize_remote_cache_path(
    path: &str,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let path = Path::new(path);
    if path.as_os_str().is_empty() || path.is_absolute() {
        return Err(format!(
            "remote artifact path は相対パスである必要があります: {}",
            path.display()
        )
        .into());
    }
    for component in path.components() {
        match component {
            Component::Normal(_) => {}
            _ => {
                return Err(format!(
                    "remote artifact path に許可されない component が含まれます: {}",
                    path.display()
                )
                .into())
            }
        }
    }
    Ok(path.to_path_buf())
}

pub(super) fn is_http_url(value: &str) -> bool {
    value.starts_with("http://") || value.starts_with("https://")
}

pub(super) fn remote_url_parent(url: &str) -> Result<String, Box<dyn std::error::Error>> {
    let path_part = url.split(['?', '#']).next().unwrap_or(url);
    let Some(index) = path_part.rfind('/') else {
        return Err(format!("URL の親 directory を解決できません: {url}").into());
    };
    Ok(path_part[..=index].to_string())
}

pub(super) fn resolve_remote_url(
    base_parent: &str,
    path_or_uri: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    if is_http_url(path_or_uri) {
        return Ok(path_or_uri.to_string());
    }
    if path_or_uri.starts_with('/') {
        let Some(scheme_end) = base_parent.find("://") else {
            return Err(format!("URL origin を解決できません: {base_parent}").into());
        };
        let origin_start = scheme_end + 3;
        let origin_end = base_parent[origin_start..]
            .find('/')
            .map(|offset| origin_start + offset)
            .unwrap_or(base_parent.len());
        return Ok(format!("{}{}", &base_parent[..origin_end], path_or_uri));
    }
    Ok(format!("{base_parent}{path_or_uri}"))
}

pub(super) fn remote_url_filename(url: &str) -> Option<String> {
    let path_part = url.split(['?', '#']).next().unwrap_or(url);
    path_part
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}

pub(super) fn percent_encode_query_value(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(byte as char)
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}
