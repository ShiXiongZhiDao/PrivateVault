#![forbid(unsafe_code)]

use http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use percent_encoding::NON_ALPHANUMERIC;

pub const MEDIA_HOST: &str = "vault-media.localhost";
pub const MEDIA_TOKEN_BYTES: usize = 32;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MediaResource {
    Stream,
    Thumbnail,
    Document(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MediaPath {
    pub token: String,
    pub asset_id: [u8; 16],
    pub resource: MediaResource,
}

pub fn parse_media_path(uri: &Uri) -> Result<MediaPath, StatusCode> {
    if uri.host() != Some(MEDIA_HOST) && uri.host() != Some("localhost") {
        return Err(StatusCode::NOT_FOUND);
    }
    if uri.query().is_some() {
        return Err(StatusCode::NOT_FOUND);
    }
    let rest = uri.path().strip_prefix('/').ok_or(StatusCode::NOT_FOUND)?;
    let rest = rest.strip_prefix("s/").ok_or(StatusCode::NOT_FOUND)?;
    let (token, rest) = rest.split_once('/').ok_or(StatusCode::NOT_FOUND)?;
    if token.len() != MEDIA_TOKEN_BYTES * 2 || !is_lower_hex(token) {
        return Err(StatusCode::NOT_FOUND);
    }
    let rest = rest.strip_prefix("asset/").ok_or(StatusCode::NOT_FOUND)?;
    let (asset, tail) = rest.split_once('/').ok_or(StatusCode::NOT_FOUND)?;
    let asset_id = parse_asset_id(asset).map_err(|_| StatusCode::NOT_FOUND)?;
    let resource = match tail {
        "stream" => MediaResource::Stream,
        "thumb" => MediaResource::Thumbnail,
        tail => {
            let encoded = tail.strip_prefix("doc/").ok_or(StatusCode::NOT_FOUND)?;
            if encoded.is_empty() {
                return Err(StatusCode::NOT_FOUND);
            }
            let decoded = percent_encoding::percent_decode_str(encoded)
                .decode_utf8()
                .map_err(|_| StatusCode::NOT_FOUND)?;
            if decoded.is_empty()
                || decoded.starts_with('/')
                || decoded.chars().any(char::is_control)
            {
                return Err(StatusCode::NOT_FOUND);
            }
            MediaResource::Document(decoded.into_owned())
        }
    };
    Ok(MediaPath {
        token: token.to_owned(),
        asset_id,
        resource,
    })
}

pub fn stream_url(token: &str, asset_id: [u8; 16]) -> String {
    format!(
        "http://{MEDIA_HOST}/s/{token}/asset/{}/stream",
        hex_lower(&asset_id)
    )
}

pub fn thumbnail_url(token: &str, asset_id: [u8; 16]) -> String {
    format!(
        "http://{MEDIA_HOST}/s/{token}/asset/{}/thumb",
        hex_lower(&asset_id)
    )
}

pub fn document_url(token: &str, asset_id: [u8; 16], path: &str) -> String {
    let encoded = path
        .split('/')
        .map(|segment| percent_encoding::utf8_percent_encode(segment, NON_ALPHANUMERIC).to_string())
        .collect::<Vec<_>>()
        .join("/");
    format!(
        "http://{MEDIA_HOST}/s/{token}/asset/{}/doc/{encoded}",
        hex_lower(&asset_id)
    )
}

pub fn document_content_type(path: &str) -> &'static str {
    let extension = path
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "html" | "htm" | "xhtml" => "application/xhtml+xml",
        "css" => "text/css",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        _ => "application/octet-stream",
    }
}

pub fn media_headers(mime: &str, total_length: u64, range: Option<(u64, u64)>) -> HeaderMap {
    let mut headers = HeaderMap::new();
    apply_security_headers(&mut headers);
    let (length, content_range) = match range {
        Some((start, end)) => (
            end.saturating_sub(start).saturating_add(1),
            Some(format!("bytes {start}-{end}/{total_length}")),
        ),
        None => (total_length, None),
    };
    if let Ok(value) = HeaderValue::from_str(mime) {
        headers.insert(header::CONTENT_TYPE, value);
    }
    if let Ok(value) = HeaderValue::from_str(&length.to_string()) {
        headers.insert(header::CONTENT_LENGTH, value);
    }
    if let Ok(value) = HeaderValue::from_str("bytes") {
        headers.insert(header::ACCEPT_RANGES, value);
    }
    if let Some(value) = content_range
        && let Ok(value) = HeaderValue::from_str(&value)
    {
        headers.insert(header::CONTENT_RANGE, value);
    }
    headers
}

pub fn range_error_headers(total_length: u64) -> HeaderMap {
    let mut headers = HeaderMap::new();
    apply_security_headers(&mut headers);
    if let Ok(value) = HeaderValue::from_str(&format!("bytes */{total_length}")) {
        headers.insert(header::CONTENT_RANGE, value);
    }
    if let Ok(value) = HeaderValue::from_str("0") {
        headers.insert(header::CONTENT_LENGTH, value);
    }
    headers
}

fn apply_security_headers(headers: &mut HeaderMap) {
    for (name, value) in [
        (header::CACHE_CONTROL, "no-store"),
        (header::PRAGMA, "no-cache"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::VARY, "Origin"),
    ] {
        if let Ok(value) = HeaderValue::from_str(value) {
            headers.insert(name, value);
        }
    }
    for (name, value) in [
        ("Access-Control-Allow-Origin", "http://tauri.localhost"),
        (
            "Access-Control-Expose-Headers",
            "Content-Range, Content-Length, Accept-Ranges, Content-Type, Cache-Control, Pragma, X-Content-Type-Options",
        ),
    ] {
        if let Ok(value) = HeaderValue::from_str(value) {
            headers.insert(name, value);
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AssetIdParseError;

pub fn parse_asset_id(value: &str) -> Result<[u8; 16], AssetIdParseError> {
    if value.len() != 32 || !is_lower_hex(value) {
        return Err(AssetIdParseError);
    }
    let mut output = [0u8; 16];
    for (index, byte) in output.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&value[index * 2..index * 2 + 2], 16)
            .map_err(|_| AssetIdParseError)?;
    }
    Ok(output)
}

fn is_lower_hex(value: &str) -> bool {
    value
        .bytes()
        .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn hex_lower(bytes: &[u8; 16]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn parses_stream_thumbnail_and_document_paths() {
        let token = "ab".repeat(32);
        let asset = "12".repeat(16);
        let stream: Uri = format!("http://{MEDIA_HOST}/s/{token}/asset/{asset}/stream")
            .parse()
            .unwrap();
        assert_eq!(
            parse_media_path(&stream).unwrap(),
            MediaPath {
                token: token.clone(),
                asset_id: [0x12; 16],
                resource: MediaResource::Stream,
            }
        );
        let document: Uri =
            format!("http://localhost/s/{token}/asset/{asset}/doc/Text/Chapter%201.xhtml")
                .parse()
                .unwrap();
        assert_eq!(
            parse_media_path(&document).unwrap().resource,
            MediaResource::Document("Text/Chapter 1.xhtml".to_owned())
        );
    }

    #[test]
    fn rejects_wrong_host_token_asset_and_routes() {
        for value in [
            format!(
                "http://example.com/s/{}/asset/{}/stream",
                "ab".repeat(32),
                "12".repeat(16)
            ),
            format!(
                "http://{MEDIA_HOST}/s/short/asset/{}/stream",
                "12".repeat(16)
            ),
            format!("http://{MEDIA_HOST}/s/{}/asset/XYZ/stream", "ab".repeat(32)),
            format!(
                "http://{MEDIA_HOST}/s/{}/asset/{}/unknown",
                "ab".repeat(32),
                "12".repeat(16)
            ),
        ] {
            assert!(parse_media_path(&value.parse().unwrap()).is_err());
        }
    }

    #[test]
    fn emits_range_and_security_headers() {
        let headers = media_headers("video/mp4", 1000, Some((100, 199)));
        assert_eq!(headers[header::CONTENT_RANGE], "bytes 100-199/1000");
        assert_eq!(headers[header::CONTENT_LENGTH], "100");
        assert_eq!(headers[header::ACCEPT_RANGES], "bytes");
        assert_eq!(headers[header::CACHE_CONTROL], "no-store");
        assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(
            range_error_headers(1000)[header::CONTENT_RANGE],
            "bytes */1000"
        );
    }
}
