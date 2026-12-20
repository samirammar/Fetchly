//! Isolated `yt-dlp` metadata adapter (T-002 proof of concept).
//!
//! Security constraints:
//! - The engine is always spawned as an external process with an explicit
//!   argument array. No shell string is built or evaluated.
//! - `--ignore-config` is always passed and `--` always precedes the URL.
//! - stdin is null, stdout/stderr are captured privately, and the process is
//!   killed (including its process group on Unix) on timeout or cancellation.
//! - Raw stderr is never returned to the UI; it is classified into stable
//!   error categories.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::Value;
use tokio::io::AsyncReadExt;
use tokio::process::{Child, Command};
use tokio::time::{Instant, timeout};
use url::Url;

/// Default timeout for metadata extraction.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60);

const POLL_INTERVAL: Duration = Duration::from_millis(50);
const MAX_STDOUT_BYTES: u64 = 4 * 1024 * 1024;
const MAX_STDERR_BYTES: u64 = 64 * 1024;
const MAX_URL_LEN: usize = 2048;

/// Stable, UI-safe error categories for the engine PoC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    /// `yt-dlp` could not be found.
    NotInstalled,
    /// The URL is not a supported YouTube video URL.
    InvalidUrl,
    /// The video is private.
    PrivateVideo,
    /// The video is unavailable (for example, removed or region-restricted).
    VideoUnavailable,
    /// The video or its channel was deleted.
    DeletedVideo,
    /// A network/DNS/HTTP failure occurred while contacting YouTube.
    Network,
    /// YouTube requested a sign-in or bot check. Fetchly never bypasses this.
    Blocked,
    /// The engine did not finish before the timeout.
    Timeout,
    /// The caller cancelled the operation.
    Canceled,
    /// The engine exited unsuccessfully without a more specific category.
    ProcessFailed { exit_code: Option<i32> },
    /// The engine returned data that could not be parsed as video metadata.
    Parse,
    /// The process could not be started, monitored, or read.
    Io(String),
}

impl EngineError {
    /// Stable message key for a future `ApiError`/`ErrorCode` mapping.
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotInstalled => "engine_not_installed",
            Self::InvalidUrl => "invalid_url",
            Self::PrivateVideo => "video_private",
            Self::VideoUnavailable => "video_unavailable",
            Self::DeletedVideo => "video_deleted",
            Self::Network => "network_error",
            Self::Blocked => "youtube_sign_in_required",
            Self::Timeout => "engine_timeout",
            Self::Canceled => "canceled",
            Self::ProcessFailed { .. } => "engine_process_failed",
            Self::Parse => "engine_parse_error",
            Self::Io(_) => "engine_io_error",
        }
    }
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInstalled => f.write_str("yt-dlp was not found"),
            Self::InvalidUrl => f.write_str("The URL is not a supported YouTube video URL"),
            Self::PrivateVideo => f.write_str("This video is private"),
            Self::VideoUnavailable => f.write_str("This video is unavailable"),
            Self::DeletedVideo => f.write_str("This video has been removed"),
            Self::Network => f.write_str("Could not reach YouTube (network error)"),
            Self::Blocked => {
                f.write_str("YouTube requires sign-in or a bot check for this request")
            }
            Self::Timeout => f.write_str("The engine timed out"),
            Self::Canceled => f.write_str("The operation was canceled"),
            Self::ProcessFailed { exit_code } => {
                write!(f, "yt-dlp exited unsuccessfully (status: {exit_code:?})")
            }
            Self::Parse => f.write_str("The video metadata could not be read"),
            Self::Io(_) => f.write_str("The yt-dlp process could not be run"),
        }
    }
}

impl std::error::Error for EngineError {}

/// Core video metadata extracted from `yt-dlp --dump-single-json`.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoMetadata {
    pub id: String,
    pub title: String,
    pub channel: Option<String>,
    pub duration_seconds: Option<u64>,
    pub thumbnail_url: Option<String>,
    pub formats: Vec<VideoFormat>,
}

/// A single format entry. Format fields vary by video, so every optional field
/// is parsed tolerantly.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoFormat {
    pub format_id: String,
    pub ext: Option<String>,
    pub width: Option<u64>,
    pub height: Option<u64>,
    pub fps: Option<f64>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub file_size_bytes: Option<u64>,
    pub has_drm: bool,
}

/// Reusable wrapper around the external `yt-dlp` binary.
#[derive(Debug, Clone)]
pub struct YtDlpEngine {
    binary: PathBuf,
    timeout: Duration,
}

impl Default for YtDlpEngine {
    fn default() -> Self {
        Self {
            binary: PathBuf::from("yt-dlp"),
            timeout: DEFAULT_TIMEOUT,
        }
    }
}

impl YtDlpEngine {
    pub fn new(binary: impl Into<PathBuf>) -> Self {
        Self {
            binary: binary.into(),
            ..Self::default()
        }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn binary(&self) -> &Path {
        &self.binary
    }

    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Fetch metadata for a single public YouTube video.
    pub async fn fetch_video_metadata(&self, url: &str) -> Result<VideoMetadata, EngineError> {
        self.fetch_video_metadata_cancellable(url, None).await
    }

    /// Fetch metadata with an optional cooperative cancellation flag.
    ///
    /// The flag is polled while the child runs. When it becomes `true`, the
    /// child process group is killed and `EngineError::Canceled` is returned.
    pub async fn fetch_video_metadata_cancellable(
        &self,
        url: &str,
        cancel: Option<Arc<AtomicBool>>,
    ) -> Result<VideoMetadata, EngineError> {
        validate_youtube_url(url)?;
        let args = metadata_args(url);
        let output = run_captured(self.binary.as_os_str(), &args, self.timeout, cancel).await?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(classify_stderr(&stderr, output.status.code()));
        }

        parse_video_metadata(&output.stdout)
    }
}

/// Fetch metadata using the default `yt-dlp` from `PATH`.
pub async fn fetch_video_metadata(url: &str) -> Result<VideoMetadata, EngineError> {
    YtDlpEngine::default().fetch_video_metadata(url).await
}

/// Validate that a URL is a supported public YouTube video URL.
///
/// This is intentionally a minimal PoC validator. The authoritative parser
/// (including URL normalization and playlist handling) is T-201.
pub fn validate_youtube_url(raw: &str) -> Result<(), EngineError> {
    if raw.is_empty()
        || raw.len() > MAX_URL_LEN
        || raw.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(EngineError::InvalidUrl);
    }

    let parsed = Url::parse(raw).map_err(|_| EngineError::InvalidUrl)?;
    if !matches!(parsed.scheme(), "http" | "https")
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.port().is_some()
    {
        return Err(EngineError::InvalidUrl);
    }

    let host = parsed
        .host_str()
        .map(str::to_ascii_lowercase)
        .ok_or(EngineError::InvalidUrl)?;

    match host.as_str() {
        "youtu.be" | "www.youtu.be" => {
            let id = parsed.path().trim_matches('/');
            if is_video_id(id) {
                Ok(())
            } else {
                Err(EngineError::InvalidUrl)
            }
        }
        "youtube.com" | "www.youtube.com" | "m.youtube.com" => {
            if let Some(id) = parsed
                .query_pairs()
                .find(|(key, _)| key == "v")
                .map(|(_, value)| value.into_owned())
            {
                return if is_video_id(&id) {
                    Ok(())
                } else {
                    Err(EngineError::InvalidUrl)
                };
            }

            let path = parsed.path();
            let short_id = path
                .strip_prefix("/shorts/")
                .or_else(|| path.strip_prefix("/live/"))
                .or_else(|| path.strip_prefix("/embed/"));

            match short_id {
                Some(id) if is_video_id(id.trim_end_matches('/')) => Ok(()),
                _ => Err(EngineError::InvalidUrl),
            }
        }
        _ => Err(EngineError::InvalidUrl),
    }
}

fn is_video_id(value: &str) -> bool {
    value.len() == 11
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn metadata_args(url: &str) -> Vec<OsString> {
    [
        "--ignore-config",
        "--dump-single-json",
        "--no-playlist",
        "--skip-download",
        "--no-warnings",
        "--",
        url,
    ]
    .into_iter()
    .map(OsString::from)
    .collect()
}

/// Parse `yt-dlp`'s JSON output tolerantly.
pub fn parse_video_metadata(raw: &[u8]) -> Result<VideoMetadata, EngineError> {
    let value: Value = serde_json::from_slice(raw).map_err(|_| EngineError::Parse)?;
    if !value.is_object() {
        return Err(EngineError::Parse);
    }

    let id = value
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .ok_or(EngineError::Parse)?
        .to_owned();

    let title = value
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("Untitled")
        .to_owned();

    let channel = value
        .get("channel")
        .and_then(Value::as_str)
        .or_else(|| value.get("uploader").and_then(Value::as_str))
        .map(str::to_owned);

    let duration_seconds = value.get("duration").and_then(number_as_u64);
    let thumbnail_url = parse_thumbnail(&value);
    let formats = value
        .get("formats")
        .and_then(Value::as_array)
        .map(|entries| entries.iter().filter_map(parse_format).collect())
        .unwrap_or_default();

    Ok(VideoMetadata {
        id,
        title,
        channel,
        duration_seconds,
        thumbnail_url,
        formats,
    })
}

fn parse_thumbnail(value: &Value) -> Option<String> {
    if let Some(url) = string_field(value, "thumbnail") {
        return Some(url);
    }

    value
        .get("thumbnails")
        .and_then(Value::as_array)
        .and_then(|thumbnails| {
            thumbnails
                .iter()
                .rev()
                .find_map(|thumbnail| string_field(thumbnail, "url"))
        })
}

fn parse_format(value: &Value) -> Option<VideoFormat> {
    let format_id = value
        .get("format_id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())?
        .to_owned();

    Some(VideoFormat {
        format_id,
        ext: string_field(value, "ext"),
        width: value.get("width").and_then(number_as_u64),
        height: value.get("height").and_then(number_as_u64),
        fps: value.get("fps").and_then(number_as_f64),
        video_codec: string_field(value, "vcodec"),
        audio_codec: string_field(value, "acodec"),
        file_size_bytes: value
            .get("filesize")
            .and_then(number_as_u64)
            .or_else(|| value.get("filesize_approx").and_then(number_as_u64)),
        has_drm: value
            .get("has_drm")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

fn string_field(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn number_as_u64(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| {
        value
            .as_f64()
            .filter(|number| number.is_finite() && *number >= 0.0)
            .map(|number| number.round() as u64)
    })
}

fn number_as_f64(value: &Value) -> Option<f64> {
    value.as_f64().filter(|number| number.is_finite())
}

/// Map `yt-dlp` stderr to a stable error category without exposing the raw text.
pub fn classify_stderr(stderr: &str, exit_code: Option<i32>) -> EngineError {
    let lower = stderr.to_ascii_lowercase();

    if lower.contains("private video") || lower.contains("this video is private") {
        EngineError::PrivateVideo
    } else if lower.contains("has been removed")
        || lower.contains("video has been deleted")
        || lower.contains("account associated with this video has been terminated")
    {
        EngineError::DeletedVideo
    } else if lower.contains("video unavailable")
        || lower.contains("video is unavailable")
        || lower.contains("this video is not available")
    {
        EngineError::VideoUnavailable
    } else if lower.contains("not a valid url") || lower.contains("unsupported url") {
        EngineError::InvalidUrl
    } else if lower.contains("sign in to confirm")
        || lower.contains("not a bot")
        || lower.contains("cookies-from-browser")
    {
        EngineError::Blocked
    } else if lower.contains("unable to download webpage")
        || lower.contains("getaddrinfo")
        || lower.contains("temporary failure in name resolution")
        || lower.contains("network is unreachable")
        || lower.contains("connection refused")
        || lower.contains("connection reset")
        || lower.contains("timed out")
        || lower.contains("http error")
    {
        EngineError::Network
    } else {
        EngineError::ProcessFailed { exit_code }
    }
}

#[derive(Debug)]
struct ProcessOutput {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

enum WaitOutcome {
    Exited(ExitStatus),
    TimedOut,
    Canceled,
    Failed(io::Error),
}

async fn run_captured(
    program: &OsStr,
    args: &[OsString],
    timeout_duration: Duration,
    cancel: Option<Arc<AtomicBool>>,
) -> Result<ProcessOutput, EngineError> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(unix)]
    command.process_group(0);

    let mut child = command.spawn().map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => EngineError::NotInstalled,
        _ => EngineError::Io(error.to_string()),
    })?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| EngineError::Io("stdout pipe was not available".to_owned()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| EngineError::Io("stderr pipe was not available".to_owned()))?;

    let stdout_task = tokio::spawn(async move {
        let mut buffer = Vec::new();
        let mut limited = stdout.take(MAX_STDOUT_BYTES);
        limited.read_to_end(&mut buffer).await.map(|_| buffer)
    });
    let stderr_task = tokio::spawn(async move {
        let mut buffer = Vec::new();
        let mut limited = stderr.take(MAX_STDERR_BYTES);
        limited.read_to_end(&mut buffer).await.map(|_| buffer)
    });

    let deadline = Instant::now() + timeout_duration;
    let outcome = loop {
        if cancel
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::SeqCst))
        {
            break WaitOutcome::Canceled;
        }

        let now = Instant::now();
        if now >= deadline {
            break WaitOutcome::TimedOut;
        }

        let slice = (deadline - now).min(POLL_INTERVAL);
        match timeout(slice, child.wait()).await {
            Ok(Ok(status)) => break WaitOutcome::Exited(status),
            Ok(Err(error)) => break WaitOutcome::Failed(error),
            Err(_) => continue,
        }
    };

    match outcome {
        WaitOutcome::Exited(status) => {
            let stdout = join_output(stdout_task).await?;
            let stderr = join_output(stderr_task).await?;
            Ok(ProcessOutput {
                status,
                stdout,
                stderr,
            })
        }
        WaitOutcome::TimedOut | WaitOutcome::Canceled | WaitOutcome::Failed(_) => {
            let reason = match &outcome {
                WaitOutcome::TimedOut => EngineError::Timeout,
                WaitOutcome::Canceled => EngineError::Canceled,
                WaitOutcome::Failed(error) => EngineError::Io(error.to_string()),
                WaitOutcome::Exited(_) => unreachable!("exited outcome handled above"),
            };

            kill_process_tree(&mut child);
            let _ = child.wait().await;
            let _ = stdout_task.await;
            let _ = stderr_task.await;
            Err(reason)
        }
    }
}

async fn join_output(
    task: tokio::task::JoinHandle<io::Result<Vec<u8>>>,
) -> Result<Vec<u8>, EngineError> {
    task.await
        .map_err(|_| EngineError::Io("output reader task failed".to_owned()))?
        .map_err(|error| EngineError::Io(error.to_string()))
}

fn kill_process_tree(child: &mut Child) {
    #[cfg(unix)]
    if let Some(pid) = child.id() {
        // SAFETY: the child was spawned with `process_group(0)`, so its PID is
        // also its process-group ID. A negative PID signals the whole group.
        unsafe {
            libc::kill(-(pid as i32), libc::SIGKILL);
        }
    }

    // Fallback for platforms without process groups (and for a child that
    // exited its group): terminate the direct child.
    let _ = child.start_kill();
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRIMARY_FIXTURE: &[u8] = include_bytes!("../../../test-assets/fixtures/video-info.json");
    const ALT_FIXTURE: &[u8] = include_bytes!("../../../test-assets/fixtures/video-info-alt.json");

    #[test]
    fn parses_primary_fixture() {
        let metadata = parse_video_metadata(PRIMARY_FIXTURE).expect("fixture should parse");

        assert_eq!(metadata.id, "jNQXAC9IVRw");
        assert_eq!(metadata.title, "Me at the zoo");
        assert_eq!(metadata.channel.as_deref(), Some("jawed"));
        assert_eq!(metadata.duration_seconds, Some(19));
        assert!(
            metadata
                .thumbnail_url
                .as_deref()
                .is_some_and(|url| url.starts_with("https://i.ytimg.com/"))
        );
        assert!(!metadata.formats.is_empty());
        assert!(
            metadata
                .formats
                .iter()
                .all(|format| !format.format_id.is_empty())
        );
    }

    #[test]
    fn parses_alt_fixture_and_optional_fields() {
        let metadata = parse_video_metadata(ALT_FIXTURE).expect("fixture should parse");

        assert_eq!(metadata.id, "_OBlgSz8sSM");
        assert_eq!(metadata.title, "Charlie bit my finger - again !");
        assert_eq!(metadata.channel.as_deref(), Some("HDCYT"));
        assert_eq!(metadata.duration_seconds, Some(56));
        assert!(!metadata.formats.is_empty());
    }

    #[test]
    fn tolerates_missing_optional_fields() {
        let metadata = parse_video_metadata(br#"{"id":"jNQXAC9IVRw","title":"Minimal"}"#)
            .expect("minimal metadata should parse");

        assert_eq!(metadata.id, "jNQXAC9IVRw");
        assert_eq!(metadata.title, "Minimal");
        assert_eq!(metadata.channel, None);
        assert_eq!(metadata.duration_seconds, None);
        assert_eq!(metadata.thumbnail_url, None);
        assert!(metadata.formats.is_empty());
    }

    #[test]
    fn rejects_missing_id_and_invalid_json() {
        assert_eq!(
            parse_video_metadata(br#"{"title":"No id"}"#),
            Err(EngineError::Parse)
        );
        assert_eq!(parse_video_metadata(b"not json"), Err(EngineError::Parse));
        assert_eq!(parse_video_metadata(b"null"), Err(EngineError::Parse));
    }

    #[test]
    fn validates_youtube_urls() {
        for url in [
            "https://www.youtube.com/watch?v=jNQXAC9IVRw",
            "https://youtube.com/watch?v=jNQXAC9IVRw&list=PL123",
            "https://m.youtube.com/watch?v=jNQXAC9IVRw",
            "https://youtu.be/jNQXAC9IVRw?t=5",
            "https://www.youtube.com/shorts/jNQXAC9IVRw",
            "https://www.youtube.com/live/jNQXAC9IVRw",
            "https://www.youtube.com/embed/jNQXAC9IVRw",
        ] {
            assert!(validate_youtube_url(url).is_ok(), "should accept {url}");
        }

        for url in [
            "not-a-url",
            "",
            "https://example.com/watch?v=jNQXAC9IVRw",
            "https://youtu.be/short",
            "https://www.youtube.com/watch?v=short",
            "https://www.youtube.com/feed/trending",
            "ftp://youtube.com/watch?v=jNQXAC9IVRw",
            "https://user:pass@youtube.com/watch?v=jNQXAC9IVRw",
            "https://youtube.com:8443/watch?v=jNQXAC9IVRw",
            " https://youtube.com/watch?v=jNQXAC9IVRw",
        ] {
            assert_eq!(
                validate_youtube_url(url),
                Err(EngineError::InvalidUrl),
                "should reject {url}"
            );
        }
    }

    #[test]
    fn builds_safe_metadata_arguments() {
        let url = "https://www.youtube.com/watch?v=jNQXAC9IVRw";
        let args: Vec<String> = metadata_args(url)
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
                url,
            ]
        );
    }

    #[test]
    fn classifies_common_engine_failures() {
        assert_eq!(
            classify_stderr(
                "ERROR: [youtube] x: Private video. Sign in if allowed",
                Some(1)
            ),
            EngineError::PrivateVideo
        );
        assert_eq!(
            classify_stderr("ERROR: [youtube] x: This video is unavailable", Some(1)),
            EngineError::VideoUnavailable
        );
        assert_eq!(
            classify_stderr(
                "ERROR: [youtube] x: This video has been removed by the uploader",
                Some(1)
            ),
            EngineError::DeletedVideo
        );
        assert_eq!(
            classify_stderr("ERROR: [generic] 'not-a-url' is not a valid URL", Some(1)),
            EngineError::InvalidUrl
        );
        assert_eq!(
            classify_stderr(
                "ERROR: Unable to download webpage: Temporary failure in name resolution",
                Some(1)
            ),
            EngineError::Network
        );
        assert_eq!(
            classify_stderr(
                "ERROR: [youtube] x: Sign in to confirm you're not a bot",
                Some(1)
            ),
            EngineError::Blocked
        );
        assert_eq!(
            classify_stderr("ERROR: something unexpected", Some(1)),
            EngineError::ProcessFailed { exit_code: Some(1) }
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn timeout_kills_the_child() {
        let started = std::time::Instant::now();
        let result = run_captured(
            OsStr::new("sleep"),
            &[OsString::from("30")],
            Duration::from_millis(150),
            None,
        )
        .await;

        assert_eq!(result.unwrap_err(), EngineError::Timeout);
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn timeout_kills_descendant_processes_in_the_group() {
        // `timeout` spawns `sleep` as a child that inherits the stdout/stderr
        // pipes. If only the direct child were killed, awaiting the pipe
        // readers below would block until `sleep` exits (30s).
        let started = std::time::Instant::now();
        let result = run_captured(
            OsStr::new("timeout"),
            &[
                OsString::from("30"),
                OsString::from("sleep"),
                OsString::from("30"),
            ],
            Duration::from_millis(150),
            None,
        )
        .await;

        assert_eq!(result.unwrap_err(), EngineError::Timeout);
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn cancellation_kills_the_child() {
        let cancel = Arc::new(AtomicBool::new(false));
        let setter = Arc::clone(&cancel);

        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(150)).await;
            setter.store(true, Ordering::SeqCst);
        });

        let result = run_captured(
            OsStr::new("sleep"),
            &[OsString::from("30")],
            Duration::from_secs(30),
            Some(cancel),
        )
        .await;

        assert_eq!(result.unwrap_err(), EngineError::Canceled);
    }
}
