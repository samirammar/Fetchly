//! Isolated `yt-dlp` download adapter (T-302).
//!
//! The adapter builds a fixed, shell-free `yt-dlp` argument array for a
//! validated [`DownloadRequest`], runs the engine through the T-301 streaming
//! process runner, parses numeric progress/stage/filepath lines, forwards
//! parsed events to an optional observer, and verifies the final file path is
//! inside the job's destination directory before returning it.
//!
//! # Safety contract
//!
//! - No shell is involved: arguments are always passed as an explicit array.
//! - `--ignore-config`, `--newline`, `--progress`, the numeric
//!   `--progress-template`, `--print after_move:filepath`, `--no-playlist`,
//!   `--continue`, `-f`, `-P`, `-o`, and a trailing `--` are always present;
//!   `--merge-output-format mp4` and `--ffmpeg-location` are present for video
//!   presets (all video presets require FFmpeg for merging).
//! - The URL is rebuilt from a validated 11-character video ID through the
//!   T-201 canonical builder (`https://www.youtube.com/watch?v=<id>`) and is
//!   placed after `--`.
//! - The quality preset is a closed [`FormatPreset`] enum mapped to fixed
//!   selectors in [`crate::domain::quality`] (H.264/AAC MP4 preference with
//!   height cap and lower-height/other-codec fallback). No user-controlled or
//!   arbitrary engine options are accepted.
//! - The destination directory is core-supplied, absolute, non-root, valid
//!   Unicode, and free of control characters; it is normalized lexically.
//! - The output template is core-supplied (never from the UI), validated as a
//!   single relative filename template using only `%(title)s`, `%(id)s`, and
//!   `%(ext)s` with safe literal characters, and always includes `%(ext)s`.
//! - Raw stderr never leaves this module: failures are classified into stable
//!   [`ErrorCode`] values.
//!
//! # Progress and stage parsing
//!
//! Numeric progress lines use the stable ASCII template:
//! `downloaded=<bytes> total=<bytes> total_est=<bytes> speed=<bytes/s> eta=<seconds>`
//! with `NA` for unavailable values. Malformed or missing values become `None`
//! and an indeterminate fraction; the fraction is computed against `total`
//! (falling back to `total_est`) and clamped to `0.0..=1.0`. Progress resets
//! between separate stream-download phases; phase aggregation belongs to
//! T-303.
//!
//! Post-processing stages are detected from stable bracketed engine tags
//! (`[Merger]`/`[ffmpeg]` -> muxing; `[ExtractAudio]`, `[VideoConvertor]`,
//! `[VideoRemuxer]`, and other post-processor tags -> processing), never from
//! localized human text. The final path comes from the `filepath=` prefix (as
//! emitted by the fake engine) or a bare absolute path line (as emitted by
//! real `yt-dlp --print after_move:filepath`), and is verified to be an
//! existing regular file strictly inside the destination directory after both
//! lexical normalization (rejecting `..` and relative/escaping paths) and
//! canonicalization (rejecting symlink escapes).

use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use fetchly_shared::{DownloadStage, ErrorCode, FormatPreset};

use crate::adapters::process_runner::{
    CancellationToken, ProcessError, ProcessLine, ProcessObserver, ProcessRequest, ProcessStream,
    StreamingProcessRunner, TokioProcessRunner,
};
use crate::adapters::youtube_metadata::DEFAULT_YTDLP_BINARY;
use crate::domain::quality::{format_selector, requires_ffmpeg};
use crate::domain::youtube_url::{YouTubeUrlError, canonical_video_watch_url};
use crate::errors::classify::{
    StderrContext, classify_engine_failure, classify_stderr, log_classified_failure,
};
use crate::services::youtube_session::{
    SESSION_ENGINE_ARGS, SessionFileError, validate_cookie_file_path,
};

/// Default deadline for a download invocation (one hour; callers may override).
pub const DEFAULT_DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(60 * 60);
/// Maximum captured download stdout (64 MiB) so long-running jobs with many
/// progress lines do not hit the generic 4 MiB process-output limit.
pub const MAX_DOWNLOAD_STDOUT_BYTES: usize = 64 * 1024 * 1024;

/// Numeric progress template matching the T-004/T-107 progress fixtures.
pub const PROGRESS_TEMPLATE: &str = "download:downloaded=%(progress.downloaded_bytes)s total=%(progress.total_bytes)s total_est=%(progress.total_bytes_estimate)s speed=%(progress.speed)s eta=%(progress.eta)s";

/// Default single-video output template relative to `-P <dest_dir>`.
pub const DEFAULT_OUTPUT_TEMPLATE: &str = "%(title)s [%(id)s].%(ext)s";

/// Unambiguous prefix used by the fake engine for the final-path line.
pub const FINAL_PATH_PREFIX: &str = "filepath=";

/// Maximum accepted core-supplied output template length in characters.
pub const MAX_OUTPUT_TEMPLATE_CHARS: usize = 200;

/// Allowed output-template placeholders.
const ALLOWED_PLACEHOLDERS: [&str; 3] = ["%(title)s", "%(id)s", "%(ext)s"];

/// A validated single-video download request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadRequest {
    /// Validated YouTube video ID (11 characters); the canonical watch URL is
    /// rebuilt from this value.
    pub video_id: String,
    /// Quality preset mapped to a fixed selector.
    pub preset: FormatPreset,
    /// Core-supplied absolute destination directory (never from the UI).
    pub dest_dir: PathBuf,
    /// Core-supplied output template relative to `dest_dir`.
    pub output_template: String,
    /// Resolved FFmpeg executable path; required for video presets.
    pub ffmpeg_path: Option<PathBuf>,
    /// Optional core-created temporary Netscape cookie jar for an authorized
    /// authenticated run (never supplied by the UI; path only, not values).
    pub cookies_file: Option<PathBuf>,
}

impl DownloadRequest {
    /// Creates a request using the default safe output template and no FFmpeg
    /// path (fine for audio-only; video presets must call [`Self::with_ffmpeg_path`]).
    pub fn new(
        video_id: impl Into<String>,
        preset: FormatPreset,
        dest_dir: impl Into<PathBuf>,
    ) -> Self {
        Self {
            video_id: video_id.into(),
            preset,
            dest_dir: dest_dir.into(),
            output_template: DEFAULT_OUTPUT_TEMPLATE.to_owned(),
            ffmpeg_path: None,
            cookies_file: None,
        }
    }

    /// Overrides the core-supplied output template (validated before use).
    pub fn with_output_template(mut self, template: impl Into<String>) -> Self {
        self.output_template = template.into();
        self
    }

    /// Sets the resolved FFmpeg executable path.
    pub fn with_ffmpeg_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.ffmpeg_path = Some(path.into());
        self
    }

    /// Sets the core-created temporary session cookie jar for an authorized
    /// authenticated download. The file must exist as a regular non-symlink
    /// file and is passed only as `--cookies <path>` (never directly from UI).
    pub fn with_cookies_file(mut self, path: impl Into<PathBuf>) -> Self {
        self.cookies_file = Some(path.into());
        self
    }
}

/// Numeric download progress parsed from one progress-template line.
#[derive(Debug, Clone, PartialEq)]
pub struct DownloadProgress {
    /// Bytes downloaded in the current phase (`None` when missing/`NA`/invalid).
    pub downloaded_bytes: Option<u64>,
    /// Expected total bytes in the current phase (`None` when missing/`NA`).
    pub total_bytes: Option<u64>,
    /// Estimated total bytes when the exact total is unavailable.
    pub total_estimate_bytes: Option<u64>,
    /// Transfer speed rounded to whole bytes/second (`None` when missing/`NA`).
    pub speed_bps: Option<u64>,
    /// Estimated seconds remaining (`None` when missing/`NA`).
    pub eta_seconds: Option<u64>,
    /// Fraction in `0.0..=1.0` computed from `downloaded` and `total` (or
    /// `total_est`); `None` means indeterminate.
    pub fraction: Option<f64>,
}

/// Event emitted while a download is running.
#[derive(Debug, Clone, PartialEq)]
pub enum DownloadEvent {
    /// A numeric progress line was parsed.
    Progress(DownloadProgress),
    /// The engine entered a post-processing stage (deduplicated transitions).
    StageChanged(DownloadStage),
}

/// Synchronous observer for parsed download events.
///
/// Observers may be called concurrently from process reader tasks; they must
/// be thread-safe and must not block for long.
pub trait DownloadObserver: Send + Sync {
    /// Handles one parsed download event.
    fn on_event(&self, event: DownloadEvent);
}

impl<F> DownloadObserver for F
where
    F: Fn(DownloadEvent) + Send + Sync,
{
    fn on_event(&self, event: DownloadEvent) {
        self(event);
    }
}

/// Result of a successful download with a verified final file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadResult {
    /// Verified final file path (absolute, lexically normalized, inside the
    /// request's destination directory and existing as a regular file).
    pub final_path: PathBuf,
    /// Process exit code when reported for this run.
    pub exit_code: Option<i32>,
}

/// Pure classification of one stdout line.
#[derive(Debug, Clone, PartialEq)]
pub enum ParsedStdoutLine {
    /// Numeric progress line.
    Progress(DownloadProgress),
    /// Post-processing stage transition.
    Stage(DownloadStage),
    /// Final path report (`filepath=` prefix or bare absolute path).
    FilePath(String),
    /// Any other line (ignored).
    Ignored,
}

/// Validation failures for core-supplied download request fields.
///
/// Messages are static and never echo paths or templates, so they are safe for
/// UI details and sanitized logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DownloadRequestError {
    /// Destination directory is empty.
    #[error("destination directory must not be empty")]
    DestDirEmpty,
    /// Destination directory is not valid Unicode.
    #[error("destination directory must be valid Unicode")]
    DestDirNotUnicode,
    /// Destination directory contains a control character.
    #[error("destination directory must not contain control characters")]
    DestDirControlCharacters,
    /// Destination directory has leading or trailing whitespace.
    #[error("destination directory must not have leading or trailing whitespace")]
    DestDirSurroundingWhitespace,
    /// Destination directory is relative.
    #[error("destination directory must be an absolute path")]
    DestDirNotAbsolute,
    /// Destination directory is the filesystem root.
    #[error("destination directory must not be the filesystem root")]
    DestDirFilesystemRoot,
    /// Output template is empty.
    #[error("output template must not be empty")]
    OutputTemplateEmpty,
    /// Output template exceeds [`MAX_OUTPUT_TEMPLATE_CHARS`].
    #[error("output template must be at most {max_chars} characters")]
    OutputTemplateTooLong {
        /// Maximum accepted length in characters.
        max_chars: usize,
    },
    /// Output template contains a control character.
    #[error("output template must not contain control characters")]
    OutputTemplateControlCharacters,
    /// Output template has leading or trailing whitespace.
    #[error("output template must not have leading or trailing whitespace")]
    OutputTemplateSurroundingWhitespace,
    /// Output template starts with `-` (option-like value).
    #[error("output template must not start with a dash")]
    OutputTemplateLeadingDash,
    /// Output template contains a path separator.
    #[error("output template must not contain path separators")]
    OutputTemplatePathSeparator,
    /// Output template contains `..`.
    #[error("output template must not contain parent directory segments")]
    OutputTemplateParentDirectory,
    /// Output template has an unsupported placeholder or stray `%`.
    #[error("output template contains an unsupported placeholder or stray percent sign")]
    OutputTemplateInvalidPlaceholder,
    /// Output template contains a character unsafe for file names.
    #[error("output template contains a forbidden file-name character")]
    OutputTemplateForbiddenCharacter,
    /// Output template does not include `%(ext)s`.
    #[error("output template must include %(ext)s")]
    OutputTemplateMissingExtension,
    /// FFmpeg path is empty.
    #[error("FFmpeg path must not be empty")]
    FfmpegPathEmpty,
    /// FFmpeg path is not valid Unicode.
    #[error("FFmpeg path must be valid Unicode")]
    FfmpegPathNotUnicode,
    /// FFmpeg path contains a control character.
    #[error("FFmpeg path must not contain control characters")]
    FfmpegPathControlCharacters,
    /// FFmpeg path has leading or trailing whitespace.
    #[error("FFmpeg path must not have leading or trailing whitespace")]
    FfmpegPathSurroundingWhitespace,
    /// FFmpeg path is relative.
    #[error("FFmpeg path must be an absolute path")]
    FfmpegPathNotAbsolute,
    /// FFmpeg path is the filesystem root.
    #[error("FFmpeg path must not be the filesystem root")]
    FfmpegPathFilesystemRoot,
    /// Temporary session cookie file path failed validation.
    #[error(transparent)]
    SessionFile(#[from] SessionFileError),
}

impl DownloadRequestError {
    /// Request field associated with this validation failure (for safe details).
    pub const fn field(self) -> &'static str {
        match self {
            Self::DestDirEmpty
            | Self::DestDirNotUnicode
            | Self::DestDirControlCharacters
            | Self::DestDirSurroundingWhitespace
            | Self::DestDirNotAbsolute
            | Self::DestDirFilesystemRoot => "dest_dir",
            Self::OutputTemplateEmpty
            | Self::OutputTemplateTooLong { .. }
            | Self::OutputTemplateControlCharacters
            | Self::OutputTemplateSurroundingWhitespace
            | Self::OutputTemplateLeadingDash
            | Self::OutputTemplatePathSeparator
            | Self::OutputTemplateParentDirectory
            | Self::OutputTemplateInvalidPlaceholder
            | Self::OutputTemplateForbiddenCharacter
            | Self::OutputTemplateMissingExtension => "output_template",
            Self::FfmpegPathEmpty
            | Self::FfmpegPathNotUnicode
            | Self::FfmpegPathControlCharacters
            | Self::FfmpegPathSurroundingWhitespace
            | Self::FfmpegPathNotAbsolute
            | Self::FfmpegPathFilesystemRoot => "ffmpeg_path",
            Self::SessionFile(_) => "cookies",
        }
    }
}

/// Errors returned by the download adapter.
///
/// Raw stderr never appears here; failures carry a stable [`ErrorCode`] only.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DownloadEngineError {
    /// The video ID failed T-201 validation.
    #[error(transparent)]
    InvalidVideoId(#[from] YouTubeUrlError),
    /// A video preset was requested without an FFmpeg path.
    #[error(
        "FFmpeg is required for video downloads; install FFmpeg or configure its path in Settings"
    )]
    FfmpegRequired,
    /// A core-supplied destination directory, template, or FFmpeg path was invalid.
    #[error("invalid download request: {0}")]
    InvalidRequest(#[from] DownloadRequestError),
    /// The process runner failed before producing a usable exit status.
    #[error(transparent)]
    Process(#[from] ProcessError),
    /// The engine exited unsuccessfully; `code` is the stable classification.
    #[error("the download engine reported an error")]
    EngineFailed {
        /// Stable UI-safe error code derived from sanitized stderr patterns.
        code: ErrorCode,
        /// Exit code for sanitized diagnostics.
        exit_code: Option<i32>,
    },
    /// The engine exited successfully without reporting a final path.
    #[error("the download engine did not report a final file path")]
    MissingFinalPath,
    /// The reported path is invalid, escaped, or resolved outside the destination.
    #[error("the reported final path is outside the destination directory")]
    PathOutsideRoot,
    /// The reported path is missing or is not a regular file.
    #[error("the reported final path is not a valid existing file")]
    FinalFileInvalid,
}

/// Validated request fields used to build the fixed argument array.
struct ValidatedDownload {
    canonical_url: String,
    preset: FormatPreset,
    dest_dir: PathBuf,
    output_template: String,
    ffmpeg_path: Option<PathBuf>,
    cookies_file: Option<PathBuf>,
    selector: &'static str,
}

/// Validates a request and builds the exact shell-free argument array.
///
/// Returns [`DownloadEngineError`] before any process is spawned when the
/// video ID, destination directory, output template, or FFmpeg path is invalid.
pub fn download_args(request: &DownloadRequest) -> Result<Vec<OsString>, DownloadEngineError> {
    let validated = validate_download_request(request)?;
    Ok(build_args(&validated))
}

fn validate_download_request(
    request: &DownloadRequest,
) -> Result<ValidatedDownload, DownloadEngineError> {
    let canonical_url = canonical_video_watch_url(&request.video_id)?;
    let dest_dir = validate_dest_dir(&request.dest_dir)?;
    validate_output_template(&request.output_template)?;
    let ffmpeg_path = match request.ffmpeg_path.as_deref() {
        Some(path) => Some(validate_ffmpeg_path(path)?),
        None if requires_ffmpeg(request.preset) => {
            return Err(DownloadEngineError::FfmpegRequired);
        }
        None => None,
    };
    let cookies_file = request
        .cookies_file
        .as_deref()
        .map(validate_cookie_file_path)
        .transpose()
        .map_err(DownloadRequestError::SessionFile)?;

    Ok(ValidatedDownload {
        canonical_url,
        preset: request.preset,
        dest_dir,
        output_template: request.output_template.clone(),
        ffmpeg_path,
        cookies_file,
        selector: format_selector(request.preset),
    })
}

fn build_args(validated: &ValidatedDownload) -> Vec<OsString> {
    let mut args: Vec<OsString> = [
        "--ignore-config",
        "--newline",
        "--progress",
        "--progress-template",
        PROGRESS_TEMPLATE,
        "--print",
        "after_move:filepath",
        "--no-playlist",
        "--continue",
    ]
    .into_iter()
    .map(OsString::from)
    .collect();

    if let Some(cookies_file) = &validated.cookies_file {
        args.push(OsString::from("--cookies"));
        args.push(cookies_file.as_os_str().to_os_string());
        args.extend(SESSION_ENGINE_ARGS.into_iter().map(OsString::from));
    }

    if let Some(ffmpeg_path) = &validated.ffmpeg_path {
        args.push(OsString::from("--ffmpeg-location"));
        args.push(ffmpeg_path.as_os_str().to_os_string());
    }

    args.push(OsString::from("-f"));
    args.push(OsString::from(validated.selector));

    if !validated.preset.is_audio_only() {
        args.push(OsString::from("--merge-output-format"));
        args.push(OsString::from("mp4"));
    }

    args.push(OsString::from("-P"));
    args.push(validated.dest_dir.as_os_str().to_os_string());
    args.push(OsString::from("-o"));
    args.push(OsString::from(&validated.output_template));
    args.push(OsString::from("--"));
    args.push(OsString::from(&validated.canonical_url));
    args
}

/// Validates and lexically normalizes a core-supplied destination directory.
///
/// Shared with the T-303 download manager so jobs are rejected before insertion
/// when their destination is relative, root, non-Unicode, or malformed.
pub fn validate_dest_dir(raw: &Path) -> Result<PathBuf, DownloadRequestError> {
    if raw.as_os_str().is_empty() {
        return Err(DownloadRequestError::DestDirEmpty);
    }
    let text = raw
        .to_str()
        .ok_or(DownloadRequestError::DestDirNotUnicode)?;
    if text.chars().any(char::is_control) {
        return Err(DownloadRequestError::DestDirControlCharacters);
    }
    if text.trim() != text {
        return Err(DownloadRequestError::DestDirSurroundingWhitespace);
    }
    if !raw.is_absolute() {
        return Err(DownloadRequestError::DestDirNotAbsolute);
    }
    let normalized = normalize_lexical_path(raw);
    if normalized.parent().is_none() {
        return Err(DownloadRequestError::DestDirFilesystemRoot);
    }
    Ok(normalized)
}

/// Validates a core-supplied output template against the T-302 template
/// contract (single relative filename, length cap, T-302 allowed placeholders,
/// required `%(ext)s`, no path separators/`..`/forbidden literal characters).
///
/// Exposed for core planners (T-401 playlist planning) so generated templates
/// are validated authoritatively without spawning any process.
pub fn validate_output_template(template: &str) -> Result<(), DownloadRequestError> {
    if template.is_empty() {
        return Err(DownloadRequestError::OutputTemplateEmpty);
    }
    if template.chars().count() > MAX_OUTPUT_TEMPLATE_CHARS {
        return Err(DownloadRequestError::OutputTemplateTooLong {
            max_chars: MAX_OUTPUT_TEMPLATE_CHARS,
        });
    }
    if template.chars().any(char::is_control) {
        return Err(DownloadRequestError::OutputTemplateControlCharacters);
    }
    if template.trim() != template {
        return Err(DownloadRequestError::OutputTemplateSurroundingWhitespace);
    }
    if template.starts_with('-') {
        return Err(DownloadRequestError::OutputTemplateLeadingDash);
    }
    if template.contains('/') || template.contains('\\') {
        return Err(DownloadRequestError::OutputTemplatePathSeparator);
    }
    if template.contains("..") {
        return Err(DownloadRequestError::OutputTemplateParentDirectory);
    }

    let mut rest = template;
    let mut saw_extension = false;
    while let Some(percent_index) = rest.find('%') {
        validate_template_literal(&rest[..percent_index])?;
        let after_percent = &rest[percent_index..];
        let Some(placeholder) = ALLOWED_PLACEHOLDERS
            .iter()
            .find(|placeholder| after_percent.starts_with(**placeholder))
        else {
            return Err(DownloadRequestError::OutputTemplateInvalidPlaceholder);
        };
        if *placeholder == "%(ext)s" {
            saw_extension = true;
        }
        rest = &after_percent[placeholder.len()..];
    }
    validate_template_literal(rest)?;
    if !saw_extension {
        return Err(DownloadRequestError::OutputTemplateMissingExtension);
    }
    Ok(())
}

fn validate_template_literal(literal: &str) -> Result<(), DownloadRequestError> {
    for ch in literal.chars() {
        if matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            return Err(DownloadRequestError::OutputTemplateForbiddenCharacter);
        }
        if !ch.is_alphanumeric()
            && !matches!(
                ch,
                ' ' | '-' | '_' | '.' | '[' | ']' | '(' | ')' | ',' | '+'
            )
        {
            return Err(DownloadRequestError::OutputTemplateForbiddenCharacter);
        }
    }
    Ok(())
}

fn validate_ffmpeg_path(raw: &Path) -> Result<PathBuf, DownloadRequestError> {
    if raw.as_os_str().is_empty() {
        return Err(DownloadRequestError::FfmpegPathEmpty);
    }
    let text = raw
        .to_str()
        .ok_or(DownloadRequestError::FfmpegPathNotUnicode)?;
    if text.chars().any(char::is_control) {
        return Err(DownloadRequestError::FfmpegPathControlCharacters);
    }
    if text.trim() != text {
        return Err(DownloadRequestError::FfmpegPathSurroundingWhitespace);
    }
    if !raw.is_absolute() {
        return Err(DownloadRequestError::FfmpegPathNotAbsolute);
    }
    let normalized = normalize_lexical_path(raw);
    if normalized.parent().is_none() {
        return Err(DownloadRequestError::FfmpegPathFilesystemRoot);
    }
    Ok(normalized)
}

/// Lexically resolves `.` and `..` without touching the filesystem.
fn normalize_lexical_path(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Normal(part) => normalized.push(part),
        }
    }
    normalized
}

/// Normalizes an absolute path while rejecting any `..` component.
fn normalize_absolute_without_parent_dir(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => return None,
            Component::Normal(part) => normalized.push(part),
        }
    }
    Some(normalized)
}

/// Verifies that an engine-reported final path is a regular file strictly
/// inside `dest_dir`.
///
/// The path must be absolute, contain no control characters or `..` segments,
/// normalize inside the destination, exist, be a regular file, and resolve
/// (after symlink canonicalization) inside the canonical destination.
pub fn verify_final_path(
    dest_dir: &Path,
    raw_filepath: &str,
) -> Result<PathBuf, DownloadEngineError> {
    if raw_filepath.is_empty() || raw_filepath.chars().any(char::is_control) {
        return Err(DownloadEngineError::PathOutsideRoot);
    }
    if !dest_dir.is_absolute() {
        return Err(DownloadEngineError::PathOutsideRoot);
    }
    let normalized_dest = normalize_lexical_path(dest_dir);
    if normalized_dest.parent().is_none() {
        return Err(DownloadEngineError::PathOutsideRoot);
    }

    let reported = Path::new(raw_filepath);
    if !reported.is_absolute() {
        return Err(DownloadEngineError::PathOutsideRoot);
    }
    let normalized_reported = normalize_absolute_without_parent_dir(reported)
        .ok_or(DownloadEngineError::PathOutsideRoot)?;
    if !normalized_reported.starts_with(&normalized_dest) {
        return Err(DownloadEngineError::PathOutsideRoot);
    }
    if normalized_reported == normalized_dest {
        return Err(DownloadEngineError::FinalFileInvalid);
    }

    let metadata =
        fs::metadata(&normalized_reported).map_err(|_| DownloadEngineError::FinalFileInvalid)?;
    if !metadata.is_file() {
        return Err(DownloadEngineError::FinalFileInvalid);
    }

    let canonical_dest =
        fs::canonicalize(&normalized_dest).map_err(|_| DownloadEngineError::FinalFileInvalid)?;
    let canonical_file = fs::canonicalize(&normalized_reported)
        .map_err(|_| DownloadEngineError::FinalFileInvalid)?;
    if !canonical_file.starts_with(&canonical_dest) {
        return Err(DownloadEngineError::PathOutsideRoot);
    }
    if canonical_file == canonical_dest {
        return Err(DownloadEngineError::FinalFileInvalid);
    }
    Ok(normalized_reported)
}

/// Parses one numeric progress-template line.
///
/// Returns `None` when the line contains none of the known progress keys.
/// Recognized keys with missing/malformed/`NA` values become `None`; malformed
/// lines never panic and never fabricate numbers.
pub fn parse_progress_line(line: &str) -> Option<DownloadProgress> {
    let mut saw_progress_key = false;
    let mut downloaded = None;
    let mut total = None;
    let mut total_estimate = None;
    let mut speed = None;
    let mut eta = None;

    for token in line.split_whitespace() {
        let Some((key, value)) = token.split_once('=') else {
            continue;
        };
        match key {
            "downloaded" => {
                saw_progress_key = true;
                downloaded = parse_optional_bytes(value);
            }
            "total" => {
                saw_progress_key = true;
                total = parse_optional_bytes(value);
            }
            "total_est" => {
                saw_progress_key = true;
                total_estimate = parse_optional_bytes(value);
            }
            "speed" => {
                saw_progress_key = true;
                speed = parse_optional_speed(value);
            }
            "eta" => {
                saw_progress_key = true;
                eta = parse_optional_bytes(value);
            }
            _ => {}
        }
    }

    if !saw_progress_key {
        return None;
    }

    let fraction = compute_fraction(downloaded, total.or(total_estimate));
    Some(DownloadProgress {
        downloaded_bytes: downloaded,
        total_bytes: total,
        total_estimate_bytes: total_estimate,
        speed_bps: speed,
        eta_seconds: eta,
        fraction,
    })
}

fn parse_optional_bytes(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if is_missing_value(trimmed) {
        return None;
    }
    if let Ok(value) = trimmed.parse::<u64>() {
        return Some(value);
    }
    parse_non_negative_number(trimmed)
}

fn parse_optional_speed(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if is_missing_value(trimmed) {
        return None;
    }
    if let Ok(value) = trimmed.parse::<u64>() {
        return Some(value);
    }
    parse_non_negative_number(trimmed)
}

fn parse_non_negative_number(raw: &str) -> Option<u64> {
    let value = raw.parse::<f64>().ok()?;
    if !value.is_finite() || value < 0.0 || value > u64::MAX as f64 {
        return None;
    }
    Some(value.round() as u64)
}

fn is_missing_value(value: &str) -> bool {
    value.is_empty()
        || value.eq_ignore_ascii_case("NA")
        || value.eq_ignore_ascii_case("N/A")
        || value.eq_ignore_ascii_case("none")
        || value.eq_ignore_ascii_case("null")
}

fn compute_fraction(downloaded: Option<u64>, total: Option<u64>) -> Option<f64> {
    let downloaded = downloaded?;
    let total = total?;
    if total == 0 {
        return None;
    }
    let fraction = downloaded as f64 / total as f64;
    fraction.is_finite().then(|| fraction.clamp(0.0, 1.0))
}

/// Detects a post-processing stage from a stable bracketed engine tag.
///
/// Only engine component tags are matched (ASCII case-insensitive); localized
/// or free-form messages are never interpreted.
pub fn detect_stage(line: &str) -> Option<DownloadStage> {
    let trimmed = line.trim_start();
    let rest = trimmed.strip_prefix('[')?;
    let end = rest.find(']')?;
    if end == 0 || end > 32 {
        return None;
    }
    let tag = rest[..end].trim();
    if tag.eq_ignore_ascii_case("merger") || tag.eq_ignore_ascii_case("ffmpeg") {
        return Some(DownloadStage::Muxing);
    }
    const PROCESSING_TAGS: [&str; 14] = [
        "extractaudio",
        "videoconvertor",
        "videoremuxer",
        "fixupm3u8",
        "fixuptimestamp",
        "fixupduration",
        "metadata",
        "embedthumbnail",
        "embedsubtitle",
        "subtitlesconvertor",
        "thumbnailsconvertor",
        "movefiles",
        "splitchapters",
        "modifychapters",
    ];
    if PROCESSING_TAGS
        .iter()
        .any(|processing| tag.eq_ignore_ascii_case(processing))
    {
        return Some(DownloadStage::Processing);
    }
    None
}

/// Parses one stdout line into a progress, stage, filepath, or ignored line.
pub fn parse_stdout_line(line: &str) -> ParsedStdoutLine {
    let line = line.strip_suffix('\r').unwrap_or(line);
    if let Some(path) = line.strip_prefix(FINAL_PATH_PREFIX) {
        return ParsedStdoutLine::FilePath(path.to_owned());
    }
    if let Some(stage) = detect_stage(line) {
        return ParsedStdoutLine::Stage(stage);
    }
    if let Some(progress) = parse_progress_line(line) {
        return ParsedStdoutLine::Progress(progress);
    }
    if looks_like_absolute_path_line(line) {
        return ParsedStdoutLine::FilePath(line.to_owned());
    }
    ParsedStdoutLine::Ignored
}

fn looks_like_absolute_path_line(line: &str) -> bool {
    if line.is_empty() || line.chars().any(char::is_control) || line.trim() != line {
        return false;
    }
    if line.starts_with('/') || line.starts_with("\\\\") {
        return true;
    }
    let bytes = line.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/')
}

/// Maps sanitized `yt-dlp` download stderr fragments to a stable [`ErrorCode`].
///
/// Delegates to the unified T-405 classifier in download context: shared
/// operational rules (canceled, missing engine/FFmpeg, disk, permissions, file
/// exists, explicit timeout) followed by metadata video rules. Raw stderr is
/// never retained or logged.
pub fn classify_download_stderr(stderr: &str) -> ErrorCode {
    classify_stderr(stderr, StderrContext::Download)
}

#[derive(Default)]
struct CollectedState {
    final_path: Option<String>,
    current_stage: Option<DownloadStage>,
}

fn lock_state(state: &Mutex<CollectedState>) -> MutexGuard<'_, CollectedState> {
    match state.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

struct DownloadProcessObserver {
    events: Option<Arc<dyn DownloadObserver>>,
    state: Arc<Mutex<CollectedState>>,
}

impl ProcessObserver for DownloadProcessObserver {
    fn on_line(&self, line: ProcessLine) {
        if line.stream != ProcessStream::Stdout {
            return;
        }
        match parse_stdout_line(&line.line) {
            ParsedStdoutLine::Progress(progress) => {
                if let Some(events) = &self.events {
                    events.on_event(DownloadEvent::Progress(progress));
                }
            }
            ParsedStdoutLine::Stage(stage) => {
                let changed = {
                    let mut state = lock_state(&self.state);
                    if state.current_stage == Some(stage) {
                        false
                    } else {
                        state.current_stage = Some(stage);
                        true
                    }
                };
                if changed && let Some(events) = &self.events {
                    events.on_event(DownloadEvent::StageChanged(stage));
                }
            }
            ParsedStdoutLine::FilePath(path) => {
                lock_state(&self.state).final_path = Some(path);
            }
            ParsedStdoutLine::Ignored => {}
        }
    }
}

/// `yt-dlp` download adapter with an injectable streaming process runner.
#[derive(Clone)]
pub struct DownloadEngineAdapter {
    runner: Arc<dyn StreamingProcessRunner>,
    binary: PathBuf,
    timeout: Duration,
}

impl DownloadEngineAdapter {
    /// Creates an adapter with the default `yt-dlp` binary name and timeout.
    pub fn new(runner: Arc<dyn StreamingProcessRunner>) -> Self {
        Self {
            runner,
            binary: PathBuf::from(DEFAULT_YTDLP_BINARY),
            timeout: DEFAULT_DOWNLOAD_TIMEOUT,
        }
    }

    /// Creates an adapter using the production [`TokioProcessRunner`].
    pub fn production() -> Self {
        Self::new(Arc::new(TokioProcessRunner::new()))
    }

    /// Overrides the engine executable path (resolved by T-301 discovery).
    pub fn with_binary(mut self, binary: impl Into<PathBuf>) -> Self {
        self.binary = binary.into();
        self
    }

    /// Overrides the download timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Returns the executable path/name used for engine invocations.
    pub fn binary(&self) -> &Path {
        &self.binary
    }

    /// Returns the configured download timeout.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Downloads a single video and returns the verified final file path.
    pub async fn download(
        &self,
        request: DownloadRequest,
    ) -> Result<DownloadResult, DownloadEngineError> {
        self.download_with_events(request, None, None).await
    }

    /// Downloads with cooperative cancellation, forwarding parsed events.
    pub async fn download_with_events(
        &self,
        request: DownloadRequest,
        cancel: Option<CancellationToken>,
        observer: Option<Arc<dyn DownloadObserver>>,
    ) -> Result<DownloadResult, DownloadEngineError> {
        let validated = validate_download_request(&request)?;
        let args = build_args(&validated);

        let state = Arc::new(Mutex::new(CollectedState::default()));
        let process_observer: Arc<dyn ProcessObserver> = Arc::new(DownloadProcessObserver {
            events: observer,
            state: Arc::clone(&state),
        });

        let mut process_request = ProcessRequest::new(&self.binary)
            .args(args)
            .timeout(self.timeout)
            .max_stdout_bytes(MAX_DOWNLOAD_STDOUT_BYTES);
        if let Some(token) = cancel {
            process_request = process_request.cancel_token(token);
        }

        let output = self
            .runner
            .run_streaming(process_request, process_observer)
            .await?;

        if !output.status.success {
            if output.status.code == Some(130) {
                log_classified_failure(
                    StderrContext::Download,
                    ErrorCode::Canceled,
                    output.status.code,
                );
                return Err(DownloadEngineError::Process(ProcessError::Canceled));
            }
            let stderr = String::from_utf8_lossy(&output.stderr);
            let code =
                classify_engine_failure(&stderr, output.status.code, StderrContext::Download);
            log_classified_failure(StderrContext::Download, code, output.status.code);
            if code == ErrorCode::Canceled {
                return Err(DownloadEngineError::Process(ProcessError::Canceled));
            }
            return Err(DownloadEngineError::EngineFailed {
                code,
                exit_code: output.status.code,
            });
        }

        let mut raw_path = lock_state(&state).final_path.clone();
        if raw_path.is_none() {
            // Fallback for runners that only populate captured stdout.
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                if let ParsedStdoutLine::FilePath(path) = parse_stdout_line(line) {
                    raw_path = Some(path);
                }
            }
        }
        let raw_path = raw_path.ok_or(DownloadEngineError::MissingFinalPath)?;
        let final_path = verify_final_path(&validated.dest_dir, &raw_path)?;

        Ok(DownloadResult {
            final_path,
            exit_code: output.status.code,
        })
    }
}

/// A `StreamingProcessRunner` test double used inside module unit tests.
#[cfg(test)]
mod test_support {
    use std::collections::VecDeque;
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::{Arc, Mutex};

    use crate::adapters::process_runner::{
        ProcessError, ProcessLine, ProcessObserver, ProcessOutput, ProcessRequest, ProcessRunner,
        ProcessStatus, StreamingProcessRunner,
    };

    pub struct MockStreamingRunner {
        pub requests: Mutex<Vec<ProcessRequest>>,
        lines: Mutex<Vec<ProcessLine>>,
        responses: Mutex<VecDeque<Result<ProcessOutput, ProcessError>>>,
    }

    impl MockStreamingRunner {
        pub fn new(
            lines: Vec<ProcessLine>,
            responses: Vec<Result<ProcessOutput, ProcessError>>,
        ) -> Arc<Self> {
            Arc::new(Self {
                requests: Mutex::new(Vec::new()),
                lines: Mutex::new(lines),
                responses: Mutex::new(responses.into()),
            })
        }

        pub fn requests(&self) -> Vec<ProcessRequest> {
            self.requests.lock().expect("requests lock").clone()
        }
    }

    impl ProcessRunner for MockStreamingRunner {
        fn run(
            &self,
            request: ProcessRequest,
        ) -> Pin<Box<dyn Future<Output = Result<ProcessOutput, ProcessError>> + Send + '_>>
        {
            self.requests.lock().expect("requests lock").push(request);
            let response = self
                .responses
                .lock()
                .expect("responses lock")
                .pop_front()
                .unwrap_or_else(|| success_output(b""));
            Box::pin(async move { response })
        }
    }

    impl StreamingProcessRunner for MockStreamingRunner {
        fn run_streaming(
            &self,
            request: ProcessRequest,
            observer: Arc<dyn ProcessObserver>,
        ) -> Pin<Box<dyn Future<Output = Result<ProcessOutput, ProcessError>> + Send + '_>>
        {
            self.requests.lock().expect("requests lock").push(request);
            let lines = self.lines.lock().expect("lines lock").clone();
            let response = self
                .responses
                .lock()
                .expect("responses lock")
                .pop_front()
                .unwrap_or_else(|| success_output(b""));
            Box::pin(async move {
                for line in lines {
                    observer.on_line(line);
                }
                response
            })
        }
    }

    pub fn success_output(stdout: &[u8]) -> Result<ProcessOutput, ProcessError> {
        Ok(ProcessOutput {
            status: ProcessStatus {
                success: true,
                code: Some(0),
            },
            stdout: stdout.to_vec(),
            stderr: Vec::new(),
            stderr_truncated: false,
        })
    }

    pub fn failure_output(stderr: &[u8], code: i32) -> ProcessOutput {
        ProcessOutput {
            status: ProcessStatus {
                success: false,
                code: Some(code),
            },
            stdout: Vec::new(),
            stderr: stderr.to_vec(),
            stderr_truncated: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::test_support::{MockStreamingRunner, failure_output, success_output};
    use super::*;
    use crate::domain::quality::{
        AUDIO_M4A_SELECTOR, BEST_VIDEO_SELECTOR, P360_VIDEO_SELECTOR, P480_VIDEO_SELECTOR,
        P720_VIDEO_SELECTOR, P1080_VIDEO_SELECTOR,
    };
    use crate::services::youtube_session::{SessionCookie, SessionFileError, TemporaryCookieFile};

    const PROGRESS_FIXTURE: &str = include_str!("../../../test-assets/fixtures/progress-lines.txt");
    const PROGRESS_EDGE_FIXTURE: &str =
        include_str!("../../../test-assets/fixtures/progress-lines-edge-cases.txt");

    const PRIVATE_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/private-video.stderr.txt");
    const UNAVAILABLE_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/video-unavailable.stderr.txt");
    const DELETED_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/deleted-video.stderr.txt");
    const SIGN_IN_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/sign-in-required.stderr.txt");
    const NETWORK_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/network-error.stderr.txt");
    const INVALID_URL_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/invalid-url.stderr.txt");
    const FORMAT_UNAVAILABLE_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/format-unavailable.stderr.txt");
    const GENERIC_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/generic-failure.stderr.txt");
    const GEO_BLOCKED_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/geo-blocked.stderr.txt");
    const LIVE_EVENT_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/live-event.stderr.txt");
    const PLAYLIST_PRIVATE_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/playlist-private.stderr.txt");
    const PLAYLIST_NOT_FOUND_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/playlist-not-found.stderr.txt");
    const PLAYLIST_EMPTY_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/playlist-empty.stderr.txt");

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let unique = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "fetchly-t302-test-{}-{label}-{unique}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp test directory");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }

        fn write_file(&self, relative: &str, bytes: &[u8]) -> PathBuf {
            let path = self.path.join(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("create parent directory");
            }
            fs::write(&path, bytes).expect("write test file");
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn args_strings(request: &DownloadRequest) -> Vec<String> {
        download_args(request)
            .expect("valid request builds args")
            .into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    fn video_request(preset: FormatPreset, dest: &Path) -> DownloadRequest {
        DownloadRequest::new("jNQXAC9IVRw", preset, dest).with_ffmpeg_path("/usr/bin/ffmpeg")
    }

    fn stdout_line(line: &str) -> ProcessLine {
        ProcessLine {
            stream: ProcessStream::Stdout,
            line: line.to_owned(),
        }
    }

    #[test]
    fn download_args_for_every_preset_are_fixed_and_shell_free() {
        let expected_selectors = [
            (FormatPreset::Best, BEST_VIDEO_SELECTOR),
            (FormatPreset::P1080, P1080_VIDEO_SELECTOR),
            (FormatPreset::P720, P720_VIDEO_SELECTOR),
            (FormatPreset::P480, P480_VIDEO_SELECTOR),
            (FormatPreset::P360, P360_VIDEO_SELECTOR),
            (FormatPreset::AudioM4a, AUDIO_M4A_SELECTOR),
        ];
        for (preset, selector) in expected_selectors {
            let dest = Path::new("/tmp/fetchly-downloads");
            let request = if preset.is_audio_only() {
                DownloadRequest::new("jNQXAC9IVRw", preset, dest)
            } else {
                video_request(preset, dest)
            };
            let args = args_strings(&request);

            let ffmpeg_args: &[&str] = if preset.is_audio_only() {
                &[]
            } else {
                &["--ffmpeg-location", "/usr/bin/ffmpeg"]
            };
            let merge_args: &[&str] = if preset.is_audio_only() {
                &[]
            } else {
                &["--merge-output-format", "mp4"]
            };
            let mut expected: Vec<&str> = vec![
                "--ignore-config",
                "--newline",
                "--progress",
                "--progress-template",
                PROGRESS_TEMPLATE,
                "--print",
                "after_move:filepath",
                "--no-playlist",
                "--continue",
            ];
            expected.extend_from_slice(ffmpeg_args);
            expected.extend_from_slice(&["-f", selector]);
            expected.extend_from_slice(merge_args);
            expected.extend_from_slice(&[
                "-P",
                "/tmp/fetchly-downloads",
                "-o",
                DEFAULT_OUTPUT_TEMPLATE,
                "--",
                "https://www.youtube.com/watch?v=jNQXAC9IVRw",
            ]);
            let actual: Vec<&str> = args.iter().map(String::as_str).collect();
            assert_eq!(actual, expected, "preset {preset:?}");

            // No dangerous or user-controlled raw engine options are present.
            for arg in &args {
                for forbidden in [
                    "--exec",
                    "--update",
                    "--config-location",
                    "--cookies-from-browser",
                    "--download-archive",
                    "--external-downloader",
                    "--proxy",
                    "--username",
                    "--password",
                    "--netrc",
                    "--batch-file",
                    "--load-info-json",
                ] {
                    assert!(
                        !arg.starts_with(forbidden),
                        "forbidden option {arg} in args for {preset:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn download_args_include_optional_ffmpeg_location_for_audio_and_custom_template() {
        let request = DownloadRequest::new("jNQXAC9IVRw", FormatPreset::AudioM4a, "/tmp/out")
            .with_ffmpeg_path("/opt/ffmpeg")
            .with_output_template("001 - %(title)s [%(id)s].%(ext)s");
        let args = args_strings(&request);
        assert!(
            args.windows(2)
                .any(|w| w == ["--ffmpeg-location", "/opt/ffmpeg"])
        );
        assert!(
            args.windows(2)
                .any(|w| w == ["-o", "001 - %(title)s [%(id)s].%(ext)s"])
        );
        assert!(!args.iter().any(|arg| arg == "--merge-output-format"));
        assert_eq!(
            args.last().map(String::as_str),
            Some("https://www.youtube.com/watch?v=jNQXAC9IVRw")
        );
    }

    #[test]
    fn download_args_normalize_dest_dir_without_accepting_relative_or_root_paths() {
        let request = DownloadRequest::new(
            "jNQXAC9IVRw",
            FormatPreset::AudioM4a,
            "/tmp/fetchly-downloads/./nested/..",
        );
        let args = args_strings(&request);
        let position = args.iter().position(|arg| arg == "-P").expect("-P present");
        assert_eq!(args[position + 1], "/tmp/fetchly-downloads");

        let cases = [
            (
                DownloadRequest::new("short", FormatPreset::AudioM4a, "/tmp/out"),
                DownloadEngineError::InvalidVideoId(YouTubeUrlError::InvalidVideoId),
            ),
            (
                DownloadRequest::new("jNQXAC9IVRw", FormatPreset::AudioM4a, "relative/dest"),
                DownloadEngineError::InvalidRequest(DownloadRequestError::DestDirNotAbsolute),
            ),
            (
                DownloadRequest::new("jNQXAC9IVRw", FormatPreset::AudioM4a, "/"),
                DownloadEngineError::InvalidRequest(DownloadRequestError::DestDirFilesystemRoot),
            ),
            (
                DownloadRequest::new(
                    "jNQXAC9IVRw",
                    FormatPreset::AudioM4a,
                    "/tmp/with\u{0007}control",
                ),
                DownloadEngineError::InvalidRequest(DownloadRequestError::DestDirControlCharacters),
            ),
            (
                DownloadRequest::new("jNQXAC9IVRw", FormatPreset::AudioM4a, "/tmp/trailing "),
                DownloadEngineError::InvalidRequest(
                    DownloadRequestError::DestDirSurroundingWhitespace,
                ),
            ),
        ];
        for (request, expected) in cases {
            assert_eq!(download_args(&request), Err(expected));
        }
    }

    #[test]
    fn download_args_require_ffmpeg_for_video_presets() {
        let request = DownloadRequest::new("jNQXAC9IVRw", FormatPreset::P720, "/tmp/out");
        assert_eq!(
            download_args(&request),
            Err(DownloadEngineError::FfmpegRequired)
        );

        let request = DownloadRequest::new("jNQXAC9IVRw", FormatPreset::P720, "/tmp/out")
            .with_ffmpeg_path("relative/ffmpeg");
        assert_eq!(
            download_args(&request),
            Err(DownloadEngineError::InvalidRequest(
                DownloadRequestError::FfmpegPathNotAbsolute
            ))
        );

        let request = DownloadRequest::new("jNQXAC9IVRw", FormatPreset::Best, "/tmp/out")
            .with_ffmpeg_path("/");
        assert_eq!(
            download_args(&request),
            Err(DownloadEngineError::InvalidRequest(
                DownloadRequestError::FfmpegPathFilesystemRoot
            ))
        );

        // Audio-only does not need FFmpeg.
        assert!(
            download_args(&DownloadRequest::new(
                "jNQXAC9IVRw",
                FormatPreset::AudioM4a,
                "/tmp/out"
            ))
            .is_ok()
        );
    }

    #[test]
    fn download_args_reject_unsafe_or_malformed_output_templates() {
        let base = || DownloadRequest::new("jNQXAC9IVRw", FormatPreset::AudioM4a, "/tmp/out");
        let cases = [
            ("", DownloadRequestError::OutputTemplateEmpty),
            (
                "  %(ext)s",
                DownloadRequestError::OutputTemplateSurroundingWhitespace,
            ),
            (
                "-dash.%(ext)s",
                DownloadRequestError::OutputTemplateLeadingDash,
            ),
            (
                "sub/dir.%(ext)s",
                DownloadRequestError::OutputTemplatePathSeparator,
            ),
            (
                "sub\\dir.%(ext)s",
                DownloadRequestError::OutputTemplatePathSeparator,
            ),
            (
                "../escape.%(ext)s",
                DownloadRequestError::OutputTemplatePathSeparator,
            ),
            (
                "..dots.%(ext)s",
                DownloadRequestError::OutputTemplateParentDirectory,
            ),
            (
                "% (ext)s",
                DownloadRequestError::OutputTemplateInvalidPlaceholder,
            ),
            (
                "%(filepath)s.%(ext)s",
                DownloadRequestError::OutputTemplateInvalidPlaceholder,
            ),
            (
                "stray%.%(ext)s",
                DownloadRequestError::OutputTemplateInvalidPlaceholder,
            ),
            (
                "bad:name.%(ext)s",
                DownloadRequestError::OutputTemplateForbiddenCharacter,
            ),
            (
                "bad*name.%(ext)s",
                DownloadRequestError::OutputTemplateForbiddenCharacter,
            ),
            (
                "no-extension",
                DownloadRequestError::OutputTemplateMissingExtension,
            ),
            (
                "tab\there.%(ext)s",
                DownloadRequestError::OutputTemplateControlCharacters,
            ),
            (
                "video-name-without-ext",
                DownloadRequestError::OutputTemplateMissingExtension,
            ),
        ];
        for (template, expected) in cases {
            let request = base().with_output_template(template);
            assert_eq!(
                download_args(&request),
                Err(DownloadEngineError::InvalidRequest(expected)),
                "template: {template:?}"
            );
        }
        let too_long = format!("{}.%(ext)s", "a".repeat(MAX_OUTPUT_TEMPLATE_CHARS));
        assert_eq!(
            download_args(&base().with_output_template(too_long)),
            Err(DownloadEngineError::InvalidRequest(
                DownloadRequestError::OutputTemplateTooLong {
                    max_chars: MAX_OUTPUT_TEMPLATE_CHARS
                }
            ))
        );

        let valid = base().with_output_template("عنوان - %(title)s [%(id)s].%(ext)s");
        assert!(download_args(&valid).is_ok());
        assert!(download_args(&base().with_output_template("%(ext)s")).is_ok());
    }

    #[test]
    fn parses_real_progress_fixture_with_two_phases_and_filepath() {
        let mut progress_lines = Vec::new();
        let mut filepaths = Vec::new();
        for line in PROGRESS_FIXTURE.lines() {
            match parse_stdout_line(line) {
                ParsedStdoutLine::Progress(progress) => progress_lines.push(progress),
                ParsedStdoutLine::FilePath(path) => filepaths.push(path),
                other => panic!("unexpected line classification for {line:?}: {other:?}"),
            }
        }
        assert_eq!(progress_lines.len(), 42);
        assert_eq!(filepaths, vec!["/downloads/sample-720p.mp4"]);

        let first = &progress_lines[0];
        assert_eq!(first.downloaded_bytes, Some(1024));
        assert_eq!(first.total_bytes, Some(17_593_076));
        assert_eq!(first.total_estimate_bytes, None);
        assert_eq!(first.speed_bps, Some(81_346));
        assert_eq!(first.eta_seconds, Some(216));
        let expected_first = 1024.0 / 17_593_076.0;
        assert!((first.fraction.expect("fraction") - expected_first).abs() < 1e-12);

        for progress in &progress_lines {
            let fraction = progress.fraction.expect("fixture lines have totals");
            assert!((0.0..=1.0).contains(&fraction));
        }

        let first_phase_end = &progress_lines[27];
        assert_eq!(first_phase_end.total_bytes, Some(17_593_076));
        assert_eq!(first_phase_end.fraction, Some(1.0));
        let eta_na_line = &progress_lines[28];
        assert_eq!(eta_na_line.total_bytes, Some(17_593_076));
        assert_eq!(eta_na_line.eta_seconds, None);
        assert_eq!(eta_na_line.fraction, Some(1.0));

        let second_phase_start = &progress_lines[29];
        assert_eq!(second_phase_start.downloaded_bytes, Some(1024));
        assert_eq!(second_phase_start.total_bytes, Some(3_449_447));
        assert!(second_phase_start.fraction.expect("fraction") < 0.01);
        let last = progress_lines.last().expect("last progress line");
        assert_eq!(last.downloaded_bytes, Some(3_449_447));
        assert_eq!(last.total_bytes, Some(3_449_447));
        assert_eq!(last.fraction, Some(1.0));
        assert_eq!(last.eta_seconds, None);
    }

    #[test]
    fn parses_progress_edge_case_fixture_with_na_and_estimate_fallbacks() {
        let parsed: Vec<DownloadProgress> = PROGRESS_EDGE_FIXTURE
            .lines()
            .map(|line| match parse_stdout_line(line) {
                ParsedStdoutLine::Progress(progress) => progress,
                other => panic!("unexpected classification: {other:?}"),
            })
            .collect();
        assert_eq!(parsed.len(), 6);

        assert_eq!(parsed[0].downloaded_bytes, Some(0));
        assert_eq!(parsed[0].total_bytes, None);
        assert_eq!(parsed[0].total_estimate_bytes, Some(1_048_576));
        assert_eq!(parsed[0].speed_bps, None);
        assert_eq!(parsed[0].eta_seconds, None);
        assert_eq!(parsed[0].fraction, Some(0.0));

        assert_eq!(parsed[1].downloaded_bytes, Some(262_144));
        assert_eq!(parsed[1].total_bytes, None);
        assert_eq!(parsed[1].total_estimate_bytes, Some(1_048_576));
        assert_eq!(parsed[1].speed_bps, Some(131_073));
        assert_eq!(parsed[1].eta_seconds, Some(6));
        assert_eq!(parsed[1].fraction, Some(0.25));

        assert_eq!(parsed[2].total_bytes, Some(1_048_576));
        assert_eq!(parsed[2].total_estimate_bytes, None);
        assert_eq!(parsed[2].speed_bps, None);
        assert_eq!(parsed[2].eta_seconds, None);
        assert_eq!(parsed[2].fraction, Some(0.5));

        assert_eq!(parsed[4].fraction, Some(1.0));
        assert_eq!(parsed[5].speed_bps, None);
        assert_eq!(parsed[5].eta_seconds, None);
        assert_eq!(parsed[5].fraction, Some(1.0));
    }

    #[test]
    fn progress_parser_tolerates_malformed_missing_and_out_of_range_values() {
        assert_eq!(parse_progress_line("not a progress line"), None);
        assert_eq!(
            parse_progress_line("downloaded=1"),
            Some(DownloadProgress {
                downloaded_bytes: Some(1),
                total_bytes: None,
                total_estimate_bytes: None,
                speed_bps: None,
                eta_seconds: None,
                fraction: None,
            })
        );

        let malformed = parse_progress_line(
            "downloaded=abc total=NaN total_est= speed=inf eta=-5 unknown=value",
        )
        .expect("known keys make it a progress line");
        assert_eq!(malformed.downloaded_bytes, None);
        assert_eq!(malformed.total_bytes, None);
        assert_eq!(malformed.total_estimate_bytes, None);
        assert_eq!(malformed.speed_bps, None);
        assert_eq!(malformed.eta_seconds, None);
        assert_eq!(malformed.fraction, None);

        let reordered = parse_progress_line(
            "eta=2 speed=512 total=2048 downloaded=1024 total_est=NA extra=ignored",
        )
        .expect("reordered progress parses");
        assert_eq!(reordered.downloaded_bytes, Some(1024));
        assert_eq!(reordered.total_bytes, Some(2048));
        assert_eq!(reordered.total_estimate_bytes, None);
        assert_eq!(reordered.speed_bps, Some(512));
        assert_eq!(reordered.eta_seconds, Some(2));
        assert_eq!(reordered.fraction, Some(0.5));

        let over_total = parse_progress_line("downloaded=200 total=100 total_est=NA speed=1 eta=0")
            .expect("progress parses");
        assert_eq!(over_total.fraction, Some(1.0));

        let zero_total = parse_progress_line("downloaded=0 total=0 total_est=NA speed=NA eta=NA")
            .expect("progress parses");
        assert_eq!(zero_total.fraction, None);

        let negative_total =
            parse_progress_line("downloaded=5 total=-10 total_est=NA speed=NA eta=NA")
                .expect("progress parses");
        assert_eq!(negative_total.total_bytes, None);
        assert_eq!(negative_total.fraction, None);

        let unknown_only = parse_progress_line("foo=bar downloadedness=2");
        assert_eq!(unknown_only, None);
    }

    #[test]
    fn parses_stage_lines_filepath_variants_and_ignores_free_text() {
        assert_eq!(
            parse_stdout_line("[Merger] Merging formats into \"/tmp/out.mp4\""),
            ParsedStdoutLine::Stage(DownloadStage::Muxing)
        );
        assert_eq!(
            parse_stdout_line("[ffmpeg] Merging formats"),
            ParsedStdoutLine::Stage(DownloadStage::Muxing)
        );
        assert_eq!(
            parse_stdout_line("[ExtractAudio] Destination: /tmp/out.m4a"),
            ParsedStdoutLine::Stage(DownloadStage::Processing)
        );
        assert_eq!(
            parse_stdout_line("[VideoConvertor] Converting video"),
            ParsedStdoutLine::Stage(DownloadStage::Processing)
        );
        assert_eq!(
            parse_stdout_line("[VideoRemuxer] Remuxing video"),
            ParsedStdoutLine::Stage(DownloadStage::Processing)
        );
        assert_eq!(
            parse_stdout_line("[download] Destination: /tmp/out.mp4"),
            ParsedStdoutLine::Ignored
        );
        assert_eq!(
            parse_stdout_line("[youtube] Extracting URL"),
            ParsedStdoutLine::Ignored
        );
        assert_eq!(
            parse_stdout_line("filepath=/downloads/sample.mp4"),
            ParsedStdoutLine::FilePath("/downloads/sample.mp4".to_owned())
        );
        assert_eq!(
            parse_stdout_line("/downloads/raw-path.mp4"),
            ParsedStdoutLine::FilePath("/downloads/raw-path.mp4".to_owned())
        );
        assert_eq!(
            parse_stdout_line("C:\\Users\\test\\video.mp4"),
            ParsedStdoutLine::FilePath("C:\\Users\\test\\video.mp4".to_owned())
        );
        assert_eq!(
            parse_stdout_line("ملف محلي بدون صيغة"),
            ParsedStdoutLine::Ignored
        );
        assert_eq!(parse_stdout_line(""), ParsedStdoutLine::Ignored);
    }

    #[test]
    fn verify_final_path_accepts_files_inside_dest_and_normalizes() {
        let temp = TempDir::new("verify-ok");
        let dest = temp.path().join("dest");
        let file = temp.write_file("dest/video.mp4", b"data");
        assert!(file.is_file());

        let verified = verify_final_path(&dest, file.to_str().unwrap()).expect("inside dest");
        assert_eq!(verified, file);
        assert!(verified.starts_with(&dest));

        let dotted_dest = temp.path().join("dest/./nested/..");
        let verified = verify_final_path(&dotted_dest, file.to_str().unwrap())
            .expect("dotted dest normalizes");
        assert_eq!(verified, file);
    }

    #[test]
    fn verify_final_path_rejects_escape_parent_missing_and_non_file_paths() {
        let temp = TempDir::new("verify-reject");
        let dest = temp.path().join("dest");
        let inside = temp.write_file("dest/inside.mp4", b"data");
        let outside = temp.write_file("outside.mp4", b"data");
        let sibling = temp.write_file("dest_evil/evil.mp4", b"data");
        let nested_dir = temp.path().join("dest/folder");
        fs::create_dir_all(&nested_dir).expect("create nested dir");

        assert_eq!(
            verify_final_path(&dest, outside.to_str().unwrap()),
            Err(DownloadEngineError::PathOutsideRoot)
        );
        assert_eq!(
            verify_final_path(&dest, sibling.to_str().unwrap()),
            Err(DownloadEngineError::PathOutsideRoot)
        );
        let with_dotdot = format!("{}/../outside.mp4", dest.display());
        assert_eq!(
            verify_final_path(&dest, &with_dotdot),
            Err(DownloadEngineError::PathOutsideRoot)
        );
        let internal_dotdot = format!("{}/folder/../inside.mp4", dest.display());
        assert_eq!(
            verify_final_path(&dest, &internal_dotdot),
            Err(DownloadEngineError::PathOutsideRoot),
            "any parent-dir segment is rejected"
        );
        assert_eq!(
            verify_final_path(&dest, "inside.mp4"),
            Err(DownloadEngineError::PathOutsideRoot)
        );
        assert_eq!(
            verify_final_path(&dest, ""),
            Err(DownloadEngineError::PathOutsideRoot)
        );
        let control = format!("{}\u{0000}", inside.display());
        assert_eq!(
            verify_final_path(&dest, &control),
            Err(DownloadEngineError::PathOutsideRoot)
        );
        assert_eq!(
            verify_final_path(&dest, dest.to_str().unwrap()),
            Err(DownloadEngineError::FinalFileInvalid)
        );
        assert_eq!(
            verify_final_path(&dest, nested_dir.to_str().unwrap()),
            Err(DownloadEngineError::FinalFileInvalid)
        );
        let missing = dest.join("missing.mp4");
        assert_eq!(
            verify_final_path(&dest, missing.to_str().unwrap()),
            Err(DownloadEngineError::FinalFileInvalid)
        );
    }

    #[cfg(unix)]
    #[test]
    fn verify_final_path_rejects_symlink_escaping_destination() {
        use std::os::unix::fs::symlink;

        let temp = TempDir::new("verify-symlink");
        let dest = temp.path().join("dest");
        fs::create_dir_all(&dest).expect("create dest");
        let outside = temp.write_file("outside.mp4", b"data");
        let link = dest.join("link.mp4");
        symlink(&outside, &link).expect("create symlink");

        assert_eq!(
            verify_final_path(&dest, link.to_str().unwrap()),
            Err(DownloadEngineError::PathOutsideRoot)
        );
    }

    #[test]
    fn classifies_all_sanitized_download_stderr_fixtures_to_stable_codes() {
        let cases = [
            (PRIVATE_STDERR, ErrorCode::VideoPrivate),
            (UNAVAILABLE_STDERR, ErrorCode::VideoUnavailable),
            (DELETED_STDERR, ErrorCode::VideoDeleted),
            (SIGN_IN_STDERR, ErrorCode::YoutubeSignInRequired),
            (NETWORK_STDERR, ErrorCode::Network),
            (INVALID_URL_STDERR, ErrorCode::InvalidUrl),
            (FORMAT_UNAVAILABLE_STDERR, ErrorCode::EngineProcessFailed),
            (GENERIC_STDERR, ErrorCode::EngineProcessFailed),
            (GEO_BLOCKED_STDERR, ErrorCode::GeoBlocked),
            (LIVE_EVENT_STDERR, ErrorCode::LiveUnsupported),
            (PLAYLIST_PRIVATE_STDERR, ErrorCode::EngineProcessFailed),
            (PLAYLIST_NOT_FOUND_STDERR, ErrorCode::EngineProcessFailed),
            (PLAYLIST_EMPTY_STDERR, ErrorCode::EngineProcessFailed),
        ];
        for (stderr, expected) in cases {
            assert_eq!(
                classify_download_stderr(stderr),
                expected,
                "stderr: {stderr}"
            );
        }

        let inline_cases = [
            (
                "ERROR: Requested format is not available. Use --list-formats",
                ErrorCode::EngineProcessFailed,
            ),
            (
                "ERROR: [Errno 28] No space left on device",
                ErrorCode::DiskFull,
            ),
            (
                "ERROR: unable to open for writing: Permission denied",
                ErrorCode::PermissionDenied,
            ),
            (
                "ERROR: ffmpeg is not installed. Please install it",
                ErrorCode::FfmpegNotInstalled,
            ),
            ("ERROR: Interrupted by user", ErrorCode::Canceled),
            (
                "ERROR: [youtube] x: Private video. Sign in if allowed",
                ErrorCode::VideoPrivate,
            ),
            (
                "ERROR: [youtube] x: Video unavailable. This video is not available in your region",
                ErrorCode::GeoBlocked,
            ),
            (
                "ERROR: [youtube] x: This live event will begin in 2 hours",
                ErrorCode::LiveUnsupported,
            ),
            (
                "ERROR: [youtube] x: Something unexpected happened",
                ErrorCode::EngineProcessFailed,
            ),
        ];
        for (stderr, expected) in inline_cases {
            assert_eq!(
                classify_download_stderr(stderr),
                expected,
                "stderr: {stderr}"
            );
        }
    }

    #[test]
    fn adapter_rejects_invalid_requests_before_spawning() {
        let runner = MockStreamingRunner::new(Vec::new(), Vec::new());
        let adapter = DownloadEngineAdapter::new(runner.clone());
        let cases = [
            (
                DownloadRequest::new("short", FormatPreset::AudioM4a, "/tmp/out"),
                DownloadEngineError::InvalidVideoId(YouTubeUrlError::InvalidVideoId),
            ),
            (
                DownloadRequest::new("jNQXAC9IVRw", FormatPreset::AudioM4a, "relative"),
                DownloadEngineError::InvalidRequest(DownloadRequestError::DestDirNotAbsolute),
            ),
            (
                DownloadRequest::new("jNQXAC9IVRw", FormatPreset::P720, "/tmp/out"),
                DownloadEngineError::FfmpegRequired,
            ),
            (
                DownloadRequest::new("jNQXAC9IVRw", FormatPreset::AudioM4a, "/tmp/out")
                    .with_output_template("../bad.%(ext)s"),
                DownloadEngineError::InvalidRequest(
                    DownloadRequestError::OutputTemplatePathSeparator,
                ),
            ),
        ];
        for (request, expected) in cases {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("tokio runtime");
            let error = runtime
                .block_on(adapter.download(request))
                .expect_err("request must be rejected");
            assert_eq!(error, expected);
        }
        assert!(runner.requests().is_empty(), "no process may be spawned");
    }

    #[tokio::test]
    async fn adapter_streams_events_and_verifies_reported_path_inside_dest() {
        let temp = TempDir::new("adapter-success");
        let dest = temp.path().join("dest");
        let file = temp.write_file("dest/Me at the zoo [jNQXAC9IVRw].mp4", b"video bytes");
        let lines = vec![
            stdout_line("downloaded=1024 total=4096 total_est=NA speed=1024.4 eta=3"),
            stdout_line("downloaded=4096 total=4096 total_est=NA speed=NA eta=NA"),
            stdout_line("[Merger] Merging formats into \"/tmp/ignored.mp4\""),
            stdout_line("[ffmpeg] Merging formats"),
            stdout_line(&format!("filepath={}", file.display())),
            ProcessLine {
                stream: ProcessStream::Stderr,
                line: "raw stderr must not be forwarded".to_owned(),
            },
        ];
        let runner = MockStreamingRunner::new(lines, vec![success_output(b"")]);
        let adapter = DownloadEngineAdapter::new(runner.clone())
            .with_binary("/opt/fetchly-test/yt-dlp")
            .with_timeout(Duration::from_secs(7));
        assert_eq!(adapter.binary(), Path::new("/opt/fetchly-test/yt-dlp"));
        assert_eq!(adapter.timeout(), Duration::from_secs(7));

        let events = Arc::new(Mutex::new(Vec::<DownloadEvent>::new()));
        let sink = Arc::clone(&events);
        let observer: Arc<dyn DownloadObserver> = Arc::new(move |event: DownloadEvent| {
            sink.lock().expect("events lock").push(event);
        });
        let token = CancellationToken::new();
        let request = video_request(FormatPreset::P720, &dest);

        let result = adapter
            .download_with_events(request, Some(token.clone()), Some(observer))
            .await
            .expect("download succeeds");
        assert_eq!(result.final_path, file);
        assert_eq!(result.exit_code, Some(0));

        let requests = runner.requests();
        assert_eq!(requests.len(), 1);
        let process_request = &requests[0];
        assert_eq!(
            process_request.program,
            PathBuf::from("/opt/fetchly-test/yt-dlp")
        );
        assert_eq!(process_request.timeout, Duration::from_secs(7));
        let request_token = process_request
            .cancel
            .clone()
            .expect("cancel token forwarded");
        token.cancel();
        assert!(request_token.is_cancelled());
        let args: Vec<String> = process_request
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            args_strings(&video_request(FormatPreset::P720, &dest))
        );

        let recorded = events.lock().expect("events lock").clone();
        assert_eq!(recorded.len(), 3, "events: {recorded:?}");
        match &recorded[0] {
            DownloadEvent::Progress(progress) => {
                assert_eq!(progress.downloaded_bytes, Some(1024));
                assert_eq!(progress.total_bytes, Some(4096));
                assert_eq!(progress.speed_bps, Some(1024));
                assert_eq!(progress.eta_seconds, Some(3));
                assert_eq!(progress.fraction, Some(0.25));
            }
            other => panic!("expected progress, got {other:?}"),
        }
        match &recorded[1] {
            DownloadEvent::Progress(progress) => {
                assert_eq!(progress.fraction, Some(1.0));
                assert_eq!(progress.speed_bps, None);
            }
            other => panic!("expected progress, got {other:?}"),
        }
        assert_eq!(
            recorded[2],
            DownloadEvent::StageChanged(DownloadStage::Muxing)
        );
    }

    #[tokio::test]
    async fn adapter_falls_back_to_captured_stdout_for_filepath() {
        let temp = TempDir::new("stdout-fallback");
        let dest = temp.path().join("dest");
        let file = temp.write_file("dest/video.mp4", b"data");
        let stdout = format!(
            "downloaded=1 total=2 total_est=NA speed=1 eta=1\nfilepath={}\n",
            file.display()
        );
        let runner = MockStreamingRunner::new(Vec::new(), vec![success_output(stdout.as_bytes())]);
        let adapter = DownloadEngineAdapter::new(runner);
        let result = adapter
            .download(DownloadRequest::new(
                "jNQXAC9IVRw",
                FormatPreset::AudioM4a,
                &dest,
            ))
            .await
            .expect("fallback parses stdout filepath");
        assert_eq!(result.final_path, file);
        assert_eq!(result.exit_code, Some(0));
    }

    #[tokio::test]
    async fn adapter_classifies_failures_and_never_exposes_raw_stderr() {
        let temp = TempDir::new("adapter-errors");
        let dest = temp.path().join("dest");
        fs::create_dir_all(&dest).expect("create dest");

        for (stderr, expected_code) in [
            (PRIVATE_STDERR, ErrorCode::VideoPrivate),
            (UNAVAILABLE_STDERR, ErrorCode::VideoUnavailable),
            (DELETED_STDERR, ErrorCode::VideoDeleted),
            (SIGN_IN_STDERR, ErrorCode::YoutubeSignInRequired),
            (NETWORK_STDERR, ErrorCode::Network),
            (INVALID_URL_STDERR, ErrorCode::InvalidUrl),
            (FORMAT_UNAVAILABLE_STDERR, ErrorCode::EngineProcessFailed),
            (GENERIC_STDERR, ErrorCode::EngineProcessFailed),
            (GEO_BLOCKED_STDERR, ErrorCode::GeoBlocked),
            (LIVE_EVENT_STDERR, ErrorCode::LiveUnsupported),
        ] {
            let runner = MockStreamingRunner::new(
                Vec::new(),
                vec![Ok(failure_output(stderr.as_bytes(), 1))],
            );
            let adapter = DownloadEngineAdapter::new(runner);
            let error = adapter
                .download(DownloadRequest::new(
                    "jNQXAC9IVRw",
                    FormatPreset::AudioM4a,
                    &dest,
                ))
                .await
                .expect_err("engine failure must propagate");
            assert_eq!(
                error,
                DownloadEngineError::EngineFailed {
                    code: expected_code,
                    exit_code: Some(1),
                }
            );
            let message = error.to_string();
            assert!(!message.contains("ERROR:"));
            assert!(!message.contains("Sign in"));
            assert!(!message.contains("getaddrinfo"));
        }

        // Exit code 130 (self-interrupted) maps to Canceled.
        let runner = MockStreamingRunner::new(
            Vec::new(),
            vec![Ok(failure_output(b"ERROR: Interrupted by user\n", 130))],
        );
        let adapter = DownloadEngineAdapter::new(runner);
        assert_eq!(
            adapter
                .download(DownloadRequest::new(
                    "jNQXAC9IVRw",
                    FormatPreset::AudioM4a,
                    &dest,
                ))
                .await,
            Err(DownloadEngineError::Process(ProcessError::Canceled))
        );

        // Runner-level errors propagate unchanged.
        for process_error in [
            ProcessError::Timeout,
            ProcessError::Canceled,
            ProcessError::NotInstalled,
            ProcessError::NotExecutable,
        ] {
            let runner = MockStreamingRunner::new(Vec::new(), vec![Err(process_error.clone())]);
            let adapter = DownloadEngineAdapter::new(runner);
            assert_eq!(
                adapter
                    .download(DownloadRequest::new(
                        "jNQXAC9IVRw",
                        FormatPreset::AudioM4a,
                        &dest,
                    ))
                    .await,
                Err(DownloadEngineError::Process(process_error))
            );
        }
    }

    #[tokio::test]
    async fn adapter_rejects_missing_outside_and_invalid_final_paths() {
        let temp = TempDir::new("adapter-bad-path");
        let dest = temp.path().join("dest");
        fs::create_dir_all(&dest).expect("create dest");
        let outside = temp.write_file("outside.mp4", b"data");
        let missing = dest.join("missing.mp4");

        let request = || DownloadRequest::new("jNQXAC9IVRw", FormatPreset::AudioM4a, &dest);

        let runner = MockStreamingRunner::new(Vec::new(), vec![success_output(b"")]);
        let adapter = DownloadEngineAdapter::new(runner);
        assert_eq!(
            adapter.download(request()).await,
            Err(DownloadEngineError::MissingFinalPath)
        );

        let runner = MockStreamingRunner::new(
            vec![stdout_line(&format!("filepath={}", outside.display()))],
            vec![success_output(b"")],
        );
        let adapter = DownloadEngineAdapter::new(runner);
        assert_eq!(
            adapter.download(request()).await,
            Err(DownloadEngineError::PathOutsideRoot)
        );

        let runner = MockStreamingRunner::new(
            vec![stdout_line(&format!("filepath={}", missing.display()))],
            vec![success_output(b"")],
        );
        let adapter = DownloadEngineAdapter::new(runner);
        assert_eq!(
            adapter.download(request()).await,
            Err(DownloadEngineError::FinalFileInvalid)
        );

        let empty_path =
            MockStreamingRunner::new(vec![stdout_line("filepath=")], vec![success_output(b"")]);
        let adapter = DownloadEngineAdapter::new(empty_path);
        assert_eq!(
            adapter.download(request()).await,
            Err(DownloadEngineError::PathOutsideRoot)
        );
    }

    fn session_cookie(name: &str) -> SessionCookie {
        SessionCookie {
            name: name.to_owned(),
            value: "secret-value".to_owned(),
            domain: ".youtube.com".to_owned(),
            include_subdomains: true,
            path: "/".to_owned(),
            secure: true,
            http_only: true,
            expires_unix: 0,
        }
    }

    #[test]
    fn download_args_include_only_the_explicit_temporary_cookie_file() {
        let cookie_file = TemporaryCookieFile::create(&[session_cookie("SID")]).unwrap();
        let request = DownloadRequest::new("jNQXAC9IVRw", FormatPreset::AudioM4a, "/tmp/out")
            .with_cookies_file(cookie_file.path());
        let args = args_strings(&request);
        let position = args
            .iter()
            .position(|arg| arg == "--cookies")
            .expect("--cookies flag");
        assert_eq!(
            args[position + 1],
            cookie_file.path().to_string_lossy().into_owned()
        );
        assert_eq!(
            args.iter()
                .filter(|arg| arg.as_str() == "--cookies")
                .count(),
            1
        );
        assert!(!args.iter().any(|arg| arg == "--cookies-from-browser"));
        assert_eq!(
            args.last().map(String::as_str),
            Some("https://www.youtube.com/watch?v=jNQXAC9IVRw")
        );
        assert_eq!(
            args.get(args.len().saturating_sub(2)).map(String::as_str),
            Some("--")
        );
        for (flag, value) in [
            ("--js-runtimes", "node"),
            ("--js-runtimes", "bun"),
            ("--js-runtimes", "deno"),
            ("--js-runtimes", "quickjs"),
            ("--remote-components", "ejs:github"),
        ] {
            assert!(
                args.windows(2)
                    .any(|window| window[0].as_str() == flag && window[1].as_str() == value),
                "authenticated args missing {flag} {value}"
            );
        }
        assert!(
            !args.iter().any(|arg| arg.contains("secret-value")),
            "cookie values must never enter process arguments"
        );

        let default_args = args_strings(&DownloadRequest::new(
            "jNQXAC9IVRw",
            FormatPreset::AudioM4a,
            "/tmp/out",
        ));
        assert!(!default_args.iter().any(|arg| arg == "--cookies"));
        assert!(
            !default_args
                .iter()
                .any(|arg| arg == "--js-runtimes" || arg == "--remote-components"),
            "public/no-cookie args must stay free of JS-runtime/solver flags"
        );
    }

    #[test]
    fn download_args_reject_invalid_cookie_file_paths() {
        let dest = Path::new("/tmp/out");
        let cases = [
            (
                PathBuf::from("relative/cookies.txt"),
                SessionFileError::NotAbsolute,
            ),
            (
                PathBuf::from("/tmp/nonexistent-fetchly-cookies.txt"),
                SessionFileError::Missing,
            ),
            (std::env::temp_dir(), SessionFileError::NotRegularFile),
            (PathBuf::from("/"), SessionFileError::FilesystemRoot),
            (
                PathBuf::from("/tmp/../cookies.txt"),
                SessionFileError::ParentTraversal,
            ),
        ];
        for (path, expected) in cases {
            let request = DownloadRequest::new("jNQXAC9IVRw", FormatPreset::AudioM4a, dest)
                .with_cookies_file(path);
            assert_eq!(
                download_args(&request),
                Err(DownloadEngineError::InvalidRequest(
                    DownloadRequestError::SessionFile(expected)
                ))
            );
        }
        assert_eq!(
            DownloadRequestError::SessionFile(SessionFileError::Missing).field(),
            "cookies"
        );
    }
}
