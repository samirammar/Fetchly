//! About & diagnostics commands (T-605): sanitized diagnostics collection,
//! opening the local logs folder, and opening allowlisted local documents.
//!
//! Command handlers stay thin. The pure helpers here build a privacy-safe
//! [`DiagnosticsInfo`] report (no file paths, usernames, titles, queries,
//! cookies, tokens, or log contents), resolve allowlisted documentation IDs
//! inside trusted roots, and delegate OS opening to the opener plugin Rust API
//! (direct core call, matching T-505/D-044). Because the opener plugin is
//! called from Rust, the WebView capability set stays unchanged and the UI can
//! never pass arbitrary paths or URLs.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use fetchly_shared::{
    ApiError, AppInfo, DiagnosticsEngine, DiagnosticsInfo, EngineInfo, EngineState, EngineStatus,
    ErrorCode,
};
use tauri::{Manager, State};

use crate::app::commands::system::read_engine_status;
use crate::app::paths::AppPaths;
use crate::app::state::AppState;

/// Tauri command name: sanitized diagnostics report (`diagnostics_info`).
pub const COMMAND_DIAGNOSTICS_INFO: &str = "diagnostics_info";
/// Tauri command name: open the local logs folder (`open_logs_folder`).
pub const COMMAND_OPEN_LOGS_FOLDER: &str = "open_logs_folder";
/// Tauri command name: open an allowlisted local document (`open_document`).
pub const COMMAND_OPEN_DOCUMENT: &str = "open_document";

/// Maximum characters kept in the formatted plain-text report.
pub const MAX_REPORT_CHARS: usize = 4096;
/// Maximum characters kept in one report field.
pub const MAX_FIELD_CHARS: usize = 128;
/// Maximum characters kept for a sanitized version/webview token.
pub const MAX_VERSION_CHARS: usize = 64;

/// Allowlisted local documentation IDs accepted by `open_document`.
///
/// The UI sends only one of these stable wire IDs; arbitrary paths, URLs, and
/// file names are never accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DocumentationId {
    /// `docs/user-guide.md` (T-705).
    UserGuide,
    /// `docs/usage-policy.md` (T-705).
    UsagePolicy,
    /// `THIRD_PARTY_LICENSES.md` (T-705).
    ThirdPartyLicenses,
    /// `docs/engine-setup.md` (T-705).
    EngineSetup,
    /// `docs/keyboard-shortcuts.md` (T-603).
    KeyboardShortcuts,
}

impl DocumentationId {
    /// Every allowlisted document in display order.
    pub const ALL: [Self; 5] = [
        Self::UserGuide,
        Self::UsagePolicy,
        Self::ThirdPartyLicenses,
        Self::EngineSetup,
        Self::KeyboardShortcuts,
    ];

    /// Stable wire identifier accepted from the UI and used in logs.
    pub const fn wire(self) -> &'static str {
        match self {
            Self::UserGuide => "user_guide",
            Self::UsagePolicy => "usage_policy",
            Self::ThirdPartyLicenses => "third_party_licenses",
            Self::EngineSetup => "engine_setup",
            Self::KeyboardShortcuts => "keyboard_shortcuts",
        }
    }

    /// Fixed relative path inside a trusted documentation root.
    pub const fn relative_path(self) -> &'static str {
        match self {
            Self::UserGuide => "docs/user-guide.md",
            Self::UsagePolicy => "docs/usage-policy.md",
            Self::ThirdPartyLicenses => "THIRD_PARTY_LICENSES.md",
            Self::EngineSetup => "docs/engine-setup.md",
            Self::KeyboardShortcuts => "docs/keyboard-shortcuts.md",
        }
    }

    /// Parses a stable wire ID; unknown values are rejected.
    pub fn parse_wire(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|document| document.wire() == value)
    }
}

/// Safe failure categories for diagnostics/document/log-folder operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DiagnosticsError {
    /// The UI sent a documentation ID outside the allowlist.
    #[error("unknown documentation ID")]
    InvalidDocumentId,
    /// The requested document has not been written/bundled yet.
    #[error("documentation file not found")]
    DocumentNotFound,
    /// The filesystem or OS opener denied access.
    #[error("permission denied")]
    PermissionDenied,
    /// The logs directory could not be prepared for opening.
    #[error("logs folder unavailable")]
    LogsFolderUnavailable,
    /// The OS opener failed for another reason.
    #[error("failed to open path")]
    OpenFailed,
}

impl DiagnosticsError {
    /// Stable, non-sensitive category for sanitized logs.
    pub const fn kind(self) -> &'static str {
        match self {
            Self::InvalidDocumentId => "invalid_document_id",
            Self::DocumentNotFound => "document_not_found",
            Self::PermissionDenied => "permission_denied",
            Self::LogsFolderUnavailable => "logs_folder_unavailable",
            Self::OpenFailed => "open_failed",
        }
    }
}

/// Safe failure categories returned by a [`SystemPathOpener`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenPathError {
    /// The target path disappeared before opening.
    NotFound,
    /// The platform denied access to the file manager/default viewer.
    PermissionDenied,
    /// Opening paths is unsupported on this platform.
    Unsupported,
    /// Any other failure; raw OS messages may contain paths and are never kept.
    Failed,
}

/// Abstraction over opening a path/folder with the OS default handler.
///
/// Production uses [`PluginPathOpener`] (the opener plugin Rust API). Tests
/// inject a recorder/failure double so no test launches a real file manager.
pub trait SystemPathOpener: Send + Sync {
    /// Opens the already-validated canonical path.
    fn open_path(&self, path: &Path) -> Result<(), OpenPathError>;
}

/// Production opener backed by the opener plugin Rust API.
///
/// Direct Rust calls keep the Tauri capability set at least privilege: no
/// `opener:allow-open-path` or `opener:allow-reveal-item-in-dir` permission is
/// granted to the WebView.
#[derive(Debug, Clone, Copy, Default)]
pub struct PluginPathOpener;

impl SystemPathOpener for PluginPathOpener {
    fn open_path(&self, path: &Path) -> Result<(), OpenPathError> {
        match tauri_plugin_opener::open_path(path, None::<&str>) {
            Ok(()) => Ok(()),
            Err(error) => Err(classify_opener_error(&error)),
        }
    }
}

fn classify_opener_error(error: &tauri_plugin_opener::Error) -> OpenPathError {
    match error {
        tauri_plugin_opener::Error::Io(io_error) => match io_error.kind() {
            io::ErrorKind::NotFound => OpenPathError::NotFound,
            io::ErrorKind::PermissionDenied => OpenPathError::PermissionDenied,
            _ => OpenPathError::Failed,
        },
        tauri_plugin_opener::Error::UnsupportedPlatform => OpenPathError::Unsupported,
        // The opener error enum is non-exhaustive and its message can contain
        // paths, so it is never inspected or logged.
        _ => OpenPathError::Failed,
    }
}

/// Platform details captured before sanitization.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlatformSnapshot {
    /// Operating system family (`std::env::consts::OS`).
    pub os: String,
    /// CPU architecture (`std::env::consts::ARCH`).
    pub arch: String,
    /// OS release when available.
    pub os_version: Option<String>,
    /// Safe WebView runtime version when available.
    pub webview: Option<String>,
    /// Home directory used only for redaction (never emitted).
    pub home_dir: Option<String>,
    /// Current username used only for redaction (never emitted).
    pub username: Option<String>,
}

/// Captures non-sensitive platform details and redaction inputs on this host.
pub fn platform_snapshot() -> PlatformSnapshot {
    PlatformSnapshot {
        os: std::env::consts::OS.to_owned(),
        arch: std::env::consts::ARCH.to_owned(),
        os_version: os_release_version(),
        webview: tauri::webview_version().ok(),
        home_dir: std::env::var("HOME")
            .ok()
            .or_else(|| std::env::var("USERPROFILE").ok()),
        username: std::env::var("USER")
            .ok()
            .or_else(|| std::env::var("USERNAME").ok()),
    }
}

#[cfg(target_os = "linux")]
fn os_release_version() -> Option<String> {
    let raw = fs::read_to_string("/proc/sys/kernel/osrelease").ok()?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

#[cfg(not(target_os = "linux"))]
fn os_release_version() -> Option<String> {
    None
}

#[derive(Debug, Clone, Default)]
struct SanitizeContext {
    home_dir: Option<String>,
    username: Option<String>,
}

impl SanitizeContext {
    fn from_platform(platform: &PlatformSnapshot) -> Self {
        let clean = |value: Option<&str>| {
            value
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        };
        Self {
            home_dir: clean(platform.home_dir.as_deref())
                .map(|home| home.trim_end_matches(['/', '\\']).to_owned())
                .filter(|home| !home.is_empty()),
            username: clean(platform.username.as_deref()),
        }
    }
}

fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

fn bound_chars(text: String, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    if text.chars().count() <= max_chars {
        return text;
    }
    let mut bounded: String = text.chars().take(max_chars - 1).collect();
    bounded.push('…');
    bounded
}

fn looks_like_absolute_path(token: &str) -> bool {
    if token.starts_with("\\\\") || token.starts_with("file://") {
        return true;
    }
    let bytes = token.as_bytes();
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        return true;
    }
    if token.starts_with('/') && token.len() > 1 {
        return true;
    }
    let lower = token.to_ascii_lowercase();
    lower.contains("/home/")
        || lower.contains("/users/")
        || lower.contains("\\users\\")
        || lower.contains("\\home\\")
}

fn looks_like_secret(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    [
        "token=",
        "token:",
        "cookie=",
        "cookie:",
        "secret=",
        "secret:",
        "password=",
        "password:",
        "passwd=",
        "authorization",
        "bearer",
        "api_key",
        "apikey",
        "access_token",
        "auth=",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

fn looks_like_url(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    lower.contains("http://") || lower.contains("https://") || lower.contains("www.")
}

fn sanitize_token(token: &str) -> String {
    if token.starts_with("~/") || token.starts_with("~\\") {
        // Home-relative paths were already reduced to `~`; drop the private
        // sub-path segments for stronger redaction.
        return "~".to_owned();
    }
    if looks_like_url(token) {
        return "<url>".to_owned();
    }
    if looks_like_secret(token) {
        return "<redacted>".to_owned();
    }
    if looks_like_absolute_path(token) {
        return "<path>".to_owned();
    }
    token.to_owned()
}

fn sanitize_field(raw: &str, max_chars: usize, context: &SanitizeContext) -> String {
    let mut cleaned: String = raw
        .chars()
        .filter(|ch| !ch.is_control() && !is_bidi_control(*ch))
        .collect();
    if let Some(home) = context.home_dir.as_deref() {
        cleaned = cleaned.replace(home, "~");
    }
    if let Some(username) = context.username.as_deref()
        && username.chars().count() >= 2
    {
        cleaned = cleaned.replace(username, "<user>");
    }
    let sanitized = cleaned
        .split_whitespace()
        .map(sanitize_token)
        .collect::<Vec<_>>()
        .join(" ");
    bound_chars(sanitized, max_chars)
}

fn sanitize_engine(info: &EngineInfo, context: &SanitizeContext) -> DiagnosticsEngine {
    let version = info
        .version
        .as_deref()
        .map(|value| sanitize_field(value, MAX_VERSION_CHARS, context))
        .filter(|value| !value.is_empty());
    let warning = info
        .warning
        .as_deref()
        .map(|value| sanitize_field(value, MAX_VERSION_CHARS, context))
        .filter(|value| !value.is_empty());
    DiagnosticsEngine {
        state: info.state,
        version,
        warning,
    }
}

fn engine_state_wire(state: EngineState) -> &'static str {
    match state {
        EngineState::Available => "available",
        EngineState::Missing => "missing",
        EngineState::NotExecutable => "not_executable",
    }
}

fn append_engine_line(line: &mut String, name: &str, engine: &DiagnosticsEngine) {
    line.push_str(name);
    line.push_str(": ");
    line.push_str(engine_state_wire(engine.state));
    if let Some(version) = engine.version.as_deref().filter(|value| !value.is_empty()) {
        line.push(' ');
        line.push_str(version);
    }
    if let Some(warning) = engine.warning.as_deref().filter(|value| !value.is_empty()) {
        line.push_str(" [warning: ");
        line.push_str(warning);
        line.push(']');
    }
}

fn non_empty(value: &str) -> bool {
    !value.trim().is_empty()
}

fn format_report(info: &DiagnosticsInfo, context: &SanitizeContext) -> String {
    let field = |raw: &str, max: usize| sanitize_field(raw, max, context);
    let name = field(&info.app.name, MAX_FIELD_CHARS);
    let version = field(&info.app.version, MAX_VERSION_CHARS);
    let identifier = field(&info.app.identifier, MAX_FIELD_CHARS);
    let os = field(&info.os, 32);
    let arch = field(&info.arch, 32);
    let os_version = info
        .os_version
        .as_deref()
        .map(|value| field(value, MAX_VERSION_CHARS))
        .filter(|value| non_empty(value));
    let webview = info
        .webview
        .as_deref()
        .map(|value| field(value, MAX_VERSION_CHARS))
        .filter(|value| non_empty(value));

    let display = |value: &str| {
        if non_empty(value) {
            value.to_owned()
        } else {
            "unknown".to_owned()
        }
    };

    let mut lines = Vec::new();
    lines.push("Fetchly diagnostics".to_owned());
    lines.push(format!(
        "App: {} {} ({})",
        display(&name),
        display(&version),
        display(&identifier)
    ));
    let os_line = match os_version {
        Some(os_version) => format!("OS: {} {} ({})", display(&os), os_version, display(&arch)),
        None => format!("OS: {} ({})", display(&os), display(&arch)),
    };
    lines.push(os_line);
    lines.push(match webview {
        Some(webview) => format!("WebView: {webview}"),
        None => "WebView: unavailable".to_owned(),
    });

    let yt_dlp = DiagnosticsEngine {
        state: info.yt_dlp.state,
        version: info
            .yt_dlp
            .version
            .as_deref()
            .map(|value| field(value, MAX_VERSION_CHARS))
            .filter(|value| non_empty(value)),
        warning: info
            .yt_dlp
            .warning
            .as_deref()
            .map(|value| field(value, MAX_VERSION_CHARS))
            .filter(|value| non_empty(value)),
    };
    let ffmpeg = DiagnosticsEngine {
        state: info.ffmpeg.state,
        version: info
            .ffmpeg
            .version
            .as_deref()
            .map(|value| field(value, MAX_VERSION_CHARS))
            .filter(|value| non_empty(value)),
        warning: info
            .ffmpeg
            .warning
            .as_deref()
            .map(|value| field(value, MAX_VERSION_CHARS))
            .filter(|value| non_empty(value)),
    };
    let mut yt_line = String::new();
    append_engine_line(&mut yt_line, "yt-dlp", &yt_dlp);
    lines.push(yt_line);
    let mut ffmpeg_line = String::new();
    append_engine_line(&mut ffmpeg_line, "FFmpeg", &ffmpeg);
    lines.push(ffmpeg_line);
    lines.push(
        "Privacy: local-only diagnostics; no automatic submission, paths, usernames, or log contents."
            .to_owned(),
    );
    bound_chars(lines.join("\n"), MAX_REPORT_CHARS)
}

/// Formats a sanitized, bounded plain-text diagnostics report.
///
/// Every field is scrubbed again before formatting, so callers that construct
/// [`DiagnosticsInfo`] directly never leak paths, URLs, or secret-like tokens.
pub fn format_diagnostics_report(info: &DiagnosticsInfo) -> String {
    format_report(info, &SanitizeContext::default())
}

/// Builds the sanitized diagnostics payload and its copy-ready report.
pub fn build_diagnostics_info(
    app: &AppInfo,
    engine_status: &EngineStatus,
    platform: &PlatformSnapshot,
) -> DiagnosticsInfo {
    let context = SanitizeContext::from_platform(platform);
    let app = AppInfo {
        name: sanitize_field(&app.name, MAX_FIELD_CHARS, &context),
        version: sanitize_field(&app.version, MAX_VERSION_CHARS, &context),
        identifier: sanitize_field(&app.identifier, MAX_FIELD_CHARS, &context),
    };
    let os = sanitize_field(&platform.os, 32, &context);
    let arch = sanitize_field(&platform.arch, 32, &context);
    let os_version = platform
        .os_version
        .as_deref()
        .map(|value| sanitize_field(value, MAX_VERSION_CHARS, &context))
        .filter(|value| !value.is_empty());
    let webview = platform
        .webview
        .as_deref()
        .map(|value| sanitize_field(value, MAX_VERSION_CHARS, &context))
        .filter(|value| !value.is_empty());
    let mut info = DiagnosticsInfo {
        app,
        yt_dlp: sanitize_engine(&engine_status.yt_dlp, &context),
        ffmpeg: sanitize_engine(&engine_status.ffmpeg, &context),
        os,
        arch,
        os_version,
        webview,
        report: String::new(),
    };
    info.report = format_report(&info, &context);
    info
}

/// Testable helper: collects cached engine status, app metadata, and
/// sanitized platform details for `diagnostics_info`.
pub async fn collect_diagnostics_with_platform(
    state: &AppState,
    platform: PlatformSnapshot,
) -> Result<DiagnosticsInfo, ApiError> {
    let engine_status = read_engine_status(state).await?;
    Ok(build_diagnostics_info(
        state.app_info(),
        &engine_status,
        &platform,
    ))
}

/// Testable helper: collects diagnostics using the host platform snapshot.
pub async fn collect_diagnostics(state: &AppState) -> Result<DiagnosticsInfo, ApiError> {
    collect_diagnostics_with_platform(state, platform_snapshot()).await
}

fn map_io_error(error: io::Error) -> DiagnosticsError {
    match error.kind() {
        io::ErrorKind::PermissionDenied => DiagnosticsError::PermissionDenied,
        _ => DiagnosticsError::LogsFolderUnavailable,
    }
}

fn prepare_logs_folder(logs_dir: &Path) -> Result<PathBuf, DiagnosticsError> {
    if logs_dir.as_os_str().is_empty() || !logs_dir.is_absolute() {
        return Err(DiagnosticsError::LogsFolderUnavailable);
    }
    fs::create_dir_all(logs_dir).map_err(map_io_error)?;
    let canonical = fs::canonicalize(logs_dir).map_err(map_io_error)?;
    let metadata = fs::metadata(&canonical).map_err(map_io_error)?;
    if !metadata.is_dir() {
        return Err(DiagnosticsError::LogsFolderUnavailable);
    }
    Ok(canonical)
}

fn map_logs_open_error(error: OpenPathError) -> DiagnosticsError {
    match error {
        OpenPathError::PermissionDenied => DiagnosticsError::PermissionDenied,
        OpenPathError::NotFound | OpenPathError::Unsupported | OpenPathError::Failed => {
            DiagnosticsError::LogsFolderUnavailable
        }
    }
}

fn map_document_open_error(error: OpenPathError) -> DiagnosticsError {
    match error {
        OpenPathError::NotFound => DiagnosticsError::DocumentNotFound,
        OpenPathError::PermissionDenied => DiagnosticsError::PermissionDenied,
        OpenPathError::Unsupported | OpenPathError::Failed => DiagnosticsError::OpenFailed,
    }
}

/// Testable helper: creates the logs directory when needed and opens it with
/// the injected opener. Raw paths and OS error text never appear in results.
pub fn open_logs_folder_with(
    paths: &AppPaths,
    opener: &dyn SystemPathOpener,
) -> Result<(), DiagnosticsError> {
    let folder = prepare_logs_folder(paths.logs_dir())?;
    opener
        .open_path(&folder)
        .map_err(map_logs_open_error)
        .inspect_err(|error| {
            tracing::warn!(
                operation = "open_logs_folder",
                reason = error.kind(),
                "logs folder operation failed"
            );
        })?;
    tracing::info!(
        operation = "open_logs_folder",
        outcome = "opened",
        "logs folder opened"
    );
    Ok(())
}

/// Resolves an allowlisted document inside the first trusted root that
/// contains a safe regular file. Symlink escapes outside a root are ignored
/// and missing documents return [`DiagnosticsError::DocumentNotFound`].
pub fn resolve_document_path(
    document: DocumentationId,
    roots: &[PathBuf],
) -> Result<PathBuf, DiagnosticsError> {
    let mut saw_permission_denied = false;
    for root in roots {
        if !root.is_absolute() {
            continue;
        }
        let canonical_root = match fs::canonicalize(root) {
            Ok(root) => root,
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                saw_permission_denied = true;
                continue;
            }
            Err(_) => continue,
        };
        match fs::metadata(&canonical_root) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => continue,
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                saw_permission_denied = true;
                continue;
            }
            Err(_) => continue,
        }
        let candidate = canonical_root.join(document.relative_path());
        match fs::canonicalize(&candidate) {
            Ok(canonical) => {
                if canonical == canonical_root || !canonical.starts_with(&canonical_root) {
                    continue;
                }
                match fs::metadata(&canonical) {
                    Ok(metadata) if metadata.is_file() => return Ok(canonical),
                    Ok(_) => continue,
                    Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                        saw_permission_denied = true;
                    }
                    Err(_) => continue,
                }
            }
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                saw_permission_denied = true;
            }
            Err(_) => continue,
        }
    }
    if saw_permission_denied {
        Err(DiagnosticsError::PermissionDenied)
    } else {
        Err(DiagnosticsError::DocumentNotFound)
    }
}

/// Testable helper: validates the allowlisted document ID, resolves its safe
/// local path, and opens it with the injected opener.
pub fn open_document_with(
    doc_id: &str,
    roots: &[PathBuf],
    opener: &dyn SystemPathOpener,
) -> Result<(), DiagnosticsError> {
    let document =
        DocumentationId::parse_wire(doc_id).ok_or(DiagnosticsError::InvalidDocumentId)?;
    let path = resolve_document_path(document, roots)?;
    opener
        .open_path(&path)
        .map_err(map_document_open_error)
        .inspect_err(|error| {
            tracing::warn!(
                operation = "open_document",
                document = document.wire(),
                reason = error.kind(),
                "local document open failed"
            );
        })?;
    tracing::info!(
        operation = "open_document",
        document = document.wire(),
        outcome = "opened",
        "local document opened"
    );
    Ok(())
}

fn api_error_from_diagnostics(error: DiagnosticsError) -> ApiError {
    match error {
        DiagnosticsError::InvalidDocumentId => {
            tracing::warn!(
                reason = error.kind(),
                "diagnostics command rejected documentation ID"
            );
            ApiError::new(ErrorCode::InvalidInput).with_details("doc_id: unknown documentation ID")
        }
        DiagnosticsError::DocumentNotFound => {
            tracing::info!(reason = error.kind(), "local documentation not found");
            ApiError::new(ErrorCode::NotFound)
        }
        DiagnosticsError::PermissionDenied => {
            tracing::warn!(
                reason = error.kind(),
                "diagnostics action permission denied"
            );
            ApiError::new(ErrorCode::PermissionDenied)
        }
        DiagnosticsError::LogsFolderUnavailable | DiagnosticsError::OpenFailed => {
            tracing::warn!(reason = error.kind(), "diagnostics action failed");
            ApiError::new(ErrorCode::Internal)
        }
    }
}

/// Trusted local roots searched for allowlisted documents: the Tauri resource
/// directory (for packaged builds) and the repository root in development.
pub fn documentation_roots(app: &tauri::AppHandle) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(resource_dir) = app.path().resource_dir() {
        roots.push(resource_dir);
    }
    if let Some(repo_root) = Path::new(env!("CARGO_MANIFEST_DIR")).parent() {
        roots.push(repo_root.to_path_buf());
    }
    roots
}

/// Returns app/engine/platform details and a sanitized, bounded diagnostics
/// report. Engines are read from the T-301 cache (lazy version probing only).
#[tauri::command]
pub async fn diagnostics_info(state: State<'_, AppState>) -> Result<DiagnosticsInfo, ApiError> {
    collect_diagnostics(state.inner()).await
}

/// Creates the logs directory when needed and opens it with the OS file
/// manager. The UI sends no path; the core resolves `AppPaths::logs_dir()`.
#[tauri::command]
pub fn open_logs_folder(state: State<'_, AppState>) -> Result<(), ApiError> {
    open_logs_folder_with(state.inner().paths(), &PluginPathOpener)
        .map_err(api_error_from_diagnostics)
}

/// Opens an allowlisted local documentation file in the OS default viewer.
/// The UI sends only a stable documentation ID; paths and URLs are impossible.
#[tauri::command]
pub fn open_document(app: tauri::AppHandle, doc_id: String) -> Result<(), ApiError> {
    let roots = documentation_roots(&app);
    open_document_with(&doc_id, &roots, &PluginPathOpener).map_err(api_error_from_diagnostics)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};

    use fetchly_shared::{AppInfo, EngineInfo, EngineState, EngineStatus};

    use super::*;
    use crate::app::events::NoopEventEmitter;
    use crate::services::EngineManager;

    struct TestDir {
        path: PathBuf,
    }

    impl TestDir {
        fn new(label: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let unique = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "fetchly-t605-diagnostics-{label}-{}-{unique}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[derive(Default)]
    struct RecordingOpener {
        paths: Mutex<Vec<PathBuf>>,
        error: Option<OpenPathError>,
    }

    impl RecordingOpener {
        fn new() -> Arc<Self> {
            Arc::new(Self::default())
        }

        fn failing(error: OpenPathError) -> Arc<Self> {
            Arc::new(Self {
                paths: Mutex::new(Vec::new()),
                error: Some(error),
            })
        }

        fn opened(&self) -> Vec<PathBuf> {
            self.paths.lock().expect("opener lock").clone()
        }
    }

    impl SystemPathOpener for RecordingOpener {
        fn open_path(&self, path: &Path) -> Result<(), OpenPathError> {
            if let Some(error) = self.error {
                return Err(error);
            }
            self.paths
                .lock()
                .expect("opener lock")
                .push(path.to_path_buf());
            Ok(())
        }
    }

    fn sample_app() -> AppInfo {
        AppInfo {
            name: "Fetchly".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            identifier: "com.samirammar.fetchly".into(),
        }
    }

    fn sample_platform() -> PlatformSnapshot {
        PlatformSnapshot {
            os: "linux".into(),
            arch: "x86_64".into(),
            os_version: Some("6.8.0-test".into()),
            webview: Some("WebKitGTK 2.48.5".into()),
            home_dir: Some("/home/alice".into()),
            username: Some("alice".into()),
        }
    }

    fn sample_status() -> EngineStatus {
        EngineStatus {
            yt_dlp: EngineInfo {
                state: EngineState::Available,
                version: Some("2026.12.12".into()),
                path: Some("/home/alice/.local/bin/yt-dlp".into()),
                warning: None,
            },
            ffmpeg: EngineInfo {
                state: EngineState::Missing,
                version: None,
                path: None,
                warning: None,
            },
        }
    }

    #[test]
    fn command_names_match_the_ui_ipc_contract() {
        assert_eq!(COMMAND_DIAGNOSTICS_INFO, "diagnostics_info");
        assert_eq!(COMMAND_OPEN_LOGS_FOLDER, "open_logs_folder");
        assert_eq!(COMMAND_OPEN_DOCUMENT, "open_document");
    }

    #[test]
    fn allowlisted_documents_have_unique_wire_ids_and_safe_relative_paths() {
        let mut wires = std::collections::BTreeSet::new();
        for document in DocumentationId::ALL {
            assert!(wires.insert(document.wire()));
            assert_eq!(DocumentationId::parse_wire(document.wire()), Some(document));
            assert!(!document.relative_path().starts_with('/'));
            assert!(!document.relative_path().contains(".."));
            assert!(!document.relative_path().contains('\\'));
        }
        for rejected in [
            "",
            "../secret.txt",
            "/etc/passwd",
            "C:\\Users\\alice\\secret.txt",
            "https://example.com/doc",
            "docs/keyboard-shortcuts.md",
            "user-guide",
            "USER_GUIDE",
        ] {
            assert_eq!(
                DocumentationId::parse_wire(rejected),
                None,
                "rejected: {rejected:?}"
            );
        }
    }

    #[test]
    fn build_diagnostics_sanitizes_paths_usernames_secrets_and_bounds_report() {
        let app = AppInfo {
            name: "Fetchly".into(),
            version: "1.0.0 /home/alice/secret token=abc".into(),
            identifier: "com.samirammar.fetchly".into(),
        };
        let status = EngineStatus {
            yt_dlp: EngineInfo {
                state: EngineState::Available,
                version: Some("/home/alice/bin/yt-dlp 2026.12.12".into()),
                path: Some("/home/alice/bin/yt-dlp".into()),
                warning: Some("C:\\Users\\alice\\cookie=xyz".into()),
            },
            ffmpeg: EngineInfo {
                state: EngineState::NotExecutable,
                version: Some("ffmpeg https://example.com/?q=secret".into()),
                path: Some("/home/alice/bin/ffmpeg".into()),
                warning: None,
            },
        };
        let platform = PlatformSnapshot {
            os: "linux".into(),
            arch: "x86_64".into(),
            os_version: Some("6.8.0 /home/alice".into()),
            webview: Some("WebKitGTK C:\\Users\\alice\\AppData".into()),
            home_dir: Some("/home/alice".into()),
            username: Some("alice".into()),
        };

        let info = build_diagnostics_info(&app, &status, &platform);
        let report = &info.report;
        let serialized = serde_json::to_string(&info).unwrap();
        for forbidden in [
            "alice",
            "/home/",
            "C:\\Users",
            "token=abc",
            "cookie=xyz",
            "q=secret",
            ".local/bin",
            "/usr/bin",
        ] {
            assert!(
                !report.contains(forbidden),
                "report leaked {forbidden}: {report}"
            );
            assert!(
                !serialized.contains(forbidden),
                "payload leaked {forbidden}: {serialized}"
            );
        }
        assert!(report.contains("OS: linux 6.8.0 ~ (x86_64)"));
        assert!(report.contains("yt-dlp: available ~ 2026.12.12 [warning: <redacted>]"));
        assert!(report.contains("FFmpeg: not_executable ffmpeg <url>"));
        assert!(report.contains("WebView: WebKitGTK <path>"));
        assert!(!serialized.contains("\"path\""));
        assert!(report.chars().count() <= MAX_REPORT_CHARS);
        assert!(report.contains("Privacy: local-only diagnostics"));
        assert_eq!(info.app.name, "Fetchly");
        assert_eq!(info.yt_dlp.state, EngineState::Available);
        assert!(
            info.yt_dlp
                .version
                .as_deref()
                .unwrap()
                .contains("2026.12.12")
        );
        assert_eq!(info.ffmpeg.state, EngineState::NotExecutable);
        assert_eq!(info.os, "linux");
        assert_eq!(info.arch, "x86_64");
    }

    #[test]
    fn build_diagnostics_preserves_clean_engine_versions_and_warning_keys() {
        let status = EngineStatus {
            yt_dlp: EngineInfo {
                state: EngineState::Available,
                version: Some("2026.12.12".into()),
                path: Some("/home/alice/.local/bin/yt-dlp".into()),
                warning: Some("yt_dlp_version_old".into()),
            },
            ffmpeg: EngineInfo {
                state: EngineState::Available,
                version: Some("8.1.3".into()),
                path: Some("/usr/bin/ffmpeg".into()),
                warning: None,
            },
        };
        let info = build_diagnostics_info(&sample_app(), &status, &sample_platform());
        assert_eq!(info.yt_dlp.version.as_deref(), Some("2026.12.12"));
        assert_eq!(info.yt_dlp.warning.as_deref(), Some("yt_dlp_version_old"));
        assert_eq!(info.ffmpeg.version.as_deref(), Some("8.1.3"));
        assert!(
            info.report
                .contains("yt-dlp: available 2026.12.12 [warning: yt_dlp_version_old]")
        );
        assert!(info.report.contains("FFmpeg: available 8.1.3"));
        assert!(info.report.contains("WebView: WebKitGTK 2.48.5"));
        assert!(!info.report.contains("/home/alice"));
        assert!(!info.report.contains("/usr/bin"));
        let serialized = serde_json::to_string(&info).unwrap();
        assert!(!serialized.contains("/home/alice"));
        assert!(!serialized.contains("/usr/bin"));
        assert!(!serialized.contains("alice"));
    }

    #[test]
    fn report_bounding_helper_truncates_on_char_boundaries() {
        for max in [0usize, 1, 2, 8] {
            let bounded = bound_chars("abcdefghij".to_owned(), max);
            assert!(bounded.chars().count() <= max);
            if max >= 1 {
                assert!(bounded.ends_with('…'));
            }
        }
        let arabic = "مرحبا بالعالم".to_owned();
        let bounded = bound_chars(arabic.clone(), 5);
        assert_eq!(bounded.chars().count(), 5);
        assert!(bounded.ends_with('…'));
        assert_eq!(bound_chars(arabic.clone(), 100), arabic);
    }

    #[test]
    fn report_formatter_scrubs_directly_constructed_info_and_bounds_huge_text() {
        let huge = "x".repeat(20_000);
        let info = DiagnosticsInfo {
            app: AppInfo {
                name: "Fetchly".into(),
                version: huge.clone(),
                identifier: "com.samirammar.fetchly".into(),
            },
            yt_dlp: DiagnosticsEngine {
                state: EngineState::Available,
                version: Some(huge.clone()),
                warning: Some("token=super-secret".into()),
            },
            ffmpeg: DiagnosticsEngine::default(),
            os: "windows".into(),
            arch: "x86_64".into(),
            os_version: Some("10 token=abc".into()),
            webview: Some("WebView2 https://evil.example/?q=1".into()),
            report: String::new(),
        };
        let report = format_diagnostics_report(&info);
        assert!(report.chars().count() <= MAX_REPORT_CHARS);
        assert!(report.chars().count() < MAX_REPORT_CHARS);
        assert!(!report.contains("super-secret"));
        assert!(!report.contains("token=abc"));
        assert!(!report.contains("https://"));
        assert!(report.contains("<redacted>"));
        assert!(report.contains("<url>"));
        assert!(report.contains("FFmpeg: missing"));
        assert!(report.contains("WebView: WebView2 <url>"));

        let full = DiagnosticsInfo {
            app: sample_app(),
            yt_dlp: DiagnosticsEngine::from(&sample_status().yt_dlp),
            ffmpeg: DiagnosticsEngine::from(&sample_status().ffmpeg),
            os: "linux".into(),
            arch: "x86_64".into(),
            os_version: None,
            webview: None,
            report: String::new(),
        };
        let report = format_diagnostics_report(&full);
        assert!(report.contains(&format!(
            "App: Fetchly {} (com.samirammar.fetchly)",
            env!("CARGO_PKG_VERSION")
        )));
        assert!(report.contains("WebView: unavailable"));
        assert!(report.contains("FFmpeg: missing"));
    }

    #[tokio::test]
    async fn collect_diagnostics_uses_injected_platform_and_omits_engine_paths() {
        let manager = EngineManager::production().with_path_env("");
        let state = AppState::in_memory_for_tests_with_engines(Arc::new(NoopEventEmitter), manager)
            .await
            .unwrap();

        let info = collect_diagnostics_with_platform(&state, sample_platform())
            .await
            .unwrap();
        assert_eq!(info.app, sample_app());
        assert_eq!(info.yt_dlp.state, EngineState::Missing);
        assert_eq!(info.ffmpeg.state, EngineState::Missing);
        assert_eq!(info.os, "linux");
        assert_eq!(info.arch, "x86_64");
        assert_eq!(info.os_version.as_deref(), Some("6.8.0-test"));
        assert_eq!(info.webview.as_deref(), Some("WebKitGTK 2.48.5"));
        assert!(
            info.report
                .contains(&format!("App: Fetchly {}", env!("CARGO_PKG_VERSION")))
        );
        assert!(info.report.contains("yt-dlp: missing"));
        assert!(!info.report.contains("alice"));
        assert!(!info.report.contains("/home/"));
        assert!(
            !info
                .report
                .contains(&std::env::temp_dir().to_string_lossy().to_string())
        );
        state.pool().close().await;
    }

    #[test]
    fn resolve_document_path_finds_allowed_files_and_rejects_missing_or_escaping_paths() {
        let repo = TestDir::new("repo");
        let docs = repo.path().join("docs");
        fs::create_dir_all(&docs).unwrap();
        let shortcuts = docs.join("keyboard-shortcuts.md");
        fs::write(&shortcuts, b"# Shortcuts").unwrap();

        let roots = vec![repo.path().to_path_buf()];
        let resolved = resolve_document_path(DocumentationId::KeyboardShortcuts, &roots).unwrap();
        assert_eq!(resolved, fs::canonicalize(&shortcuts).unwrap());
        for missing in [
            DocumentationId::UserGuide,
            DocumentationId::UsagePolicy,
            DocumentationId::ThirdPartyLicenses,
            DocumentationId::EngineSetup,
        ] {
            assert_eq!(
                resolve_document_path(missing, &roots),
                Err(DiagnosticsError::DocumentNotFound)
            );
        }
        assert_eq!(
            resolve_document_path(DocumentationId::KeyboardShortcuts, &[]),
            Err(DiagnosticsError::DocumentNotFound)
        );
        assert_eq!(
            resolve_document_path(
                DocumentationId::KeyboardShortcuts,
                &[PathBuf::from("relative/root")]
            ),
            Err(DiagnosticsError::DocumentNotFound)
        );

        // A later trusted root can supply a missing document.
        let second = TestDir::new("second");
        let second_docs = second.path().join("docs");
        fs::create_dir_all(&second_docs).unwrap();
        let guide = second_docs.join("user-guide.md");
        fs::write(&guide, b"# Guide").unwrap();
        let roots = vec![repo.path().to_path_buf(), second.path().to_path_buf()];
        assert_eq!(
            resolve_document_path(DocumentationId::UserGuide, &roots).unwrap(),
            fs::canonicalize(&guide).unwrap()
        );

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let outside = TestDir::new("outside");
            let secret = outside.path().join("secret.md");
            fs::write(&secret, b"secret").unwrap();
            symlink(&secret, docs.join("usage-policy.md")).unwrap();
            assert_eq!(
                resolve_document_path(DocumentationId::UsagePolicy, &roots),
                Err(DiagnosticsError::DocumentNotFound),
                "a symlink escaping the root must not be opened"
            );
        }
    }

    #[test]
    fn open_document_with_accepts_only_allowlisted_ids_and_maps_failures_safely() {
        let repo = TestDir::new("open-doc");
        let docs = repo.path().join("docs");
        fs::create_dir_all(&docs).unwrap();
        let shortcuts = docs.join("keyboard-shortcuts.md");
        fs::write(&shortcuts, b"# Shortcuts").unwrap();
        let roots = vec![repo.path().to_path_buf()];

        let opener = RecordingOpener::new();
        open_document_with("keyboard_shortcuts", &roots, opener.as_ref()).unwrap();
        assert_eq!(opener.opened(), vec![fs::canonicalize(&shortcuts).unwrap()]);

        let opener = RecordingOpener::new();
        for invalid in [
            "../secret",
            "/etc/passwd",
            "https://example.com/user-guide",
            "",
        ] {
            assert_eq!(
                open_document_with(invalid, &roots, opener.as_ref()),
                Err(DiagnosticsError::InvalidDocumentId)
            );
        }
        assert_eq!(
            open_document_with("user_guide", &roots, opener.as_ref()),
            Err(DiagnosticsError::DocumentNotFound)
        );
        assert!(opener.opened().is_empty());

        for (failure, expected) in [
            (OpenPathError::NotFound, DiagnosticsError::DocumentNotFound),
            (
                OpenPathError::PermissionDenied,
                DiagnosticsError::PermissionDenied,
            ),
            (OpenPathError::Unsupported, DiagnosticsError::OpenFailed),
            (OpenPathError::Failed, DiagnosticsError::OpenFailed),
        ] {
            let failing = RecordingOpener::failing(failure);
            assert_eq!(
                open_document_with("keyboard_shortcuts", &roots, failing.as_ref()),
                Err(expected)
            );
        }
    }

    #[test]
    fn open_logs_folder_creates_missing_directory_and_maps_failures() {
        let temp = TestDir::new("logs");
        let logs = temp.path().join("logs");
        let paths = AppPaths::from_base_dirs(
            temp.path().join("app-data"),
            &logs,
            temp.path().join("Downloads"),
        );
        assert!(!logs.exists());
        let opener = RecordingOpener::new();
        open_logs_folder_with(&paths, opener.as_ref()).unwrap();
        assert!(logs.is_dir());
        assert_eq!(opener.opened(), vec![fs::canonicalize(&logs).unwrap()]);

        // Opening an existing logs directory is idempotent.
        open_logs_folder_with(&paths, opener.as_ref()).unwrap();
        assert_eq!(opener.opened().len(), 2);

        for (failure, expected) in [
            (
                OpenPathError::PermissionDenied,
                DiagnosticsError::PermissionDenied,
            ),
            (
                OpenPathError::NotFound,
                DiagnosticsError::LogsFolderUnavailable,
            ),
            (
                OpenPathError::Unsupported,
                DiagnosticsError::LogsFolderUnavailable,
            ),
            (
                OpenPathError::Failed,
                DiagnosticsError::LogsFolderUnavailable,
            ),
        ] {
            let failing = RecordingOpener::failing(failure);
            assert_eq!(
                open_logs_folder_with(&paths, failing.as_ref()),
                Err(expected)
            );
        }

        // A file occupying the logs path fails safely without calling opener.
        let conflict_root = TestDir::new("logs-conflict");
        let file_path = conflict_root.path().join("logs");
        fs::write(&file_path, b"not a directory").unwrap();
        let conflict_paths = AppPaths::from_base_dirs(
            conflict_root.path().join("app-data"),
            &file_path,
            conflict_root.path().join("Downloads"),
        );
        let opener = RecordingOpener::new();
        assert_eq!(
            open_logs_folder_with(&conflict_paths, opener.as_ref()),
            Err(DiagnosticsError::LogsFolderUnavailable)
        );
        assert!(opener.opened().is_empty());
    }

    #[test]
    fn diagnostics_errors_map_to_safe_api_errors_without_echoing_inputs() {
        let invalid = api_error_from_diagnostics(DiagnosticsError::InvalidDocumentId);
        assert_eq!(invalid.code, ErrorCode::InvalidInput);
        assert_eq!(
            invalid.details.as_deref(),
            Some("doc_id: unknown documentation ID")
        );
        let not_found = api_error_from_diagnostics(DiagnosticsError::DocumentNotFound);
        assert_eq!(not_found.code, ErrorCode::NotFound);
        assert_eq!(not_found.details, None);
        let denied = api_error_from_diagnostics(DiagnosticsError::PermissionDenied);
        assert_eq!(denied.code, ErrorCode::PermissionDenied);
        assert_eq!(denied.details, None);
        for hidden in [
            DiagnosticsError::LogsFolderUnavailable,
            DiagnosticsError::OpenFailed,
        ] {
            let error = api_error_from_diagnostics(hidden);
            assert_eq!(error.code, ErrorCode::Internal);
            assert_eq!(error.details, None);
        }
        for error in [
            DiagnosticsError::InvalidDocumentId,
            DiagnosticsError::DocumentNotFound,
            DiagnosticsError::PermissionDenied,
            DiagnosticsError::LogsFolderUnavailable,
            DiagnosticsError::OpenFailed,
        ] {
            assert!(!error.kind().is_empty());
            assert!(!error.to_string().contains('/'));
            assert!(!error.to_string().contains('\\'));
        }
    }
}
