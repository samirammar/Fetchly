//! Local media protocol (`fetchly-media://`) and Linux loopback media server
//! for safe library playback (T-502/T-504, D-043/D-073).
//!
//! The protocol serves only files registered in the local library, addressed by
//! library record ID — never by a user-supplied filesystem path. Requests are
//! resolved through [`LibraryRepository`], validated against the effective
//! download root (lexically and after canonicalization so symlink escapes are
//! rejected), and streamed with HTTP `Range` / `HEAD` semantics for seeking.
//!
//! # URL format
//!
//! Tauri maps custom schemes differently per platform, and Linux production
//! media uses a real loopback HTTP server because WebKitGTK's GStreamer media
//! backend cannot fetch media from custom URI schemes:
//!
//! - **Linux (all builds):** `http://127.0.0.1:<port>/media/<token>/item/<id>`
//!   from the runtime loopback media server (token + exact loopback `Host`
//!   required; same library lookup, containment, and Range rules).
//! - **Windows (and Android):** `http://fetchly-media.localhost/item/<id>`
//! - **macOS / other Unix targets:** `fetchly-media://localhost/item/<id>`
//!
//! The UI must only ever send a library record ID; it must never send
//! filesystem paths. The core resolves the runtime URL via the validated
//! `library_media_url` command ([`media_url_for_endpoint`] /
//! [`media_item_url`]).
//!
//! # Security properties
//!
//! - Only `GET` and `HEAD` are accepted; other methods return `405 Method Not
//!   Allowed` with `Allow: GET, HEAD`.
//! - Only `/item/<library_id>` is routable (behind the unguessable loopback
//!   token prefix and exact loopback `Host` header on Linux). Query strings,
//!   encoded separators, backslashes, control characters, traversal segments,
//!   extra path segments, and IDs outside `[A-Za-z0-9_-]{1,64}` are rejected
//!   with `400 Bad Request` (unknown routes return `404 Not Found`).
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
//!   requested offset and read only the requested length; the loopback HTTP
//!   server streams from the file instead of buffering the whole file.
//!
//! The testable entry point is [`handle_media_request`], which runs entirely
//! outside a Tauri runtime. [`register_media_protocol`] wires the Tauri custom
//! scheme, and `start_loopback_media_server` (Linux) starts the loopback
//! HTTP media endpoint, both resolving the managed [`AppState`], effective
//! settings, and resolved download directory.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
#[cfg(target_os = "linux")]
use std::sync::Arc;

use fetchly_shared::LibraryItemStatus;
use tauri::http::header::{
    ACCEPT_RANGES, ALLOW, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, RANGE,
};
use tauri::http::{HeaderMap, HeaderValue, Method, Request, Response, StatusCode};
use tauri::{Manager, Runtime};
#[cfg(target_os = "linux")]
use uuid::Uuid;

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

/// Runtime playback endpoint information managed by the Tauri application.
///
/// On Linux, WebKitGTK's GStreamer media pipeline cannot fetch custom URI
/// schemes such as `fetchly-media://`; a loopback HTTP media server is started
/// instead (see [`start_loopback_media_server`]) and its unguessable base URL
/// is stored here. On other targets the endpoint is absent and playback URLs
/// use the platform-mapped Tauri custom protocol.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MediaEndpoint {
    base_url: Option<String>,
}

impl MediaEndpoint {
    /// Creates an endpoint that falls back to the platform-mapped custom
    /// protocol URL.
    pub fn none() -> Self {
        Self::default()
    }

    /// Creates a loopback HTTP endpoint with an unguessable base URL (for
    /// example `http://127.0.0.1:<port>/media/<token>`).
    pub fn loopback(base_url: impl Into<String>) -> Self {
        Self {
            base_url: Some(base_url.into()),
        }
    }

    /// Returns the loopback media base URL when active.
    pub fn base_url(&self) -> Option<&str> {
        self.base_url.as_deref()
    }
}

/// Builds the validated playback URL for a library record ID.
///
/// When a loopback [`MediaEndpoint`] is active the URL points at the local
/// streaming server (`<base>/item/<id>`); otherwise the platform-mapped
/// `fetchly-media` URL is returned. Returns `None` for any ID outside the safe
/// `[A-Za-z0-9_-]{1,64}` record-ID alphabet.
pub fn media_url_for_endpoint(endpoint: Option<&MediaEndpoint>, id: &str) -> Option<String> {
    if !is_valid_library_id(id) {
        return None;
    }
    match endpoint.and_then(MediaEndpoint::base_url) {
        Some(base) => Some(format!("{}/item/{id}", base.trim_end_matches('/'))),
        None => media_item_url(id),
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

/// Pure request handler used by tests and by the Tauri custom protocol
/// responder.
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
    match resolve_media_request(repository, download_root, request).await {
        Ok(resolved) => resolved.into_vec_response(),
        Err(error) => error_response(error),
    }
}

/// Resolves a media request to an open file + response headers without
/// buffering the whole file/range in memory. Callers stream the returned file
/// body up to `content_length` bytes (or ignore it for `HEAD`).
async fn resolve_media_request<R: LibraryRepository + ?Sized>(
    repository: &R,
    download_root: &Path,
    request: &Request<Vec<u8>>,
) -> Result<ResolvedMedia, MediaError> {
    let method = request.method();
    if method != Method::GET && method != Method::HEAD {
        return Err(MediaError::MethodNotAllowed);
    }

    let item_id = request_item_id(request)?;

    let item = match repository.get(item_id).await {
        Ok(Some(item)) => item,
        Ok(None) => return Err(MediaError::NotFound),
        Err(_) => {
            tracing::warn!(
                category = "media_protocol",
                stage = "library_lookup",
                "media protocol library lookup failed"
            );
            return Err(MediaError::Internal);
        }
    };
    if item.status != LibraryItemStatus::Available {
        return Err(MediaError::NotFound);
    }

    let range_input = request_range_input(request.headers());
    let root = download_root.to_path_buf();
    let stored_path = item.file_path;
    let is_head = method == Method::HEAD;

    // File validation/opening may block on disk I/O; do it off the async
    // runtime worker so protocol serving never blocks the UI thread.
    match tokio::task::spawn_blocking(move || {
        resolve_library_file(&root, &stored_path, is_head, range_input)
    })
    .await
    {
        Ok(result) => result,
        Err(_) => Err(MediaError::Internal),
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
    match resolve_app_media_response(&app_handle, &request).await {
        Ok(resolved) => resolved.into_vec_response(),
        Err(error) => error_response(error),
    }
}

async fn resolve_app_media_response<R: Runtime>(
    app_handle: &tauri::AppHandle<R>,
    request: &Request<Vec<u8>>,
) -> Result<ResolvedMedia, MediaError> {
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
        return Err(MediaError::Internal);
    };

    let effective_settings = match settings.load().await {
        Ok(settings) => settings,
        Err(_) => {
            tracing::warn!(
                category = "media_protocol",
                stage = "settings",
                "media protocol settings unavailable"
            );
            return Err(MediaError::Internal);
        }
    };
    let download_root = paths.resolve_download_dir(&effective_settings);
    let repository = SqliteLibraryRepository::new(pool);
    resolve_media_request(&repository, &download_root, request).await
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

/// Resolved media response with a lazily streamed body file.
struct ResolvedMedia {
    status: StatusCode,
    content_type: Option<&'static str>,
    content_length: u64,
    content_range: Option<String>,
    accept_ranges: bool,
    body: Option<File>,
}

impl ResolvedMedia {
    fn range_not_satisfiable(total_len: u64) -> Self {
        Self {
            status: StatusCode::RANGE_NOT_SATISFIABLE,
            content_type: None,
            content_length: 0,
            content_range: Some(format!("bytes */{total_len}")),
            accept_ranges: true,
            body: None,
        }
    }

    /// Buffers the response body for the Tauri custom-protocol responder and
    /// tests. The loopback HTTP server streams the file instead.
    fn into_vec_response(self) -> Response<Vec<u8>> {
        let mut body = Vec::new();
        if let Some(file) = self.body
            && file
                .take(self.content_length)
                .read_to_end(&mut body)
                .is_err()
        {
            return error_response(MediaError::Internal);
        }
        let mut response = Response::new(body);
        *response.status_mut() = self.status;
        let headers = response.headers_mut();
        if let Some(content_type) = self.content_type {
            headers.insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
        }
        if self.accept_ranges {
            headers.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
        }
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

fn resolve_library_file(
    download_root: &Path,
    stored_path: &str,
    is_head: bool,
    range_input: RangeInput,
) -> Result<ResolvedMedia, MediaError> {
    let ContainedFile {
        mut file,
        content_type,
        len: total_len,
    } = open_contained_file(download_root, stored_path)?;

    let (status, start, content_length, content_range) = match range_input {
        RangeInput::None => (StatusCode::OK, 0, total_len, None),
        RangeInput::Invalid => return Ok(ResolvedMedia::range_not_satisfiable(total_len)),
        RangeInput::Valid(spec) => match resolve_byte_range(spec, total_len) {
            Ok((start, end)) => (
                StatusCode::PARTIAL_CONTENT,
                start,
                end - start + 1,
                Some(format!("bytes {start}-{end}/{total_len}")),
            ),
            Err(_) => return Ok(ResolvedMedia::range_not_satisfiable(total_len)),
        },
    };

    if is_head {
        return Ok(ResolvedMedia {
            status,
            content_type: Some(content_type),
            content_length,
            content_range,
            accept_ranges: true,
            body: None,
        });
    }
    if start > 0 {
        file.seek(SeekFrom::Start(start))
            .map_err(|_| MediaError::Internal)?;
    }
    Ok(ResolvedMedia {
        status,
        content_type: Some(content_type),
        content_length,
        content_range,
        accept_ranges: true,
        body: Some(file),
    })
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

/// Loopback media endpoint path prefix (Linux streaming HTTP server).
#[cfg(target_os = "linux")]
const LOOPBACK_MEDIA_PATH_PREFIX: &str = "/media";

/// Safe startup failure categories for the Linux loopback media server.
#[cfg(target_os = "linux")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LoopbackMediaServerError {
    /// The loopback TCP listener could not be bound.
    #[error("unable to bind loopback media server")]
    Bind,
    /// The bound listener did not report a usable IPv4/IPv6 address.
    #[error("unable to resolve loopback media address")]
    Address,
    /// The server background thread could not be started.
    #[error("unable to start loopback media server")]
    Spawn,
}

#[cfg(target_os = "linux")]
impl LoopbackMediaServerError {
    /// Stable non-sensitive category for sanitized logs.
    pub const fn kind(self) -> &'static str {
        match self {
            Self::Bind => "bind",
            Self::Address => "address",
            Self::Spawn => "spawn",
        }
    }
}

#[cfg(target_os = "linux")]
type LoopbackBody = Box<dyn Read + Send>;

/// Starts the Linux loopback HTTP media server.
///
/// WebKitGTK's GStreamer media backend cannot fetch media from the Tauri
/// custom URI scheme, so local library playback on Linux streams through a
/// real HTTP server bound strictly to `127.0.0.1` on an ephemeral port. Every
/// request must target `/media/<unguessable-token>/item/<library_id>` and
/// carry the exact loopback `Host` header; the handler then delegates to the
/// same library-record lookup, path containment, and range logic as the
/// custom protocol (and streams file bytes without buffering whole files).
///
/// The returned [`MediaEndpoint`] carries the unguessable base URL that the
/// core hands to the UI through the validated `library_media_url` command.
#[cfg(target_os = "linux")]
pub fn start_loopback_media_server<R: Runtime>(
    app_handle: tauri::AppHandle<R>,
) -> Result<MediaEndpoint, LoopbackMediaServerError> {
    let server = tiny_http::Server::http(format!("{}:0", crate::loopback::LOOPBACK_HOST))
        .map_err(|_| LoopbackMediaServerError::Bind)?;
    let port = server
        .server_addr()
        .to_ip()
        .map(|addr| addr.port())
        .filter(|port| *port != 0)
        .ok_or(LoopbackMediaServerError::Address)?;
    let token: Arc<str> = Arc::from(Uuid::new_v4().simple().to_string());
    let expected_host: Arc<str> = Arc::from(format!("{}:{port}", crate::loopback::LOOPBACK_HOST));
    let base_url = format!(
        "http://{}{LOOPBACK_MEDIA_PATH_PREFIX}/{token}",
        expected_host
    );

    let request_token = Arc::clone(&token);
    let request_host = Arc::clone(&expected_host);
    std::thread::Builder::new()
        .name("fetchly-media-http".into())
        .spawn(move || {
            for raw_request in server.incoming_requests() {
                let app = app_handle.clone();
                let token = Arc::clone(&request_token);
                let host = Arc::clone(&request_host);
                let _ = std::thread::Builder::new()
                    .name("fetchly-media-request".into())
                    .spawn(move || {
                        handle_loopback_http_request(
                            app,
                            raw_request,
                            token.as_ref(),
                            host.as_ref(),
                        );
                    });
            }
        })
        .map_err(|_| LoopbackMediaServerError::Spawn)?;

    Ok(MediaEndpoint::loopback(base_url))
}

/// Validates a loopback media HTTP request (token, exact loopback Host, method,
/// path/query, Range headers) and converts it to the shared internal request
/// shape. Errors are intentionally indistinguishable for wrong token/host/path.
#[cfg(target_os = "linux")]
fn prepare_loopback_media_request(
    method: &str,
    url: &str,
    host: Option<&str>,
    range_headers: &[String],
    token: &str,
    expected_host: &str,
) -> Result<Request<Vec<u8>>, MediaError> {
    if token.is_empty() || !host.is_some_and(|value| value.eq_ignore_ascii_case(expected_host)) {
        return Err(MediaError::NotFound);
    }
    let prefix = format!("{LOOPBACK_MEDIA_PATH_PREFIX}/{token}");
    let Some(rest) = url.strip_prefix(&prefix) else {
        return Err(MediaError::NotFound);
    };
    if !rest.starts_with('/') {
        return Err(MediaError::NotFound);
    }
    let method = Method::from_bytes(method.as_bytes()).map_err(|_| MediaError::BadRequest)?;
    let uri: tauri::http::Uri = rest.parse().map_err(|_| MediaError::BadRequest)?;
    let mut builder = Request::builder().method(method).uri(uri);
    for range in range_headers {
        let value = HeaderValue::from_str(range).map_err(|_| MediaError::BadRequest)?;
        builder = builder.header(RANGE, value);
    }
    builder.body(Vec::new()).map_err(|_| MediaError::BadRequest)
}

#[cfg(target_os = "linux")]
fn loopback_media_response(
    resolved: ResolvedMedia,
    is_head: bool,
) -> tiny_http::Response<LoopbackBody> {
    let Ok(data_length) = usize::try_from(resolved.content_length) else {
        return loopback_error_response(MediaError::Internal);
    };
    let mut headers = Vec::new();
    if let Some(content_type) = resolved.content_type
        && let Ok(header) =
            tiny_http::Header::from_bytes(&b"Content-Type"[..], content_type.as_bytes())
    {
        headers.push(header);
    }
    if resolved.accept_ranges
        && let Ok(header) = tiny_http::Header::from_bytes(&b"Accept-Ranges"[..], &b"bytes"[..])
    {
        headers.push(header);
    }
    if let Some(content_range) = &resolved.content_range
        && let Ok(header) =
            tiny_http::Header::from_bytes(&b"Content-Range"[..], content_range.as_bytes())
    {
        headers.push(header);
    }
    if let Ok(header) = tiny_http::Header::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]) {
        headers.push(header);
    }

    let body: LoopbackBody = match (resolved.body, is_head) {
        (Some(file), false) => Box::new(file.take(resolved.content_length)),
        _ => Box::new(io::empty()),
    };
    tiny_http::Response::new(
        tiny_http::StatusCode(resolved.status.as_u16()),
        headers,
        body,
        Some(data_length),
        None,
    )
}

#[cfg(target_os = "linux")]
fn loopback_error_response(error: MediaError) -> tiny_http::Response<LoopbackBody> {
    tracing::debug!(
        category = "media_protocol",
        status = error.status().as_u16(),
        "media request rejected"
    );
    let mut headers = Vec::new();
    if error == MediaError::MethodNotAllowed
        && let Ok(header) = tiny_http::Header::from_bytes(&b"Allow"[..], &b"GET, HEAD"[..])
    {
        headers.push(header);
    }
    tiny_http::Response::new(
        tiny_http::StatusCode(error.status().as_u16()),
        headers,
        Box::new(io::empty()),
        Some(0),
        None,
    )
}

#[cfg(target_os = "linux")]
fn handle_loopback_http_request<R: Runtime>(
    app_handle: tauri::AppHandle<R>,
    raw_request: tiny_http::Request,
    token: &str,
    expected_host: &str,
) {
    let method = raw_request.method().as_str().to_owned();
    let url = raw_request.url().to_owned();
    let host = raw_request
        .headers()
        .iter()
        .find(|header| header.field.equiv("Host"))
        .map(|header| header.value.as_str().to_owned());
    let ranges: Vec<String> = raw_request
        .headers()
        .iter()
        .filter(|header| header.field.equiv("Range"))
        .map(|header| header.value.as_str().to_owned())
        .collect();

    let response = match prepare_loopback_media_request(
        &method,
        &url,
        host.as_deref(),
        &ranges,
        token,
        expected_host,
    ) {
        Ok(request) => {
            let is_head = request.method() == Method::HEAD;
            match tauri::async_runtime::block_on(resolve_app_media_response(&app_handle, &request))
            {
                Ok(resolved) => loopback_media_response(resolved, is_head),
                Err(error) => loopback_error_response(error),
            }
        }
        Err(error) => loopback_error_response(error),
    };
    let _ = raw_request.respond(response);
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
    fn media_url_endpoint_selects_loopback_or_platform_protocol() {
        let id = "123e4567-e89b-12d3-a456-426614174000";
        let fallback = media_url_for_endpoint(None, id).unwrap();
        let expected = if cfg!(any(target_os = "windows", target_os = "android")) {
            format!("http://fetchly-media.localhost/item/{id}")
        } else {
            format!("fetchly-media://localhost/item/{id}")
        };
        assert_eq!(fallback, expected);
        assert_eq!(
            media_url_for_endpoint(Some(&MediaEndpoint::none()), id).unwrap(),
            expected
        );
        let endpoint = MediaEndpoint::loopback("http://127.0.0.1:4567/media/token/");
        assert_eq!(
            media_url_for_endpoint(Some(&endpoint), id).unwrap(),
            format!("http://127.0.0.1:4567/media/token/item/{id}")
        );
        for invalid in ["", "../secret", "a/b", "a b", "فيديو", "a\n"] {
            assert_eq!(media_url_for_endpoint(None, invalid), None);
            assert_eq!(media_url_for_endpoint(Some(&endpoint), invalid), None);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn loopback_request_requires_token_exact_host_and_route_prefix() {
        let host = "127.0.0.1:43123";
        let token = "token123";
        let request = prepare_loopback_media_request(
            "GET",
            "/media/token123/item/lib-1",
            Some(host),
            &[],
            token,
            host,
        )
        .unwrap();
        assert_eq!(request.method(), Method::GET);
        assert_eq!(request.uri().path(), "/item/lib-1");
        assert!(request.uri().query().is_none());
        assert!(request.headers().get(RANGE).is_none());

        let ranged = prepare_loopback_media_request(
            "HEAD",
            "/media/token123/item/lib-1",
            Some("127.0.0.1:43123"),
            &["bytes=0-3".to_owned(), "bytes=8-".to_owned()],
            token,
            host,
        )
        .unwrap();
        assert_eq!(ranged.method(), Method::HEAD);
        assert_eq!(ranged.headers().get_all(RANGE).iter().count(), 2);

        let with_query = prepare_loopback_media_request(
            "GET",
            "/media/token123/item/lib-1?x=1",
            Some(host),
            &[],
            token,
            host,
        )
        .unwrap();
        assert_eq!(with_query.uri().query(), Some("x=1"));
        assert_eq!(request_item_id(&with_query), Err(MediaError::BadRequest));

        for (url, host_value) in [
            ("/item/lib-1", Some(host)),
            ("/media/wrong/item/lib-1", Some(host)),
            ("/media/token123X/item/lib-1", Some(host)),
            ("/media/token123", Some(host)),
            ("/media/token123/item/lib-1", None),
            ("/media/token123/item/lib-1", Some("127.0.0.1:9999")),
            ("/media/token123/item/lib-1", Some("evil.example")),
        ] {
            assert_eq!(
                prepare_loopback_media_request("GET", url, host_value, &[], token, host)
                    .unwrap_err(),
                MediaError::NotFound,
                "url {url:?} host {host_value:?}"
            );
        }
        assert_eq!(
            prepare_loopback_media_request("GET", "/media//item/lib-1", Some(host), &[], "", host)
                .unwrap_err(),
            MediaError::NotFound
        );
        assert_eq!(
            prepare_loopback_media_request(
                "GET",
                "/media/token123/item/lib-1",
                Some(host),
                &["bad\nvalue".to_owned()],
                token,
                host,
            )
            .unwrap_err(),
            MediaError::BadRequest
        );
        let non_ascii = prepare_loopback_media_request(
            "GET",
            "/media/token123/item/فيديو",
            Some(host),
            &[],
            token,
            host,
        )
        .unwrap();
        assert_eq!(request_item_id(&non_ascii), Err(MediaError::BadRequest));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn loopback_response_streams_full_range_head_and_416_without_buffering() {
        use std::io::Read as _;

        let temp = std::env::temp_dir().join(format!(
            "fetchly-media-loopback-response-{}",
            Uuid::new_v4()
        ));
        let root = temp.join("downloads");
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("clip.mp4");
        std::fs::write(&file, b"0123456789").unwrap();
        let stored = file.to_string_lossy().into_owned();

        let resolved = resolve_library_file(
            &root,
            &stored,
            false,
            RangeInput::Valid(RangeSpec::FromTo { start: 2, end: 5 }),
        )
        .unwrap();
        let response = loopback_media_response(resolved, false);
        assert_eq!(response.status_code().0, 206);
        assert_eq!(response.data_length(), Some(4));
        let header_value = |response: &tiny_http::Response<LoopbackBody>, name: &str| {
            response
                .headers()
                .iter()
                .find(|header| header.field.as_str().as_str().eq_ignore_ascii_case(name))
                .map(|header| header.value.as_str().to_owned())
        };
        assert_eq!(
            header_value(&response, "Content-Type").as_deref(),
            Some("video/mp4")
        );
        assert_eq!(
            header_value(&response, "Accept-Ranges").as_deref(),
            Some("bytes")
        );
        assert_eq!(
            header_value(&response, "Content-Range").as_deref(),
            Some("bytes 2-5/10")
        );
        let mut body = Vec::new();
        response.into_reader().read_to_end(&mut body).unwrap();
        assert_eq!(body, b"2345");

        let full = resolve_library_file(&root, &stored, false, RangeInput::None).unwrap();
        let full_response = loopback_media_response(full, false);
        assert_eq!(full_response.status_code().0, 200);
        assert_eq!(full_response.data_length(), Some(10));
        let mut body = Vec::new();
        full_response.into_reader().read_to_end(&mut body).unwrap();
        assert_eq!(body, b"0123456789");

        let head = resolve_library_file(&root, &stored, true, RangeInput::None).unwrap();
        let head_response = loopback_media_response(head, true);
        assert_eq!(head_response.status_code().0, 200);
        assert_eq!(head_response.data_length(), Some(10));
        assert_eq!(
            header_value(&head_response, "Content-Type").as_deref(),
            Some("video/mp4")
        );
        let mut body = Vec::new();
        head_response.into_reader().read_to_end(&mut body).unwrap();
        assert_eq!(body, b"");

        let invalid = resolve_library_file(&root, &stored, false, RangeInput::Invalid).unwrap();
        let invalid_response = loopback_media_response(invalid, false);
        assert_eq!(invalid_response.status_code().0, 416);
        assert_eq!(invalid_response.data_length(), Some(0));
        assert_eq!(
            header_value(&invalid_response, "Content-Range").as_deref(),
            Some("bytes */10")
        );
        assert_eq!(
            header_value(&invalid_response, "Accept-Ranges").as_deref(),
            Some("bytes")
        );
        assert!(header_value(&invalid_response, "Content-Type").is_none());

        let _ = std::fs::remove_dir_all(&temp);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn loopback_http_wire_serves_range_full_and_head_and_rejects_bad_host() {
        use std::io::{Read as _, Write as _};
        use std::net::TcpStream;

        let temp =
            std::env::temp_dir().join(format!("fetchly-media-loopback-wire-{}", Uuid::new_v4()));
        let root = temp.join("downloads");
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("clip.mp4");
        std::fs::write(&file, b"0123456789").unwrap();
        let stored = file.to_string_lossy().into_owned();

        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let port = server.server_addr().to_ip().unwrap().port();
        let host = format!("127.0.0.1:{port}");
        let token = "token123".to_owned();
        let test_root = root.clone();
        let test_stored = stored.clone();
        let test_host = host.clone();
        let test_token = token.clone();
        let server_thread = std::thread::spawn(move || {
            for raw in server.incoming_requests().take(4) {
                let method = raw.method().as_str().to_owned();
                let url = raw.url().to_owned();
                let raw_host = raw
                    .headers()
                    .iter()
                    .find(|header| header.field.equiv("Host"))
                    .map(|header| header.value.as_str().to_owned());
                let ranges: Vec<String> = raw
                    .headers()
                    .iter()
                    .filter(|header| header.field.equiv("Range"))
                    .map(|header| header.value.as_str().to_owned())
                    .collect();
                let response = match prepare_loopback_media_request(
                    &method,
                    &url,
                    raw_host.as_deref(),
                    &ranges,
                    &test_token,
                    &test_host,
                ) {
                    Ok(request) => {
                        let is_head = request.method() == Method::HEAD;
                        let range_input = request_range_input(request.headers());
                        match resolve_library_file(&test_root, &test_stored, is_head, range_input) {
                            Ok(resolved) => loopback_media_response(resolved, is_head),
                            Err(error) => loopback_error_response(error),
                        }
                    }
                    Err(error) => loopback_error_response(error),
                };
                let _ = raw.respond(response);
            }
        });

        let send = |request: String| -> (u16, String, Vec<u8>) {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
            stream.write_all(request.as_bytes()).unwrap();
            stream.shutdown(std::net::Shutdown::Write).ok();
            let mut response = Vec::new();
            stream.read_to_end(&mut response).unwrap();
            let split = response
                .windows(4)
                .position(|window| window == b"\r\n\r\n")
                .unwrap();
            let head = String::from_utf8_lossy(&response[..split]).to_ascii_lowercase();
            let body = response[split + 4..].to_vec();
            let status = head
                .lines()
                .next()
                .unwrap()
                .split_whitespace()
                .nth(1)
                .unwrap()
                .parse()
                .unwrap();
            (status, head, body)
        };

        let (status, head, body) = send(format!(
            "GET /media/{token}/item/lib-1 HTTP/1.1\r\nHost: {host}\r\nRange: bytes=2-5\r\nConnection: close\r\n\r\n"
        ));
        assert_eq!(status, 206);
        assert!(head.contains("content-range: bytes 2-5/10"), "{head}");
        assert!(head.contains("content-length: 4"), "{head}");
        assert!(head.contains("content-type: video/mp4"), "{head}");
        assert!(head.contains("accept-ranges: bytes"), "{head}");
        assert_eq!(body, b"2345");

        let (status, head, body) = send(format!(
            "HEAD /media/{token}/item/lib-1 HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
        ));
        assert_eq!(status, 200);
        assert!(head.contains("content-length: 10"), "{head}");
        assert!(body.is_empty());

        let (status, head, body) = send(format!(
            "GET /media/{token}/item/lib-1 HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
        ));
        assert_eq!(status, 200);
        assert!(head.contains("content-length: 10"), "{head}");
        assert_eq!(body, b"0123456789");

        let (status, _, body) = send(format!(
            "GET /media/{token}/item/lib-1 HTTP/1.1\r\nHost: evil.example\r\nConnection: close\r\n\r\n"
        ));
        assert_eq!(status, 404);
        assert!(body.is_empty());

        server_thread.join().unwrap();
        let _ = std::fs::remove_dir_all(&temp);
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
