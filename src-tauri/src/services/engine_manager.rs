//! External engine discovery, version probing, and status caching (T-301).
//!
//! Fetchly does not bundle `yt-dlp` or `FFmpeg` (D-004). This service resolves
//! each engine from an optional user-configured absolute path first and from
//! absolute `PATH` directories otherwise, verifies that the candidate is an
//! executable file, probes its version through the shell-free
//! [`ProcessRunner`] (`yt-dlp --version`, `ffmpeg -version`), and caches the
//! resulting [`EngineStatus`] keyed by the configured custom paths.
//!
//! Discovery rules:
//! - A configured custom path always wins and is never silently replaced by a
//!   `PATH` lookup, even when the path is invalid, missing, or not executable.
//! - Custom paths are validated defensively (non-empty, no control characters,
//!   no surrounding whitespace, absolute, not the filesystem root) before any
//!   filesystem or process access. Invalid values produce
//!   [`EngineError::InvalidCustomPath`] with a clear static reason.
//! - `PATH` entries that are empty or relative are ignored. Executable
//!   candidates are returned in `PATH` order; non-executable files are skipped
//!   in favor of later entries and reported as [`EngineError::NotExecutable`]
//!   when no executable candidate exists.
//! - Missing binaries produce [`EngineError::NotInstalled`]; existing
//!   directories, non-executable files, or unspawnable binaries produce
//!   [`EngineError::NotExecutable`].
//!
//! Probing and status rules:
//! - Version probes use explicit argument arrays, a bounded probe timeout,
//!   bounded stdout/stderr, and never pass `--ignore-config` (that flag belongs
//!   to yt-dlp adapter invocations, not version probing).
//! - `yt-dlp --version` returns the first token of the first non-empty line.
//!   `ffmpeg -version` returns the token after `ffmpeg version` on the first
//!   matching line. Version tokens are ASCII graphic characters of at most
//!   [`MAX_VERSION_CHARS`] characters.
//! - No strict minimum version is enforced. `yt-dlp` versions older than
//!   [`MIN_RECOMMENDED_YT_DLP_VERSION`] remain `Available` and carry the
//!   [`WARNING_YT_DLP_VERSION_OLD`] warning.
//! - Raw engine stderr and configured paths never appear in errors or logs
//!   emitted by this module.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fetchly_shared::{AppSettings, EngineInfo, EngineState, EngineStatus, ErrorCode};

use crate::adapters::process_runner::{
    ProcessError, ProcessRequest, ProcessRunner, TokioProcessRunner,
};

/// Executable name discovered on `PATH` for `yt-dlp`.
pub const YT_DLP_BINARY_NAME: &str = "yt-dlp";
/// Executable name discovered on `PATH` for `FFmpeg`.
pub const FFMPEG_BINARY_NAME: &str = "ffmpeg";
/// Argument passed to `yt-dlp` to report its version.
pub const YT_DLP_VERSION_ARG: &str = "--version";
/// Argument passed to `FFmpeg` to report its version.
pub const FFMPEG_VERSION_ARG: &str = "-version";
/// Default deadline for a single version probe.
pub const DEFAULT_PROBE_TIMEOUT: Duration = Duration::from_secs(5);
/// Maximum stdout captured from a version probe (64 KiB).
pub const MAX_VERSION_OUTPUT_BYTES: usize = 64 * 1024;
/// Maximum accepted version token length in characters.
pub const MAX_VERSION_CHARS: usize = 64;
/// Oldest `yt-dlp` release date that does not trigger a warning.
pub const MIN_RECOMMENDED_YT_DLP_VERSION: (u16, u16, u16) = (2024, 1, 1);
/// Warning key for an invalid configured custom engine path.
pub const WARNING_INVALID_CUSTOM_PATH: &str = "invalid_custom_path";
/// Warning key when an engine exists but its version probe failed.
pub const WARNING_VERSION_PROBE_FAILED: &str = "version_probe_failed";
/// Warning key when an engine version probe returned unrecognized output.
pub const WARNING_VERSION_UNRECOGNIZED: &str = "version_unrecognized";
/// Warning key for a `yt-dlp` build older than the recommended date.
pub const WARNING_YT_DLP_VERSION_OLD: &str = "yt_dlp_version_old";

/// The two external engines Fetchly depends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EngineKind {
    /// `yt-dlp`, used for metadata, search, and downloads.
    YtDlp,
    /// `FFmpeg`, used for muxing downloaded streams.
    Ffmpeg,
}

impl EngineKind {
    /// Both supported engines in stable display order.
    pub const ALL: [Self; 2] = [Self::YtDlp, Self::Ffmpeg];

    /// Executable file name looked up on `PATH`.
    pub const fn binary_name(self) -> &'static str {
        match self {
            Self::YtDlp => YT_DLP_BINARY_NAME,
            Self::Ffmpeg => FFMPEG_BINARY_NAME,
        }
    }

    /// Human-readable engine name used in internal error messages.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::YtDlp => "yt-dlp",
            Self::Ffmpeg => "FFmpeg",
        }
    }

    /// Settings field name associated with this engine's custom path.
    pub const fn settings_field(self) -> &'static str {
        match self {
            Self::YtDlp => "yt_dlp_path",
            Self::Ffmpeg => "ffmpeg_path",
        }
    }

    /// Exact version-probe argument array for this engine.
    pub const fn version_args(self) -> [&'static str; 1] {
        match self {
            Self::YtDlp => [YT_DLP_VERSION_ARG],
            Self::Ffmpeg => [FFMPEG_VERSION_ARG],
        }
    }

    /// Stable shared error code used when this engine is not installed.
    pub const fn not_installed_code(self) -> ErrorCode {
        match self {
            Self::YtDlp => ErrorCode::EngineNotInstalled,
            Self::Ffmpeg => ErrorCode::FfmpegNotInstalled,
        }
    }
}

/// Why a configured custom engine path failed shape validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidPathReason {
    /// The path string is empty.
    Empty,
    /// The path contains a control character (including NUL).
    ControlCharacters,
    /// The path has leading or trailing whitespace.
    SurroundingWhitespace,
    /// The path is not absolute.
    NotAbsolute,
    /// The path points at the filesystem root.
    FilesystemRoot,
}

impl InvalidPathReason {
    /// Short static reason matching settings validation wording.
    pub const fn message(self) -> &'static str {
        match self {
            Self::Empty => "must not be empty",
            Self::ControlCharacters => "must not contain control characters",
            Self::SurroundingWhitespace => "must not have leading or trailing whitespace",
            Self::NotAbsolute => "must be an absolute path",
            Self::FilesystemRoot => "must not be the filesystem root",
        }
    }

    /// Stable snake_case key for sanitized logs.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::ControlCharacters => "control_characters",
            Self::SurroundingWhitespace => "surrounding_whitespace",
            Self::NotAbsolute => "not_absolute",
            Self::FilesystemRoot => "filesystem_root",
        }
    }
}

/// Sanitized engine discovery/probe errors (no raw stderr, no raw paths in
/// `Display`; structured paths stay available to map into [`EngineInfo`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    /// A configured custom path failed shape validation.
    InvalidCustomPath {
        /// Engine whose custom path was rejected.
        engine: EngineKind,
        /// Static validation reason.
        reason: InvalidPathReason,
    },
    /// The binary was not found at the configured path or on `PATH`.
    NotInstalled {
        /// Engine that could not be found.
        engine: EngineKind,
    },
    /// A candidate path exists but is not an executable file.
    NotExecutable {
        /// Engine whose candidate was rejected.
        engine: EngineKind,
        /// Rejected candidate path when known.
        path: Option<PathBuf>,
    },
    /// The version probe failed at the process-runner level.
    ProbeFailed {
        /// Engine whose version probe failed.
        engine: EngineKind,
        /// Resolved executable path.
        path: PathBuf,
        /// Sanitized runner error.
        process: ProcessError,
    },
    /// The version probe exited with a non-zero status.
    ProbeExited {
        /// Engine whose version probe failed.
        engine: EngineKind,
        /// Resolved executable path.
        path: PathBuf,
        /// Exit code when reported by the platform.
        exit_code: Option<i32>,
    },
    /// The version probe succeeded but output no recognized version token.
    ProbeUnrecognized {
        /// Engine whose version output was not recognized.
        engine: EngineKind,
        /// Resolved executable path.
        path: PathBuf,
    },
}

impl EngineError {
    /// Engine associated with this error.
    pub const fn engine(&self) -> EngineKind {
        match self {
            Self::InvalidCustomPath { engine, .. }
            | Self::NotInstalled { engine }
            | Self::NotExecutable { engine, .. }
            | Self::ProbeFailed { engine, .. }
            | Self::ProbeExited { engine, .. }
            | Self::ProbeUnrecognized { engine, .. } => *engine,
        }
    }

    /// Stable non-sensitive category for sanitized logs.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::InvalidCustomPath { .. } => "invalid_custom_path",
            Self::NotInstalled { .. } => "not_installed",
            Self::NotExecutable { .. } => "not_executable",
            Self::ProbeFailed { .. } => "probe_failed",
            Self::ProbeExited { .. } => "probe_exited",
            Self::ProbeUnrecognized { .. } => "probe_unrecognized",
        }
    }

    /// Maps this error into the UI-safe per-engine status shape.
    pub fn to_engine_info(&self) -> EngineInfo {
        match self {
            Self::InvalidCustomPath { .. } => EngineInfo {
                state: EngineState::NotExecutable,
                version: None,
                path: None,
                warning: Some(WARNING_INVALID_CUSTOM_PATH.to_owned()),
            },
            Self::NotInstalled { .. } => EngineInfo::missing(),
            Self::NotExecutable { path, .. } => EngineInfo {
                state: EngineState::NotExecutable,
                version: None,
                path: path_to_string(path.as_deref()),
                warning: None,
            },
            Self::ProbeFailed { path, .. } | Self::ProbeExited { path, .. } => EngineInfo {
                state: EngineState::NotExecutable,
                version: None,
                path: Some(path_string(path)),
                warning: Some(WARNING_VERSION_PROBE_FAILED.to_owned()),
            },
            Self::ProbeUnrecognized { path, .. } => EngineInfo {
                state: EngineState::NotExecutable,
                version: None,
                path: Some(path_string(path)),
                warning: Some(WARNING_VERSION_UNRECOGNIZED.to_owned()),
            },
        }
    }
}

impl fmt::Display for EngineError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidCustomPath { engine, reason } => write!(
                formatter,
                "the configured {} path is invalid: {}",
                engine.display_name(),
                reason.message()
            ),
            Self::NotInstalled { engine } => write!(
                formatter,
                "{} was not found in the configured path or on PATH; install {} or set its path in Settings",
                engine.display_name(),
                engine.binary_name()
            ),
            Self::NotExecutable { engine, .. } => write!(
                formatter,
                "{} exists but is not executable; check its permissions or set another path in Settings",
                engine.display_name()
            ),
            Self::ProbeFailed {
                engine, process, ..
            } => {
                write!(
                    formatter,
                    "{} version probe failed: {process}",
                    engine.display_name()
                )
            }
            Self::ProbeExited { engine, .. } => write!(
                formatter,
                "{} exited unsuccessfully while reporting its version",
                engine.display_name()
            ),
            Self::ProbeUnrecognized { engine, .. } => write!(
                formatter,
                "{} did not report a recognized version",
                engine.display_name()
            ),
        }
    }
}

impl std::error::Error for EngineError {}

/// Validates a configured custom engine path without touching the filesystem.
///
/// Mirrors the T-104 settings path rules so discovery rejects malformed paths
/// with the same clear reasons even when called directly.
pub fn validate_custom_path(raw: &str) -> Result<PathBuf, InvalidPathReason> {
    if raw.is_empty() {
        return Err(InvalidPathReason::Empty);
    }
    if raw.chars().any(char::is_control) {
        return Err(InvalidPathReason::ControlCharacters);
    }
    if raw.trim() != raw {
        return Err(InvalidPathReason::SurroundingWhitespace);
    }
    let path = PathBuf::from(raw);
    if !path.is_absolute() {
        return Err(InvalidPathReason::NotAbsolute);
    }
    if path.parent().is_none() {
        return Err(InvalidPathReason::FilesystemRoot);
    }
    Ok(path)
}

/// Resolves the executable path for an engine.
///
/// When `custom_path` is `Some`, it is validated and used exclusively (no
/// `PATH` fallback). Otherwise `path_env` (or the process `PATH` when `None`)
/// is scanned in order, ignoring empty/relative entries.
pub fn resolve_engine_path(
    kind: EngineKind,
    custom_path: Option<&str>,
    path_env: Option<&OsStr>,
) -> Result<PathBuf, EngineError> {
    if let Some(raw) = custom_path {
        let candidate =
            validate_custom_path(raw).map_err(|reason| EngineError::InvalidCustomPath {
                engine: kind,
                reason,
            })?;
        return validate_candidate(kind, candidate);
    }

    let path_value = match path_env {
        Some(value) => value.to_os_string(),
        None => std::env::var_os("PATH").unwrap_or_default(),
    };
    let mut non_executable: Option<PathBuf> = None;
    for dir in std::env::split_paths(&path_value) {
        if dir.as_os_str().is_empty() || !dir.is_absolute() {
            continue;
        }
        for candidate in path_candidates(kind, &dir) {
            match fs::metadata(&candidate) {
                Ok(metadata) if is_executable_file(&metadata) => return Ok(candidate),
                Ok(metadata) if metadata.is_file() && non_executable.is_none() => {
                    non_executable = Some(candidate);
                }
                _ => {}
            }
        }
    }

    match non_executable {
        Some(path) => Err(EngineError::NotExecutable {
            engine: kind,
            path: Some(path),
        }),
        None => Err(EngineError::NotInstalled { engine: kind }),
    }
}

fn validate_candidate(kind: EngineKind, candidate: PathBuf) -> Result<PathBuf, EngineError> {
    match fs::metadata(&candidate) {
        Ok(metadata) if is_executable_file(&metadata) => Ok(candidate),
        Ok(_) => Err(EngineError::NotExecutable {
            engine: kind,
            path: Some(candidate),
        }),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            Err(EngineError::NotInstalled { engine: kind })
        }
        Err(_) => Err(EngineError::NotExecutable {
            engine: kind,
            path: Some(candidate),
        }),
    }
}

#[cfg(unix)]
fn is_executable_file(metadata: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable_file(metadata: &fs::Metadata) -> bool {
    metadata.is_file()
}

#[cfg(not(windows))]
fn path_candidates(kind: EngineKind, dir: &Path) -> Vec<PathBuf> {
    vec![dir.join(kind.binary_name())]
}

#[cfg(windows)]
fn path_candidates(kind: EngineKind, dir: &Path) -> Vec<PathBuf> {
    let name = kind.binary_name();
    vec![dir.join(format!("{name}.exe")), dir.join(name)]
}

/// Parses the version token from `yt-dlp --version` or `ffmpeg -version`
/// stdout. Returns `None` for empty, malformed, or unrecognized output.
pub fn parse_version_output(kind: EngineKind, stdout: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(stdout);
    match kind {
        EngineKind::YtDlp => {
            let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
            let token = line.split_whitespace().next()?;
            sanitize_version_token(token)
        }
        EngineKind::Ffmpeg => {
            for line in text.lines() {
                let mut tokens = line.split_whitespace();
                let Some(first) = tokens.next() else {
                    continue;
                };
                let Some(second) = tokens.next() else {
                    continue;
                };
                if !first.eq_ignore_ascii_case("ffmpeg") || !second.eq_ignore_ascii_case("version")
                {
                    continue;
                }
                let token = tokens.next()?;
                return sanitize_version_token(token);
            }
            None
        }
    }
}

fn sanitize_version_token(token: &str) -> Option<String> {
    if token.is_empty()
        || token.chars().count() > MAX_VERSION_CHARS
        || !token.chars().all(|ch| ch.is_ascii_graphic())
    {
        return None;
    }
    Some(token.to_owned())
}

/// Returns a warning key when a dated `yt-dlp` version is older than
/// [`MIN_RECOMMENDED_YT_DLP_VERSION`]; never rejects the engine.
pub fn yt_dlp_version_warning(version: &str) -> Option<&'static str> {
    let mut parts = version.split('.');
    let year = parse_leading_u16(parts.next()?)?;
    let month = parse_leading_u16(parts.next()?)?;
    let day = parse_leading_u16(parts.next()?)?;
    if (year, month, day) < MIN_RECOMMENDED_YT_DLP_VERSION {
        Some(WARNING_YT_DLP_VERSION_OLD)
    } else {
        None
    }
}

fn parse_leading_u16(raw: &str) -> Option<u16> {
    let digits: String = raw.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse().ok()
}

/// Discovers an engine and probes its version, returning a typed error on any
/// failure.
///
/// On success the returned [`EngineInfo`] is `Available` with the parsed
/// version, resolved path string, and an optional old-version warning.
pub async fn probe_engine(
    runner: &dyn ProcessRunner,
    kind: EngineKind,
    custom_path: Option<&str>,
    path_env: Option<&OsStr>,
    timeout: Duration,
) -> Result<EngineInfo, EngineError> {
    let path = resolve_engine_path(kind, custom_path, path_env)?;
    let request = ProcessRequest::new(&path)
        .args(kind.version_args())
        .timeout(timeout)
        .max_stdout_bytes(MAX_VERSION_OUTPUT_BYTES);

    let output = match runner.run(request).await {
        Ok(output) => output,
        Err(ProcessError::NotInstalled) => return Err(EngineError::NotInstalled { engine: kind }),
        Err(ProcessError::NotExecutable) => {
            return Err(EngineError::NotExecutable {
                engine: kind,
                path: Some(path),
            });
        }
        Err(process) => {
            return Err(EngineError::ProbeFailed {
                engine: kind,
                path,
                process,
            });
        }
    };

    if !output.status.success {
        return Err(EngineError::ProbeExited {
            engine: kind,
            path,
            exit_code: output.status.code,
        });
    }

    let Some(version) = parse_version_output(kind, &output.stdout) else {
        return Err(EngineError::ProbeUnrecognized { engine: kind, path });
    };

    let warning = match kind {
        EngineKind::YtDlp => yt_dlp_version_warning(&version).map(str::to_owned),
        EngineKind::Ffmpeg => None,
    };

    Ok(EngineInfo {
        state: EngineState::Available,
        version: Some(version),
        path: Some(path_string(&path)),
        warning,
    })
}

/// Probes an engine and always returns a UI-safe [`EngineInfo`], logging only
/// a sanitized reason when discovery or probing fails.
pub async fn probe_engine_status(
    runner: &dyn ProcessRunner,
    kind: EngineKind,
    custom_path: Option<&str>,
    path_env: Option<&OsStr>,
    timeout: Duration,
) -> EngineInfo {
    match probe_engine(runner, kind, custom_path, path_env, timeout).await {
        Ok(info) => info,
        Err(error) => {
            tracing::warn!(
                engine = error.engine().binary_name(),
                reason = error.kind(),
                "engine discovery or version probe failed"
            );
            error.to_engine_info()
        }
    }
}

fn path_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn path_to_string(path: Option<&Path>) -> Option<String> {
    path.map(path_string)
}

#[derive(Debug, Clone)]
struct CachedEngineStatus {
    yt_dlp_path: Option<String>,
    ffmpeg_path: Option<String>,
    status: EngineStatus,
}

impl CachedEngineStatus {
    fn matches(&self, settings: &AppSettings) -> bool {
        self.yt_dlp_path == settings.yt_dlp_path && self.ffmpeg_path == settings.ffmpeg_path
    }
}

/// Discovers and version-probes both external engines and caches the result.
///
/// The cache is keyed by the configured custom paths. Calling
/// [`Self::status`] returns the cached status when the custom paths match,
/// while [`Self::refresh`] always performs a fresh probe and updates the cache.
pub struct EngineManager {
    runner: Arc<dyn ProcessRunner>,
    probe_timeout: Duration,
    path_env: Option<OsString>,
    cache: Mutex<Option<CachedEngineStatus>>,
}

impl EngineManager {
    /// Creates a manager that runs version probes through `runner`.
    pub fn new(runner: Arc<dyn ProcessRunner>) -> Self {
        Self {
            runner,
            probe_timeout: DEFAULT_PROBE_TIMEOUT,
            path_env: None,
            cache: Mutex::new(None),
        }
    }

    /// Creates a manager backed by the production [`TokioProcessRunner`].
    pub fn production() -> Self {
        Self::new(Arc::new(TokioProcessRunner::new()))
    }

    /// Overrides the per-engine version-probe timeout.
    pub fn with_probe_timeout(mut self, timeout: Duration) -> Self {
        self.probe_timeout = timeout;
        self
    }

    /// Overrides the `PATH` value used for discovery (tests/diagnostics).
    pub fn with_path_env(mut self, path_env: impl Into<OsString>) -> Self {
        self.path_env = Some(path_env.into());
        self
    }

    /// Returns the configured version-probe timeout.
    pub fn probe_timeout(&self) -> Duration {
        self.probe_timeout
    }

    /// Returns the cached status for `settings`, probing both engines when the
    /// cache is empty or was populated for different custom paths.
    pub async fn status(&self, settings: &AppSettings) -> EngineStatus {
        if let Some(status) = self.cached_status(settings) {
            return status;
        }
        self.refresh(settings).await
    }

    /// Forces a fresh probe of both engines and updates the cache.
    pub async fn refresh(&self, settings: &AppSettings) -> EngineStatus {
        let yt_dlp = probe_engine_status(
            self.runner.as_ref(),
            EngineKind::YtDlp,
            settings.yt_dlp_path.as_deref(),
            self.path_env.as_deref(),
            self.probe_timeout,
        )
        .await;
        let ffmpeg = probe_engine_status(
            self.runner.as_ref(),
            EngineKind::Ffmpeg,
            settings.ffmpeg_path.as_deref(),
            self.path_env.as_deref(),
            self.probe_timeout,
        )
        .await;
        let status = EngineStatus { yt_dlp, ffmpeg };
        let mut cache = match self.cache.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        *cache = Some(CachedEngineStatus {
            yt_dlp_path: settings.yt_dlp_path.clone(),
            ffmpeg_path: settings.ffmpeg_path.clone(),
            status: status.clone(),
        });
        status
    }

    fn cached_status(&self, settings: &AppSettings) -> Option<EngineStatus> {
        let cache = match self.cache.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        cache
            .as_ref()
            .filter(|entry| entry.matches(settings))
            .map(|entry| entry.status.clone())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;
    use crate::adapters::process_runner::{ProcessOutput, ProcessStatus};

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let unique = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "fetchly-engine-manager-test-{}-{label}-{unique}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp test directory");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }

        fn write_file(&self, name: &str, bytes: &[u8], executable: bool) -> PathBuf {
            let path = self.path.join(name);
            fs::write(&path, bytes).expect("write temp file");
            #[cfg(unix)]
            if executable {
                use std::os::unix::fs::PermissionsExt;
                let mut permissions = fs::metadata(&path).expect("metadata").permissions();
                permissions.set_mode(0o755);
                fs::set_permissions(&path, permissions).expect("chmod temp file");
            }
            #[cfg(not(unix))]
            let _ = executable;
            path
        }

        fn write_executable(&self, name: &str, bytes: &[u8]) -> PathBuf {
            self.write_file(name, bytes, true)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn path_str(path: &Path) -> &str {
        path.to_str().expect("temp path is UTF-8")
    }

    type Responder =
        Box<dyn Fn(&ProcessRequest) -> Result<ProcessOutput, ProcessError> + Send + Sync>;

    struct MockRunner {
        requests: Mutex<Vec<ProcessRequest>>,
        responses: Mutex<VecDeque<Result<ProcessOutput, ProcessError>>>,
        responder: Option<Responder>,
    }

    impl MockRunner {
        fn scripted(responses: Vec<Result<ProcessOutput, ProcessError>>) -> Arc<Self> {
            Arc::new(Self {
                requests: Mutex::new(Vec::new()),
                responses: Mutex::new(responses.into()),
                responder: None,
            })
        }

        fn responding<F>(responder: F) -> Arc<Self>
        where
            F: Fn(&ProcessRequest) -> Result<ProcessOutput, ProcessError> + Send + Sync + 'static,
        {
            Arc::new(Self {
                requests: Mutex::new(Vec::new()),
                responses: Mutex::new(VecDeque::new()),
                responder: Some(Box::new(responder)),
            })
        }

        fn requests(&self) -> Vec<ProcessRequest> {
            self.requests.lock().expect("requests lock").clone()
        }

        fn request_count(&self) -> usize {
            self.requests.lock().expect("requests lock").len()
        }
    }

    impl ProcessRunner for MockRunner {
        fn run(
            &self,
            request: ProcessRequest,
        ) -> Pin<Box<dyn Future<Output = Result<ProcessOutput, ProcessError>> + Send + '_>>
        {
            self.requests
                .lock()
                .expect("requests lock")
                .push(request.clone());
            let response = match &self.responder {
                Some(responder) => responder(&request),
                None => self
                    .responses
                    .lock()
                    .expect("responses lock")
                    .pop_front()
                    .unwrap_or_else(|| success_output(b"2026.12.21\n")),
            };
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

    fn failure_output(code: Option<i32>, stderr: &[u8]) -> ProcessOutput {
        ProcessOutput {
            status: ProcessStatus {
                success: false,
                code,
            },
            stdout: Vec::new(),
            stderr: stderr.to_vec(),
            stderr_truncated: false,
        }
    }

    fn version_responder(request: &ProcessRequest) -> Result<ProcessOutput, ProcessError> {
        let arg = request
            .args
            .first()
            .and_then(|arg| arg.to_str())
            .unwrap_or("");
        match arg {
            "--version" => success_output(b"2026.12.21\n"),
            "-version" => {
                success_output(b"ffmpeg version 6.1.1-3ubuntu5 Copyright (c) 2000-2024\n")
            }
            _ => Ok(failure_output(
                Some(2),
                b"unexpected version probe arguments",
            )),
        }
    }

    #[test]
    fn engine_constants_define_binary_names_and_version_arguments() {
        assert_eq!(EngineKind::ALL, [EngineKind::YtDlp, EngineKind::Ffmpeg]);
        assert_eq!(EngineKind::YtDlp.binary_name(), YT_DLP_BINARY_NAME);
        assert_eq!(EngineKind::Ffmpeg.binary_name(), FFMPEG_BINARY_NAME);
        assert_eq!(EngineKind::YtDlp.version_args(), ["--version"]);
        assert_eq!(EngineKind::Ffmpeg.version_args(), ["-version"]);
        assert_eq!(EngineKind::YtDlp.settings_field(), "yt_dlp_path");
        assert_eq!(EngineKind::Ffmpeg.settings_field(), "ffmpeg_path");
        assert_eq!(
            EngineKind::YtDlp.not_installed_code(),
            ErrorCode::EngineNotInstalled
        );
        assert_eq!(
            EngineKind::Ffmpeg.not_installed_code(),
            ErrorCode::FfmpegNotInstalled
        );
    }

    #[test]
    fn invalid_custom_paths_are_rejected_with_clear_reasons() {
        let cases = [
            ("", InvalidPathReason::Empty),
            ("relative/path", InvalidPathReason::NotAbsolute),
            ("/tmp/with\0nul", InvalidPathReason::ControlCharacters),
            ("/tmp/trailing ", InvalidPathReason::SurroundingWhitespace),
            ("   ", InvalidPathReason::SurroundingWhitespace),
        ];
        for (raw, reason) in cases {
            assert_eq!(validate_custom_path(raw), Err(reason), "raw: {raw:?}");
            assert!(!reason.message().is_empty());
            assert!(!reason.key().is_empty());
        }
        #[cfg(unix)]
        assert_eq!(
            validate_custom_path("/"),
            Err(InvalidPathReason::FilesystemRoot)
        );

        let error = EngineError::InvalidCustomPath {
            engine: EngineKind::YtDlp,
            reason: InvalidPathReason::NotAbsolute,
        };
        let message = error.to_string();
        assert!(message.contains("yt-dlp"));
        assert!(message.contains("absolute path"));
        assert!(!message.contains("relative/path"));
    }

    #[test]
    fn path_discovery_prefers_custom_and_scans_absolute_path_entries() {
        let path_dir = TempDir::new("path-lookup");
        let custom_dir = TempDir::new("custom-lookup");
        let path_bin = path_dir.write_executable("yt-dlp", b"#!/bin/sh\necho 1\n");
        let custom_bin = custom_dir.write_executable("yt-dlp", b"#!/bin/sh\necho 2\n");
        let env = path_dir.path().as_os_str();

        assert_eq!(
            resolve_engine_path(EngineKind::YtDlp, Some(path_str(&custom_bin)), Some(env))
                .expect("custom path resolves"),
            custom_bin
        );
        assert_eq!(
            resolve_engine_path(EngineKind::YtDlp, None, Some(env)).expect("PATH lookup resolves"),
            path_bin
        );
        assert_eq!(
            resolve_engine_path(EngineKind::YtDlp, None, Some(OsStr::new(""))).unwrap_err(),
            EngineError::NotInstalled {
                engine: EngineKind::YtDlp
            }
        );
        assert_eq!(
            resolve_engine_path(EngineKind::YtDlp, None, Some(OsStr::new("."))).unwrap_err(),
            EngineError::NotInstalled {
                engine: EngineKind::YtDlp
            },
            "relative PATH entries must be ignored"
        );

        // A broken custom path must not silently fall back to PATH.
        let missing_custom = custom_dir.path().join("missing-yt-dlp");
        assert_eq!(
            resolve_engine_path(
                EngineKind::YtDlp,
                Some(path_str(&missing_custom)),
                Some(env)
            )
            .unwrap_err(),
            EngineError::NotInstalled {
                engine: EngineKind::YtDlp
            }
        );
        assert_eq!(
            resolve_engine_path(EngineKind::YtDlp, Some("relative/yt-dlp"), Some(env)).unwrap_err(),
            EngineError::InvalidCustomPath {
                engine: EngineKind::YtDlp,
                reason: InvalidPathReason::NotAbsolute
            }
        );
    }

    #[cfg(unix)]
    #[test]
    fn path_discovery_reports_non_executable_candidates_and_continues_scanning() {
        let blocked_dir = TempDir::new("blocked");
        let good_dir = TempDir::new("good");
        let blocked = blocked_dir.write_file("ffmpeg", b"#!/bin/sh\necho blocked\n", false);
        let good = good_dir.write_executable("ffmpeg", b"#!/bin/sh\necho good\n");

        let only_blocked = resolve_engine_path(
            EngineKind::Ffmpeg,
            None,
            Some(blocked_dir.path().as_os_str()),
        )
        .unwrap_err();
        assert_eq!(
            only_blocked,
            EngineError::NotExecutable {
                engine: EngineKind::Ffmpeg,
                path: Some(blocked.clone())
            }
        );
        let info = only_blocked.to_engine_info();
        assert_eq!(info.state, EngineState::NotExecutable);
        assert_eq!(info.path.as_deref(), Some(path_str(&blocked)));
        assert_eq!(info.warning, None);

        let combined =
            std::env::join_paths([blocked_dir.path(), good_dir.path()]).expect("join PATH");
        assert_eq!(
            resolve_engine_path(EngineKind::Ffmpeg, None, Some(&combined))
                .expect("later executable entry wins"),
            good
        );

        // Custom non-executable paths are rejected without PATH fallback.
        let error = resolve_engine_path(
            EngineKind::Ffmpeg,
            Some(path_str(&blocked)),
            Some(good_dir.path().as_os_str()),
        )
        .unwrap_err();
        assert_eq!(
            error,
            EngineError::NotExecutable {
                engine: EngineKind::Ffmpeg,
                path: Some(blocked)
            }
        );
    }

    #[test]
    fn directory_custom_paths_are_not_executable() {
        let dir = TempDir::new("directory-candidate");
        let error = resolve_engine_path(
            EngineKind::YtDlp,
            Some(path_str(dir.path())),
            Some(OsStr::new("")),
        )
        .unwrap_err();
        assert!(matches!(
            error,
            EngineError::NotExecutable {
                engine: EngineKind::YtDlp,
                path: Some(_)
            }
        ));
    }

    #[test]
    fn parse_version_output_handles_yt_dlp_and_ffmpeg_formats() {
        assert_eq!(
            parse_version_output(EngineKind::YtDlp, b"\n  2026.12.21\r\n"),
            Some("2026.12.21".to_owned())
        );
        assert_eq!(
            parse_version_output(EngineKind::YtDlp, b"2026.12.21 extra\n"),
            Some("2026.12.21".to_owned())
        );
        assert_eq!(
            parse_version_output(
                EngineKind::Ffmpeg,
                b"ffmpeg version 6.1.1-3ubuntu5 Copyright (c) 2000-2024\nbuilt with gcc\n"
            ),
            Some("6.1.1-3ubuntu5".to_owned())
        );
        assert_eq!(
            parse_version_output(EngineKind::Ffmpeg, b"FFmpeg version n7.0.2 Copyright\n"),
            Some("n7.0.2".to_owned())
        );
        assert_eq!(
            parse_version_output(EngineKind::Ffmpeg, b"not ffmpeg output\n"),
            None
        );
        assert_eq!(parse_version_output(EngineKind::YtDlp, b"   \n"), None);
        assert_eq!(parse_version_output(EngineKind::YtDlp, b"\x07bad\n"), None);
        let too_long = "9".repeat(MAX_VERSION_CHARS + 1);
        assert_eq!(
            parse_version_output(EngineKind::YtDlp, too_long.as_bytes()),
            None
        );
    }

    #[test]
    fn old_yt_dlp_versions_produce_a_warning_without_rejection() {
        assert_eq!(
            yt_dlp_version_warning("2023.07.06"),
            Some(WARNING_YT_DLP_VERSION_OLD)
        );
        assert_eq!(
            yt_dlp_version_warning("2023.12.30"),
            Some(WARNING_YT_DLP_VERSION_OLD)
        );
        assert_eq!(yt_dlp_version_warning("2024.01.01"), None);
        assert_eq!(yt_dlp_version_warning("2026.12.21-fetchly-fake"), None);
        assert_eq!(yt_dlp_version_warning("custom-build"), None);
    }

    #[tokio::test]
    async fn probe_engine_uses_exact_version_arguments_and_reports_available() {
        let dir = TempDir::new("probe-args");
        let yt_dlp = dir.write_executable("yt-dlp", b"#!/bin/sh\necho 2026.12.21\n");
        let ffmpeg = dir.write_executable("ffmpeg", b"#!/bin/sh\necho ffmpeg version 6.1.1\n");
        let runner = MockRunner::responding(version_responder);

        let yt_info = probe_engine(
            runner.as_ref(),
            EngineKind::YtDlp,
            Some(path_str(&yt_dlp)),
            Some(path_str(dir.path()).as_ref()),
            Duration::from_millis(1234),
        )
        .await
        .expect("yt-dlp probe succeeds");
        assert_eq!(
            yt_info,
            EngineInfo {
                state: EngineState::Available,
                version: Some("2026.12.21".to_owned()),
                path: Some(path_str(&yt_dlp).to_owned()),
                warning: None,
            }
        );

        let ffmpeg_info = probe_engine(
            runner.as_ref(),
            EngineKind::Ffmpeg,
            Some(path_str(&ffmpeg)),
            None,
            Duration::from_secs(2),
        )
        .await
        .expect("ffmpeg probe succeeds");
        assert_eq!(
            ffmpeg_info,
            EngineInfo {
                state: EngineState::Available,
                version: Some("6.1.1-3ubuntu5".to_owned()),
                path: Some(path_str(&ffmpeg).to_owned()),
                warning: None,
            }
        );

        let requests = runner.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].program, yt_dlp);
        let yt_args: Vec<&str> = requests[0]
            .args
            .iter()
            .map(|arg| arg.to_str().expect("utf-8 arg"))
            .collect();
        assert_eq!(yt_args, ["--version"]);
        assert_eq!(requests[0].timeout, Duration::from_millis(1234));
        assert_eq!(requests[0].max_stdout_bytes, MAX_VERSION_OUTPUT_BYTES);
        assert!(requests[0].cancel.is_none());

        assert_eq!(requests[1].program, ffmpeg);
        let ffmpeg_args: Vec<&str> = requests[1]
            .args
            .iter()
            .map(|arg| arg.to_str().expect("utf-8 arg"))
            .collect();
        assert_eq!(ffmpeg_args, ["-version"]);
        assert_eq!(requests[1].timeout, Duration::from_secs(2));
    }

    #[tokio::test]
    async fn probe_engine_maps_process_and_output_failures_to_clear_errors_and_info() {
        let dir = TempDir::new("probe-failures");
        let executable = dir.write_executable("yt-dlp", b"#!/bin/sh\necho 1\n");
        let path_arg = path_str(&executable);

        let not_executable = probe_engine(
            MockRunner::scripted(vec![Err(ProcessError::NotExecutable)]).as_ref(),
            EngineKind::YtDlp,
            Some(path_arg),
            None,
            Duration::from_secs(1),
        )
        .await
        .unwrap_err();
        assert_eq!(
            not_executable,
            EngineError::NotExecutable {
                engine: EngineKind::YtDlp,
                path: Some(executable.clone())
            }
        );
        let info = not_executable.to_engine_info();
        assert_eq!(info.state, EngineState::NotExecutable);
        assert_eq!(info.path.as_deref(), Some(path_arg));
        assert_eq!(info.warning, None);

        let not_installed = probe_engine(
            MockRunner::scripted(vec![Err(ProcessError::NotInstalled)]).as_ref(),
            EngineKind::YtDlp,
            Some(path_arg),
            None,
            Duration::from_secs(1),
        )
        .await
        .unwrap_err();
        assert_eq!(
            not_installed,
            EngineError::NotInstalled {
                engine: EngineKind::YtDlp
            }
        );
        assert_eq!(not_installed.to_engine_info(), EngineInfo::missing());

        for process in [
            ProcessError::Timeout,
            ProcessError::Canceled,
            ProcessError::Io { stage: "spawn" },
            ProcessError::OutputLimitExceeded {
                stream: crate::adapters::process_runner::ProcessStream::Stdout,
            },
        ] {
            let error = probe_engine(
                MockRunner::scripted(vec![Err(process.clone())]).as_ref(),
                EngineKind::YtDlp,
                Some(path_arg),
                None,
                Duration::from_secs(1),
            )
            .await
            .unwrap_err();
            assert_eq!(
                error,
                EngineError::ProbeFailed {
                    engine: EngineKind::YtDlp,
                    path: executable.clone(),
                    process
                }
            );
            assert_eq!(error.kind(), "probe_failed");
            let info = error.to_engine_info();
            assert_eq!(info.state, EngineState::NotExecutable);
            assert_eq!(info.path.as_deref(), Some(path_arg));
            assert_eq!(info.warning.as_deref(), Some(WARNING_VERSION_PROBE_FAILED));
        }

        let exited = probe_engine(
            MockRunner::scripted(vec![Ok(failure_output(Some(2), b"raw secret stderr"))]).as_ref(),
            EngineKind::YtDlp,
            Some(path_arg),
            None,
            Duration::from_secs(1),
        )
        .await
        .unwrap_err();
        assert_eq!(
            exited,
            EngineError::ProbeExited {
                engine: EngineKind::YtDlp,
                path: executable.clone(),
                exit_code: Some(2)
            }
        );
        assert!(!exited.to_string().contains("raw secret stderr"));
        assert_eq!(
            exited.to_engine_info().warning.as_deref(),
            Some(WARNING_VERSION_PROBE_FAILED)
        );

        let unrecognized = probe_engine(
            MockRunner::scripted(vec![success_output(b"")]).as_ref(),
            EngineKind::Ffmpeg,
            Some(path_arg),
            None,
            Duration::from_secs(1),
        )
        .await
        .unwrap_err();
        assert_eq!(
            unrecognized,
            EngineError::ProbeUnrecognized {
                engine: EngineKind::Ffmpeg,
                path: executable.clone()
            }
        );
        let info = unrecognized.to_engine_info();
        assert_eq!(info.state, EngineState::NotExecutable);
        assert_eq!(info.warning.as_deref(), Some(WARNING_VERSION_UNRECOGNIZED));

        let old_available = probe_engine(
            MockRunner::scripted(vec![success_output(b"2023.07.06\n")]).as_ref(),
            EngineKind::YtDlp,
            Some(path_arg),
            None,
            Duration::from_secs(1),
        )
        .await
        .expect("old yt-dlp stays available");
        assert_eq!(old_available.state, EngineState::Available);
        assert_eq!(old_available.version.as_deref(), Some("2023.07.06"));
        assert_eq!(
            old_available.warning.as_deref(),
            Some(WARNING_YT_DLP_VERSION_OLD)
        );
    }

    #[tokio::test]
    async fn engine_manager_caches_by_settings_paths_and_refreshes() {
        let path_dir = TempDir::new("manager-path");
        let custom_dir = TempDir::new("manager-custom");
        path_dir.write_executable("yt-dlp", b"#!/bin/sh\necho 1\n");
        path_dir.write_executable("ffmpeg", b"#!/bin/sh\necho 1\n");
        let custom_yt_dlp = custom_dir.write_executable("yt-dlp", b"#!/bin/sh\necho 1\n");

        let runner = MockRunner::responding(version_responder);
        let manager = EngineManager::new(runner.clone())
            .with_path_env(path_dir.path().as_os_str().to_os_string())
            .with_probe_timeout(Duration::from_secs(3));
        assert_eq!(manager.probe_timeout(), Duration::from_secs(3));

        let settings = AppSettings::default();
        let first = manager.status(&settings).await;
        assert_eq!(first.yt_dlp.state, EngineState::Available);
        assert_eq!(first.yt_dlp.version.as_deref(), Some("2026.12.21"));
        assert_eq!(first.ffmpeg.state, EngineState::Available);
        assert_eq!(first.ffmpeg.version.as_deref(), Some("6.1.1-3ubuntu5"));
        assert_eq!(runner.request_count(), 2);

        let cached = manager.status(&settings).await;
        assert_eq!(cached, first);
        assert_eq!(runner.request_count(), 2, "status must use the cache");

        let refreshed = manager.refresh(&settings).await;
        assert_eq!(refreshed, first);
        assert_eq!(runner.request_count(), 4, "refresh must probe again");

        let settings_with_custom = AppSettings {
            yt_dlp_path: Some(path_str(&custom_yt_dlp).to_owned()),
            ..AppSettings::default()
        };
        let status = manager.status(&settings_with_custom).await;
        assert_eq!(status.yt_dlp.state, EngineState::Available);
        assert_eq!(runner.request_count(), 6);
        let requests = runner.requests();
        assert_eq!(requests[4].program, custom_yt_dlp);
        assert_eq!(requests[5].program, path_dir.path().join("ffmpeg"));

        let settings_with_missing = AppSettings {
            yt_dlp_path: Some(path_str(&custom_yt_dlp).to_owned()),
            ffmpeg_path: Some(path_str(&custom_dir.path().join("missing-ffmpeg")).to_owned()),
            ..AppSettings::default()
        };
        let status = manager.status(&settings_with_missing).await;
        assert_eq!(status.yt_dlp.state, EngineState::Available);
        assert_eq!(status.ffmpeg.state, EngineState::Missing);
        assert_eq!(status.ffmpeg.path, None);
        assert_eq!(
            runner.request_count(),
            7,
            "missing ffmpeg must not be probed or fall back to PATH"
        );
    }

    #[tokio::test]
    async fn engine_manager_reports_invalid_custom_path_without_probing_or_path_fallback() {
        let path_dir = TempDir::new("manager-invalid");
        path_dir.write_executable("yt-dlp", b"#!/bin/sh\necho 1\n");
        path_dir.write_executable("ffmpeg", b"#!/bin/sh\necho 1\n");
        let runner = MockRunner::responding(version_responder);
        let manager = EngineManager::new(runner.clone())
            .with_path_env(path_dir.path().as_os_str().to_os_string());

        let settings = AppSettings {
            yt_dlp_path: Some("relative/yt-dlp".to_owned()),
            ffmpeg_path: Some(path_str(&path_dir.path().join("missing-ffmpeg")).to_owned()),
            ..AppSettings::default()
        };
        let status = manager.status(&settings).await;
        assert_eq!(status.yt_dlp.state, EngineState::NotExecutable);
        assert_eq!(status.yt_dlp.version, None);
        assert_eq!(status.yt_dlp.path, None);
        assert_eq!(
            status.yt_dlp.warning.as_deref(),
            Some(WARNING_INVALID_CUSTOM_PATH)
        );
        assert_eq!(status.ffmpeg.state, EngineState::Missing);
        assert_eq!(runner.request_count(), 0);
    }
}
