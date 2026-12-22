//! Quality-aware safe output path planning (T-304).
//!
//! This service owns the rules that keep generated file and folder names safe
//! on Windows and Linux, inside the configured download root, and free of
//! unexpected overwrites:
//!
//! - **Sanitization**: control characters and bidirectional formatting
//!   characters are removed/replaced, Windows-forbidden characters
//!   (`< > : " / \ | ? *`) become `_`, whitespace is collapsed, leading
//!   dots/dashes and trailing dots/spaces are trimmed, and Windows reserved
//!   device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`,
//!   case-insensitive, including with extensions/trailing dots or spaces) are
//!   prefixed with `_`. Arabic, other Unicode letters, and emoji are preserved.
//! - **Byte limits**: generated components are limited by UTF-8 byte length
//!   (not character count). Truncated components receive a deterministic
//!   `_<8 hex>` suffix derived from a standard-library FNV-1a 32-bit hash, so
//!   the same title always produces the same name without adding a dependency.
//! - **Naming**: single videos use `<Title> [<video_id>]` (extension chosen by
//!   the preset or supplied by the engine); playlist entries use
//!   `NNN - <Title> [<video_id>]` (minimum three digits) inside a
//!   `<Playlist title> [<playlist_id>]` folder.
//! - **Path guard**: every generated relative path is a single safe component
//!   or a safe folder + file pair; `..`, absolute paths, leading dashes,
//!   control/forbidden characters, reserved names, and symlink escapes are
//!   rejected. Canonical containment is checked best-effort even when the root
//!   or file does not exist yet.
//! - **Conflicts**: existing files/directories whose name equals the stem or
//!   starts with `<stem>.` (case-insensitive, ignoring `*.part` partial files)
//!   cause alternate names `<stem> (2)`, `<stem> (3)`, ... up to
//!   [`MAX_CONFLICT_NUMBER`]. The planner never creates or deletes files.
//!   Because the final extension is provided by the engine on completion, a
//!   stem conflict is treated as a conflict for any extension; the manager
//!   passes the conflict suffix as a safe literal in the T-302 output template
//!   (`%(title)s [%(id)s] (2).%(ext)s`).
//! - **Duplicates**: a video is blocked when it already has an active
//!   (`queued`/`running`/`paused`) job, a completed download whose file still
//!   exists, or an available library record whose file still exists. A
//!   re-download is allowed when the final file is missing (or the only record
//!   is failed/canceled/marked missing).
//!
//! Raw templates and paths are never accepted from the UI; callers pass core
//! metadata (`title`, validated IDs, preset) and the core-supplied root.

use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use fetchly_shared::media::is_valid_video_id;
use fetchly_shared::{
    DownloadJob, DownloadStatus, ErrorCode, FormatPreset, LibraryItem, LibraryItemStatus,
};

use crate::adapters::download_engine::MAX_OUTPUT_TEMPLATE_CHARS;
use crate::database::DatabaseError;
use crate::domain::youtube_url::canonical_playlist_url;
use crate::repositories::{DownloadsRepository, LibraryRepository};

/// Fallback component used when both the raw name and fallback sanitize empty.
pub const DEFAULT_FALLBACK_COMPONENT: &str = "video";
/// Maximum UTF-8 byte length of a sanitized title/name component (before the
/// `[<id>]` marker and any conflict suffix are appended).
///
/// This keeps every planned file name well below the 255-byte common
/// filesystem limit while also keeping T-302 output templates below their
/// 200-character cap.
pub const MAX_TITLE_COMPONENT_BYTES: usize = 120;
/// Maximum UTF-8 byte length of a planned file stem (name without extension,
/// including markers and conflict/mux suffix).
pub const MAX_FILE_STEM_BYTES: usize = 180;
/// Maximum UTF-8 byte length of a planned file name including extension.
pub const MAX_FILE_NAME_BYTES: usize = 200;
/// Maximum UTF-8 byte length of a playlist folder name.
pub const MAX_FOLDER_NAME_BYTES: usize = 200;
/// Byte length of the deterministic truncation suffix (`_` + 8 hex digits).
pub const HASH_SUFFIX_BYTES: usize = 9;
/// Highest conflict suffix number (`(2)` ... `(9999)`).
pub const MAX_CONFLICT_NUMBER: u32 = 9999;
/// Default safe single-video output template (identical to T-302's default).
///
/// The manager only appends a validated conflict suffix (` (2)`) to this
/// template; the title itself stays a yt-dlp placeholder so Unicode/emoji
/// titles are not constrained by the strict T-302 template literal allowlist.
pub const BASE_OUTPUT_TEMPLATE: &str = "%(title)s [%(id)s].%(ext)s";

/// Safe errors returned by the output planner.
///
/// Messages are static and never contain raw titles, paths, or templates, so
/// they are safe for logs and UI details.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OutputPlannerError {
    /// The video ID failed structural validation.
    #[error("YouTube video ID must be 11 characters using A-Z, a-z, 0-9, _ or -")]
    InvalidVideoId,
    /// The playlist ID failed T-201/T-203 validation.
    #[error("YouTube playlist ID is invalid")]
    InvalidPlaylistId,
    /// Playlist indices are 1-based.
    #[error("playlist index must be at least 1")]
    InvalidPlaylistIndex,
    /// A caller-supplied planner input was invalid.
    #[error("invalid output planner input ({field}): {reason}")]
    InvalidInput {
        /// Stable field category (for example `path`, `name`, `root`).
        field: &'static str,
        /// Static reason (never echoes user input).
        reason: &'static str,
    },
    /// A generated or supplied path escapes the download root or contains a
    /// parent-directory segment.
    #[error("generated path escapes the download root")]
    PathOutsideRoot,
    /// Every alternate conflict name up to the bound is occupied.
    #[error("too many conflicting files with the same name")]
    TooManyConflicts,
    /// The video is already active or completed with an existing file.
    #[error("duplicate download: {0}")]
    DuplicateDownload(DuplicateReason),
    /// Reading the destination directory failed while checking conflicts.
    #[error("filesystem access failed while planning output")]
    Io {
        /// `true` when the failure was a permission denial.
        permission_denied: bool,
    },
}

impl OutputPlannerError {
    /// Stable shared error code for safe UI/detail mapping.
    pub const fn code(&self) -> ErrorCode {
        match self {
            Self::InvalidVideoId => ErrorCode::InvalidUrl,
            Self::InvalidPlaylistId | Self::InvalidPlaylistIndex | Self::InvalidInput { .. } => {
                ErrorCode::InvalidInput
            }
            Self::PathOutsideRoot => ErrorCode::PathOutsideRoot,
            Self::TooManyConflicts => ErrorCode::FileExists,
            Self::DuplicateDownload(_) => ErrorCode::DuplicateDownload,
            Self::Io { permission_denied } => {
                if *permission_denied {
                    ErrorCode::PermissionDenied
                } else {
                    ErrorCode::Internal
                }
            }
        }
    }
}

fn invalid(field: &'static str, reason: &'static str) -> OutputPlannerError {
    OutputPlannerError::InvalidInput { field, reason }
}

fn map_io_error(error: std::io::Error) -> OutputPlannerError {
    OutputPlannerError::Io {
        permission_denied: crate::errors::classify::classify_io_error(&error)
            == ErrorCode::PermissionDenied,
    }
}

/// Computes the deterministic 32-bit FNV-1a hash of `input`.
///
/// FNV-1a is implemented locally with the standard library so names stay
/// stable across runs and Rust versions (unlike `DefaultHasher`) without adding
/// a hashing dependency.
pub fn stable_hash_hex(input: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in input.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}

fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{061C}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
    )
}

fn is_unsafe_control(ch: char) -> bool {
    ch.is_control() || is_bidi_control(ch)
}

fn is_forbidden_windows_char(ch: char) -> bool {
    matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
}

/// Returns `true` when `name` is a Windows reserved device name.
///
/// The check is case-insensitive, ignores trailing dots/spaces, and uses the
/// part before the first dot so names such as `CON.txt` and `com1.mp4` are also
/// caught. `CONIN$`/`CONOUT$` are included as modern Windows reserved names.
pub fn is_reserved_device_name(name: &str) -> bool {
    let trimmed = name.trim_end_matches([' ', '.']);
    let base = trimmed
        .split('.')
        .next()
        .unwrap_or(trimmed)
        .trim_end_matches([' ', '.']);
    let upper = base.to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    let bytes = upper.as_bytes();
    bytes.len() == 4
        && (upper.starts_with("COM") || upper.starts_with("LPT"))
        && matches!(bytes[3], b'1'..=b'9')
}

fn escape_reserved_device_name(name: &str) -> String {
    if is_reserved_device_name(name) {
        let mut escaped = String::with_capacity(name.len() + 1);
        escaped.push('_');
        escaped.push_str(name);
        escaped
    } else {
        name.to_owned()
    }
}

/// Trims leading dots/dashes/whitespace and trailing whitespace/dots.
fn trim_unsafe_edges(input: &str) -> String {
    let mut start = 0;
    for (index, ch) in input.char_indices() {
        if ch == '-' || ch == '.' || ch.is_whitespace() {
            start = index + ch.len_utf8();
        } else {
            break;
        }
    }
    let mut end = input.len();
    while end > start {
        let Some((index, ch)) = input[start..end].char_indices().next_back() else {
            break;
        };
        if ch.is_whitespace() || ch == '.' {
            end = start + index;
        } else {
            break;
        }
    }
    input[start..end].trim().to_owned()
}

/// Cleans one name component without applying the length limit.
/// Returns an empty string when nothing usable remains.
fn clean_component(raw: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len());
    let mut last_was_replacement = false;
    let mut last_was_space = false;

    for ch in raw.chars() {
        if is_bidi_control(ch) {
            continue;
        }
        if ch.is_control() || ch.is_whitespace() {
            if !cleaned.is_empty() && !last_was_space {
                cleaned.push(' ');
                last_was_space = true;
                last_was_replacement = false;
            }
            continue;
        }
        if is_forbidden_windows_char(ch) {
            if !last_was_replacement {
                cleaned.push('_');
                last_was_replacement = true;
                last_was_space = false;
            }
            continue;
        }
        cleaned.push(ch);
        last_was_replacement = false;
        last_was_space = false;
    }

    let trimmed = trim_unsafe_edges(&cleaned);
    if trimmed.is_empty() {
        return String::new();
    }
    escape_reserved_device_name(&trimmed)
}

/// Truncates `input` to at most `max_bytes` UTF-8 bytes, appending a
/// deterministic `_<8 hex>` suffix derived from the full input when truncated.
///
/// Truncation always happens on a character boundary and never splits a
/// multi-byte Arabic character or emoji.
pub fn truncate_with_hash(input: &str, max_bytes: usize) -> String {
    if input.len() <= max_bytes {
        return input.to_owned();
    }
    let suffix = format!("_{}", stable_hash_hex(input));
    if max_bytes <= suffix.len() {
        return suffix[..max_bytes.min(suffix.len())].to_owned();
    }
    let budget = max_bytes - suffix.len();
    let mut prefix_end = 0;
    for (index, ch) in input.char_indices() {
        let next = index + ch.len_utf8();
        if next > budget {
            break;
        }
        prefix_end = next;
    }
    let prefix = input[..prefix_end].trim_end_matches([' ', '.']);
    if prefix.is_empty() {
        return suffix;
    }
    format!("{prefix}{suffix}")
}

/// Sanitizes a title/name component for both Windows and Linux.
///
/// The result is never empty: when `raw` has no usable characters, `fallback`
/// is sanitized; when that is also empty, [`DEFAULT_FALLBACK_COMPONENT`] is
/// used. The component is limited to [`MAX_TITLE_COMPONENT_BYTES`] UTF-8 bytes
/// and never starts with `.`/`-` or ends with `.`/space.
pub fn sanitize_file_component(raw: &str, fallback: &str) -> String {
    let primary = clean_component(raw);
    if !primary.is_empty() {
        return truncate_with_hash(&primary, MAX_TITLE_COMPONENT_BYTES);
    }
    let fallback_cleaned = clean_component(fallback);
    if !fallback_cleaned.is_empty() {
        return truncate_with_hash(&fallback_cleaned, MAX_TITLE_COMPONENT_BYTES);
    }
    DEFAULT_FALLBACK_COMPONENT.to_owned()
}

/// Returns the default planned file extension for a preset.
///
/// The engine remains authoritative for the final extension on completion; this
/// value is used for previews/plans and conflict-free default names.
pub const fn default_extension(preset: FormatPreset) -> &'static str {
    if preset.is_audio_only() { "m4a" } else { "mp4" }
}

/// Validates a generated path component (a single file/folder name).
///
/// Rejects empty names, `.`/`..`, leading dots/dashes, leading/trailing
/// whitespace, trailing dots, control/bidi characters, Windows-forbidden
/// characters, reserved device names, non-Unicode text, and names longer than
/// 255 bytes.
pub fn validate_path_component(component: &str) -> Result<(), OutputPlannerError> {
    if component.is_empty() {
        return Err(invalid("path", "path component must not be empty"));
    }
    if component == "." || component == ".." {
        return Err(OutputPlannerError::PathOutsideRoot);
    }
    if component.chars().any(is_unsafe_control) {
        return Err(invalid(
            "path",
            "path component must not contain control characters",
        ));
    }
    if component.starts_with('-') {
        return Err(invalid("path", "path component must not start with a dash"));
    }
    if component.starts_with('.') {
        return Err(invalid("path", "path component must not start with a dot"));
    }
    if component.trim() != component {
        return Err(invalid(
            "path",
            "path component must not have leading or trailing whitespace",
        ));
    }
    if component.ends_with('.') {
        return Err(invalid("path", "path component must not end with a dot"));
    }
    if component.chars().any(is_forbidden_windows_char) {
        return Err(invalid(
            "path",
            "path component contains a forbidden file-name character",
        ));
    }
    if component.len() > 255 {
        return Err(invalid(
            "path",
            "path component exceeds the maximum byte length",
        ));
    }
    if is_reserved_device_name(component) {
        return Err(invalid("path", "path component is a reserved device name"));
    }
    Ok(())
}

fn validate_stem(stem: &str) -> Result<(), OutputPlannerError> {
    validate_path_component(stem)?;
    if stem.len() > MAX_FILE_STEM_BYTES {
        return Err(invalid("name", "file stem exceeds the maximum byte length"));
    }
    Ok(())
}

fn validate_playlist_id(playlist_id: &str) -> Result<(), OutputPlannerError> {
    canonical_playlist_url(playlist_id)
        .map(|_| ())
        .map_err(|_| OutputPlannerError::InvalidPlaylistId)
}

/// Builds the sanitized file stem for a single video: `<Title> [<id>]`.
pub fn single_video_file_stem(title: &str, video_id: &str) -> Result<String, OutputPlannerError> {
    if !is_valid_video_id(video_id) {
        return Err(OutputPlannerError::InvalidVideoId);
    }
    let sanitized_title = sanitize_file_component(title, video_id);
    let stem = format!("{sanitized_title} [{video_id}]");
    validate_stem(&stem)?;
    Ok(stem)
}

/// Validates a safe extension token (1–8 ASCII alphanumeric characters).
fn validate_extension(extension: &str) -> Result<(), OutputPlannerError> {
    if extension.is_empty()
        || extension.len() > 8
        || !extension.bytes().all(|byte| byte.is_ascii_alphanumeric())
    {
        return Err(invalid(
            "extension",
            "extension must be 1 to 8 ASCII letters or digits",
        ));
    }
    Ok(())
}

/// Builds a safe file name from a validated stem and extension.
pub fn file_name_for_stem(stem: &str, extension: &str) -> Result<String, OutputPlannerError> {
    validate_stem(stem)?;
    validate_extension(extension)?;
    let file_name = format!("{stem}.{extension}");
    if file_name.len() > MAX_FILE_NAME_BYTES {
        return Err(invalid("name", "file name exceeds the maximum byte length"));
    }
    validate_path_component(&file_name)?;
    Ok(file_name)
}

/// Builds the planned file name for a single video without conflict checks.
pub fn single_video_file_name(
    title: &str,
    video_id: &str,
    preset: FormatPreset,
) -> Result<String, OutputPlannerError> {
    let stem = single_video_file_stem(title, video_id)?;
    file_name_for_stem(&stem, default_extension(preset))
}

/// Builds the sanitized file stem for a playlist entry:
/// `NNN - <Title> [<id>]` (at least three digits; indices above 999 keep all
/// digits).
pub fn playlist_entry_file_stem(
    index: u32,
    title: &str,
    video_id: &str,
) -> Result<String, OutputPlannerError> {
    if index == 0 {
        return Err(OutputPlannerError::InvalidPlaylistIndex);
    }
    if !is_valid_video_id(video_id) {
        return Err(OutputPlannerError::InvalidVideoId);
    }
    let sanitized_title = sanitize_file_component(title, video_id);
    let stem = format!("{index:03} - {sanitized_title} [{video_id}]");
    validate_stem(&stem)?;
    Ok(stem)
}

/// Builds the planned file name for a playlist entry without conflict checks.
pub fn playlist_entry_file_name(
    index: u32,
    title: &str,
    video_id: &str,
    preset: FormatPreset,
) -> Result<String, OutputPlannerError> {
    let stem = playlist_entry_file_stem(index, title, video_id)?;
    file_name_for_stem(&stem, default_extension(preset))
}

/// Builds the sanitized playlist folder name: `<Playlist title> [<id>]`.
pub fn playlist_folder_name(title: &str, playlist_id: &str) -> Result<String, OutputPlannerError> {
    validate_playlist_id(playlist_id)?;
    let sanitized_title = sanitize_file_component(title, playlist_id);
    let folder = format!("{sanitized_title} [{playlist_id}]");
    if folder.len() > MAX_FOLDER_NAME_BYTES {
        return Err(invalid(
            "folder",
            "folder name exceeds the maximum byte length",
        ));
    }
    validate_path_component(&folder)?;
    Ok(folder)
}

/// Validates and lexically normalizes a core-supplied download root.
///
/// Rejects relative paths, the filesystem root, control characters, leading or
/// trailing whitespace, and `..` components.
pub fn validate_download_root(root: &Path) -> Result<PathBuf, OutputPlannerError> {
    if root.as_os_str().is_empty() {
        return Err(invalid("root", "download root must not be empty"));
    }
    let Some(text) = root.to_str() else {
        return Err(invalid("root", "download root must be valid Unicode"));
    };
    if text.chars().any(is_unsafe_control) {
        return Err(invalid(
            "root",
            "download root must not contain control characters",
        ));
    }
    if text.trim() != text {
        return Err(invalid(
            "root",
            "download root must not have leading or trailing whitespace",
        ));
    }
    if !root.is_absolute() {
        return Err(invalid("root", "download root must be an absolute path"));
    }

    let mut normalized = PathBuf::new();
    for component in root.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => return Err(OutputPlannerError::PathOutsideRoot),
            Component::Normal(part) => normalized.push(part),
        }
    }
    if normalized.parent().is_none() {
        return Err(invalid(
            "root",
            "download root must not be the filesystem root",
        ));
    }
    Ok(normalized)
}

/// Resolves a validated relative path inside `root` and verifies containment
/// both lexically and after canonicalizing existing path components.
pub fn resolve_inside_root(root: &Path, relative: &Path) -> Result<PathBuf, OutputPlannerError> {
    let root = validate_download_root(root)?;
    if relative.as_os_str().is_empty() {
        return Err(invalid("path", "relative path must not be empty"));
    }
    if relative.is_absolute() {
        return Err(OutputPlannerError::PathOutsideRoot);
    }

    let mut parts: Vec<&str> = Vec::new();
    for component in relative.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => {
                return Err(OutputPlannerError::PathOutsideRoot);
            }
            Component::CurDir => continue,
            Component::ParentDir => return Err(OutputPlannerError::PathOutsideRoot),
            Component::Normal(part) => {
                let Some(part) = part.to_str() else {
                    return Err(invalid("path", "path component must be valid Unicode"));
                };
                validate_path_component(part)?;
                parts.push(part);
            }
        }
    }
    if parts.is_empty() {
        return Err(OutputPlannerError::PathOutsideRoot);
    }

    let mut candidate = root.clone();
    for part in &parts {
        candidate.push(part);
    }
    if candidate == root || !candidate.starts_with(&root) {
        return Err(OutputPlannerError::PathOutsideRoot);
    }

    let canonical_root = canonicalize_best_effort(&root)?;
    let canonical_candidate = canonicalize_best_effort(&candidate)?;
    if canonical_candidate == canonical_root || !canonical_candidate.starts_with(&canonical_root) {
        return Err(OutputPlannerError::PathOutsideRoot);
    }
    Ok(candidate)
}

/// Verifies that an absolute planned/engine-reported path stays strictly inside
/// `root`, rejecting `..`, other absolute roots, and symlink escapes.
pub fn verify_within_root(root: &Path, candidate: &Path) -> Result<PathBuf, OutputPlannerError> {
    let root = validate_download_root(root)?;
    if candidate.as_os_str().is_empty() {
        return Err(invalid("path", "path must not be empty"));
    }
    let Some(text) = candidate.to_str() else {
        return Err(invalid("path", "path must be valid Unicode"));
    };
    if text.chars().any(is_unsafe_control) {
        return Err(invalid("path", "path must not contain control characters"));
    }
    if !candidate.is_absolute() {
        return Err(OutputPlannerError::PathOutsideRoot);
    }

    let mut normalized = PathBuf::new();
    for component in candidate.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => return Err(OutputPlannerError::PathOutsideRoot),
            Component::Normal(part) => normalized.push(part),
        }
    }
    if normalized == root || !normalized.starts_with(&root) {
        return Err(OutputPlannerError::PathOutsideRoot);
    }
    let relative = normalized
        .strip_prefix(&root)
        .map_err(|_| OutputPlannerError::PathOutsideRoot)?;
    for component in relative.components() {
        match component {
            Component::Normal(part) => {
                let Some(part) = part.to_str() else {
                    return Err(invalid("path", "path component must be valid Unicode"));
                };
                validate_path_component(part)?;
            }
            _ => return Err(OutputPlannerError::PathOutsideRoot),
        }
    }

    let canonical_root = canonicalize_best_effort(&root)?;
    let canonical_candidate = canonicalize_best_effort(&normalized)?;
    if canonical_candidate == canonical_root || !canonical_candidate.starts_with(&canonical_root) {
        return Err(OutputPlannerError::PathOutsideRoot);
    }
    Ok(normalized)
}

/// Canonicalizes the longest existing prefix of `path` and rejoins the
/// remaining components lexically.
fn canonicalize_best_effort(path: &Path) -> Result<PathBuf, OutputPlannerError> {
    let mut cursor = path.to_path_buf();
    let mut tail: Vec<OsString> = Vec::new();
    loop {
        match fs::symlink_metadata(&cursor) {
            Ok(_) => {
                let canonical = fs::canonicalize(&cursor).map_err(map_io_error)?;
                let mut result = canonical;
                for part in tail.iter().rev() {
                    result.push(part);
                }
                return Ok(result);
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                let Some(name) = cursor.file_name().map(|name| name.to_os_string()) else {
                    return Ok(path.to_path_buf());
                };
                tail.push(name);
                if !cursor.pop() {
                    return Ok(path.to_path_buf());
                }
            }
            Err(error) => return Err(map_io_error(error)),
        }
    }
}

/// Result of resolving a conflict-free stem inside a destination directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UniqueStem {
    /// Conflict-free stem (base or base with ` (N)` suffix).
    pub stem: String,
    /// `1` for the base stem, `2+` for numbered alternates.
    pub conflict_number: u32,
}

fn entry_occupies_stem(entry_lower: &str, stem_lower: &str) -> bool {
    if entry_lower.ends_with(".part") {
        return false;
    }
    if entry_lower == stem_lower {
        return true;
    }
    entry_lower
        .strip_prefix(stem_lower)
        .is_some_and(|rest| rest.starts_with('.'))
}

/// Finds a conflict-free stem in `dest_dir` without creating or modifying
/// files.
///
/// Existing entries conflict when their lowercased name equals the stem or
/// starts with `<stem>.` (any extension, case-insensitive on all platforms).
/// `*.part` partial files are ignored so pause/resume keeps the same output
/// template.
pub fn resolve_unique_stem(
    dest_dir: &Path,
    base_stem: &str,
) -> Result<UniqueStem, OutputPlannerError> {
    validate_stem(base_stem)?;
    let existing = existing_entry_names(dest_dir)?;
    let lower_names: Vec<String> = existing.iter().map(|name| name.to_lowercase()).collect();

    for conflict_number in 1..=MAX_CONFLICT_NUMBER {
        let candidate = if conflict_number == 1 {
            base_stem.to_owned()
        } else {
            format!("{base_stem} ({conflict_number})")
        };
        if candidate.len() > MAX_FILE_STEM_BYTES {
            return Err(invalid("name", "file stem exceeds the maximum byte length"));
        }
        validate_path_component(&candidate)?;
        let candidate_lower = candidate.to_lowercase();
        let occupied = lower_names
            .iter()
            .any(|name| entry_occupies_stem(name, &candidate_lower));
        if !occupied {
            return Ok(UniqueStem {
                stem: candidate,
                conflict_number,
            });
        }
    }
    Err(OutputPlannerError::TooManyConflicts)
}

fn existing_entry_names(dest_dir: &Path) -> Result<Vec<String>, OutputPlannerError> {
    match fs::read_dir(dest_dir) {
        Ok(entries) => {
            let mut names = Vec::new();
            for entry in entries {
                let entry = entry.map_err(map_io_error)?;
                names.push(entry.file_name().to_string_lossy().into_owned());
            }
            Ok(names)
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(map_io_error(error)),
    }
}

/// Fully planned destination, file name, and path for a single video or
/// playlist entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedOutput {
    /// Destination directory (absolute, inside the download root).
    pub dest_dir: PathBuf,
    /// Conflict-free planned file name (using the preset's default extension).
    pub file_name: String,
    /// Verified absolute planned file path inside the download root.
    pub file_path: PathBuf,
    /// Conflict-free file stem (without extension).
    pub stem: String,
    /// `1` when the base stem is free, `2+` when an alternate was chosen.
    pub conflict_number: u32,
}

/// Plans a single-video output path under `download_root`.
///
/// Does not create directories or files; conflicts are checked against the
/// current directory contents.
pub fn plan_single_video(
    download_root: &Path,
    title: &str,
    video_id: &str,
    preset: FormatPreset,
) -> Result<PlannedOutput, OutputPlannerError> {
    let root = validate_download_root(download_root)?;
    let base_stem = single_video_file_stem(title, video_id)?;
    let unique = resolve_unique_stem(&root, &base_stem)?;
    let file_name = file_name_for_stem(&unique.stem, default_extension(preset))?;
    let file_path = resolve_inside_root(&root, Path::new(&file_name))?;
    Ok(PlannedOutput {
        dest_dir: root,
        file_name,
        file_path,
        stem: unique.stem,
        conflict_number: unique.conflict_number,
    })
}

/// Plans a playlist-entry output path under
/// `<download_root>/<playlist title> [<playlist_id>]/`.
///
/// Does not create directories or files. Indices are 1-based and keep their
/// original playlist numbering (gaps are allowed).
pub fn plan_playlist_entry(
    download_root: &Path,
    playlist_id: &str,
    playlist_title: &str,
    index: u32,
    title: &str,
    video_id: &str,
    preset: FormatPreset,
) -> Result<PlannedOutput, OutputPlannerError> {
    let root = validate_download_root(download_root)?;
    let folder = playlist_folder_name(playlist_title, playlist_id)?;
    let dest_dir = resolve_inside_root(&root, Path::new(&folder))?;
    let base_stem = playlist_entry_file_stem(index, title, video_id)?;
    let unique = resolve_unique_stem(&dest_dir, &base_stem)?;
    let file_name = file_name_for_stem(&unique.stem, default_extension(preset))?;
    let relative = Path::new(&folder).join(&file_name);
    let file_path = resolve_inside_root(&root, &relative)?;
    Ok(PlannedOutput {
        dest_dir,
        file_name,
        file_path,
        stem: unique.stem,
        conflict_number: unique.conflict_number,
    })
}

/// Safe T-302 output template plus the conflict information used to build it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedTemplate {
    /// Validated template for `yt-dlp -o` (uses only T-302 allowed placeholders
    /// and ASCII-safe literal conflict suffixes).
    pub output_template: String,
    /// Sanitized predicted stem used for conflict detection.
    pub predicted_stem: String,
    /// `1` for the default template, `2+` when a conflict suffix was added.
    pub conflict_number: u32,
}

/// Builds the T-302 output template for a conflict number.
///
/// `1` returns [`BASE_OUTPUT_TEMPLATE`]; `2+` returns
/// `%(title)s [%(id)s] (<N>).%(ext)s`.
pub fn output_template_for_conflict(conflict_number: u32) -> Result<String, OutputPlannerError> {
    if conflict_number == 0 || conflict_number > MAX_CONFLICT_NUMBER {
        return Err(invalid(
            "conflict",
            "conflict number must be between 1 and 9999",
        ));
    }
    let template = if conflict_number == 1 {
        BASE_OUTPUT_TEMPLATE.to_owned()
    } else {
        format!("%(title)s [%(id)s] ({conflict_number}).%(ext)s")
    };
    if template.chars().count() > MAX_OUTPUT_TEMPLATE_CHARS {
        return Err(invalid(
            "template",
            "output template exceeds the maximum length",
        ));
    }
    Ok(template)
}

/// Plans the core-supplied T-302 output template for a single video,
/// appending a numeric conflict suffix when the predicted file stem is already
/// occupied in `dest_dir`.
///
/// The title stays a `%(title)s` placeholder so arbitrary Unicode/emoji titles
/// remain valid under the strict T-302 literal allowlist; the manager relies on
/// the T-302 final-path verification for containment and on yt-dlp's own
/// filename sanitization for the rendered title.
pub fn plan_output_template(
    dest_dir: &Path,
    title: &str,
    video_id: &str,
) -> Result<PlannedTemplate, OutputPlannerError> {
    let root = validate_download_root(dest_dir)?;
    let base_stem = single_video_file_stem(title, video_id)?;
    let unique = resolve_unique_stem(&root, &base_stem)?;
    let output_template = output_template_for_conflict(unique.conflict_number)?;
    Ok(PlannedTemplate {
        output_template,
        predicted_stem: unique.stem,
        conflict_number: unique.conflict_number,
    })
}

/// Why a video is considered a duplicate download.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DuplicateReason {
    /// A queued, running, or paused job already exists for the video.
    ActiveDownload,
    /// A completed download job exists and its final file is still present.
    CompletedDownload,
    /// An available library record exists and its file is still present.
    LibraryItem,
}

impl DuplicateReason {
    /// Stable snake_case key for logs and safe details.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ActiveDownload => "active_download",
            Self::CompletedDownload => "completed_download",
            Self::LibraryItem => "library_item",
        }
    }

    /// Static user-safe detail fragment (no paths or user input).
    pub const fn detail(self) -> &'static str {
        match self {
            Self::ActiveDownload => "already has an active download",
            Self::CompletedDownload => "already downloaded",
            Self::LibraryItem => "already in library",
        }
    }

    /// Stable shared error code.
    pub const fn error_code(self) -> ErrorCode {
        ErrorCode::DuplicateDownload
    }
}

impl std::fmt::Display for DuplicateReason {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Result of duplicate detection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DuplicateCheck {
    /// No active/completed record with an existing file blocks a new download.
    Allowed,
    /// The video is a duplicate for the recorded reason.
    Blocked(DuplicateReason),
}

impl DuplicateCheck {
    /// Returns `true` when the video is blocked.
    pub const fn is_blocked(self) -> bool {
        matches!(self, Self::Blocked(_))
    }

    /// Returns the blocking reason, if any.
    pub const fn reason(self) -> Option<DuplicateReason> {
        match self {
            Self::Allowed => None,
            Self::Blocked(reason) => Some(reason),
        }
    }

    /// Converts into a `Result` carrying the blocking reason.
    pub const fn into_result(self) -> Result<(), DuplicateReason> {
        match self {
            Self::Allowed => Ok(()),
            Self::Blocked(reason) => Err(reason),
        }
    }
}

/// Pure duplicate check over jobs and library records.
///
/// Rules:
/// - Any queued, running, or paused job for the video blocks a new job
///   (`ActiveDownload`), regardless of files.
/// - Failed and canceled jobs do not block.
/// - Completed jobs block only when their recorded `file_path` still exists.
/// - Available library items block only when their recorded `file_path` still
///   exists; `missing` records do not block.
/// - Priority: active job, then available library item, then completed job.
pub fn check_duplicate_with<F>(
    video_id: &str,
    downloads: &[DownloadJob],
    library_items: &[LibraryItem],
    file_exists: F,
) -> DuplicateCheck
where
    F: Fn(&str) -> bool,
{
    let mut completed_with_file = false;
    for job in downloads.iter().filter(|job| job.video_id == video_id) {
        match job.status {
            DownloadStatus::Queued | DownloadStatus::Running | DownloadStatus::Paused => {
                return DuplicateCheck::Blocked(DuplicateReason::ActiveDownload);
            }
            DownloadStatus::Completed => {
                if job
                    .file_path
                    .as_deref()
                    .is_some_and(|path| !path.is_empty() && file_exists(path))
                {
                    completed_with_file = true;
                }
            }
            DownloadStatus::Failed | DownloadStatus::Canceled => {}
        }
    }

    for item in library_items
        .iter()
        .filter(|item| item.video_id == video_id)
    {
        if item.status == LibraryItemStatus::Available
            && !item.file_path.is_empty()
            && file_exists(&item.file_path)
        {
            return DuplicateCheck::Blocked(DuplicateReason::LibraryItem);
        }
    }

    if completed_with_file {
        return DuplicateCheck::Blocked(DuplicateReason::CompletedDownload);
    }
    DuplicateCheck::Allowed
}

/// Repository-backed duplicate check used by job creation.
///
/// Reads persisted jobs and library items and treats a path as existing only
/// when it currently resolves to a regular file.
pub async fn check_duplicate_in_repositories<D, L>(
    downloads: &D,
    library: &L,
    video_id: &str,
) -> Result<DuplicateCheck, DatabaseError>
where
    D: DownloadsRepository,
    L: LibraryRepository,
{
    let jobs = downloads.list().await?;
    let items = library.list().await?;
    Ok(check_duplicate_with(video_id, &jobs, &items, |path| {
        fs::metadata(path)
            .map(|metadata| metadata.is_file())
            .unwrap_or(false)
    }))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use fetchly_shared::{DownloadJob, LibraryItem, LibraryItemStatus};

    use super::*;
    use crate::adapters::download_engine::{DownloadRequest, download_args};

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let unique = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "fetchly-t304-unit-{}-{label}-{unique}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp test directory");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    const VIDEO_ID: &str = "dQw4w9WgXcQ";

    #[test]
    fn sanitizes_forbidden_control_bidi_and_edge_characters() {
        assert_eq!(
            sanitize_file_component("A<B>C:D\"E/F\\G|H?I*J", "fallback"),
            "A_B_C_D_E_F_G_H_I_J"
        );
        assert_eq!(
            sanitize_file_component("  ...hidden  ", "fallback"),
            "hidden"
        );
        assert_eq!(sanitize_file_component("---dash", "fallback"), "dash");
        assert_eq!(
            sanitize_file_component("trailing. . .", "fallback"),
            "trailing"
        );
        assert_eq!(
            sanitize_file_component("a   b\tc\nd", "fallback"),
            "a b c d"
        );
        assert_eq!(
            sanitize_file_component("safe\u{202E}text\u{2066}", "fallback"),
            "safetext"
        );
        assert_eq!(
            sanitize_file_component("100% real", "fallback"),
            "100% real"
        );
        assert_eq!(sanitize_file_component("A//B::C", "fallback"), "A_B_C");
    }

    #[test]
    fn sanitized_components_are_never_empty_and_use_the_fallback() {
        assert_eq!(sanitize_file_component("...", "dQw4w9WgXcQ"), "dQw4w9WgXcQ");
        assert_eq!(
            sanitize_file_component("", "fallback name"),
            "fallback name"
        );
        assert_eq!(
            sanitize_file_component(" \u{0000}\u{0001} ", "---"),
            "video"
        );
        assert_eq!(
            sanitize_file_component("...", "..."),
            DEFAULT_FALLBACK_COMPONENT
        );
        let sanitized = sanitize_file_component(&"a".repeat(500), "fallback");
        assert!(sanitized.len() <= MAX_TITLE_COMPONENT_BYTES);
        assert!(!sanitized.is_empty());
    }

    #[test]
    fn escapes_windows_reserved_device_names_case_extensions_and_edges() {
        let reserved = [
            ("CON", "_CON"),
            ("con", "_con"),
            ("Prn", "_Prn"),
            ("AUX", "_AUX"),
            ("NUL", "_NUL"),
            ("COM1", "_COM1"),
            ("com9", "_com9"),
            ("LPT1", "_LPT1"),
            ("lpt9", "_lpt9"),
            ("CON.txt", "_CON.txt"),
            ("con.mp4", "_con.mp4"),
            ("NUL.tar.gz", "_NUL.tar.gz"),
            ("COM1 .txt", "_COM1 .txt"),
            ("CON... ", "_CON"),
            (" aux ", "_aux"),
            ("CONIN$", "_CONIN$"),
            ("CONOUT$.log", "_CONOUT$.log"),
        ];
        for (raw, expected) in reserved {
            assert_eq!(
                sanitize_file_component(raw, "fallback"),
                expected,
                "raw reserved name {raw:?}"
            );
        }
        for allowed in ["CONSOLE", "COM0", "LPT10", "CON [dQw4w9WgXcQ]", "auxiliary"] {
            assert_eq!(sanitize_file_component(allowed, "fallback"), allowed);
            assert!(!is_reserved_device_name(allowed), "{allowed} is allowed");
        }
        assert!(is_reserved_device_name("CON.txt"));
        assert!(is_reserved_device_name("com1."));
        assert!(!is_reserved_device_name("CON_"));
        assert!(validate_path_component("CON").is_err());
    }

    #[test]
    fn preserves_arabic_unicode_letters_and_emoji() {
        assert_eq!(
            sanitize_file_component("خط عربي (1960) 🎬", "fallback"),
            "خط عربي (1960) 🎬"
        );
        assert_eq!(
            sanitize_file_component("مرحبا/عالم: اختبار؟", "fallback"),
            "مرحبا_عالم_ اختبار؟"
        );
        assert_eq!(sanitize_file_component("العنوان", "fallback"), "العنوان");
        assert_eq!(
            sanitize_file_component("日本語の動画", "fallback"),
            "日本語の動画"
        );
    }

    #[test]
    fn truncates_by_utf8_bytes_with_deterministic_hash_suffix() {
        assert_eq!(stable_hash_hex("hello"), stable_hash_hex("hello"));
        assert_eq!(stable_hash_hex("hello").len(), 8);
        assert!(
            stable_hash_hex("hello")
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        );
        assert_ne!(stable_hash_hex("hello"), stable_hash_hex("hellO"));
        assert_eq!(stable_hash_hex("hello"), "4f9f2cab");

        let exact = "a".repeat(MAX_TITLE_COMPONENT_BYTES);
        assert_eq!(sanitize_file_component(&exact, "fallback"), exact);

        let long_ascii = "a".repeat(500);
        let first = sanitize_file_component(&long_ascii, "fallback");
        let second = sanitize_file_component(&long_ascii, "fallback");
        assert_eq!(first, second, "hash suffix must be deterministic");
        assert!(first.len() <= MAX_TITLE_COMPONENT_BYTES);
        assert!(first.len() > MAX_TITLE_COMPONENT_BYTES - 20);
        assert!(first.ends_with(&format!("_{}", stable_hash_hex(&long_ascii))));
        assert!(first.starts_with("aaaa"));

        let arabic = "ع".repeat(200);
        let truncated_arabic = sanitize_file_component(&arabic, "fallback");
        assert!(truncated_arabic.len() <= MAX_TITLE_COMPONENT_BYTES);
        assert!(truncated_arabic.starts_with("ععع"));
        assert!(truncated_arabic.ends_with(&format!("_{}", stable_hash_hex(&arabic))));
        assert!(truncated_arabic.chars().count() > 5);

        let emoji = "🎬".repeat(100);
        let truncated_emoji = sanitize_file_component(&emoji, "fallback");
        assert!(truncated_emoji.len() <= MAX_TITLE_COMPONENT_BYTES);
        assert!(truncated_emoji.starts_with("🎬"));
        assert!(truncated_emoji.ends_with(&format!("_{}", stable_hash_hex(&emoji))));

        let other = format!("{long_ascii}b");
        assert_ne!(
            sanitize_file_component(&other, "fallback"),
            first,
            "different long titles must get different hashes"
        );

        assert_eq!(truncate_with_hash("short", 120), "short");
        assert!(truncate_with_hash("abcdef", 5).len() <= 5);
    }

    #[test]
    fn builds_single_video_and_playlist_names_with_sanitization() {
        assert_eq!(
            single_video_file_stem("Me at the zoo", VIDEO_ID).unwrap(),
            "Me at the zoo [dQw4w9WgXcQ]"
        );
        assert_eq!(
            single_video_file_stem("", VIDEO_ID).unwrap(),
            "dQw4w9WgXcQ [dQw4w9WgXcQ]"
        );
        assert_eq!(
            single_video_file_stem("A/B: Test?", VIDEO_ID).unwrap(),
            "A_B_ Test_ [dQw4w9WgXcQ]"
        );
        assert_eq!(
            single_video_file_name("عنوان عربي", VIDEO_ID, FormatPreset::P720).unwrap(),
            "عنوان عربي [dQw4w9WgXcQ].mp4"
        );
        assert_eq!(
            single_video_file_name("عنوان عربي", VIDEO_ID, FormatPreset::AudioM4a).unwrap(),
            "عنوان عربي [dQw4w9WgXcQ].m4a"
        );
        assert_eq!(
            single_video_file_stem("short", "bad").unwrap_err(),
            OutputPlannerError::InvalidVideoId
        );

        assert_eq!(
            playlist_entry_file_stem(1, "Me at the zoo", VIDEO_ID).unwrap(),
            "001 - Me at the zoo [dQw4w9WgXcQ]"
        );
        assert_eq!(
            playlist_entry_file_stem(7, "A/B: Test?", "B-yqjttO1_Q").unwrap(),
            "007 - A_B_ Test_ [B-yqjttO1_Q]"
        );
        assert_eq!(
            playlist_entry_file_stem(1000, "Episode", "ygp-OQY8ruM").unwrap(),
            "1000 - Episode [ygp-OQY8ruM]"
        );
        assert_eq!(
            playlist_entry_file_stem(0, "Episode", VIDEO_ID).unwrap_err(),
            OutputPlannerError::InvalidPlaylistIndex
        );
        assert_eq!(
            playlist_entry_file_name(3, "حلقة", "Xf7gMgah3W0", FormatPreset::P360).unwrap(),
            "003 - حلقة [Xf7gMgah3W0].mp4"
        );

        assert_eq!(
            playlist_folder_name("Public Domain: Shorts", "PLfetchlyTestSmall01").unwrap(),
            "Public Domain_ Shorts [PLfetchlyTestSmall01]"
        );
        assert_eq!(
            playlist_folder_name("", "PLfetchlyTestSmall01").unwrap(),
            "PLfetchlyTestSmall01 [PLfetchlyTestSmall01]"
        );
        assert_eq!(
            playlist_folder_name("Playlist", "short").unwrap_err(),
            OutputPlannerError::InvalidPlaylistId
        );
        assert_eq!(
            playlist_folder_name("Playlist", "PL with spaces").unwrap_err(),
            OutputPlannerError::InvalidPlaylistId
        );

        assert!(file_name_for_stem("stem", "../mp4").is_err());
        assert!(file_name_for_stem("stem", "mp4/evil").is_err());
        assert_eq!(default_extension(FormatPreset::AudioM4a), "m4a");
        assert_eq!(default_extension(FormatPreset::Best), "mp4");
    }

    #[test]
    fn resolves_conflicts_without_overwriting_and_ignores_partial_files() {
        let temp = TempDir::new("conflicts");
        let root = temp.path().join("root");
        fs::create_dir_all(&root).expect("create root");

        let first = plan_single_video(&root, "Me at the zoo", VIDEO_ID, FormatPreset::P720)
            .expect("base plan");
        assert_eq!(first.conflict_number, 1);
        assert_eq!(first.file_name, "Me at the zoo [dQw4w9WgXcQ].mp4");
        assert_eq!(first.file_path, root.join(&first.file_name));

        // A partial file from a paused job must not cause a rename so resume
        // keeps the same template.
        fs::write(root.join("Me at the zoo [dQw4w9WgXcQ].mp4.part"), b"part").expect("write part");
        let resumed = plan_single_video(&root, "Me at the zoo", VIDEO_ID, FormatPreset::P720)
            .expect("part ignored");
        assert_eq!(resumed.conflict_number, 1);
        assert_eq!(resumed.file_name, "Me at the zoo [dQw4w9WgXcQ].mp4");

        // Existing final file (case-insensitive, any extension) forces (2).
        fs::write(root.join("ME AT THE ZOO [dQw4w9WgXcQ].mp4"), b"user").expect("write user file");
        let second = plan_single_video(&root, "Me at the zoo", VIDEO_ID, FormatPreset::P720)
            .expect("alternate plan");
        assert_eq!(second.conflict_number, 2);
        assert_eq!(second.file_name, "Me at the zoo [dQw4w9WgXcQ] (2).mp4");

        fs::create_dir(root.join("Me at the zoo [dQw4w9WgXcQ] (2).mkv"))
            .expect("create occupied alternate");
        let third = plan_single_video(&root, "Me at the zoo", VIDEO_ID, FormatPreset::P720)
            .expect("third plan");
        assert_eq!(third.conflict_number, 3);
        assert_eq!(third.file_name, "Me at the zoo [dQw4w9WgXcQ] (3).mp4");

        // An unrelated file or directory with a shared prefix is not a conflict.
        fs::write(root.join("Me at the zoo [dQw4w9WgXcQ] extra.txt"), b"x").expect("write");
        let unusual = plan_single_video(&root, "Other", VIDEO_ID, FormatPreset::AudioM4a)
            .expect("other stem");
        assert_eq!(unusual.conflict_number, 1);
        assert_eq!(unusual.file_name, "Other [dQw4w9WgXcQ].m4a");

        // A directory occupying the stem also conflicts.
        fs::create_dir(root.join("Dir [dQw4w9WgXcQ].mp4")).expect("create dir");
        let dir_conflict = plan_single_video(&root, "Dir", VIDEO_ID, FormatPreset::P720)
            .expect("dir conflict plan");
        assert_eq!(dir_conflict.conflict_number, 2);
    }

    #[test]
    fn plans_output_templates_with_safe_conflict_suffixes() {
        let temp = TempDir::new("templates");
        let root = temp.path().join("root");
        fs::create_dir_all(&root).expect("create root");

        let base = plan_output_template(&root, "Me at the zoo", VIDEO_ID).expect("base template");
        assert_eq!(base.output_template, BASE_OUTPUT_TEMPLATE);
        assert_eq!(base.output_template, "%(title)s [%(id)s].%(ext)s");
        assert_eq!(base.conflict_number, 1);
        assert_eq!(base.predicted_stem, "Me at the zoo [dQw4w9WgXcQ]");

        fs::write(root.join("Me at the zoo [dQw4w9WgXcQ].mp4"), b"user").expect("write user file");
        let alternate =
            plan_output_template(&root, "Me at the zoo", VIDEO_ID).expect("alternate template");
        assert_eq!(alternate.conflict_number, 2);
        assert_eq!(alternate.output_template, "%(title)s [%(id)s] (2).%(ext)s");
        assert_eq!(alternate.predicted_stem, "Me at the zoo [dQw4w9WgXcQ] (2)");

        // Both templates pass the T-302 request/template validation.
        for template in [&base.output_template, &alternate.output_template] {
            let request = DownloadRequest::new(VIDEO_ID, FormatPreset::AudioM4a, &root)
                .with_output_template(template);
            assert!(download_args(&request).is_ok(), "template {template}");
        }
        assert!(output_template_for_conflict(0).is_err());
        assert!(output_template_for_conflict(MAX_CONFLICT_NUMBER + 1).is_err());
        assert_eq!(
            output_template_for_conflict(3).unwrap(),
            "%(title)s [%(id)s] (3).%(ext)s"
        );
    }

    #[test]
    fn path_guard_rejects_traversal_absolute_dash_and_bad_components() {
        let temp = TempDir::new("guard");
        let root = temp.path().join("root");
        fs::create_dir_all(&root).expect("create root");

        let ok = resolve_inside_root(&root, Path::new("Title [dQw4w9WgXcQ].mp4"))
            .expect("safe relative path");
        assert!(ok.starts_with(&root));
        assert_eq!(ok, root.join("Title [dQw4w9WgXcQ].mp4"));

        let safe_children = resolve_inside_root(&root, Path::new("Folder/File.mp4")).unwrap();
        assert_eq!(safe_children, root.join("Folder").join("File.mp4"));

        let outside_path = temp.path().join("outside.mp4");
        let traversal_cases: [&Path; 5] = [
            Path::new("../evil.mp4"),
            Path::new("folder/../../evil.mp4"),
            Path::new("folder/../file.mp4"),
            outside_path.as_path(),
            Path::new("/etc/passwd"),
        ];
        for traversal in traversal_cases {
            assert_eq!(
                resolve_inside_root(&root, traversal).unwrap_err(),
                OutputPlannerError::PathOutsideRoot,
                "traversal {traversal:?}"
            );
        }

        let invalid_inputs = [
            Path::new("-oops.mp4"),
            Path::new(".hidden.mp4"),
            Path::new("CON"),
            Path::new("bad:name.mp4"),
            Path::new("bad*name.mp4"),
            Path::new("trailing. "),
            Path::new(" leading.mp4"),
            Path::new("tab\tname.mp4"),
            Path::new(""),
        ];
        for relative in invalid_inputs {
            match resolve_inside_root(&root, relative) {
                Err(
                    OutputPlannerError::InvalidInput { .. } | OutputPlannerError::PathOutsideRoot,
                ) => {}
                other => panic!("expected rejection for {relative:?}, got {other:?}"),
            }
        }
        assert!(matches!(
            resolve_inside_root(&root, Path::new("-oops.mp4")),
            Err(OutputPlannerError::InvalidInput { field: "path", .. })
        ));

        // Invalid roots are rejected.
        assert!(matches!(
            validate_download_root(Path::new("relative/root")),
            Err(OutputPlannerError::InvalidInput { field: "root", .. })
        ));
        assert!(matches!(
            validate_download_root(Path::new("/")),
            Err(OutputPlannerError::InvalidInput { field: "root", .. })
        ));
        let dotted_root = temp.path().join("root").join("..").join("other");
        assert_eq!(
            validate_download_root(&dotted_root).unwrap_err(),
            OutputPlannerError::PathOutsideRoot
        );
        let trailing_space_root = temp.path().join("root ");
        assert!(matches!(
            validate_download_root(&trailing_space_root),
            Err(OutputPlannerError::InvalidInput { field: "root", .. })
        ));

        // Nonexistent roots are allowed (created lazily) and stay absolute.
        let pending = temp.path().join("not-created").join("root");
        let planned = resolve_inside_root(&pending, Path::new("file.mp4")).unwrap();
        assert_eq!(planned, pending.join("file.mp4"));
        assert!(!pending.exists(), "planning never creates directories");
    }

    #[cfg(unix)]
    #[test]
    fn path_guard_rejects_symlink_escapes() {
        use std::os::unix::fs::symlink;

        let temp = TempDir::new("symlink");
        let root = temp.path().join("root");
        let outside = temp.path().join("outside");
        fs::create_dir_all(&root).expect("create root");
        fs::create_dir_all(&outside).expect("create outside");
        fs::write(outside.join("secret.mp4"), b"outside").expect("write outside");

        let dir_link = root.join("link-dir");
        symlink(&outside, &dir_link).expect("create dir symlink");
        assert_eq!(
            resolve_inside_root(&root, Path::new("link-dir/secret.mp4")).unwrap_err(),
            OutputPlannerError::PathOutsideRoot
        );

        let file_link = root.join("link.mp4");
        symlink(outside.join("secret.mp4"), &file_link).expect("create file symlink");
        assert_eq!(
            resolve_inside_root(&root, Path::new("link.mp4")).unwrap_err(),
            OutputPlannerError::PathOutsideRoot
        );
        assert_eq!(
            verify_within_root(&root, &file_link).unwrap_err(),
            OutputPlannerError::PathOutsideRoot
        );

        let inside_target = root.join("real.mp4");
        fs::write(&inside_target, b"inside").expect("write inside");
        let inside_link = root.join("inside-link.mp4");
        symlink(&inside_target, &inside_link).expect("create inside symlink");
        assert!(resolve_inside_root(&root, Path::new("inside-link.mp4")).is_ok());
    }

    #[test]
    fn verify_within_root_checks_relative_containment_and_rejects_escape() {
        let temp = TempDir::new("verify");
        let root = temp.path().join("root");
        fs::create_dir_all(&root).expect("create root");
        let inside = root.join("nested").join("file.mp4");
        assert_eq!(verify_within_root(&root, &inside).unwrap(), inside);
        assert_eq!(
            verify_within_root(&root, &root).unwrap_err(),
            OutputPlannerError::PathOutsideRoot
        );
        assert_eq!(
            verify_within_root(&root, &temp.path().join("outside.mp4")).unwrap_err(),
            OutputPlannerError::PathOutsideRoot
        );
        assert_eq!(
            verify_within_root(&root, Path::new("relative/file.mp4")).unwrap_err(),
            OutputPlannerError::PathOutsideRoot
        );
        assert_eq!(
            verify_within_root(&root, &root.join("nested").join("..").join("file.mp4"))
                .unwrap_err(),
            OutputPlannerError::PathOutsideRoot
        );
        assert!(matches!(
            verify_within_root(&root, &root.join(".hidden.mp4")),
            Err(OutputPlannerError::InvalidInput { field: "path", .. })
        ));
    }

    #[test]
    fn plans_single_and_playlist_outputs_inside_root_without_touching_filesystem() {
        let temp = TempDir::new("plans");
        let root = temp.path().join("downloads");

        let single = plan_single_video(&root, "خط عربي: جزء/1", VIDEO_ID, FormatPreset::P720)
            .expect("single plan");
        assert_eq!(single.dest_dir, root);
        assert_eq!(single.conflict_number, 1);
        assert_eq!(single.file_name, "خط عربي_ جزء_1 [dQw4w9WgXcQ].mp4");
        assert_eq!(single.file_path, root.join(&single.file_name));
        assert!(single.file_path.starts_with(&root));
        assert!(!root.exists(), "planner must not create the root");

        let playlist = plan_playlist_entry(
            &root,
            "PLfetchlyTestSmall01",
            "قائمة التشغيل",
            3,
            "حلقة ٣",
            "B-yqjttO1_Q",
            FormatPreset::AudioM4a,
        )
        .expect("playlist plan");
        assert_eq!(
            playlist.dest_dir,
            root.join("قائمة التشغيل [PLfetchlyTestSmall01]")
        );
        assert_eq!(playlist.file_name, "003 - حلقة ٣ [B-yqjttO1_Q].m4a");
        assert_eq!(
            playlist.file_path,
            playlist.dest_dir.join(&playlist.file_name)
        );
        assert!(playlist.file_path.starts_with(&root));
        assert!(!root.exists(), "planner must not create folders");

        // Hostile titles still produce a single safe component inside root.
        let long_title = "long ".repeat(100);
        for hostile in [
            "../../etc/passwd",
            "/absolute/path",
            "..\\..\\windows\\system32",
            "CON",
            long_title.as_str(),
        ] {
            let planned =
                plan_single_video(&root, hostile, VIDEO_ID, FormatPreset::P360).expect("plan");
            assert!(planned.file_path.starts_with(&root));
            let relative = planned.file_path.strip_prefix(&root).unwrap();
            assert_eq!(relative.components().count(), 1);
            assert_eq!(
                relative.components().next(),
                Some(Component::Normal(relative.as_os_str()))
            );
            assert!(!planned.file_name.contains('/'));
            assert!(!planned.file_name.contains('\\'));
            assert!(planned.file_name.len() <= MAX_FILE_NAME_BYTES);
        }

        let hostile_playlist = plan_playlist_entry(
            &root,
            "PLfetchlyTestSmall01",
            "../../outside",
            1,
            "..//..",
            VIDEO_ID,
            FormatPreset::P720,
        )
        .expect("hostile playlist plan");
        assert!(hostile_playlist.file_path.starts_with(&root));
        assert_eq!(
            hostile_playlist
                .file_path
                .strip_prefix(&root)
                .unwrap()
                .components()
                .count(),
            2
        );
    }

    #[test]
    fn playlist_planning_detects_conflicts_inside_its_folder() {
        let temp = TempDir::new("playlist-conflicts");
        let root = temp.path().join("root");
        let folder = root.join("My List [PLfetchlyTestSmall01]");
        fs::create_dir_all(&folder).expect("create playlist folder");
        fs::write(
            folder.join("001 - Me at the zoo [dQw4w9WgXcQ].mp4"),
            b"existing",
        )
        .expect("write existing playlist entry");

        let planned = plan_playlist_entry(
            &root,
            "PLfetchlyTestSmall01",
            "My List",
            1,
            "Me at the zoo",
            VIDEO_ID,
            FormatPreset::P720,
        )
        .expect("playlist alternate");
        assert_eq!(planned.conflict_number, 2);
        assert_eq!(
            planned.file_name,
            "001 - Me at the zoo [dQw4w9WgXcQ] (2).mp4"
        );
        assert!(planned.file_path.starts_with(&root));
    }

    fn job(video_id: &str, status: DownloadStatus, file_path: Option<&str>) -> DownloadJob {
        DownloadJob {
            id: "job-1".into(),
            video_id: video_id.into(),
            playlist_id: None,
            playlist_index: None,
            title: "Example".into(),
            channel: None,
            duration_seconds: None,
            preset: FormatPreset::P720,
            status,
            progress: None,
            downloaded_bytes: None,
            total_bytes: None,
            speed_bps: None,
            eta_seconds: None,
            dest_dir: Some("/downloads".into()),
            file_path: file_path.map(str::to_owned),
            error_code: None,
            error_message: None,
            retry_count: 0,
            created_at: "2026-12-21T00:00:00.000Z".into(),
            started_at: None,
            finished_at: None,
        }
    }

    fn library_item(video_id: &str, status: LibraryItemStatus, file_path: &str) -> LibraryItem {
        LibraryItem {
            id: "lib-1".into(),
            download_id: None,
            video_id: video_id.into(),
            playlist_id: None,
            playlist_title: None,
            playlist_index: None,
            title: "Example".into(),
            channel: None,
            duration_seconds: None,
            file_path: file_path.into(),
            file_size_bytes: 10,
            status,
            quality: Some("720p".into()),
            format: Some("mp4".into()),
            downloaded_at: "2026-12-21T00:00:00.000Z".into(),
        }
    }

    #[test]
    fn duplicate_check_blocks_active_completed_and_library_while_allowing_missing_files() {
        let exists = |path: &str| path == "/downloads/existing.mp4";

        for status in [
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Paused,
        ] {
            let jobs = [job(VIDEO_ID, status, None)];
            assert_eq!(
                check_duplicate_with(VIDEO_ID, &jobs, &[], exists),
                DuplicateCheck::Blocked(DuplicateReason::ActiveDownload),
                "active status {status:?}"
            );
        }
        for status in [DownloadStatus::Failed, DownloadStatus::Canceled] {
            let jobs = [job(VIDEO_ID, status, Some("/downloads/existing.mp4"))];
            assert_eq!(
                check_duplicate_with(VIDEO_ID, &jobs, &[], exists),
                DuplicateCheck::Allowed
            );
        }

        let completed_existing = [job(
            VIDEO_ID,
            DownloadStatus::Completed,
            Some("/downloads/existing.mp4"),
        )];
        assert_eq!(
            check_duplicate_with(VIDEO_ID, &completed_existing, &[], exists),
            DuplicateCheck::Blocked(DuplicateReason::CompletedDownload)
        );
        let completed_missing = [job(
            VIDEO_ID,
            DownloadStatus::Completed,
            Some("/downloads/missing.mp4"),
        )];
        assert_eq!(
            check_duplicate_with(VIDEO_ID, &completed_missing, &[], exists),
            DuplicateCheck::Allowed,
            "completed job with a missing file allows re-download"
        );
        let completed_no_path = [job(VIDEO_ID, DownloadStatus::Completed, None)];
        assert_eq!(
            check_duplicate_with(VIDEO_ID, &completed_no_path, &[], exists),
            DuplicateCheck::Allowed
        );

        let available_existing = [library_item(
            VIDEO_ID,
            LibraryItemStatus::Available,
            "/downloads/existing.mp4",
        )];
        assert_eq!(
            check_duplicate_with(VIDEO_ID, &[], &available_existing, exists),
            DuplicateCheck::Blocked(DuplicateReason::LibraryItem)
        );
        let available_missing = [library_item(
            VIDEO_ID,
            LibraryItemStatus::Available,
            "/downloads/missing.mp4",
        )];
        assert_eq!(
            check_duplicate_with(VIDEO_ID, &[], &available_missing, exists),
            DuplicateCheck::Allowed
        );
        let missing_status = [library_item(
            VIDEO_ID,
            LibraryItemStatus::Missing,
            "/downloads/existing.mp4",
        )];
        assert_eq!(
            check_duplicate_with(VIDEO_ID, &[], &missing_status, exists),
            DuplicateCheck::Allowed
        );

        // Unrelated videos and priority ordering.
        let unrelated = [job(
            "BBBBBBBBBBB",
            DownloadStatus::Running,
            Some("/downloads/existing.mp4"),
        )];
        assert_eq!(
            check_duplicate_with(VIDEO_ID, &unrelated, &[], exists),
            DuplicateCheck::Allowed
        );
        let active_and_library = [
            job(VIDEO_ID, DownloadStatus::Running, None),
            job(
                VIDEO_ID,
                DownloadStatus::Completed,
                Some("/downloads/existing.mp4"),
            ),
        ];
        let library = [library_item(
            VIDEO_ID,
            LibraryItemStatus::Available,
            "/downloads/existing.mp4",
        )];
        assert_eq!(
            check_duplicate_with(VIDEO_ID, &active_and_library, &library, exists),
            DuplicateCheck::Blocked(DuplicateReason::ActiveDownload)
        );
        let completed_and_library = [job(
            VIDEO_ID,
            DownloadStatus::Completed,
            Some("/downloads/existing.mp4"),
        )];
        assert_eq!(
            check_duplicate_with(VIDEO_ID, &completed_and_library, &library, exists),
            DuplicateCheck::Blocked(DuplicateReason::LibraryItem)
        );

        assert!(DuplicateCheck::Allowed.into_result().is_ok());
        assert_eq!(
            DuplicateCheck::Blocked(DuplicateReason::ActiveDownload).into_result(),
            Err(DuplicateReason::ActiveDownload)
        );
        assert!(!DuplicateCheck::Allowed.is_blocked());
        assert_eq!(DuplicateReason::ActiveDownload.as_str(), "active_download");
        assert_eq!(
            DuplicateReason::CompletedDownload.error_code(),
            ErrorCode::DuplicateDownload
        );
        assert!(DuplicateReason::LibraryItem.detail().contains("library"));
        assert_eq!(
            OutputPlannerError::DuplicateDownload(DuplicateReason::ActiveDownload).to_string(),
            "duplicate download: active_download"
        );
        assert!(
            OutputPlannerError::PathOutsideRoot
                .to_string()
                .contains("root")
        );
    }
}
