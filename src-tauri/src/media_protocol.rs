//! Local media protocol (`fetchly-media://`) for safe library playback (T-502).
//!
//! The protocol serves only files registered in the local library, addressed by
//! library record ID — never by a user-supplied filesystem path. Requests are
//! resolved through [`LibraryRepository`], validated against the effective
//! download root (lexically and after canonicalization so symlink escapes are
//! rejected), and streamed with HTTP `Range` / `HEAD` semantics for seeking.
//!
//! # URL format
//!
//! Tauri maps custom schemes differently per platform:
//!
//! - **Linux / macOS:** `fetchly-media://localhost/item/<library_id>`
//! - **Windows (and Android):** `http://fetchly-media.localhost/item/<library_id>`
//!
//! The UI must only ever put a library record ID in the URL; it must never send
//! filesystem paths. Use [`media_item_url`] / [`media_item_url_for`] to build a
//! URL for a known-valid ID (or replicate the format in the UI player for
//! T-504 using the current platform's mapped origin).
//!
//! # Security properties
//!
//! - Only `GET` and `HEAD` are accepted; other methods return `405 Method Not
//!   Allowed` with `Allow: GET, HEAD`.
//! - Only `/item/<library_id>` is routable. Query strings, encoded separators,
//!   backslashes, control characters, traversal segments, extra path segments,
//!   and IDs outside `[A-Za-z0-9_-]{1,64}` are rejected with `400 Bad Request`
//!   (unknown routes return `404 Not Found`).
//! - Unknown IDs, records marked `missing`, and records whose file no longer
//!   exists return `404 Not Found`.
//! - Stored paths that are relative, contain `..`/control characters, are not
//!   lexically inside the configured download root, canonicalize outside the
//!   canonical download root (for example through a symlink), or are not
//!   regular files return `403 Forbidden`.
//! - Errors have an empty body and never include system paths, SQL messages,
//!   record file paths, or raw request input. Logs record only a static
//!   category/status, never paths or IDs.
//! - Single `Range: bytes=...` requests return `206 Partial Content` with
//!   `Content-Range`, `Accept-Ranges: bytes`, and `Content-Length`. Malformed,
//!   multi-range, or unsatisfiable ranges return `416 Range Not Satisfiable`
//!   with `Content-Range: bytes */<total>` and no body. Range reads seek to the
//!   requested offset and read only the requested length.
//!
//! The testable entry point is [`handle_media_request`], which runs entirely
//! outside a Tauri runtime. [`register_media_protocol`] wires the production
//! Tauri builder to it using the managed [`AppState`], effective settings, and
//! resolved download directory.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

use fetchly_shared::LibraryItemStatus;
use tauri::http::header::{
    ACCEPT_RANGES, ALLOW, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, RANGE,
};
use tauri::http::{HeaderMap, HeaderValue, Method, Request, Response, StatusCode};
use tauri::{Manager, Runtime};

use crate::app::AppState;
use crate::repositories::{LibraryRepository, SqliteLibraryRepository};

/// Custom URI scheme registered with Tauri.
pub const MEDIA_SCHEME: &str = "fetchly-media";

/// Path prefix for library items (`/item/<library_id>`).
pub const MEDIA_ITEM_PATH_PREFIX: &str = "/item/";

/// Maximum accepted library record ID length (UUIDs are 36 characters).
pub const MAX_LIBRARY_ID_LENGTH: usize = 64;

/// Platform-specific URL forms for the media protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaUrlPlatform {
    /// Linux/macOS (and iOS): `fetchly-media://localhost/item/<id>`.
    Unix,
    /// Windows/Android mapped form: `http://fetchly-media.localhost/item/<id>`.
    Windows,
}

/// Errors mapped to stable HTTP status codes (no response detail leaked).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaError {
    /// Malformed route, query, path, or library ID.
    BadRequest,
    /// Stored path tampering, outside-root path, symlink escape, or non-file.
    Forbidden,
    /// Unknown route/ID, missing library record, or missing file.
    NotFound,
    /// HTTP method other than `GET`/`HEAD`.
    MethodNotAllowed,
    /// Malformed, multi-range, or unsatisfiable `Range` header.
    RangeNotSatisfiable,
    /// Database, configuration, or unexpected I/O failure.
    Internal,
}

impl MediaError {
    /// Returns the HTTP status code for this error.
    pub fn status(self) -> StatusCode {
        match self {
            Self::BadRequest => StatusCode::BAD_REQUEST,
            Self::Forbidden => StatusCode::FORBIDDEN,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::MethodNotAllowed => StatusCode::METHOD_NOT_ALLOWED,
            Self::RangeNotSatisfiable => StatusCode::RANGE_NOT_SATISFIABLE,
            Self::Internal => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

/// Route parser failure categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaRouteError {
    /// The path does not address the item route (for example `/` or `/other`).
    NotFound,
    /// The path looks like an item route but is malformed or unsafe.
    BadRequest,
}

/// A single HTTP byte range parsed from a `Range` header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeSpec {
    /// `bytes=start-end` (inclusive).
    FromTo { start: u64, end: u64 },
    /// `bytes=start-`.
    From { start: u64 },
    /// `bytes=-suffix_length` (last N bytes).
    Suffix { length: u64 },
}

/// Failure categories for `Range` parsing/resolution (all map to HTTP 416).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeError {
    /// Header does not follow `bytes=<range>` syntax or numbers overflow.
    Malformed,
    /// Unit is not `bytes`.
    UnsupportedUnit,
    /// More than one range was requested (multi-range is unsupported).
    MultipleRanges,
    /// Range starts beyond the end of the file, is reversed, or suffix is zero.
    Unsatisfiable,
}

/// Returns whether `id` is a syntactically safe library record ID.
///
/// Library IDs are UUIDs in production; tests/legacy rows may use shorter safe
/// identifiers. Only ASCII letters, digits, `_`, and `-` are allowed, bounded
/// to [`MAX_LIBRARY_ID_LENGTH`] characters.
pub fn is_valid_library_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_LIBRARY_ID_LENGTH
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// Builds the platform-specific media URL for a valid library record ID.
///
/// Returns `None` for an unsafe/invalid ID so callers cannot construct URLs
/// that the handler would reject.
pub fn media_item_url_for(platform: MediaUrlPlatform, id: &str) -> Option<String> {
    if !is_valid_library_id(id) {
        return None;
    }
    match platform {
        MediaUrlPlatform::Unix => Some(format!(
            "{MEDIA_SCHEME}://localhost{MEDIA_ITEM_PATH_PREFIX}{id}"
        )),
        MediaUrlPlatform::Windows => Some(format!(
            "http://{MEDIA_SCHEME}.localhost{MEDIA_ITEM_PATH_PREFIX}{id}"
        )),
    }
}

/// Builds the media URL for the current target platform.
///
/// Linux/macOS use `fetchly-media://localhost/item/<id>`; Windows/Android use
/// the mapped `http://fetchly-media.localhost/item/<id>` origin.
pub fn media_item_url(id: &str) -> Option<String> {
    #[cfg(any(target_os = "windows", target_os = "android"))]
    let platform = MediaUrlPlatform::Windows;
    #[cfg(not(any(target_os = "windows", target_os = "android")))]
    let platform = MediaUrlPlatform::Unix;
    media_item_url_for(platform, id)
}

/// Parses the path portion of a media protocol request (`/item/<library_id>`).
///
/// Query strings are checked by the request handler before calling this. A
/// single leading and/or trailing slash is tolerated; encoded characters,
/// backslashes, control/non-ASCII characters, extra segments, traversal, and
/// invalid IDs are rejected.
pub fn parse_item_path(path: &str) -> Result<&str, MediaRouteError> {
    if path.is_empty() {
        return Err(MediaRouteError::NotFound);
    }
    if !path.is_ascii()
        || path.bytes().any(|byte| {
            byte.is_ascii_control() || byte == b'\\' || byte == b'%' || byte == b'?' || byte == b'#'
        })
    {
        return Err(MediaRouteError::BadRequest);
    }

    let mut body = path;
    if let Some(rest) = body.strip_prefix('/') {
        body = rest;
    }
    if let Some(rest) = body.strip_suffix('/') {
        body = rest;
    }

    let Some(rest) = body.strip_prefix("item/") else {
        return if body == "item" {
            Err(MediaRouteError::BadRequest)
        } else {
            Err(MediaRouteError::NotFound)
        };
    };
    if rest.is_empty() || rest.contains('/') || !is_valid_library_id(rest) {
        return Err(MediaRouteError::BadRequest);
    }
    Ok(rest)
}

/// Parses a single `Range` header value (`bytes=...`).
///
/// Only a single byte range is supported. Multi-range, non-byte units,
/// malformed values, zero/overflowing numbers, and reversed ranges are
/// rejected; the caller maps every variant to `416 Range Not Satisfiable`.
pub fn parse_range_header(value: &str) -> Result<RangeSpec, RangeError> {
    let trimmed = value.trim();
    let Some((unit, spec)) = trimmed.split_once('=') else {
        return Err(RangeError::Malformed);
    };
    if !unit.eq_ignore_ascii_case("bytes") {
        return Err(RangeError::UnsupportedUnit);
    }
    if spec.contains(',') {
        return Err(RangeError::MultipleRanges);
    }
    if spec.is_empty() {
        return Err(RangeError::Malformed);
    }
    let Some((start_part, end_part)) = spec.split_once('-') else {
        return Err(RangeError::Malformed);
    };
    if start_part.is_empty() && end_part.is_empty() {
        return Err(RangeError::Malformed);
    }
    if start_part.is_empty() {
        let length = parse_decimal_u64(end_part)?;
        return Ok(RangeSpec::Suffix { length });
    }
    let start = parse_decimal_u64(start_part)?;
    if end_part.is_empty() {
        return Ok(RangeSpec::From { start });
    }
    let end = parse_decimal_u64(end_part)?;
    if end < start {
        return Err(RangeError::Unsatisfiable);
    }
    Ok(RangeSpec::FromTo { start, end })
}

fn parse_decimal_u64(value: &str) -> Result<u64, RangeError> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(RangeError::Malformed);
    }
    value.parse::<u64>().map_err(|_| RangeError::Malformed)
}

/// Resolves a parsed range against the file length, returning inclusive
/// `(start, end)` offsets.
///
/// Ends beyond EOF are clamped to `total_len - 1`; suffix ranges larger than
/// the file return the whole file; empty files and zero-length suffixes are
/// unsatisfiable.
pub fn resolve_byte_range(spec: RangeSpec, total_len: u64) -> Result<(u64, u64), RangeError> {
    if total_len == 0 {
        return Err(RangeError::Unsatisfiable);
    }
    let last = total_len - 1;
    match spec {
        RangeSpec::FromTo { start, end } => {
            if start >= total_len || end < start {
                return Err(RangeError::Unsatisfiable);
            }
            Ok((start, end.min(last)))
        }
        RangeSpec::From { start } => {
            if start >= total_len {
                return Err(RangeError::Unsatisfiable);
            }
            Ok((start, last))
        }
        RangeSpec::Suffix { length } => {
            if length == 0 {
                return Err(RangeError::Unsatisfiable);
            }
            Ok((total_len.saturating_sub(length), last))
        }
    }
}

/// Maps a file extension (case-insensitive) to a media content type.
///
/// Unknown/missing extensions fall back to `application/octet-stream`. MIME
/// types are derived only from the stored file extension, never from file
/// contents or external commands.
pub fn content_type_for_extension(extension: Option<&str>) -> &'static str {
    let Some(extension) = extension else {
        return "application/octet-stream";
    };
    match extension.to_ascii_lowercase().as_str() {
        "mp4" | "m4v" => "video/mp4",
        "m4a" => "audio/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "mp3" => "audio/mpeg",
        _ => "application/octet-stream",
    }
}

/// Maps a file path's extension to a media content type.
pub fn content_type_for_path(path: &Path) -> &'static str {
    content_type_for_extension(path.extension().and_then(|ext| ext.to_str()))
}

/// Pure request handler used by tests and by the Tauri protocol responder.
///
/// `download_root` is the effective core-managed download root (resolved from
/// settings + application paths in production). `repository` provides library
/// record lookup by ID. No file is opened until the record exists, is marked
/// available, and its stored path passes lexical + canonical containment.
pub async fn handle_media_request<R: LibraryRepository + ?Sized>(
    repository: &R,
    download_root: &Path,
    request: &Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    let method = request.method();
    if method != Method::GET && method != Method::HEAD {
        return error_response(MediaError::MethodNotAllowed);
    }

    let item_id = match request_item_id(request) {
        Ok(id) => id,
        Err(error) => return error_response(error),
    };

    let item = match repository.get(item_id).await {
        Ok(Some(item)) => item,
        Ok(None) => return error_response(MediaError::NotFound),
        Err(_) => {
            tracing::warn!(
                category = "media_protocol",
                stage = "library_lookup",
                "media protocol library lookup failed"
            );
            return error_response(MediaError::Internal);
        }
    };
    if item.status != LibraryItemStatus::Available {
        return error_response(MediaError::NotFound);
    }

    let range_input = request_range_input(request.headers());
    let root = download_root.to_path_buf();
    let stored_path = item.file_path;
    let is_head = method == Method::HEAD;

    // File validation/reading may block on disk I/O; do it off the async
    // runtime worker so protocol serving never blocks the UI thread.
    match tokio::task::spawn_blocking(move || {
        serve_library_file(&root, &stored_path, is_head, range_input)
    })
    .await
    {
        Ok(Ok(response)) => response,
        Ok(Err(error)) => error_response(error),
        Err(_) => error_response(MediaError::Internal),
    }
}

/// Registers the `fetchly-media` protocol on a Tauri builder (T-502).
///
/// The handler runs asynchronously off the UI thread, resolves the managed
/// [`AppState`] and its effective download root from settings + paths, and
/// delegates to [`handle_media_request`].
pub fn register_media_protocol<R: Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
    builder.register_asynchronous_uri_scheme_protocol(MEDIA_SCHEME, |ctx, request, responder| {
        let app_handle = ctx.app_handle().clone();
        tauri::async_runtime::spawn(async move {
            let response = handle_app_request(app_handle, request).await;
            responder.respond(response);
        });
    })
}

async fn handle_app_request<R: Runtime>(
    app_handle: tauri::AppHandle<R>,
    request: Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    let Some((pool, settings, paths)) = app_handle.try_state::<AppState>().map(|state| {
        (
            state.pool().clone(),
            state.settings().clone(),
            state.paths().clone(),
        )
    }) else {
        tracing::warn!(
            category = "media_protocol",
            stage = "state",
            "media protocol state unavailable"
        );
        return error_response(MediaError::Internal);
    };

    let effective_settings = match settings.load().await {
        Ok(settings) => settings,
        Err(_) => {
            tracing::warn!(
                category = "media_protocol",
                stage = "settings",
                "media protocol settings unavailable"
            );
            return error_response(MediaError::Internal);
        }
    };
    let download_root = paths.resolve_download_dir(&effective_settings);
    let repository = SqliteLibraryRepository::new(pool);
    handle_media_request(&repository, &download_root, &request).await
}

fn request_item_id(request: &Request<Vec<u8>>) -> Result<&str, MediaError> {
    let uri = request.uri();
    if uri.query().is_some() {
        return Err(MediaError::BadRequest);
    }
    parse_item_path(uri.path()).map_err(|error| match error {
        MediaRouteError::NotFound => MediaError::NotFound,
        MediaRouteError::BadRequest => MediaError::BadRequest,
    })
}

#[derive(Debug, Clone, Copy)]
enum RangeInput {
    None,
    Valid(RangeSpec),
    Invalid,
}

fn request_range_input(headers: &HeaderMap) -> RangeInput {
    let mut values = headers.get_all(RANGE).iter();
    let Some(first) = values.next() else {
        return RangeInput::None;
    };
    if values.next().is_some() {
        return RangeInput::Invalid;
    }
    match first.to_str() {
        Ok(value) => match parse_range_header(value) {
            Ok(spec) => RangeInput::Valid(spec),
            Err(_) => RangeInput::Invalid,
        },
        Err(_) => RangeInput::Invalid,
    }
}

struct ContainedFile {
    file: File,
    content_type: &'static str,
    len: u64,
}

fn serve_library_file(
    download_root: &Path,
    stored_path: &str,
    is_head: bool,
    range_input: RangeInput,
) -> Result<Response<Vec<u8>>, MediaError> {
    let ContainedFile {
        mut file,
        content_type,
        len: total_len,
    } = open_contained_file(download_root, stored_path)?;

    match range_input {
        RangeInput::None => {
            let headers = FileHeaders {
                status: StatusCode::OK,
                content_type,
                content_length: total_len,
                content_range: None,
            };
            if is_head {
                return Ok(headers.into_response(Vec::new()));
            }
            let body = read_full_file(&mut file, total_len)?;
            Ok(headers.into_response(body))
        }
        RangeInput::Invalid => Ok(range_not_satisfiable_response(total_len)),
        RangeInput::Valid(spec) => match resolve_byte_range(spec, total_len) {
            Ok((start, end)) => {
                let length = end - start + 1;
                let headers = FileHeaders {
                    status: StatusCode::PARTIAL_CONTENT,
                    content_type,
                    content_length: length,
                    content_range: Some(format!("bytes {start}-{end}/{total_len}")),
                };
                if is_head {
                    return Ok(headers.into_response(Vec::new()));
                }
                let body = read_byte_range(&mut file, start, length)?;
                Ok(headers.into_response(body))
            }
            Err(_) => Ok(range_not_satisfiable_response(total_len)),
        },
    }
}

fn open_contained_file(
    download_root: &Path,
    stored_path: &str,
) -> Result<ContainedFile, MediaError> {
    let normalized_root = normalize_lexical_root(download_root).ok_or(MediaError::Internal)?;
    let candidate = normalize_contained_candidate(&normalized_root, stored_path)
        .ok_or(MediaError::Forbidden)?;

    let canonical_root = match fs::canonicalize(&normalized_root) {
        Ok(path) => path,
        Err(error) => return Err(map_root_io_error(error)),
    };
    let canonical_candidate = match fs::canonicalize(&candidate) {
        Ok(path) => path,
        Err(error) => return Err(map_candidate_canonicalize_error(error)),
    };
    if canonical_candidate == canonical_root || !canonical_candidate.starts_with(&canonical_root) {
        return Err(MediaError::Forbidden);
    }

    // Check the target type before opening so FIFOs/devices/directories are
    // rejected without blocking or reading them.
    let metadata = match fs::metadata(&canonical_candidate) {
        Ok(metadata) => metadata,
        Err(error) => return Err(map_open_error(error)),
    };
    if !metadata.is_file() {
        return Err(MediaError::Forbidden);
    }

    let file = File::open(&canonical_candidate).map_err(map_open_error)?;
    let opened_metadata = file.metadata().map_err(|_| MediaError::Internal)?;
    if !opened_metadata.is_file() {
        return Err(MediaError::Forbidden);
    }

    Ok(ContainedFile {
        file,
        content_type: content_type_for_path(&candidate),
        len: opened_metadata.len(),
    })
}

fn normalize_lexical_root(root: &Path) -> Option<PathBuf> {
    let root_text = root.as_os_str().to_string_lossy();
    if root_text.is_empty() || root_text.chars().any(char::is_control) || !root.is_absolute() {
        return None;
    }
    let mut normalized = PathBuf::new();
    for component in root.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => return None,
            Component::Normal(part) => normalized.push(part),
        }
    }
    // Reject filesystem roots as download roots; a file must live strictly
    // beneath a non-root directory.
    normalized.parent()?;
    Some(normalized)
}

fn normalize_contained_candidate(root: &Path, stored_path: &str) -> Option<PathBuf> {
    if stored_path.is_empty() || stored_path.chars().any(char::is_control) {
        return None;
    }
    let candidate = Path::new(stored_path);
    if !candidate.is_absolute() {
        return None;
    }
    let mut normalized = PathBuf::new();
    for component in candidate.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => return None,
            Component::Normal(part) => normalized.push(part),
        }
    }
    if normalized == root || !normalized.starts_with(root) {
        return None;
    }
    Some(normalized)
}

fn map_root_io_error(error: io::Error) -> MediaError {
    match error.kind() {
        io::ErrorKind::NotFound => MediaError::NotFound,
        io::ErrorKind::PermissionDenied => MediaError::Forbidden,
        _ => MediaError::Internal,
    }
}

fn map_candidate_canonicalize_error(error: io::Error) -> MediaError {
    match error.kind() {
        io::ErrorKind::NotFound => MediaError::NotFound,
        _ => MediaError::Forbidden,
    }
}

fn map_open_error(error: io::Error) -> MediaError {
    match error.kind() {
        io::ErrorKind::NotFound => MediaError::NotFound,
        io::ErrorKind::PermissionDenied => MediaError::Forbidden,
        _ => MediaError::Internal,
    }
}

fn read_full_file(file: &mut File, total_len: u64) -> Result<Vec<u8>, MediaError> {
    let size = usize::try_from(total_len).map_err(|_| MediaError::Internal)?;
    let mut body = vec![0u8; size];
    file.read_exact(&mut body)
        .map_err(|_| MediaError::Internal)?;
    Ok(body)
}

fn read_byte_range(file: &mut File, start: u64, length: u64) -> Result<Vec<u8>, MediaError> {
    let size = usize::try_from(length).map_err(|_| MediaError::Internal)?;
    file.seek(SeekFrom::Start(start))
        .map_err(|_| MediaError::Internal)?;
    let mut body = vec![0u8; size];
    file.take(length)
        .read_exact(&mut body)
        .map_err(|_| MediaError::Internal)?;
    Ok(body)
}

struct FileHeaders {
    status: StatusCode,
    content_type: &'static str,
    content_length: u64,
    content_range: Option<String>,
}

impl FileHeaders {
    fn into_response(self, body: Vec<u8>) -> Response<Vec<u8>> {
        let mut response = Response::new(body);
        *response.status_mut() = self.status;
        let headers = response.headers_mut();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static(self.content_type));
        headers.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
        if let Ok(value) = HeaderValue::from_str(&self.content_length.to_string()) {
            headers.insert(CONTENT_LENGTH, value);
        }
        if let Some(content_range) = self.content_range
            && let Ok(value) = HeaderValue::from_str(&content_range)
        {
            headers.insert(CONTENT_RANGE, value);
        }
        response
    }
}

fn range_not_satisfiable_response(total_len: u64) -> Response<Vec<u8>> {
    let mut response = error_response(MediaError::RangeNotSatisfiable);
    let headers = response.headers_mut();
    headers.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    if let Ok(value) = HeaderValue::from_str(&format!("bytes */{total_len}")) {
        headers.insert(CONTENT_RANGE, value);
    }
    response
}

fn error_response(error: MediaError) -> Response<Vec<u8>> {
    tracing::debug!(
        category = "media_protocol",
        status = error.status().as_u16(),
        "media request rejected"
    );
    let mut response = Response::new(Vec::new());
    *response.status_mut() = error.status();
    let headers = response.headers_mut();
    headers.insert(CONTENT_LENGTH, HeaderValue::from_static("0"));
    if error == MediaError::MethodNotAllowed {
        headers.insert(ALLOW, HeaderValue::from_static("GET, HEAD"));
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_path_parsing_accepts_only_the_item_route() {
        assert_eq!(parse_item_path("/item/lib-1"), Ok("lib-1"));
        assert_eq!(parse_item_path("/item/lib-1/"), Ok("lib-1"));
        assert_eq!(parse_item_path("item/lib-1"), Ok("lib-1"));
        assert_eq!(
            parse_item_path("/item/7f3a7c6e-2b5d-4f1a-9d0b-5c8e9a1b2c3d"),
            Ok("7f3a7c6e-2b5d-4f1a-9d0b-5c8e9a1b2c3d")
        );

        assert_eq!(parse_item_path("/"), Err(MediaRouteError::NotFound));
        assert_eq!(
            parse_item_path("/other/lib-1"),
            Err(MediaRouteError::NotFound)
        );
        assert_eq!(parse_item_path("/item"), Err(MediaRouteError::BadRequest));
        assert_eq!(parse_item_path("/item/"), Err(MediaRouteError::BadRequest));
        assert_eq!(
            parse_item_path("/item/lib-1/extra"),
            Err(MediaRouteError::BadRequest)
        );
        assert_eq!(
            parse_item_path("/item/..%2f..%2fsecret"),
            Err(MediaRouteError::BadRequest)
        );
        assert_eq!(
            parse_item_path("/item/../../secret"),
            Err(MediaRouteError::BadRequest)
        );
        assert_eq!(
            parse_item_path("/item/lib-1?path=/etc/passwd"),
            Err(MediaRouteError::BadRequest)
        );
        assert_eq!(
            parse_item_path("/item/lib 1"),
            Err(MediaRouteError::BadRequest)
        );
        assert_eq!(
            parse_item_path(&format!("/item/{}", "a".repeat(MAX_LIBRARY_ID_LENGTH + 1))),
            Err(MediaRouteError::BadRequest)
        );
        assert_eq!(
            parse_item_path("/item/a\\b"),
            Err(MediaRouteError::BadRequest)
        );
        assert_eq!(
            parse_item_path("/item/a%00b"),
            Err(MediaRouteError::BadRequest)
        );
    }

    #[test]
    fn library_ids_are_bounded_to_safe_ascii() {
        assert!(is_valid_library_id("lib-1"));
        assert!(is_valid_library_id("abc_DEF-123"));
        assert!(is_valid_library_id(&"a".repeat(MAX_LIBRARY_ID_LENGTH)));
        assert!(!is_valid_library_id(""));
        assert!(!is_valid_library_id("lib 1"));
        assert!(!is_valid_library_id("lib/1"));
        assert!(!is_valid_library_id("lib.1"));
        assert!(!is_valid_library_id("lib%31"));
        assert!(!is_valid_library_id("caf\u{e9}"));
        assert!(!is_valid_library_id(&"a".repeat(MAX_LIBRARY_ID_LENGTH + 1)));
    }

    #[test]
    fn media_url_helper_matches_platform_mapping() {
        assert_eq!(
            media_item_url_for(MediaUrlPlatform::Unix, "lib-1").as_deref(),
            Some("fetchly-media://localhost/item/lib-1")
        );
        assert_eq!(
            media_item_url_for(MediaUrlPlatform::Windows, "lib-1").as_deref(),
            Some("http://fetchly-media.localhost/item/lib-1")
        );
        assert_eq!(media_item_url_for(MediaUrlPlatform::Unix, "../x"), None);
        assert_eq!(media_item_url_for(MediaUrlPlatform::Windows, "a b"), None);

        let current = media_item_url("lib-1");
        let expected = if cfg!(any(target_os = "windows", target_os = "android")) {
            "http://fetchly-media.localhost/item/lib-1"
        } else {
            "fetchly-media://localhost/item/lib-1"
        };
        assert_eq!(current.as_deref(), Some(expected));
    }

    #[test]
    fn range_header_parser_handles_supported_and_invalid_forms() {
        assert_eq!(
            parse_range_header("bytes=0-3"),
            Ok(RangeSpec::FromTo { start: 0, end: 3 })
        );
        assert_eq!(
            parse_range_header("bytes=5-"),
            Ok(RangeSpec::From { start: 5 })
        );
        assert_eq!(
            parse_range_header("bytes=-4"),
            Ok(RangeSpec::Suffix { length: 4 })
        );
        assert_eq!(
            parse_range_header(" BYTES=0-0 "),
            Ok(RangeSpec::FromTo { start: 0, end: 0 })
        );

        for malformed in [
            "",
            "bytes",
            "bytes=",
            "bytes=-",
            "bytes=0",
            "bytes=--1",
            "bytes=0-1-2",
            "bytes=+1-2",
            "bytes= 0-1",
            "bytes=0 -1",
            "bytes=99999999999999999999999999-",
        ] {
            assert_eq!(
                parse_range_header(malformed),
                Err(RangeError::Malformed),
                "expected malformed for {malformed:?}"
            );
        }
        assert_eq!(
            parse_range_header("items=0-1"),
            Err(RangeError::UnsupportedUnit)
        );
        assert_eq!(
            parse_range_header("bytes=0-1,3-4"),
            Err(RangeError::MultipleRanges)
        );
        assert_eq!(
            parse_range_header("bytes=8-3"),
            Err(RangeError::Unsatisfiable)
        );
    }

    #[test]
    fn range_resolution_clamps_and_rejects_unsatisfiable_ranges() {
        assert_eq!(
            resolve_byte_range(RangeSpec::FromTo { start: 0, end: 3 }, 16),
            Ok((0, 3))
        );
        assert_eq!(
            resolve_byte_range(
                RangeSpec::FromTo {
                    start: 10,
                    end: 999
                },
                16
            ),
            Ok((10, 15))
        );
        assert_eq!(
            resolve_byte_range(RangeSpec::From { start: 12 }, 16),
            Ok((12, 15))
        );
        assert_eq!(
            resolve_byte_range(RangeSpec::Suffix { length: 4 }, 16),
            Ok((12, 15))
        );
        assert_eq!(
            resolve_byte_range(RangeSpec::Suffix { length: 100 }, 16),
            Ok((0, 15))
        );

        assert_eq!(
            resolve_byte_range(RangeSpec::FromTo { start: 16, end: 20 }, 16),
            Err(RangeError::Unsatisfiable)
        );
        assert_eq!(
            resolve_byte_range(RangeSpec::From { start: 16 }, 16),
            Err(RangeError::Unsatisfiable)
        );
        assert_eq!(
            resolve_byte_range(RangeSpec::Suffix { length: 0 }, 16),
            Err(RangeError::Unsatisfiable)
        );
        assert_eq!(
            resolve_byte_range(RangeSpec::FromTo { start: 0, end: 0 }, 0),
            Err(RangeError::Unsatisfiable)
        );
        assert_eq!(
            resolve_byte_range(RangeSpec::Suffix { length: 1 }, 0),
            Err(RangeError::Unsatisfiable)
        );
        // Directly constructed reversed range is still rejected.
        assert_eq!(
            resolve_byte_range(RangeSpec::FromTo { start: 8, end: 3 }, 16),
            Err(RangeError::Unsatisfiable)
        );
    }

    #[test]
    fn content_type_uses_extension_only() {
        assert_eq!(content_type_for_extension(Some("MP4")), "video/mp4");
        assert_eq!(content_type_for_extension(Some("m4a")), "audio/mp4");
        assert_eq!(content_type_for_extension(Some("webm")), "video/webm");
        assert_eq!(content_type_for_extension(Some("mov")), "video/quicktime");
        assert_eq!(content_type_for_extension(Some("mkv")), "video/x-matroska");
        assert_eq!(content_type_for_extension(Some("mp3")), "audio/mpeg");
        assert_eq!(
            content_type_for_extension(Some("txt")),
            "application/octet-stream"
        );
        assert_eq!(content_type_for_extension(None), "application/octet-stream");
        assert_eq!(
            content_type_for_path(Path::new("/downloads/example.mp4")),
            "video/mp4"
        );
    }

    #[test]
    fn lexical_path_validation_rejects_unsafe_roots_and_candidates() {
        let root = Path::new("/tmp/fetchly-downloads");
        let normalized_root = normalize_lexical_root(root).unwrap();
        assert_eq!(normalized_root, root);

        assert!(
            normalize_contained_candidate(&normalized_root, "/tmp/fetchly-downloads/a.mp4")
                .is_some()
        );
        assert!(
            normalize_contained_candidate(&normalized_root, "/tmp/fetchly-downloads/sub/a.mp4")
                .is_some()
        );

        for rejected in [
            "relative/a.mp4",
            "/tmp/fetchly-downloads/../secret.mp4",
            "/tmp/fetchly-downloads-evil/a.mp4",
            "/tmp/other/a.mp4",
            "/tmp/fetchly-downloads",
            "/tmp/fetchly-downloads/a.mp4\n",
            "",
        ] {
            assert!(
                normalize_contained_candidate(&normalized_root, rejected).is_none(),
                "expected rejected candidate {rejected:?}"
            );
        }

        assert!(normalize_lexical_root(Path::new("relative/root")).is_none());
        assert!(normalize_lexical_root(Path::new("/")).is_none());
        assert!(normalize_lexical_root(Path::new("/tmp/root/../escape")).is_none());
        assert!(normalize_lexical_root(Path::new("/tmp/bad\nroot")).is_none());
    }
}
