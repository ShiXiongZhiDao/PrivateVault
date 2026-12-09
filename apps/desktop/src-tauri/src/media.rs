#![forbid(unsafe_code)]

use http::{HeaderValue, Method, Request, Response, StatusCode, header};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use vault_core::VaultError;
use vault_manager_core::{
    DocumentEntry, DocumentInfo, DocumentKind, ManagerService, ReaderTicket, TextEncoding,
    TextPreview,
};
use vault_manager_media::protocol::{
    MediaResource, media_headers, parse_media_path, range_error_headers,
};
use vault_manager_media::{ByteRange, parse_asset_id};

use crate::{AppState, SafeError};

/// 单次 Range 响应的字节上限。媒体经自定义协议交给 WebView，一次返回超大区间会把
/// 整个明文读进内存；超限时截断为可续传的分片（见 [`resolve_bounds`]）而不是报 416。
/// 无 Range 的整文件请求不受此限制（PDF.js 依赖它拿到完整内容）。
const MAX_MEDIA_RESPONSE_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReaderTicketDto {
    pub token: String,
    pub stream_url: String,
    pub thumb_url: Option<String>,
    pub mime: String,
    pub size: u64,
    pub has_thumbnail: bool,
    pub progress: String,
}

impl From<ReaderTicket> for ReaderTicketDto {
    fn from(value: ReaderTicket) -> Self {
        Self {
            token: value.token,
            stream_url: value.stream_url,
            thumb_url: value.thumb_url,
            mime: value.mime,
            size: value.size,
            has_thumbnail: value.has_thumbnail,
            progress: value.progress.to_string(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextPreviewDto {
    pub text: String,
    pub encoding: String,
    pub truncated: bool,
}

impl From<TextPreview> for TextPreviewDto {
    fn from(value: TextPreview) -> Self {
        Self {
            text: value.text.to_string(),
            encoding: value.encoding.as_str().to_owned(),
            truncated: value.truncated,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentEntryDto {
    pub name: String,
    pub compressed_size: u64,
    pub uncompressed_size: u64,
}

impl From<DocumentEntry> for DocumentEntryDto {
    fn from(value: DocumentEntry) -> Self {
        Self {
            name: value.name,
            compressed_size: value.compressed_size,
            uncompressed_size: value.uncompressed_size,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentInfoDto {
    pub kind: String,
    pub entries: Vec<DocumentEntryDto>,
    pub cover: Option<DocumentEntryDto>,
}

impl From<DocumentInfo> for DocumentInfoDto {
    fn from(value: DocumentInfo) -> Self {
        Self {
            kind: match value.kind {
                DocumentKind::Cbz => "cbz",
                DocumentKind::Epub => "epub",
            }
            .to_owned(),
            entries: value.entries.into_iter().map(Into::into).collect(),
            cover: value.cover.map(Into::into),
        }
    }
}

#[tauri::command]
pub fn get_asset_document(app: AppHandle, asset_id: String) -> Result<DocumentInfoDto, SafeError> {
    let asset_id =
        parse_asset_id(&asset_id).map_err(|_| VaultError::InvalidInput("invalid asset id"))?;
    app.state::<AppState>()
        .vault_manager
        .get_asset_document(&asset_id)
        .map(Into::into)
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn open_asset_reader(app: AppHandle, asset_id: String) -> Result<ReaderTicketDto, SafeError> {
    let asset_id =
        parse_asset_id(&asset_id).map_err(|_| VaultError::InvalidInput("invalid asset id"))?;
    app.state::<AppState>()
        .vault_manager
        .open_asset_reader(&asset_id)
        .map(ReaderTicketDto::from)
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn close_asset_reader(app: AppHandle, token: String) -> Result<(), SafeError> {
    app.state::<AppState>()
        .vault_manager
        .close_asset_reader(&token)
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn read_text_preview(
    app: AppHandle,
    token: String,
    encoding: Option<String>,
) -> Result<TextPreviewDto, SafeError> {
    let encoding = match encoding.as_deref() {
        None => None,
        Some("utf-8") => Some(TextEncoding::Utf8),
        Some("utf-16le") => Some(TextEncoding::Utf16Le),
        Some("utf-16be") => Some(TextEncoding::Utf16Be),
        Some("gb18030") => Some(TextEncoding::Gb18030),
        _ => return Err(VaultError::InvalidInput("unsupported text encoding").into()),
    };
    app.state::<AppState>()
        .vault_manager
        .read_text_preview(&token, encoding)
        .map(TextPreviewDto::from)
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn save_reading_progress(
    app: AppHandle,
    asset_id: String,
    progress: String,
) -> Result<(), SafeError> {
    let asset_id =
        parse_asset_id(&asset_id).map_err(|_| VaultError::InvalidInput("invalid asset id"))?;
    let state = app.state::<AppState>();
    // ADR-0028：进度未变化时不写盘、不广播（多窗口 30 秒周期保存的去重）。
    let unchanged = state
        .vault_manager
        .get_asset_detail(&asset_id)
        .map(|asset| asset.progress.as_str() == progress.as_str())
        .unwrap_or(false);
    if unchanged {
        return Ok(());
    }
    state
        .vault_manager
        .save_reading_progress(&asset_id, &progress)
        .map_err(SafeError::from)?;
    let _ = app.emit(
        VIEWER_PROGRESS_EVENT,
        ProgressChangedDto {
            asset_id: crate::manager::hex_id(&asset_id),
            progress,
        },
    );
    Ok(())
}

/// 查看器窗口进度变更广播（ADR-0028）。
pub const VIEWER_PROGRESS_EVENT: &str = "vault://progress";

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressChangedDto {
    pub asset_id: String,
    pub progress: String,
}

/// 查看器窗口打开时取票：不记录活动（ADR-0028，后台行为不重置自动锁定时钟）。
#[tauri::command]
pub fn open_viewer_asset_reader(
    app: AppHandle,
    asset_id: String,
) -> Result<ReaderTicketDto, SafeError> {
    let asset_id =
        parse_asset_id(&asset_id).map_err(|_| VaultError::InvalidInput("invalid asset id"))?;
    app.state::<AppState>()
        .vault_manager
        .open_asset_reader_quiet(&asset_id)
        .map(ReaderTicketDto::from)
        .map_err(SafeError::from)
}

pub fn handle_media_request(app: &AppHandle, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let response =
        handle_media_request_for_manager(&app.state::<AppState>().vault_manager, request);
    let Some(origin) = request
        .headers()
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
        .filter(|value| is_allowed_origin(value))
    else {
        return response;
    };
    let mut response = response;
    if let Ok(value) = HeaderValue::from_str(origin) {
        response
            .headers_mut()
            .insert("Access-Control-Allow-Origin", value);
    }
    response
}

fn is_allowed_origin(value: &str) -> bool {
    matches!(
        value,
        "http://tauri.localhost"
            | "http://127.0.0.1:1420"
            | "http://localhost:1420"
            | "http://127.0.0.1:1421"
            | "http://127.0.0.1:1422"
            | "http://localhost:1422"
    )
}

fn handle_media_request_for_manager(
    manager: &ManagerService,
    request: &Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    let path = match parse_media_path(request.uri()) {
        Ok(path) => path,
        Err(status) => return empty_response(status),
    };
    if request.method() == Method::OPTIONS {
        let mut response = empty_response(StatusCode::NO_CONTENT);
        response
            .headers_mut()
            .insert(header::ALLOW, static_header("GET, HEAD, OPTIONS"));
        response.headers_mut().insert(
            "Access-Control-Allow-Methods",
            static_header("GET, HEAD, OPTIONS"),
        );
        response
            .headers_mut()
            .insert("Access-Control-Allow-Headers", static_header("Range"));
        return response;
    }
    if request.method() != Method::GET && request.method() != Method::HEAD {
        let mut response = empty_response(StatusCode::METHOD_NOT_ALLOWED);
        response
            .headers_mut()
            .insert(header::ALLOW, static_header("GET, HEAD, OPTIONS"));
        response.headers_mut().insert(
            "Access-Control-Allow-Methods",
            static_header("GET, HEAD, OPTIONS"),
        );
        response
            .headers_mut()
            .insert("Access-Control-Allow-Headers", static_header("Range"));
        return response;
    }

    if let Err(error) = manager.validate_asset_reader(&path.token, path.asset_id) {
        return error_response(error);
    }

    let (mime, total_length, full_body) = match &path.resource {
        MediaResource::Stream => {
            let asset = match manager.get_asset_detail(&path.asset_id) {
                Ok(asset) => asset,
                Err(error) => return error_response(error),
            };
            (asset.mime.to_string(), asset.original_size, None)
        }
        MediaResource::Thumbnail => match manager
            .get_asset_thumbnail_for_reader(&path.token, path.asset_id)
        {
            Ok(thumbnail) => (
                thumbnail.mime.to_owned(),
                thumbnail.jpeg.len() as u64,
                Some(thumbnail.jpeg.to_vec()),
            ),
            Err(VaultError::ManagerUnsupported) => return empty_response(StatusCode::NOT_FOUND),
            Err(error) => return error_response(error),
        },
        MediaResource::Document(resource_path) => {
            match manager.read_asset_document_resource_for_reader(
                &path.token,
                path.asset_id,
                resource_path,
            ) {
                Ok(resource) => (
                    resource.mime.to_owned(),
                    resource.bytes.len() as u64,
                    Some(resource.bytes.to_vec()),
                ),
                Err(error) => return error_response(error),
            }
        }
    };

    let range = match request.headers().get(header::RANGE) {
        None => None,
        Some(value) => match value
            .to_str()
            .ok()
            .and_then(|text| ByteRange::parse(text).ok())
        {
            Some(range) => Some(range),
            None => {
                return response_with_headers(
                    StatusCode::RANGE_NOT_SATISFIABLE,
                    range_error_headers(total_length),
                    Vec::new(),
                );
            }
        },
    };
    let bounds = match range {
        Some(range) => match resolve_bounds(range, total_length) {
            Some(bounds) => Some(bounds),
            None => {
                return response_with_headers(
                    StatusCode::RANGE_NOT_SATISFIABLE,
                    range_error_headers(total_length),
                    Vec::new(),
                );
            }
        },
        None if total_length == 0 => None,
        // 无 Range 的整文件请求必须返回完整内容与真实 Content-Length：PDF.js 的首个请求
        // 就是不带 Range 的 GET（见 pdf.mjs 的 fetch_stream），它按 Content-Length 认定
        // 文件大小并据此启用分块；这里截断会被当成完整文件解析成无效 PDF。
        None => Some((0, total_length - 1)),
    };
    let (start, selected_length) = match bounds {
        Some((start, end)) => (start, end - start + 1),
        None => (0, 0),
    };

    let body = if request.method() == Method::HEAD {
        Vec::new()
    } else if let Some(full_body) = full_body {
        let start = start as usize;
        let end = start + selected_length as usize;
        full_body[start..end].to_vec()
    } else {
        match manager.read_asset_reader_range_for_asset(
            &path.token,
            path.asset_id,
            start,
            selected_length,
        ) {
            Ok(bytes) => bytes.to_vec(),
            Err(error) => return error_response(error),
        }
    };
    if let Err(error) = manager.validate_asset_reader(&path.token, path.asset_id) {
        return error_response(error);
    }
    let status = if range.is_some() || selected_length != total_length {
        StatusCode::PARTIAL_CONTENT
    } else {
        StatusCode::OK
    };
    response_with_headers(status, media_headers(&mime, total_length, bounds), body)
}

/// 把请求区间收敛到 [`MAX_MEDIA_RESPONSE_BYTES`] 以内：服务器允许返回比请求更短的
/// 区间，客户端（PDF.js、mpv）会继续发后续 Range。返回 `None` 表示区间确实不可满足。
fn resolve_bounds(range: ByteRange, total_length: u64) -> Option<(u64, u64)> {
    let (start, end) = range.resolve(total_length)?;
    let end = end.min(start.saturating_add(MAX_MEDIA_RESPONSE_BYTES - 1));
    Some((start, end))
}

fn error_response(error: VaultError) -> Response<Vec<u8>> {
    let status = match error {
        VaultError::ManagerLocked | VaultError::ManagerSessionExpired => StatusCode::GONE,
        VaultError::ManagerCorrupt
        | VaultError::PasswordOrIntegrityFailure
        | VaultError::MalformedContainer => StatusCode::UNPROCESSABLE_ENTITY,
        VaultError::ManagerLimit | VaultError::InvalidInput(_) => StatusCode::RANGE_NOT_SATISFIABLE,
        VaultError::ManagerUnsupported | VaultError::UnsupportedFormat => {
            StatusCode::UNSUPPORTED_MEDIA_TYPE
        }
        VaultError::ManagerPathNotAllowed => StatusCode::NOT_FOUND,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    };
    empty_response(status)
}

fn empty_response(status: StatusCode) -> Response<Vec<u8>> {
    response_with_headers(
        status,
        media_headers("application/octet-stream", 0, None),
        Vec::new(),
    )
}

fn response_with_headers(
    status: StatusCode,
    headers: http::HeaderMap,
    body: Vec<u8>,
) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .body(body)
        .map(|mut response| {
            response.headers_mut().extend(headers);
            response
        })
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

fn static_header(value: &'static str) -> http::HeaderValue {
    http::HeaderValue::from_static(value)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::fs;

    use vault_core::CancellationToken;
    use vault_manager_core::{AssetQuery, ImportOptions};

    use super::*;

    fn request(method: Method, uri: &str, range: Option<&str>) -> Request<Vec<u8>> {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(range) = range {
            builder = builder.header(header::RANGE, range);
        }
        builder.body(Vec::new()).unwrap()
    }

    #[test]
    fn large_assets_support_ranges_and_full_downloads() {
        // 复现：173 MiB 的 PDF 曾因 Range 超过 64 MiB 上限被回 416；截断整文件响应又会让
        // PDF.js 按错误的 Content-Length 解析出 "Invalid PDF structure"。
        const SIZE: usize = 64 * 1024 * 1024 + 1;
        let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
        let source = temp.path().join("large.pdf");
        fs::write(&source, vec![0x5au8; SIZE]).unwrap();
        let manager = ManagerService::new();
        manager
            .create_vault(temp.path(), "Large", "correct horse battery staple")
            .unwrap();
        manager
            .import_files(
                std::slice::from_ref(&source),
                [0; 16],
                ImportOptions::default(),
                &mut |_| {},
                &CancellationToken::default(),
            )
            .unwrap();
        let asset = manager
            .list_assets(&AssetQuery {
                limit: 10,
                ..AssetQuery::default()
            })
            .unwrap()
            .assets
            .into_iter()
            .find(|asset| asset.name.as_str() == "large.pdf")
            .unwrap();
        let ticket = manager.open_asset_reader(&asset.asset_id).unwrap();

        let response = handle_media_request_for_manager(
            &manager,
            &request(Method::GET, &ticket.stream_url, Some("bytes=0-")),
        );
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            response.headers()[header::CONTENT_RANGE],
            format!("bytes 0-{}/{SIZE}", MAX_MEDIA_RESPONSE_BYTES - 1)
        );
        assert_eq!(response.body().len() as u64, MAX_MEDIA_RESPONSE_BYTES);

        // 无 Range 的整文件请求返回完整内容与真实长度：PDF.js 靠它认定文件大小。
        let response = handle_media_request_for_manager(
            &manager,
            &request(Method::GET, &ticket.stream_url, None),
        );
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.body().len(), SIZE);
        assert_eq!(response.headers()[header::CONTENT_LENGTH], SIZE.to_string());

        // 超出末尾的区间仍然是真正的 416。
        let response = handle_media_request_for_manager(
            &manager,
            &request(
                Method::GET,
                &ticket.stream_url,
                Some(&format!("bytes={SIZE}-")),
            ),
        );
        assert_eq!(response.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    }

    #[test]
    fn protocol_serves_ranges_head_errors_and_lock_gone() {
        let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
        let first_path = temp.path().join("first.mp4");
        let second_path = temp.path().join("second.mp4");
        fs::write(&first_path, b"0123456789abcdef").unwrap();
        fs::write(&second_path, b"second").unwrap();
        let manager = ManagerService::new();
        manager
            .create_vault(temp.path(), "Protocol", "correct horse battery staple")
            .unwrap();
        manager
            .import_files(
                &[first_path, second_path],
                [0; 16],
                ImportOptions::default(),
                &mut |_| {},
                &CancellationToken::default(),
            )
            .unwrap();
        let assets = manager
            .list_assets(&AssetQuery {
                limit: 10,
                ..AssetQuery::default()
            })
            .unwrap()
            .assets;
        let first = assets
            .iter()
            .find(|asset| asset.name.as_str() == "first.mp4")
            .unwrap();
        let second = assets
            .iter()
            .find(|asset| asset.name.as_str() == "second.mp4")
            .unwrap();
        let ticket = manager.open_asset_reader(&first.asset_id).unwrap();

        let response = handle_media_request_for_manager(
            &manager,
            &request(Method::GET, &ticket.stream_url, None),
        );
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.body(), b"0123456789abcdef");
        assert_eq!(response.headers()[header::ACCEPT_RANGES], "bytes");
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        assert_eq!(
            response.headers()["Access-Control-Allow-Origin"],
            "http://tauri.localhost"
        );

        let response = handle_media_request_for_manager(
            &manager,
            &request(Method::GET, &ticket.stream_url, Some("bytes=2-5")),
        );
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(response.body(), b"2345");
        assert_eq!(response.headers()[header::CONTENT_RANGE], "bytes 2-5/16");

        let response = handle_media_request_for_manager(
            &manager,
            &request(Method::HEAD, &ticket.stream_url, Some("bytes=-4")),
        );
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert!(response.body().is_empty());
        assert_eq!(response.headers()[header::CONTENT_LENGTH], "4");
        assert_eq!(response.headers()[header::CONTENT_RANGE], "bytes 12-15/16");

        let response = handle_media_request_for_manager(
            &manager,
            &request(Method::GET, &ticket.stream_url, Some("bytes=16-")),
        );
        assert_eq!(response.status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(response.headers()[header::CONTENT_RANGE], "bytes */16");

        let wrong_url = ticket.stream_url.replace(
            &first
                .asset_id
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>(),
            &second
                .asset_id
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>(),
        );
        let response =
            handle_media_request_for_manager(&manager, &request(Method::GET, &wrong_url, None));
        assert_eq!(response.status(), StatusCode::GONE);

        manager.close_asset_reader(&ticket.token).unwrap();
        let object_id = first
            .object_id
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let object_path = manager
            .get_vault_status()
            .path
            .unwrap()
            .join("objects")
            .join(&object_id[..2])
            .join(&object_id[2..4])
            .join(format!("{object_id}.pvo"));
        let mut bytes = fs::read(&object_path).unwrap();
        bytes[180] ^= 1;
        fs::write(&object_path, bytes).unwrap();
        let ticket = manager.open_asset_reader(&first.asset_id).unwrap();
        let response = handle_media_request_for_manager(
            &manager,
            &request(Method::GET, &ticket.stream_url, Some("bytes=0-3")),
        );
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);

        manager.lock_vault().unwrap();
        let response = handle_media_request_for_manager(
            &manager,
            &request(Method::GET, &ticket.stream_url, None),
        );
        assert_eq!(response.status(), StatusCode::GONE);
    }
}
