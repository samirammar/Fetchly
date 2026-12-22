//! Isolated `yt-dlp` video metadata adapter (T-202).
//!
//! The adapter validates input through the authoritative T-201 parser, runs
//! `yt-dlp` through the shell-free [`ProcessRunner`] with the exact metadata
//! argument shape, and parses its JSON into the shared [`VideoInfo`] DTO. Raw
//! `yt-dlp` format objects and stderr never leave this module.
//!
//! # Derivation rules
//!
//! - **ID**: `id` must be a string accepted by
//!   [`fetchly_shared::media::is_valid_video_id`] and must match the video ID
//!   of the requested canonical URL; otherwise the output is a parse error.
//! - **Title**: `title` string, or `""` when missing/non-string.
//! - **Channel**: first non-empty of `channel`, then `uploader`; `None` when
//!   neither is a non-empty string.
//! - **Duration**: `duration` numeric seconds rounded to the nearest whole
//!   second and converted to `u32` (non-numeric, negative, non-finite, or
//!   out-of-range values become `None`). Always `None` for `Live` and
//!   `Scheduled` statuses.
//! - **Thumbnail**: always derived from the validated video ID as
//!   `https://i.ytimg.com/vi/<id>/hqdefault.jpg`; engine-provided `thumbnail`
//!   or `thumbnails` URLs are ignored.
//! - **Status**: evaluated in this priority order:
//!   1. `live_status == "is_live"` / `"post_live"` or `is_live == true` -> `Live`.
//!   2. `live_status == "is_upcoming"` or `is_upcoming == true` -> `Scheduled`.
//!   3. `availability` in `private`, `premium`, `subscriber_only`, `needs_auth`,
//!      or `unavailable` -> `Unavailable`. When the metadata was fetched with
//!      the app's authorized session cookies, `subscriber_only` and `premium`
//!      are accepted as `Available` because `yt-dlp` only returns formats for
//!      content the signed-in account is entitled to access; `private`,
//!      `needs_auth`, and `unavailable` stay restricted.
//!   4. The input URL used a `/live/<id>` path (T-201 `is_live`) -> `Live`.
//!   5. Otherwise -> `Available` (including `live_status == "was_live"` and
//!      `"not_live"` when the URL is not a `/live/` URL).
//! - **Available heights**: usable video formats from `formats` with a positive
//!   integer `height` that fits `u16`, deduplicated and sorted descending.
//!   Formats with `has_drm == true`, storyboard formats (`ext == "mhtml"`,
//!   `protocol == "mhtml"`, `format_note` containing `storyboard`, or an `sbN`
//!   format ID), and formats without an actual height are ignored. A format is
//!   a video format when `vcodec` is a non-`"none"` string (falling back to
//!   `video_ext` and then to the presence of a height when codec fields are
//!   absent); audio-only formats are likewise detected from `acodec`/`audio_ext`.
//! - **Audio-only M4A**: `true` when at least one non-DRM audio-only format has
//!   `ext == "m4a"`.
//! - **Requires muxing**: `true` when any non-DRM audio-only stream exists
//!   (any container) and at least one offered height has a usable video-only
//!   format but no muxed (video + audio) format at the same height. Heights
//!   that offer a muxed format do not require muxing.
//!
//! Quality indicators describe the streams the engine listed in `formats`.
//! Consumers must still check `status == VideoStatus::Available` before
//! offering downloads, because v1 never downloads live, scheduled, or
//! unavailable videos.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use fetchly_shared::media::is_valid_video_id;
use fetchly_shared::{ErrorCode, VideoInfo, VideoStatus};
use serde_json::Value;

use crate::adapters::process_runner::{
    CancellationToken, ProcessError, ProcessRequest, ProcessRunner, TokioProcessRunner,
};
use crate::domain::youtube_url::{YouTubeUrlError, parse_youtube_url};
use crate::errors::classify::{
    StderrContext, classify_engine_failure, classify_stderr, log_classified_failure,
};
use crate::services::youtube_session::{
    SESSION_ENGINE_ARGS, SessionFileError, validate_cookie_file_path,
};

/// Default timeout for single-video metadata extraction (shorter than T-203
/// playlist metadata).
pub const DEFAULT_METADATA_TIMEOUT: Duration = Duration::from_secs(30);
/// Additional timeout for authenticated metadata extraction, which may need
/// to run the JavaScript challenge solver before YouTube returns formats.
pub const AUTHENTICATED_METADATA_TIMEOUT: Duration = Duration::from_secs(90);
/// Maximum captured metadata JSON size (16 MiB) for large video metadata.
pub const MAX_METADATA_STDOUT_BYTES: usize = 16 * 1024 * 1024;

/// Default executable name resolved from `PATH` until T-301 adds engine
/// discovery and user-configured paths.
pub const DEFAULT_YTDLP_BINARY: &str = "yt-dlp";

/// Exact fixed flags passed before `-- <canonical_url>`.
pub const METADATA_FLAGS: [&str; 5] = [
    "--ignore-config",
    "--dump-single-json",
    "--no-playlist",
    "--skip-download",
    "--no-warnings",
];

/// Host used for core-built thumbnails.
pub const THUMBNAIL_HOST: &str = "https://i.ytimg.com";

/// Errors returned by the video metadata adapter.
///
/// Raw stderr is never stored here; classification produces a stable
/// [`ErrorCode`] only.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VideoMetadataError {
    /// The input URL failed T-201 parsing/validation.
    #[error(transparent)]
    InvalidUrl(#[from] YouTubeUrlError),
    /// The input is a valid YouTube playlist URL without a video.
    #[error("the URL does not reference a video")]
    NotAVideo,
    /// The process runner failed before producing a usable exit status.
    #[error(transparent)]
    Process(#[from] ProcessError),
    /// The engine exited unsuccessfully; `code` is the stable classification.
    #[error("the metadata engine reported an error")]
    EngineFailed {
        /// Stable UI-safe error code derived from sanitized stderr patterns.
        code: ErrorCode,
        /// Exit code for sanitized diagnostics.
        exit_code: Option<i32>,
    },
    /// Engine stdout was not valid video metadata (or had an invalid ID).
    #[error("the metadata output could not be parsed")]
    Parse,
    /// Engine metadata was valid but described a different video ID.
    #[error("the metadata output described a different video")]
    VideoIdMismatch,
    /// A core-supplied temporary session cookie file path was invalid.
    #[error(transparent)]
    SessionFile(#[from] SessionFileError),
}

/// Builds the exact metadata argument array for a canonical video URL.
///
/// Callers must pass a T-201 canonical URL; `--` always terminates options so
/// the URL can never be interpreted as an engine flag.
pub fn metadata_args(canonical_url: &str) -> Vec<OsString> {
    METADATA_FLAGS
        .into_iter()
        .chain(["--", canonical_url])
        .map(OsString::from)
        .collect()
}

/// Builds the metadata argument array for a canonical video URL with an
/// optional core-created temporary cookie jar (`--cookies <path>`) used only
/// for authorized authenticated runs.
///
/// The cookie file path is validated (absolute, non-symlink regular file, no
/// traversal/control characters); cookie values are never accepted here.
pub fn metadata_args_with_session(
    canonical_url: &str,
    cookies_file: Option<&Path>,
) -> Result<Vec<OsString>, SessionFileError> {
    let Some(cookies_file) = cookies_file else {
        return Ok(metadata_args(canonical_url));
    };
    let validated = validate_cookie_file_path(cookies_file)?;
    let mut args: Vec<OsString> = METADATA_FLAGS.into_iter().map(OsString::from).collect();
    args.push(OsString::from("--cookies"));
    args.push(validated.into_os_string());
    args.extend(SESSION_ENGINE_ARGS.into_iter().map(OsString::from));
    args.push(OsString::from("--"));
    args.push(OsString::from(canonical_url));
    Ok(args)
}

/// Builds the only allowed thumbnail URL for a validated video ID.
pub fn thumbnail_url(video_id: &str) -> Option<String> {
    is_valid_video_id(video_id).then(|| format!("{THUMBNAIL_HOST}/vi/{video_id}/hqdefault.jpg"))
}

/// Video metadata adapter with an injectable process runner.
#[derive(Clone)]
pub struct YoutubeMetadataAdapter {
    runner: Arc<dyn ProcessRunner>,
    binary: PathBuf,
    timeout: Duration,
}

impl YoutubeMetadataAdapter {
    /// Creates an adapter with the default `yt-dlp` binary name and timeout.
    pub fn new(runner: Arc<dyn ProcessRunner>) -> Self {
        Self {
            runner,
            binary: PathBuf::from(DEFAULT_YTDLP_BINARY),
            timeout: DEFAULT_METADATA_TIMEOUT,
        }
    }

    /// Creates an adapter using the production [`TokioProcessRunner`].
    pub fn production() -> Self {
        Self::new(Arc::new(TokioProcessRunner::new()))
    }

    /// Overrides the engine executable path (used by tests and later by the
    /// T-301 engine manager).
    pub fn with_binary(mut self, binary: impl Into<PathBuf>) -> Self {
        self.binary = binary.into();
        self
    }

    /// Overrides the metadata extraction timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Returns the executable path/name used for engine invocations.
    pub fn binary(&self) -> &Path {
        &self.binary
    }

    /// Returns the configured metadata timeout.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Fetches metadata for a single YouTube video URL.
    pub async fn fetch_video_info(&self, raw_url: &str) -> Result<VideoInfo, VideoMetadataError> {
        self.fetch_video_info_cancellable(raw_url, None).await
    }

    /// Fetches metadata with cooperative cancellation.
    pub async fn fetch_video_info_cancellable(
        &self,
        raw_url: &str,
        cancel: Option<CancellationToken>,
    ) -> Result<VideoInfo, VideoMetadataError> {
        self.fetch_video_info_with_session(raw_url, cancel, None)
            .await
    }

    /// Fetches metadata with cooperative cancellation and an optional
    /// core-created temporary session cookie file for authorized private
    /// content. Without a cookie file this is identical to the public-only
    /// path.
    pub async fn fetch_video_info_with_session(
        &self,
        raw_url: &str,
        cancel: Option<CancellationToken>,
        cookies_file: Option<&Path>,
    ) -> Result<VideoInfo, VideoMetadataError> {
        let parsed = parse_youtube_url(raw_url)?;
        let expected_id = parsed.video_id.ok_or(VideoMetadataError::NotAVideo)?;
        let canonical_url = parsed
            .canonical_video_url
            .ok_or(VideoMetadataError::NotAVideo)?;
        let args = metadata_args_with_session(&canonical_url, cookies_file)?;
        let authenticated = cookies_file.is_some();
        let timeout = if authenticated {
            self.timeout.max(AUTHENTICATED_METADATA_TIMEOUT)
        } else {
            self.timeout
        };

        let mut request = ProcessRequest::new(&self.binary)
            .args(args)
            .timeout(timeout)
            .max_stdout_bytes(MAX_METADATA_STDOUT_BYTES);
        if let Some(token) = cancel {
            request = request.cancel_token(token);
        }

        let output = self.runner.run(request).await?;
        if !output.status.success {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let code =
                classify_engine_failure(&stderr, output.status.code, StderrContext::Metadata);
            log_classified_failure(StderrContext::Metadata, code, output.status.code);
            return Err(VideoMetadataError::EngineFailed {
                code,
                exit_code: output.status.code,
            });
        }

        let info = parse_video_info_with_access(&output.stdout, parsed.is_live, authenticated)?;
        if info.id != expected_id {
            return Err(VideoMetadataError::VideoIdMismatch);
        }
        Ok(info)
    }
}

/// Parses `yt-dlp --dump-single-json` output into the shared [`VideoInfo`].
///
/// `source_is_live_url` reflects the T-201 `/live/<id>` flag and forces `Live`
/// status unless engine metadata already classifies the video as `Scheduled`
/// or `Unavailable` (see module docs for the exact priority rules).
pub fn parse_video_info(
    raw: &[u8],
    source_is_live_url: bool,
) -> Result<VideoInfo, VideoMetadataError> {
    parse_video_info_with_access(raw, source_is_live_url, false)
}

/// Parses video metadata with an explicit authenticated-session flag.
///
/// Only when `authenticated` is true (the engine ran with the app's own
/// session cookie jar) are `subscriber_only` and `premium` availability values
/// accepted as `Available`; all other restricted values stay unavailable.
pub fn parse_video_info_with_access(
    raw: &[u8],
    source_is_live_url: bool,
    authenticated: bool,
) -> Result<VideoInfo, VideoMetadataError> {
    let value: Value = serde_json::from_slice(raw).map_err(|_| VideoMetadataError::Parse)?;
    if !value.is_object() {
        return Err(VideoMetadataError::Parse);
    }

    let id = string_field(&value, "id")
        .filter(|id| is_valid_video_id(id))
        .ok_or(VideoMetadataError::Parse)?;
    let title = string_field(&value, "title").unwrap_or_default();
    let channel = string_field(&value, "channel").or_else(|| string_field(&value, "uploader"));
    let status = derive_status(&value, source_is_live_url, authenticated);
    let duration_seconds = match status {
        VideoStatus::Live | VideoStatus::Scheduled => None,
        _ => value.get("duration").and_then(number_as_seconds),
    };
    let thumbnail_url = thumbnail_url(&id).ok_or(VideoMetadataError::Parse)?;
    let qualities = derive_qualities(&value);

    Ok(VideoInfo {
        id,
        title,
        channel,
        duration_seconds,
        thumbnail_url: Some(thumbnail_url),
        status,
        available_heights: qualities.available_heights,
        audio_only_available: qualities.audio_only_available,
        requires_muxing: qualities.requires_muxing,
    })
}

/// Maps sanitized `yt-dlp` stderr fragments to a stable shared [`ErrorCode`].
///
/// Delegates to the unified T-405 classifier in metadata context; matching
/// order and sanitization rules live in [`crate::errors::classify`].
pub fn classify_metadata_stderr(stderr: &str) -> ErrorCode {
    classify_stderr(stderr, StderrContext::Metadata)
}

fn string_field(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn number_as_seconds(value: &Value) -> Option<u32> {
    if let Some(integer) = value.as_u64() {
        return u32::try_from(integer).ok();
    }
    let float = value
        .as_f64()
        .filter(|number| number.is_finite() && *number >= 0.0)?;
    let rounded = float.round();
    if rounded > f64::from(u32::MAX) {
        return None;
    }
    Some(rounded as u32)
}

fn derive_status(value: &Value, source_is_live_url: bool, authenticated: bool) -> VideoStatus {
    let live_status = value
        .get("live_status")
        .and_then(Value::as_str)
        .map(str::to_ascii_lowercase);
    let is_live = value.get("is_live").and_then(Value::as_bool) == Some(true);
    let is_upcoming = value.get("is_upcoming").and_then(Value::as_bool) == Some(true);

    if is_live || matches!(live_status.as_deref(), Some("is_live" | "post_live")) {
        return VideoStatus::Live;
    }
    if is_upcoming || live_status.as_deref() == Some("is_upcoming") {
        return VideoStatus::Scheduled;
    }

    let availability = value
        .get("availability")
        .and_then(Value::as_str)
        .map(str::to_ascii_lowercase);
    let member_access =
        authenticated && matches!(availability.as_deref(), Some("premium" | "subscriber_only"));
    if availability
        .as_deref()
        .is_some_and(is_restricted_availability)
        && !member_access
    {
        return VideoStatus::Unavailable;
    }

    if source_is_live_url {
        return VideoStatus::Live;
    }

    VideoStatus::Available
}

fn is_restricted_availability(availability: &str) -> bool {
    matches!(
        availability,
        "private" | "premium" | "subscriber_only" | "needs_auth" | "unavailable"
    )
}

struct QualityIndicators {
    available_heights: Vec<u16>,
    audio_only_available: bool,
    requires_muxing: bool,
}

fn derive_qualities(value: &Value) -> QualityIndicators {
    let mut heights = BTreeSet::new();
    let mut muxed_heights = BTreeSet::new();
    let mut video_only_heights = BTreeSet::new();
    let mut audio_only_m4a = false;
    let mut any_audio_only = false;

    if let Some(formats) = value.get("formats").and_then(Value::as_array) {
        for format in formats {
            if !format.is_object() {
                continue;
            }
            if format.get("has_drm").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            if is_storyboard(format) {
                continue;
            }

            let ext = format
                .get("ext")
                .and_then(Value::as_str)
                .map(str::to_ascii_lowercase);
            let height = format.get("height").and_then(format_height);
            let has_video = has_video_stream(format, height);
            let has_audio = has_audio_stream(format, ext.as_deref(), has_video);

            if let (true, Some(height)) = (has_video, height) {
                heights.insert(height);
                if has_audio {
                    muxed_heights.insert(height);
                } else {
                    video_only_heights.insert(height);
                }
            }

            if !has_video && has_audio {
                any_audio_only = true;
                if ext.as_deref() == Some("m4a") {
                    audio_only_m4a = true;
                }
            }
        }
    }

    let requires_muxing = any_audio_only
        && heights
            .iter()
            .any(|height| video_only_heights.contains(height) && !muxed_heights.contains(height));

    QualityIndicators {
        available_heights: heights.into_iter().rev().collect(),
        audio_only_available: audio_only_m4a,
        requires_muxing,
    }
}

fn is_storyboard(format: &Value) -> bool {
    if format
        .get("ext")
        .and_then(Value::as_str)
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mhtml"))
    {
        return true;
    }
    if format
        .get("protocol")
        .and_then(Value::as_str)
        .is_some_and(|protocol| protocol.eq_ignore_ascii_case("mhtml"))
    {
        return true;
    }
    if format
        .get("format_note")
        .and_then(Value::as_str)
        .is_some_and(|note| note.to_ascii_lowercase().contains("storyboard"))
    {
        return true;
    }
    format
        .get("format_id")
        .and_then(Value::as_str)
        .is_some_and(|id| {
            let lower = id.to_ascii_lowercase();
            lower.strip_prefix("sb").is_some_and(|suffix| {
                !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit())
            })
        })
}

fn format_height(value: &Value) -> Option<u16> {
    if let Some(integer) = value.as_u64() {
        return u16::try_from(integer).ok().filter(|height| *height > 0);
    }
    let float = value
        .as_f64()
        .filter(|number| number.is_finite() && *number > 0.0 && number.fract() == 0.0)?;
    if float > f64::from(u16::MAX) {
        return None;
    }
    Some(float as u16)
}

/// Returns `Some(true/false)` when the codec field is an explicit string,
/// `None` when absent/null/empty so callers can use tolerant fallbacks.
fn codec_flag(format: &Value, key: &str) -> Option<bool> {
    match format.get(key) {
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(!trimmed.eq_ignore_ascii_case("none"))
            }
        }
        _ => None,
    }
}

fn has_video_stream(format: &Value, height: Option<u16>) -> bool {
    if let Some(flag) = codec_flag(format, "vcodec") {
        return flag;
    }
    if let Some(flag) = codec_flag(format, "video_ext") {
        return flag;
    }
    height.is_some()
}

fn has_audio_stream(format: &Value, ext: Option<&str>, has_video: bool) -> bool {
    if let Some(flag) = codec_flag(format, "acodec") {
        return flag;
    }
    if let Some(flag) = codec_flag(format, "audio_ext") {
        return flag;
    }
    !has_video && matches!(ext, Some("m4a" | "mp3" | "ogg" | "opus" | "aac" | "webm"))
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::Mutex;

    use serde_json::json;

    use super::*;
    use crate::adapters::process_runner::{ProcessOutput, ProcessStatus, ProcessStream};
    use crate::services::youtube_session::{SessionCookie, TemporaryCookieFile};

    const PRIMARY_FIXTURE: &[u8] = include_bytes!("../../../test-assets/fixtures/video-info.json");
    const ALT_FIXTURE: &[u8] = include_bytes!("../../../test-assets/fixtures/video-info-alt.json");
    const LIVE_FIXTURE: &[u8] =
        include_bytes!("../../../test-assets/fixtures/video-info-live.json");
    const SCHEDULED_FIXTURE: &[u8] =
        include_bytes!("../../../test-assets/fixtures/video-info-scheduled.json");
    const UNAVAILABLE_FIXTURE: &[u8] =
        include_bytes!("../../../test-assets/fixtures/video-info-unavailable.json");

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

    struct MockProcessRunner {
        requests: Mutex<Vec<ProcessRequest>>,
        responses: Mutex<VecDeque<Result<ProcessOutput, ProcessError>>>,
    }

    impl MockProcessRunner {
        fn new(responses: Vec<Result<ProcessOutput, ProcessError>>) -> Arc<Self> {
            Arc::new(Self {
                requests: Mutex::new(Vec::new()),
                responses: Mutex::new(responses.into()),
            })
        }

        fn requests(&self) -> Vec<ProcessRequest> {
            self.requests.lock().expect("requests lock").clone()
        }
    }

    impl ProcessRunner for MockProcessRunner {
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
                .unwrap_or_else(|| Ok(failure_output(GENERIC_STDERR.as_bytes(), 1)));
            Box::pin(async move { response })
        }
    }

    fn success_output(stdout: &[u8]) -> Result<ProcessOutput, ProcessError> {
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

    fn failure_output(stderr: &[u8], code: i32) -> ProcessOutput {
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

    fn parse_json(value: Value) -> Result<VideoInfo, VideoMetadataError> {
        parse_video_info(value.to_string().as_bytes(), false)
    }

    #[test]
    fn parses_primary_fixture_into_available_video_info() {
        let info = parse_video_info(PRIMARY_FIXTURE, false).expect("primary fixture parses");
        assert_eq!(info.id, "jNQXAC9IVRw");
        assert_eq!(info.title, "Me at the zoo");
        assert_eq!(info.channel.as_deref(), Some("jawed"));
        assert_eq!(info.duration_seconds, Some(19));
        assert_eq!(
            info.thumbnail_url.as_deref(),
            Some("https://i.ytimg.com/vi/jNQXAC9IVRw/hqdefault.jpg")
        );
        assert_eq!(info.status, VideoStatus::Available);
        // Formats offer only 240p and 144p video; no higher quality is fabricated.
        assert_eq!(info.available_heights, vec![240, 144]);
        assert!(info.audio_only_available);
        assert!(info.requires_muxing);
    }

    #[test]
    fn parses_alt_fixture_and_ignores_mhtml_storyboard_heights() {
        let info = parse_video_info(ALT_FIXTURE, false).expect("alt fixture parses");
        assert_eq!(info.id, "_OBlgSz8sSM");
        assert_eq!(info.title, "Charlie bit my finger - again !");
        assert_eq!(info.channel.as_deref(), Some("HDCYT"));
        assert_eq!(info.duration_seconds, Some(56));
        assert_eq!(info.status, VideoStatus::Available);
        // Storyboards height 27/45/90/180 (ext mhtml) must not be offered.
        assert_eq!(info.available_heights, vec![480, 360, 240, 144]);
        assert!(info.audio_only_available);
        assert!(info.requires_muxing);
        assert!(!info.available_heights.contains(&180));
    }

    #[test]
    fn parses_minimal_and_missing_fields_tolerantly() {
        let info = parse_json(json!({"id": "jNQXAC9IVRw"})).expect("minimal metadata parses");
        assert_eq!(info.id, "jNQXAC9IVRw");
        assert_eq!(info.title, "");
        assert_eq!(info.channel, None);
        assert_eq!(info.duration_seconds, None);
        assert_eq!(
            info.thumbnail_url.as_deref(),
            Some("https://i.ytimg.com/vi/jNQXAC9IVRw/hqdefault.jpg")
        );
        assert_eq!(info.status, VideoStatus::Available);
        assert!(info.available_heights.is_empty());
        assert!(!info.audio_only_available);
        assert!(!info.requires_muxing);

        let info = parse_json(json!({
            "id": "jNQXAC9IVRw",
            "title": "Uploader fallback",
            "channel": "",
            "uploader": "Fallback channel",
            "duration": "not a number",
            "formats": [null, 7, "bad", {"height": "720"}, {"height": null}],
            "unknownField": {"nested": true}
        }))
        .expect("sparse metadata parses");
        assert_eq!(info.title, "Uploader fallback");
        assert_eq!(info.channel.as_deref(), Some("Fallback channel"));
        assert_eq!(info.duration_seconds, None);
        assert!(info.available_heights.is_empty());
    }

    #[test]
    fn rejects_missing_or_invalid_ids_and_unparseable_output() {
        for raw in [
            br#"{"title":"No id"}"#.as_slice(),
            br#"{"id":"short","title":"Bad id"}"#.as_slice(),
            br#"{"id":"jNQXAC9IVRw!","title":"Bad id"}"#.as_slice(),
            br#"{"id":123,"title":"Wrong type"}"#.as_slice(),
            b"not json",
            b"[]",
            b"null",
            b"",
        ] {
            assert_eq!(
                parse_video_info(raw, false),
                Err(VideoMetadataError::Parse),
                "raw: {:?}",
                String::from_utf8_lossy(raw)
            );
        }
    }

    #[test]
    fn thumbnail_is_always_derived_from_the_validated_video_id() {
        let info = parse_json(json!({
            "id": "jNQXAC9IVRw",
            "title": "Thumbnail override",
            "thumbnail": "https://evil.example/vi/jNQXAC9IVRw/hqdefault.jpg?tracking=1",
            "thumbnails": [
                {"url": "https://evil.example/override.jpg"},
                {"url": "http://127.0.0.1/private.jpg"}
            ],
            "webpage_url": "https://evil.example/watch?v=jNQXAC9IVRw"
        }))
        .expect("override fixture parses");
        assert_eq!(
            info.thumbnail_url.as_deref(),
            Some("https://i.ytimg.com/vi/jNQXAC9IVRw/hqdefault.jpg")
        );
        let serialized = serde_json::to_string(&info).unwrap();
        assert!(!serialized.contains("evil.example"));
        assert!(!serialized.contains("127.0.0.1"));

        assert_eq!(thumbnail_url("short"), None);
        assert_eq!(
            thumbnail_url("jNQXAC9IVRw").as_deref(),
            Some("https://i.ytimg.com/vi/jNQXAC9IVRw/hqdefault.jpg")
        );
    }

    #[test]
    fn duration_is_whole_u32_seconds_and_none_for_live_or_scheduled() {
        let cases = [
            (json!(213), Some(213)),
            (json!(19.6), Some(20)),
            (json!(0), Some(0)),
            (json!(-5), None),
            (json!("213"), None),
            (json!(null), None),
            (json!(5_000_000_000_u64), None),
        ];
        for (duration, expected) in cases {
            let info = parse_json(json!({"id": "jNQXAC9IVRw", "duration": duration}))
                .expect("duration case parses");
            assert_eq!(info.duration_seconds, expected, "duration: {duration}");
        }

        let live_with_duration = parse_json(json!({
            "id": "jNQXAC9IVRw",
            "live_status": "is_live",
            "duration": 213
        }))
        .unwrap();
        assert_eq!(live_with_duration.status, VideoStatus::Live);
        assert_eq!(live_with_duration.duration_seconds, None);

        let scheduled_with_duration = parse_json(json!({
            "id": "jNQXAC9IVRw",
            "is_upcoming": true,
            "duration": 213
        }))
        .unwrap();
        assert_eq!(scheduled_with_duration.status, VideoStatus::Scheduled);
        assert_eq!(scheduled_with_duration.duration_seconds, None);
    }

    #[test]
    fn derives_status_from_fixtures_metadata_fields_and_live_url_flag() {
        let live = parse_video_info(LIVE_FIXTURE, false).expect("live fixture parses");
        assert_eq!(live.status, VideoStatus::Live);
        assert_eq!(live.duration_seconds, None);
        assert_eq!(
            live.thumbnail_url.as_deref(),
            Some("https://i.ytimg.com/vi/liveTest001/hqdefault.jpg")
        );

        let scheduled =
            parse_video_info(SCHEDULED_FIXTURE, false).expect("scheduled fixture parses");
        assert_eq!(scheduled.status, VideoStatus::Scheduled);
        assert_eq!(scheduled.duration_seconds, None);

        let unavailable =
            parse_video_info(UNAVAILABLE_FIXTURE, false).expect("unavailable fixture parses");
        assert_eq!(unavailable.status, VideoStatus::Unavailable);

        let cases = [
            (
                json!({"id": "jNQXAC9IVRw", "live_status": "is_live"}),
                VideoStatus::Live,
            ),
            (
                json!({"id": "jNQXAC9IVRw", "is_live": true}),
                VideoStatus::Live,
            ),
            (
                json!({"id": "jNQXAC9IVRw", "live_status": "post_live"}),
                VideoStatus::Live,
            ),
            (
                json!({"id": "jNQXAC9IVRw", "live_status": "is_upcoming"}),
                VideoStatus::Scheduled,
            ),
            (
                json!({"id": "jNQXAC9IVRw", "is_upcoming": true}),
                VideoStatus::Scheduled,
            ),
            (
                json!({"id": "jNQXAC9IVRw", "availability": "private"}),
                VideoStatus::Unavailable,
            ),
            (
                json!({"id": "jNQXAC9IVRw", "availability": "premium"}),
                VideoStatus::Unavailable,
            ),
            (
                json!({"id": "jNQXAC9IVRw", "availability": "subscriber_only"}),
                VideoStatus::Unavailable,
            ),
            (
                json!({"id": "jNQXAC9IVRw", "availability": "needs_auth"}),
                VideoStatus::Unavailable,
            ),
            (
                json!({"id": "jNQXAC9IVRw", "availability": "unavailable"}),
                VideoStatus::Unavailable,
            ),
            (
                json!({"id": "jNQXAC9IVRw", "availability": "public"}),
                VideoStatus::Available,
            ),
            (
                json!({"id": "jNQXAC9IVRw", "availability": "unlisted"}),
                VideoStatus::Available,
            ),
            (
                json!({"id": "jNQXAC9IVRw", "live_status": "was_live"}),
                VideoStatus::Available,
            ),
            (
                json!({"id": "jNQXAC9IVRw", "live_status": "not_live"}),
                VideoStatus::Available,
            ),
        ];
        for (value, expected) in cases {
            assert_eq!(
                parse_json(value.clone()).unwrap().status,
                expected,
                "payload: {value}"
            );
        }

        // A `/live/` URL flag forces Live for plain metadata, but never hides
        // explicit Scheduled/Unavailable classifications.
        let live_url_plain =
            parse_video_info(br#"{"id":"jNQXAC9IVRw"}"#, true).expect("plain live URL parses");
        assert_eq!(live_url_plain.status, VideoStatus::Live);
        assert_eq!(
            parse_video_info(SCHEDULED_FIXTURE, true).unwrap().status,
            VideoStatus::Scheduled
        );
        assert_eq!(
            parse_video_info(UNAVAILABLE_FIXTURE, true).unwrap().status,
            VideoStatus::Unavailable
        );
        assert_eq!(
            parse_video_info(LIVE_FIXTURE, true).unwrap().status,
            VideoStatus::Live
        );
    }

    #[test]
    fn derives_heights_audio_and_muxing_without_fabricating_qualities() {
        let info = parse_json(json!({
            "id": "jNQXAC9IVRw",
            "formats": [
                {"format_id": "137", "ext": "mp4", "height": 1080, "vcodec": "avc1", "acodec": "none"},
                {"format_id": "247", "ext": "webm", "height": 720, "vcodec": "vp9", "acodec": "none"},
                {"format_id": "248-dup", "ext": "webm", "height": 720, "vcodec": "vp9", "acodec": "none"},
                {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2"},
                {"format_id": "251", "ext": "webm", "vcodec": "none", "acodec": "opus"},
                {"format_id": "sb0", "ext": "mhtml", "height": 180, "vcodec": "none", "acodec": "none"},
                {"format_id": "story", "format_note": "Storyboard", "height": 90, "vcodec": "none"},
                {"format_id": "drm", "ext": "mp4", "height": 144, "vcodec": "avc1", "has_drm": true},
                {"format_id": "no-height", "ext": "mp4", "vcodec": "avc1"},
                {"format_id": "zero", "ext": "mp4", "height": 0, "vcodec": "avc1"}
            ]
        }))
        .unwrap();
        assert_eq!(info.available_heights, vec![1080, 720]);
        assert!(info.audio_only_available);
        assert!(info.requires_muxing);

        let muxed = parse_json(json!({
            "id": "jNQXAC9IVRw",
            "formats": [
                {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a.40.2"}
            ]
        }))
        .unwrap();
        assert_eq!(muxed.available_heights, vec![360]);
        assert!(!muxed.audio_only_available);
        assert!(!muxed.requires_muxing);

        let webm_audio_only = parse_json(json!({
            "id": "jNQXAC9IVRw",
            "formats": [
                {"format_id": "134", "ext": "mp4", "height": 240, "vcodec": "avc1", "acodec": "none"},
                {"format_id": "251", "ext": "webm", "vcodec": "none", "acodec": "opus"}
            ]
        }))
        .unwrap();
        assert_eq!(webm_audio_only.available_heights, vec![240]);
        assert!(!webm_audio_only.audio_only_available);
        assert!(webm_audio_only.requires_muxing);

        let mixed = parse_json(json!({
            "id": "jNQXAC9IVRw",
            "formats": [
                {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a"},
                {"format_id": "137", "ext": "mp4", "height": 1080, "vcodec": "avc1", "acodec": "none"},
                {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a"}
            ]
        }))
        .unwrap();
        assert_eq!(mixed.available_heights, vec![1080, 360]);
        assert!(mixed.audio_only_available);
        assert!(mixed.requires_muxing);

        let muxed_covers_height = parse_json(json!({
            "id": "jNQXAC9IVRw",
            "formats": [
                {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a"},
                {"format_id": "134", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "none"},
                {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a"}
            ]
        }))
        .unwrap();
        assert_eq!(muxed_covers_height.available_heights, vec![360]);
        assert!(muxed_covers_height.audio_only_available);
        assert!(!muxed_covers_height.requires_muxing);

        let video_only_no_audio = parse_json(json!({
            "id": "jNQXAC9IVRw",
            "formats": [
                {"format_id": "135", "ext": "mp4", "height": 480, "vcodec": "avc1", "acodec": "none"}
            ]
        }))
        .unwrap();
        assert_eq!(video_only_no_audio.available_heights, vec![480]);
        assert!(!video_only_no_audio.audio_only_available);
        assert!(!video_only_no_audio.requires_muxing);
    }

    #[tokio::test]
    async fn adapter_passes_exact_arguments_and_canonical_url() {
        let runner = MockProcessRunner::new(vec![success_output(PRIMARY_FIXTURE)]);
        let adapter = YoutubeMetadataAdapter::new(runner.clone())
            .with_binary("/opt/fetchly-test/yt-dlp")
            .with_timeout(Duration::from_secs(7));

        assert_eq!(adapter.binary(), Path::new("/opt/fetchly-test/yt-dlp"));
        assert_eq!(adapter.timeout(), Duration::from_secs(7));

        let info = adapter
            .fetch_video_info(
                "https://youtu.be/jNQXAC9IVRw?si=tracking&t=42&list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz",
            )
            .await
            .expect("adapter parses primary fixture");
        assert_eq!(info.id, "jNQXAC9IVRw");

        let requests = runner.requests();
        assert_eq!(requests.len(), 1);
        let request = &requests[0];
        assert_eq!(request.program, PathBuf::from("/opt/fetchly-test/yt-dlp"));
        let args: Vec<String> = request
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            vec![
                "--ignore-config",
                "--dump-single-json",
                "--no-playlist",
                "--skip-download",
                "--no-warnings",
                "--",
                "https://www.youtube.com/watch?v=jNQXAC9IVRw",
            ]
        );
        assert_eq!(request.timeout, Duration::from_secs(7));
        assert_eq!(
            request.max_stdout_bytes,
            crate::adapters::youtube_metadata::MAX_METADATA_STDOUT_BYTES
        );
        assert_eq!(
            request.max_stderr_bytes,
            crate::adapters::process_runner::DEFAULT_MAX_STDERR_BYTES
        );
        assert!(request.cancel.is_none());
    }

    #[tokio::test]
    async fn adapter_forwards_cancellation_token_and_live_url_flag() {
        let runner = MockProcessRunner::new(vec![success_output(PRIMARY_FIXTURE)]);
        let adapter = YoutubeMetadataAdapter::new(runner.clone());
        let token = CancellationToken::new();
        let info = adapter
            .fetch_video_info_cancellable(
                "https://www.youtube.com/live/jNQXAC9IVRw?si=x",
                Some(token.clone()),
            )
            .await
            .expect("live URL metadata parses");
        assert_eq!(info.status, VideoStatus::Live);

        let requests = runner.requests();
        assert_eq!(requests.len(), 1);
        let request = &requests[0];
        let args: Vec<String> = request
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args.last().map(String::as_str),
            Some("https://www.youtube.com/watch?v=jNQXAC9IVRw")
        );
        let request_token = request.cancel.clone().expect("cancel token forwarded");
        token.cancel();
        assert!(request_token.is_cancelled());
    }

    #[tokio::test]
    async fn adapter_rejects_invalid_and_playlist_urls_before_invoking_engine() {
        let runner = MockProcessRunner::new(Vec::new());
        let adapter = YoutubeMetadataAdapter::new(runner.clone());

        let error = adapter
            .fetch_video_info("https://youtube.com.evil.com/watch?v=jNQXAC9IVRw")
            .await
            .unwrap_err();
        assert_eq!(
            error,
            VideoMetadataError::InvalidUrl(YouTubeUrlError::UnsupportedHost)
        );

        let error = adapter
            .fetch_video_info(
                "https://www.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz",
            )
            .await
            .unwrap_err();
        assert_eq!(error, VideoMetadataError::NotAVideo);
        assert!(runner.requests().is_empty());
    }

    #[tokio::test]
    async fn adapter_maps_process_errors_and_classified_failures() {
        let cases = [
            (
                ProcessError::NotInstalled,
                VideoMetadataError::Process(ProcessError::NotInstalled),
            ),
            (
                ProcessError::NotExecutable,
                VideoMetadataError::Process(ProcessError::NotExecutable),
            ),
            (
                ProcessError::Timeout,
                VideoMetadataError::Process(ProcessError::Timeout),
            ),
            (
                ProcessError::Canceled,
                VideoMetadataError::Process(ProcessError::Canceled),
            ),
            (
                ProcessError::Io { stage: "spawn" },
                VideoMetadataError::Process(ProcessError::Io { stage: "spawn" }),
            ),
            (
                ProcessError::OutputLimitExceeded {
                    stream: ProcessStream::Stdout,
                },
                VideoMetadataError::Process(ProcessError::OutputLimitExceeded {
                    stream: ProcessStream::Stdout,
                }),
            ),
        ];
        for (process_error, expected) in cases {
            let runner = MockProcessRunner::new(vec![Err(process_error.clone())]);
            let adapter = YoutubeMetadataAdapter::new(runner);
            let error = adapter
                .fetch_video_info("https://www.youtube.com/watch?v=jNQXAC9IVRw")
                .await
                .unwrap_err();
            assert_eq!(error, expected);
        }

        let runner = MockProcessRunner::new(vec![Ok(failure_output(PRIVATE_STDERR.as_bytes(), 1))]);
        let adapter = YoutubeMetadataAdapter::new(runner);
        let error = adapter
            .fetch_video_info("https://www.youtube.com/watch?v=jNQXAC9IVRw")
            .await
            .unwrap_err();
        assert_eq!(
            error,
            VideoMetadataError::EngineFailed {
                code: ErrorCode::VideoPrivate,
                exit_code: Some(1)
            }
        );

        let runner =
            MockProcessRunner::new(vec![Ok(failure_output(GEO_BLOCKED_STDERR.as_bytes(), 1))]);
        let adapter = YoutubeMetadataAdapter::new(runner);
        let error = adapter
            .fetch_video_info("https://www.youtube.com/watch?v=jNQXAC9IVRw")
            .await
            .unwrap_err();
        assert_eq!(
            error,
            VideoMetadataError::EngineFailed {
                code: ErrorCode::GeoBlocked,
                exit_code: Some(1)
            }
        );

        let runner = MockProcessRunner::new(vec![success_output(b"not json")]);
        let adapter = YoutubeMetadataAdapter::new(runner);
        let error = adapter
            .fetch_video_info("https://www.youtube.com/watch?v=jNQXAC9IVRw")
            .await
            .unwrap_err();
        assert_eq!(error, VideoMetadataError::Parse);

        let runner = MockProcessRunner::new(vec![success_output(ALT_FIXTURE)]);
        let adapter = YoutubeMetadataAdapter::new(runner);
        let error = adapter
            .fetch_video_info("https://www.youtube.com/watch?v=jNQXAC9IVRw")
            .await
            .unwrap_err();
        assert_eq!(error, VideoMetadataError::VideoIdMismatch);
    }

    #[test]
    fn metadata_args_with_session_add_cookie_and_solver_flags_only_when_requested() {
        let url = "https://www.youtube.com/watch?v=jNQXAC9IVRw";
        let default_args: Vec<String> = metadata_args(url)
            .into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let no_cookie_args = metadata_args_with_session(url, None).unwrap();
        assert_eq!(
            no_cookie_args,
            metadata_args(url),
            "no-session metadata args stay identical"
        );
        assert!(!default_args.iter().any(|arg| arg == "--cookies"));
        assert!(
            !default_args
                .iter()
                .any(|arg| arg == "--js-runtimes" || arg == "--remote-components")
        );

        let cookie_file = TemporaryCookieFile::create(&[SessionCookie {
            name: "SID".to_owned(),
            value: "secret-value".to_owned(),
            domain: ".youtube.com".to_owned(),
            include_subdomains: true,
            path: "/".to_owned(),
            secure: true,
            http_only: true,
            expires_unix: 0,
        }])
        .unwrap();
        let args: Vec<String> = metadata_args_with_session(url, Some(cookie_file.path()))
            .unwrap()
            .into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"--cookies".to_owned()));
        assert!(args.contains(&cookie_file.path().to_string_lossy().into_owned()));
        for (flag, value) in [
            ("--js-runtimes", "node"),
            ("--js-runtimes", "bun"),
            ("--js-runtimes", "deno"),
            ("--js-runtimes", "quickjs"),
            ("--remote-components", "ejs:github"),
        ] {
            assert!(
                args.windows(2)
                    .any(|w| w[0].as_str() == flag && w[1].as_str() == value)
            );
        }
        assert_eq!(args.get(args.len() - 2).map(String::as_str), Some("--"));
        assert_eq!(args.last().map(String::as_str), Some(url));
        assert!(!args.iter().any(|arg| arg.contains("secret-value")));
    }

    #[test]
    fn authenticated_video_metadata_allows_authorized_membership_content() {
        let member_json = json!({
            "id": "jNQXAC9IVRw",
            "title": "Members video",
            "duration": 120,
            "availability": "subscriber_only",
            "formats": [
                {"format_id": "137", "ext": "mp4", "height": 1080, "vcodec": "avc1", "acodec": "none"},
                {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a"}
            ]
        })
        .to_string();
        let unauthenticated = parse_video_info(member_json.as_bytes(), false).unwrap();
        assert_eq!(unauthenticated.status, VideoStatus::Unavailable);
        let authenticated =
            parse_video_info_with_access(member_json.as_bytes(), false, true).unwrap();
        assert_eq!(authenticated.status, VideoStatus::Available);
        assert_eq!(authenticated.available_heights, vec![1080]);
        assert!(authenticated.audio_only_available);

        for availability in ["subscriber_only", "premium"] {
            let raw = json!({
                "id": "jNQXAC9IVRw",
                "availability": availability,
                "formats": [
                    {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a"}
                ]
            })
            .to_string();
            let info = parse_video_info_with_access(raw.as_bytes(), false, true).unwrap();
            assert_eq!(info.status, VideoStatus::Available, "{availability}");
            assert!(
                !parse_video_info(raw.as_bytes(), false)
                    .unwrap()
                    .status
                    .eq(&VideoStatus::Available)
            );
        }
        for availability in ["private", "needs_auth", "unavailable"] {
            let raw = json!({
                "id": "jNQXAC9IVRw",
                "availability": availability,
                "formats": [
                    {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a"}
                ]
            })
            .to_string();
            let info = parse_video_info_with_access(raw.as_bytes(), false, true).unwrap();
            assert_eq!(info.status, VideoStatus::Unavailable, "{availability}");
        }
    }

    #[test]
    fn classifies_all_sanitized_stderr_fixtures_to_stable_error_codes() {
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
        ];
        for (stderr, expected) in cases {
            assert_eq!(
                classify_metadata_stderr(stderr),
                expected,
                "stderr: {stderr}"
            );
        }

        let inline_cases = [
            (
                "ERROR: [youtube] x: The uploader has not made this video available in your country",
                ErrorCode::GeoBlocked,
            ),
            (
                "ERROR: [youtube] x: Video unavailable. This video is not available in your region",
                ErrorCode::GeoBlocked,
            ),
            (
                "ERROR: [youtube] x: Sign in to confirm your age",
                ErrorCode::YoutubeSignInRequired,
            ),
            (
                "ERROR: [youtube] x: This live event will begin in 2 hours",
                ErrorCode::LiveUnsupported,
            ),
            (
                "ERROR: [youtube] x: Requested format is not available. Use --list-formats",
                ErrorCode::EngineProcessFailed,
            ),
            (
                "ERROR: [youtube] x: Something unexpected happened",
                ErrorCode::EngineProcessFailed,
            ),
        ];
        for (stderr, expected) in inline_cases {
            assert_eq!(
                classify_metadata_stderr(stderr),
                expected,
                "stderr: {stderr}"
            );
        }
    }
}
