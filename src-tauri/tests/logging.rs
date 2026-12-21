//! Offline T-606 logging integration tests.
//!
//! Verifies that the production formatting/filter configuration writes
//! structured `tracing` events to the bounded local rolling log file,
//! rotates by size while keeping the newest content, and handles unwritable
//! log paths without panicking. Tests use temporary directories only and never
//! touch the network.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use fetchly_lib::app::logging::{
    self, LOG_FILE_NAME, LoggingConfig, LoggingMode, RollingLogWriter, resolve_filter,
};
use fetchly_lib::errors::classify::{StderrContext, log_classified_failure};
use fetchly_shared::ErrorCode;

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
            "fetchly-t606-it-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create temporary test directory");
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
fn file_subscriber_writes_structured_events_with_timestamps_and_safe_fields() {
    let root = TempDir::new("structured");
    let logs = root.path().join("logs");
    let subscriber = logging::build_file_subscriber(
        &logs,
        LoggingConfig::new(64 * 1024, 3),
        resolve_filter(Some("info")),
    )
    .expect("prepare file subscriber");

    tracing::subscriber::with_default(subscriber, || {
        tracing::info!(
            target: "fetchly_lib::download",
            job_id = "job-42",
            video_id = "dQw4w9WgXcQ",
            error_code = "networkError",
            "download job failed"
        );
        tracing::warn!(
            target: "fetchly_lib::playlist",
            playlist_id = "PL123",
            error_code = "engineTimeout",
            "playlist operation timed out"
        );
        tracing::debug!(target: "fetchly_lib::engine", "verbose engine detail hidden at info");
        log_classified_failure(StderrContext::Download, ErrorCode::Network, Some(1));
    });

    let content = fs::read_to_string(logs.join(LOG_FILE_NAME)).expect("read log file");
    let lines: Vec<&str> = content.lines().collect();
    assert!(lines.len() >= 3, "log content: {content}");

    // Readable format: timestamp, level, target, message, and structured fields.
    let first = lines
        .iter()
        .find(|line| line.contains("download job failed"))
        .unwrap_or_else(|| panic!("missing first event in: {content}"));
    assert!(
        first
            .chars()
            .next()
            .is_some_and(|character| character.is_ascii_digit()),
        "missing timestamp prefix in: {first}"
    );
    assert!(first.contains("INFO"), "missing level in: {first}");
    assert!(
        first.contains("fetchly_lib::download"),
        "missing target in: {first}"
    );
    for expected in [
        "job_id",
        "job-42",
        "video_id",
        "dQw4w9WgXcQ",
        "error_code",
        "networkError",
    ] {
        assert!(first.contains(expected), "missing `{expected}` in: {first}");
    }

    assert!(content.contains("playlist_id"));
    assert!(content.contains("PL123"));
    assert!(content.contains("engineTimeout"));
    assert!(
        !content.contains("verbose engine detail hidden at info"),
        "default info filter must drop debug events: {content}"
    );
    // T-405 classified failure logs a safe summary traceable from the error code.
    assert!(content.contains("engine failure classified"));
    assert!(content.contains("message_key"));
    assert!(content.contains("network_error"));
    assert!(content.contains("context"));
    assert!(content.contains("download"));
    assert!(
        !content.contains("ERROR:"),
        "raw engine stderr must never be logged: {content}"
    );
    assert!(
        !content.contains(logs.to_string_lossy().as_ref()),
        "absolute logs path must not be written to log content: {content}"
    );
}

#[test]
fn rotation_by_size_across_events_bounds_files_and_keeps_newest_content() {
    let root = TempDir::new("rotation");
    let logs = root.path().join("logs");
    let max_bytes = 512;
    let max_files = 3;
    let subscriber = logging::build_file_subscriber(
        &logs,
        LoggingConfig::new(max_bytes, max_files),
        resolve_filter(Some("info")),
    )
    .expect("prepare file subscriber");

    tracing::subscriber::with_default(subscriber, || {
        for index in 0..40 {
            tracing::info!(seq = index, "rotation-marker-{index:02}");
        }
    });

    let files = log_files(&logs);
    assert!(!files.is_empty());
    assert!(
        files.len() <= max_files,
        "expected at most {max_files} files, got {files:?}"
    );
    for path in &files {
        let len = fs::metadata(path).unwrap().len() as usize;
        assert!(
            len <= max_bytes,
            "{} must stay within {max_bytes} bytes, got {len}",
            path.display()
        );
    }

    let current_path = logs.join(LOG_FILE_NAME);
    assert!(current_path.exists());
    assert!(
        logs.join(format!("{LOG_FILE_NAME}.1")).exists(),
        "expected a rotated file after crossing the size limit"
    );
    assert!(!logs.join(format!("{LOG_FILE_NAME}.{max_files}")).exists());

    let current = fs::read_to_string(&current_path).unwrap();
    assert!(current.contains("rotation-marker-39"));
    let all_content = files
        .iter()
        .map(|path| fs::read_to_string(path).unwrap())
        .collect::<String>();
    assert!(
        !all_content.contains("rotation-marker-00"),
        "oldest content should have been discarded"
    );
}

#[test]
fn unwritable_log_path_prepares_stderr_fallback_without_panicking() {
    let root = TempDir::new("unwritable");
    let blocked = root.path().join("logs-blocked");
    fs::write(&blocked, b"a regular file blocks directory creation").unwrap();

    // Opening the file writer fails cleanly instead of panicking.
    assert!(RollingLogWriter::open(&blocked, LoggingConfig::default()).is_err());
    assert!(
        logging::build_file_subscriber(&blocked, LoggingConfig::default(), resolve_filter(None))
            .is_err()
    );

    // Initialization planning falls back to stderr-only with no filesystem
    // side effects and no path leaked into diagnostics.
    let prepared = logging::prepare_logging_with_filter(
        &blocked,
        LoggingConfig::default(),
        resolve_filter(None),
    );
    assert_eq!(prepared.mode(), LoggingMode::StderrFallback);
    assert_eq!(prepared.logs_dir(), Some(blocked.as_path()));
    assert!(blocked.is_file());
}

/// Single global-subscriber test in this binary. Other tests above use
/// `tracing::subscriber::with_default`, so installing the global subscriber
/// here is isolated.
#[test]
fn init_with_config_creates_rolling_file_and_is_idempotent() {
    let root = TempDir::new("global-init");
    let logs = root.path().join("logs");
    assert!(!logs.exists());

    let handle = logging::init_with_config(&logs, LoggingConfig::new(64 * 1024, 3));
    assert_eq!(handle.mode(), LoggingMode::File);
    assert_eq!(handle.logs_dir(), Some(logs.as_path()));
    assert!(handle.is_file_logging());
    assert!(logs.is_dir(), "logs directory is created lazily by init");

    tracing::info!(
        job_id = "job-global",
        video_id = "dQw4w9WgXcQ",
        error_code = "internalError",
        "global logging active"
    );
    let content = fs::read_to_string(logs.join(LOG_FILE_NAME)).expect("read global log");
    assert!(content.contains("local rolling logs initialized"));
    assert!(content.contains("global logging active"));
    assert!(content.contains("job_id"));
    assert!(content.contains("job-global"));
    assert!(content.contains("error_code"));
    assert!(content.contains("internalError"));
    assert!(!content.contains(logs.to_string_lossy().as_ref()));

    // Repeated initialization is a safe no-op (global subscriber already set).
    let second = logging::init_with_config(&logs, LoggingConfig::default());
    assert_eq!(second.mode(), LoggingMode::AlreadyInitialized);
}
