//! Local rolling logging initialization (T-606).
//!
//! Fetchly logs locally only: no telemetry, no remote transport, and no
//! secrets/paths/raw engine output by default (D-009, T-405). Logs are written
//! synchronously through a small size-bounded rolling file writer under
//! [`AppPaths::logs_dir`](crate::app::paths::AppPaths::logs_dir):
//!
//! - `fetchly.log` is the active file.
//! - `fetchly.log.1`, `fetchly.log.2`, ... are rotated newest-to-oldest.
//! - Default limits are 3 files × 1 MiB ([`DEFAULT_MAX_LOG_FILES`] ×
//!   [`DEFAULT_MAX_LOG_BYTES`]); when the active file would exceed the size
//!   limit it is rotated and the oldest file is discarded.
//!
//! The standard `RUST_LOG` environment variable overrides the default `info`
//! filter. The override is bounded: invalid/empty/overly long/control-bearing
//! values fall back to `info`, and `trace` directives are clamped to `debug`.
//!
//! All initialization failures are non-fatal. If the logs directory or active
//! file cannot be created, the app falls back to a stderr-only subscriber with
//! a sanitized warning (static reason only, never the filesystem path). If a
//! later write/rotation fails, the file sink is disabled for the process and
//! log calls never panic or propagate I/O errors into application code.
//!
//! Logging policy and diagnostic collection guidance live in `docs/logging.md`.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;

/// Active local log file name inside the app logs directory.
pub const LOG_FILE_NAME: &str = "fetchly.log";
/// Default maximum size of each local log file before rotation (1 MiB).
pub const DEFAULT_MAX_LOG_BYTES: usize = 1024 * 1024;
/// Default maximum number of local log files kept (active + rotated).
pub const DEFAULT_MAX_LOG_FILES: usize = 3;
/// Environment variable that can override the default `info` filter.
pub const LOG_FILTER_ENV: &str = "RUST_LOG";
/// Default log filter used when `RUST_LOG` is absent or unusable.
pub const DEFAULT_LOG_FILTER: &str = "info";

/// Hard upper bound on the accepted `RUST_LOG` value length.
const MAX_LOG_FILTER_CHARS: usize = 256;
/// Hard upper bound on kept log files (protects against accidental huge values).
const MAX_LOG_FILES_LIMIT: usize = 32;

/// Process-wide guard so repeated initialization is a safe no-op.
static INITIALIZED: AtomicBool = AtomicBool::new(false);

/// Size/file-count limits for the rolling local log writer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoggingConfig {
    /// Maximum size in bytes of each log file before rotation.
    pub max_bytes: usize,
    /// Maximum number of log files kept (the active file plus rotated files).
    pub max_files: usize,
}

impl Default for LoggingConfig {
    fn default() -> Self {
        Self {
            max_bytes: DEFAULT_MAX_LOG_BYTES,
            max_files: DEFAULT_MAX_LOG_FILES,
        }
    }
}

impl LoggingConfig {
    /// Creates a custom configuration. Zero values are normalized to `1` and
    /// oversized file counts are capped.
    pub const fn new(max_bytes: usize, max_files: usize) -> Self {
        Self {
            max_bytes,
            max_files,
        }
    }

    const fn normalized(self) -> Self {
        let max_bytes = if self.max_bytes == 0 {
            1
        } else {
            self.max_bytes
        };
        let max_files = if self.max_files == 0 {
            1
        } else if self.max_files > MAX_LOG_FILES_LIMIT {
            MAX_LOG_FILES_LIMIT
        } else {
            self.max_files
        };
        Self {
            max_bytes,
            max_files,
        }
    }
}

/// Resulting logging mode after initialization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoggingMode {
    /// Local rolling file logging is active.
    File,
    /// Logs directory/file was unavailable; logs go to stderr only.
    StderrFallback,
    /// A global subscriber was already installed; initialization was skipped.
    AlreadyInitialized,
}

/// Handle returned by logging initialization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoggingHandle {
    mode: LoggingMode,
    logs_dir: Option<PathBuf>,
}

impl LoggingHandle {
    /// Effective logging mode.
    pub fn mode(&self) -> LoggingMode {
        self.mode
    }

    /// Logs directory associated with this initialization, when known.
    pub fn logs_dir(&self) -> Option<&Path> {
        self.logs_dir.as_deref()
    }

    /// Whether local rolling file logging is active.
    pub fn is_file_logging(&self) -> bool {
        self.mode == LoggingMode::File
    }
}

/// Thread-safe size-bounded rolling local file writer.
///
/// Clones share the same underlying file and rotation state. All writes are
/// serialized through a mutex and flushed immediately. I/O errors are swallowed
/// after disabling the sink so logging can never crash or disturb the app.
#[derive(Debug, Clone)]
pub struct RollingLogWriter {
    inner: Arc<WriterInner>,
}

#[derive(Debug)]
struct WriterInner {
    logs_dir: PathBuf,
    config: LoggingConfig,
    state: Mutex<WriterState>,
}

#[derive(Debug)]
struct WriterState {
    file: Option<File>,
    current_len: u64,
    failed: bool,
}

impl RollingLogWriter {
    /// Opens (creating the directory/file lazily) the local rolling log writer.
    ///
    /// Returns an error instead of panicking when the directory or file cannot
    /// be created. Pre-existing files larger than `max_bytes` are truncated so
    /// the configured size bound is enforced from the first write.
    pub fn open(logs_dir: &Path, config: LoggingConfig) -> io::Result<Self> {
        let config = config.normalized();
        fs::create_dir_all(logs_dir)?;
        let path = logs_dir.join(LOG_FILE_NAME);
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let mut current_len = file.metadata()?.len();
        if current_len > config.max_bytes as u64 {
            file.set_len(0)?;
            current_len = 0;
        }
        Ok(Self {
            inner: Arc::new(WriterInner {
                logs_dir: logs_dir.to_path_buf(),
                config,
                state: Mutex::new(WriterState {
                    file: Some(file),
                    current_len,
                    failed: false,
                }),
            }),
        })
    }

    /// Resolved logs directory.
    pub fn logs_dir(&self) -> &Path {
        &self.inner.logs_dir
    }

    /// Normalized configuration in effect.
    pub fn config(&self) -> LoggingConfig {
        self.inner.config
    }

    /// Path of the active log file.
    pub fn current_path(&self) -> PathBuf {
        self.inner.logs_dir.join(LOG_FILE_NAME)
    }

    /// Path of a rotated log file (`1` = newest rotated).
    pub fn rotated_path(&self, index: usize) -> PathBuf {
        if index == 0 {
            self.current_path()
        } else {
            self.inner.rotated_path(index)
        }
    }

    fn write_record(&self, buf: &[u8]) -> io::Result<()> {
        let mut state = match self.inner.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if state.failed {
            return Ok(());
        }
        if let Err(error) = self.write_locked(&mut state, buf) {
            // Disable the file sink and drop the failed handle. Subscriber
            // writers ignore this error so logs never break app behavior.
            state.failed = true;
            state.file = None;
            return Err(error);
        }
        Ok(())
    }

    fn write_locked(&self, state: &mut WriterState, buf: &[u8]) -> io::Result<()> {
        if buf.is_empty() {
            return Ok(());
        }
        let max_bytes = self.inner.config.max_bytes;
        if state.current_len > 0
            && state.current_len.saturating_add(buf.len() as u64) > max_bytes as u64
        {
            self.rotate_locked(state)?;
        }

        let mut payload = buf;
        let mut append_newline = false;
        if payload.len() > max_bytes {
            let limit = max_bytes.saturating_sub(1);
            let end = truncate_char_boundary(payload, limit);
            payload = &payload[..end];
            append_newline = max_bytes > 0;
        }

        let Some(file) = state.file.as_mut() else {
            return Ok(());
        };
        if !payload.is_empty() {
            file.write_all(payload)?;
        }
        if append_newline {
            file.write_all(b"\n")?;
        }
        state.current_len = state
            .current_len
            .saturating_add(payload.len() as u64)
            .saturating_add(u64::from(append_newline));
        file.flush()?;
        Ok(())
    }

    fn rotate_locked(&self, state: &mut WriterState) -> io::Result<()> {
        // Close the active handle first so renaming works on every platform.
        state.file = None;
        let current = self.inner.logs_dir.join(LOG_FILE_NAME);
        let max_files = self.inner.config.max_files;

        if max_files <= 1 {
            let file = OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&current)?;
            state.file = Some(file);
            state.current_len = 0;
            return Ok(());
        }

        let oldest = self.inner.rotated_path(max_files - 1);
        remove_file_if_exists(&oldest)?;
        for index in (1..max_files - 1).rev() {
            let from = self.inner.rotated_path(index);
            let to = self.inner.rotated_path(index + 1);
            rename_if_exists(&from, &to)?;
        }
        rename_if_exists(&current, &self.inner.rotated_path(1))?;

        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&current)?;
        state.file = Some(file);
        state.current_len = 0;
        Ok(())
    }
}

impl WriterInner {
    fn rotated_path(&self, index: usize) -> PathBuf {
        self.logs_dir.join(format!("{LOG_FILE_NAME}.{index}"))
    }
}

impl Write for RollingLogWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        // Errors are handled inside `write_record`; logging must never bubble
        // filesystem failures into application code.
        let _ = self.write_record(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for RollingLogWriter {
    type Writer = RollingLogWriter;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

fn remove_file_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn rename_if_exists(from: &Path, to: &Path) -> io::Result<()> {
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// Returns the longest prefix of `bytes` no longer than `max` that ends on a
/// UTF-8 character boundary (when the input is valid UTF-8).
fn truncate_char_boundary(bytes: &[u8], max: usize) -> usize {
    if bytes.len() <= max {
        return bytes.len();
    }
    let mut end = max;
    while end > 0 && (bytes[end] & 0xC0) == 0x80 {
        end -= 1;
    }
    end
}

/// Resolves the bounded log filter from a `RUST_LOG` value.
///
/// - Absent/empty/whitespace → `info`.
/// - Too long, control-bearing, or syntactically invalid → `info`.
/// - `trace` directives are clamped to `debug` so verbose trace output cannot
///   bloat the bounded local files.
pub fn resolve_filter(rust_log: Option<&str>) -> EnvFilter {
    let Some(raw) = rust_log.map(str::trim).filter(|value| !value.is_empty()) else {
        return EnvFilter::new(DEFAULT_LOG_FILTER);
    };
    if raw.chars().count() > MAX_LOG_FILTER_CHARS || raw.chars().any(char::is_control) {
        return EnvFilter::new(DEFAULT_LOG_FILTER);
    }
    let bounded = raw
        .split(',')
        .map(str::trim)
        .filter(|segment| !segment.is_empty())
        .map(clamp_directive_level)
        .collect::<Vec<_>>()
        .join(",");
    if bounded.is_empty() {
        return EnvFilter::new(DEFAULT_LOG_FILTER);
    }
    EnvFilter::try_new(&bounded).unwrap_or_else(|_| EnvFilter::new(DEFAULT_LOG_FILTER))
}

const KNOWN_LOG_LEVELS: [&str; 6] = ["off", "error", "warn", "info", "debug", "trace"];

fn clamp_directive_level(segment: &str) -> String {
    let trimmed = segment.trim();
    if trimmed.eq_ignore_ascii_case("trace") {
        return "debug".to_owned();
    }
    if KNOWN_LOG_LEVELS
        .iter()
        .any(|level| trimmed.eq_ignore_ascii_case(level))
    {
        return trimmed.to_owned();
    }
    if let Some((target, level)) = trimmed.rsplit_once('=') {
        if level.trim().eq_ignore_ascii_case("trace") {
            return format!("{}=debug", target.trim_end());
        }
        return trimmed.to_owned();
    }
    // EnvFilter treats a bare target directive as trace; clamp it to debug.
    format!("{trimmed}=debug")
}

fn filter_from_env() -> EnvFilter {
    let raw = std::env::var(LOG_FILTER_ENV).ok();
    resolve_filter(raw.as_deref())
}

fn build_fmt_subscriber<W>(
    writer: W,
    filter: EnvFilter,
) -> impl tracing::Subscriber + Send + Sync + 'static
where
    W: for<'a> MakeWriter<'a> + Send + Sync + 'static,
{
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(writer)
        .with_ansi(false)
        .with_target(true)
        .with_level(true)
        .with_file(false)
        .with_line_number(false)
        .with_thread_ids(false)
        .with_thread_names(false)
        .finish()
}

fn set_global_subscriber<W>(writer: W, filter: EnvFilter) -> bool
where
    W: for<'a> MakeWriter<'a> + Send + Sync + 'static,
{
    tracing::subscriber::set_global_default(build_fmt_subscriber(writer, filter)).is_ok()
}

/// Builds a file-backed formatting subscriber without installing it globally.
///
/// Useful for tests and scoped `tracing::subscriber::with_default` sessions;
/// returns `Err` when the logs directory/file is unavailable.
pub fn build_file_subscriber(
    logs_dir: &Path,
    config: LoggingConfig,
    filter: EnvFilter,
) -> io::Result<impl tracing::Subscriber + Send + Sync + 'static> {
    let writer = RollingLogWriter::open(logs_dir, config)?;
    Ok(build_fmt_subscriber(writer, filter))
}

/// Builds a stderr-only formatting subscriber without installing it globally.
pub fn build_stderr_subscriber(
    filter: EnvFilter,
) -> impl tracing::Subscriber + Send + Sync + 'static {
    build_fmt_subscriber(std::io::stderr, filter)
}

#[derive(Debug)]
enum LoggingBackend {
    File(RollingLogWriter),
    Stderr { reason: &'static str },
}

/// Prepared (but not yet globally installed) logging subscriber.
///
/// Splitting preparation from installation keeps the fallback decision testable
/// without touching the process-global tracing subscriber.
pub struct PreparedLogging {
    backend: LoggingBackend,
    filter: EnvFilter,
    logs_dir: Option<PathBuf>,
}

impl PreparedLogging {
    /// Logging mode that will be used if installed.
    pub fn mode(&self) -> LoggingMode {
        match self.backend {
            LoggingBackend::File(_) => LoggingMode::File,
            LoggingBackend::Stderr { .. } => LoggingMode::StderrFallback,
        }
    }

    /// Logs directory associated with this initialization, when known.
    pub fn logs_dir(&self) -> Option<&Path> {
        self.logs_dir.as_deref()
    }

    /// Installs the prepared subscriber as the global default, ignoring
    /// failures (for example when another subscriber is already installed).
    #[must_use]
    pub fn install(self) -> LoggingHandle {
        if INITIALIZED.swap(true, Ordering::SeqCst) {
            return LoggingHandle {
                mode: LoggingMode::AlreadyInitialized,
                logs_dir: self.logs_dir,
            };
        }

        let PreparedLogging {
            backend,
            filter,
            logs_dir,
        } = self;
        match backend {
            LoggingBackend::File(writer) => {
                if set_global_subscriber(writer, filter) {
                    tracing::info!("local rolling logs initialized");
                    LoggingHandle {
                        mode: LoggingMode::File,
                        logs_dir,
                    }
                } else {
                    LoggingHandle {
                        mode: LoggingMode::AlreadyInitialized,
                        logs_dir,
                    }
                }
            }
            LoggingBackend::Stderr { reason } => {
                if set_global_subscriber(std::io::stderr, filter) {
                    tracing::warn!(reason, "local file logging unavailable; using stderr only");
                    LoggingHandle {
                        mode: LoggingMode::StderrFallback,
                        logs_dir,
                    }
                } else {
                    LoggingHandle {
                        mode: LoggingMode::AlreadyInitialized,
                        logs_dir,
                    }
                }
            }
        }
    }
}

/// Prepares rolling file logging using the `RUST_LOG` override, falling back to
/// a stderr subscriber when the logs directory/file cannot be created.
pub fn prepare_logging(logs_dir: &Path, config: LoggingConfig) -> PreparedLogging {
    prepare_logging_with_filter(logs_dir, config, filter_from_env())
}

/// Prepares rolling file logging with an explicit filter (testable variant).
pub fn prepare_logging_with_filter(
    logs_dir: &Path,
    config: LoggingConfig,
    filter: EnvFilter,
) -> PreparedLogging {
    match RollingLogWriter::open(logs_dir, config) {
        Ok(writer) => PreparedLogging {
            backend: LoggingBackend::File(writer),
            filter,
            logs_dir: Some(logs_dir.to_path_buf()),
        },
        Err(_) => PreparedLogging {
            backend: LoggingBackend::Stderr {
                reason: "log_file_unavailable",
            },
            filter,
            logs_dir: Some(logs_dir.to_path_buf()),
        },
    }
}

/// Initializes local rolling logging with default limits (3 files × 1 MiB).
///
/// Safe to call more than once and safe when a global subscriber is already
/// installed; never panics if the logs directory/file cannot be created.
#[must_use]
pub fn init(logs_dir: &Path) -> LoggingHandle {
    init_with_config(logs_dir, LoggingConfig::default())
}

/// Initializes local rolling logging with explicit size/file-count limits.
#[must_use]
pub fn init_with_config(logs_dir: &Path, config: LoggingConfig) -> LoggingHandle {
    if INITIALIZED.load(Ordering::SeqCst) {
        return LoggingHandle {
            mode: LoggingMode::AlreadyInitialized,
            logs_dir: Some(logs_dir.to_path_buf()),
        };
    }
    prepare_logging(logs_dir, config).install()
}

/// Installs a stderr-only subscriber when the app logs directory cannot even be
/// resolved. Never panics and never includes a path in diagnostics.
#[must_use]
pub fn init_stderr_fallback() -> LoggingHandle {
    if INITIALIZED.load(Ordering::SeqCst) {
        return LoggingHandle {
            mode: LoggingMode::AlreadyInitialized,
            logs_dir: None,
        };
    }
    PreparedLogging {
        backend: LoggingBackend::Stderr {
            reason: "logs_dir_unavailable",
        },
        filter: filter_from_env(),
        logs_dir: None,
    }
    .install()
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use tracing_subscriber::filter::LevelFilter;

    use super::*;

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "fetchly-t606-{label}-{}-{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create temp test root");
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

    fn log_files(dir: &Path) -> Vec<PathBuf> {
        let mut files = fs::read_dir(dir)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .filter(|path| {
                        path.file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| name.starts_with(LOG_FILE_NAME))
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        files.sort();
        files
    }

    #[test]
    fn rolling_writer_appends_and_rotates_within_limits() {
        let root = TempDir::new("roll");
        let logs = root.path().join("logs");
        let writer = RollingLogWriter::open(&logs, LoggingConfig::new(80, 3)).unwrap();
        assert_eq!(writer.config(), LoggingConfig::new(80, 3));

        let mut handle = writer.clone();
        handle.write_all(b"first-line-0123456789\n").unwrap();
        handle.write_all(b"second-line-0123456789\n").unwrap();
        let current = writer.current_path();
        let initial = fs::read_to_string(&current).unwrap();
        assert!(initial.contains("first-line-0123456789"));
        assert!(initial.contains("second-line-0123456789"));
        assert!(!writer.rotated_path(1).exists());

        // Write enough records to force multiple rotations.
        for index in 0..12 {
            let record = format!("record-{index:02}-abcdefghijkl\n");
            handle.write_all(record.as_bytes()).unwrap();
        }

        let files = log_files(&logs);
        assert!(files.len() <= 3, "files: {files:?}");
        for path in &files {
            let len = fs::metadata(path).unwrap().len() as usize;
            assert!(len <= 80, "{} has {len} bytes", path.display());
        }
        assert!(current.exists());
        assert!(writer.rotated_path(1).exists());
        let current_contents = fs::read_to_string(&current).unwrap();
        assert!(current_contents.contains("record-11-abcdefghijkl"));
        assert!(
            files
                .iter()
                .all(|path| !fs::read_to_string(path).unwrap().contains("record-00-"))
        );
    }

    #[test]
    fn rolling_writer_truncates_oversized_record_and_keeps_newest() {
        let root = TempDir::new("oversized");
        let logs = root.path().join("logs");
        let writer = RollingLogWriter::open(&logs, LoggingConfig::new(32, 2)).unwrap();
        let mut handle = writer.clone();
        let oversized = "oversized-record-".repeat(10);
        handle.write_all(oversized.as_bytes()).unwrap();
        let contents = fs::read_to_string(writer.current_path()).unwrap();
        assert!(contents.len() <= 32);
        assert!(contents.ends_with('\n'));
        assert!(fs::metadata(writer.current_path()).unwrap().len() <= 32);

        // Multibyte input is truncated on a character boundary.
        handle.write_all("é".repeat(100).as_bytes()).unwrap();
        let bytes = fs::read(writer.current_path()).unwrap();
        assert!(bytes.len() <= 32);
        assert!(std::str::from_utf8(&bytes).is_ok());
    }

    #[test]
    fn rolling_writer_single_file_limit_rotates_in_place() {
        let root = TempDir::new("single");
        let logs = root.path().join("logs");
        let writer = RollingLogWriter::open(&logs, LoggingConfig::new(24, 1)).unwrap();
        let mut handle = writer.clone();
        handle.write_all(b"old-content-aaaaaaaaaa\n").unwrap();
        handle.write_all(b"new-content-bbbbbbbbbb\n").unwrap();
        let files = log_files(&logs);
        assert_eq!(files.len(), 1);
        let contents = fs::read_to_string(writer.current_path()).unwrap();
        assert!(contents.contains("new-content"));
        assert!(!contents.contains("old-content"));
    }

    #[test]
    fn rolling_writer_truncates_preexisting_oversized_file_on_open() {
        let root = TempDir::new("preexisting");
        let logs = root.path().join("logs");
        fs::create_dir_all(&logs).unwrap();
        let current = logs.join(LOG_FILE_NAME);
        fs::write(&current, vec![b'x'; 500]).unwrap();
        let writer = RollingLogWriter::open(&logs, LoggingConfig::new(64, 3)).unwrap();
        assert_eq!(fs::metadata(writer.current_path()).unwrap().len(), 0);
    }

    #[test]
    fn rolling_writer_swallows_write_errors_and_disables_sink() {
        let root = TempDir::new("write-error");
        let logs = root.path().join("logs");
        let writer = RollingLogWriter::open(&logs, LoggingConfig::default()).unwrap();
        let read_only_path = root.path().join("read-only");
        fs::write(&read_only_path, b"seed").unwrap();
        let read_only = File::open(&read_only_path).unwrap();

        {
            let mut state = writer.inner.state.lock().unwrap();
            state.file = Some(read_only);
            state.current_len = 0;
        }

        let mut handle = writer.clone();
        let result = handle.write_all(b"this write fails internally\n");
        assert!(result.is_ok(), "logging errors must never propagate");
        {
            let state = writer.inner.state.lock().unwrap();
            assert!(state.failed);
            assert!(state.file.is_none());
        }
        // Subsequent writes are cheap no-ops and still never error.
        assert!(handle.write_all(b"more text\n").is_ok());
    }

    #[test]
    fn blocked_log_directory_prepares_stderr_fallback_without_panicking() {
        let root = TempDir::new("blocked");
        let blocked = root.path().join("logs-is-a-file");
        fs::write(&blocked, b"not a directory").unwrap();

        assert!(RollingLogWriter::open(&blocked, LoggingConfig::default()).is_err());
        let prepared =
            prepare_logging_with_filter(&blocked, LoggingConfig::default(), resolve_filter(None));
        assert_eq!(prepared.mode(), LoggingMode::StderrFallback);
        assert_eq!(prepared.logs_dir(), Some(blocked.as_path()));
        assert!(blocked.is_file());
    }

    #[test]
    fn valid_log_directory_prepares_file_logging_and_creates_lazily() {
        let root = TempDir::new("prepare");
        let logs = root.path().join("nested").join("logs");
        assert!(!logs.exists());
        let prepared =
            prepare_logging_with_filter(&logs, LoggingConfig::default(), resolve_filter(None));
        assert_eq!(prepared.mode(), LoggingMode::File);
        assert_eq!(prepared.logs_dir(), Some(logs.as_path()));
        assert!(logs.is_dir());
        assert!(logs.join(LOG_FILE_NAME).exists());
        assert!(!root.path().join("Downloads").exists());
    }

    #[test]
    fn logging_config_normalizes_bounds() {
        let zero = LoggingConfig::new(0, 0).normalized();
        assert_eq!(zero.max_bytes, 1);
        assert_eq!(zero.max_files, 1);

        let huge = LoggingConfig::new(1024, 10_000).normalized();
        assert_eq!(huge.max_bytes, 1024);
        assert_eq!(huge.max_files, MAX_LOG_FILES_LIMIT);
    }

    #[test]
    fn filter_defaults_to_info_and_bounds_rust_log_override() {
        assert_eq!(
            resolve_filter(None).max_level_hint(),
            Some(LevelFilter::INFO)
        );
        assert_eq!(
            resolve_filter(Some("")).max_level_hint(),
            Some(LevelFilter::INFO)
        );
        assert_eq!(
            resolve_filter(Some("   ")).max_level_hint(),
            Some(LevelFilter::INFO)
        );
        assert_eq!(
            resolve_filter(Some("warn")).max_level_hint(),
            Some(LevelFilter::WARN)
        );
        assert_eq!(
            resolve_filter(Some("debug")).max_level_hint(),
            Some(LevelFilter::DEBUG)
        );
        // `trace` is clamped to `debug`.
        assert_eq!(
            resolve_filter(Some("trace")).max_level_hint(),
            Some(LevelFilter::DEBUG)
        );
        assert_eq!(
            resolve_filter(Some("fetchly_lib=trace,warn")).max_level_hint(),
            Some(LevelFilter::DEBUG)
        );
        assert_eq!(
            resolve_filter(Some("fetchly_lib")).max_level_hint(),
            Some(LevelFilter::DEBUG)
        );
        // Invalid, control-bearing, or overly long overrides fall back to info.
        assert_eq!(
            resolve_filter(Some("foo=notalevel")).max_level_hint(),
            Some(LevelFilter::INFO)
        );
        assert_eq!(
            resolve_filter(Some("info\nwarn")).max_level_hint(),
            Some(LevelFilter::INFO)
        );
        let long = "info,".repeat(200);
        assert_eq!(
            resolve_filter(Some(long.as_str())).max_level_hint(),
            Some(LevelFilter::INFO)
        );
    }

    #[test]
    fn rotated_paths_follow_documented_naming() {
        let root = TempDir::new("paths");
        let logs = root.path().join("logs");
        let writer = RollingLogWriter::open(&logs, LoggingConfig::default()).unwrap();
        assert_eq!(writer.logs_dir(), logs.as_path());
        assert_eq!(writer.current_path(), logs.join("fetchly.log"));
        assert_eq!(writer.rotated_path(0), logs.join("fetchly.log"));
        assert_eq!(writer.rotated_path(1), logs.join("fetchly.log.1"));
        assert_eq!(writer.rotated_path(2), logs.join("fetchly.log.2"));
    }
}
