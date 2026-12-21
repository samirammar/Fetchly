//! Offline integration tests for the T-301 engine manager and safe process
//! runner using the workspace `fetchly-fake-engine` binary. No test touches the
//! network or invokes the real `yt-dlp`/`FFmpeg`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use fetchly_lib::adapters::process_runner::{
    CancellationToken, ProcessError, ProcessLine, ProcessObserver, ProcessRequest, ProcessRunner,
    ProcessStream, StreamingProcessRunner, TokioProcessRunner,
};
use fetchly_lib::services::engine_manager::{WARNING_INVALID_CUSTOM_PATH, probe_engine};
use fetchly_lib::services::{EngineError, EngineKind, EngineManager, InvalidPathReason};
use fetchly_shared::{ApiError, AppSettings, EngineState, ErrorCode};
use uuid::Uuid;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("fetchly-t301-{label}-{}", Uuid::new_v4()));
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

/// Locates the workspace fake engine next to the test executable, building it
/// once offline when only `cargo test -p fetchly` is run.
fn fake_engine_binary() -> &'static Path {
    static BINARY: OnceLock<PathBuf> = OnceLock::new();
    BINARY.get_or_init(|| {
        let exe = std::env::current_exe().expect("current test executable path");
        let profile_dir = exe
            .parent()
            .and_then(Path::parent)
            .expect("test executable lives under <target>/<profile>/deps");
        let candidate = profile_dir.join(format!(
            "fetchly-fake-engine{}",
            std::env::consts::EXE_SUFFIX
        ));
        if !candidate.is_file() {
            build_fake_engine(profile_dir, &candidate);
        }
        candidate
    })
}

fn build_fake_engine(profile_dir: &Path, candidate: &Path) {
    let target_dir = profile_dir
        .parent()
        .expect("profile directory lives under the workspace target directory");
    let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("src-tauri lives under the workspace root");
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());

    let mut command = Command::new(cargo);
    command
        .current_dir(workspace_root)
        .arg("build")
        .arg("--offline")
        .arg("--quiet")
        .arg("-p")
        .arg("fetchly-fake-engine")
        .arg("--target-dir")
        .arg(target_dir);
    let profile = profile_dir
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("debug");
    match profile {
        "debug" => {}
        "release" => {
            command.arg("--release");
        }
        other => {
            command.arg("--profile").arg(other);
        }
    }
    let status = command
        .status()
        .expect("spawn cargo build for fetchly-fake-engine");
    assert!(
        status.success(),
        "cargo build -p fetchly-fake-engine failed with {status}"
    );
    assert!(
        candidate.is_file(),
        "expected fake engine binary at {}",
        candidate.display()
    );
}

fn parent_pid_file(pid_file: &Path) -> PathBuf {
    let mut raw = pid_file.as_os_str().to_os_string();
    raw.push(".parent");
    PathBuf::from(raw)
}

fn read_pid(path: &Path) -> Option<u32> {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| raw.trim().parse::<u32>().ok())
}

async fn wait_for_pids(pid_file: &Path, parent_file: &Path) -> (u32, u32) {
    for _ in 0..500 {
        if let (Some(child), Some(parent)) = (read_pid(pid_file), read_pid(parent_file)) {
            return (child, parent);
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!(
        "fake engine did not write pid files {} / {}",
        pid_file.display(),
        parent_file.display()
    );
}

#[cfg(unix)]
fn pid_alive(pid: u32) -> bool {
    // SAFETY: signal 0 performs only an existence/permission check and does not
    // deliver a signal.
    let result = unsafe { libc::kill(pid as i32, 0) };
    result == 0 || std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
}

#[cfg(windows)]
fn pid_alive(pid: u32) -> bool {
    let filter = format!("PID eq {pid}");
    Command::new("tasklist")
        .args(["/FI", &filter, "/NH"])
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).contains(&pid.to_string()))
        .unwrap_or(false)
}

#[cfg(not(any(unix, windows)))]
fn pid_alive(_pid: u32) -> bool {
    false
}

fn assert_pid_gone(pid: u32) -> bool {
    for _ in 0..200 {
        if !pid_alive(pid) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

#[tokio::test]
async fn fake_engine_version_probe_reports_available_and_missing_engines() {
    let path_dir = TempDir::new("empty-path");
    let runner = Arc::new(TokioProcessRunner::new());
    let manager = EngineManager::new(runner)
        .with_path_env(path_dir.path().as_os_str().to_os_string())
        .with_probe_timeout(Duration::from_secs(10));

    let settings = AppSettings {
        yt_dlp_path: Some(fake_engine_binary().to_string_lossy().into_owned()),
        ffmpeg_path: None,
        ..AppSettings::default()
    };

    let status = manager.status(&settings).await;
    assert_eq!(status.yt_dlp.state, EngineState::Available);
    assert_eq!(
        status.yt_dlp.version.as_deref(),
        Some("2026.12.21-fetchly-fake")
    );
    assert_eq!(
        status.yt_dlp.path.as_deref(),
        Some(fake_engine_binary().to_str().unwrap())
    );
    assert_eq!(status.yt_dlp.warning, None);
    assert_eq!(status.ffmpeg.state, EngineState::Missing);
    assert_eq!(status.ffmpeg.version, None);
    assert_eq!(status.ffmpeg.path, None);
    assert_eq!(status.ffmpeg.warning, None);

    // Cached result stays identical and refresh probes again.
    assert_eq!(manager.status(&settings).await, status);
    assert_eq!(manager.refresh(&settings).await, status);
}

#[tokio::test]
async fn invalid_custom_path_is_rejected_clearly_without_spawning() {
    let runner = TokioProcessRunner::new();
    let error = probe_engine(
        &runner,
        EngineKind::YtDlp,
        Some("relative/yt-dlp"),
        None,
        Duration::from_secs(1),
    )
    .await
    .expect_err("relative custom path must be rejected");
    assert_eq!(
        error,
        EngineError::InvalidCustomPath {
            engine: EngineKind::YtDlp,
            reason: InvalidPathReason::NotAbsolute,
        }
    );
    let api_error: ApiError = error.into();
    assert_eq!(api_error.code, ErrorCode::SettingsInvalid);
    assert_eq!(
        api_error.details.as_deref(),
        Some("yt_dlp_path: must be an absolute path")
    );
    assert!(
        !serde_json::to_string(&api_error)
            .unwrap()
            .contains("relative/yt-dlp")
    );

    let manager = EngineManager::new(Arc::new(TokioProcessRunner::new())).with_path_env("");
    let settings = AppSettings {
        yt_dlp_path: Some("relative/yt-dlp".to_owned()),
        ..AppSettings::default()
    };
    let status = manager.status(&settings).await;
    assert_eq!(status.yt_dlp.state, EngineState::NotExecutable);
    assert_eq!(status.yt_dlp.path, None);
    assert_eq!(
        status.yt_dlp.warning.as_deref(),
        Some(WARNING_INVALID_CUSTOM_PATH)
    );
    assert_eq!(status.ffmpeg.state, EngineState::Missing);
}

#[cfg(unix)]
#[tokio::test]
async fn non_executable_custom_engine_file_is_not_executable_and_not_probed() {
    use std::os::unix::fs::PermissionsExt;

    let dir = TempDir::new("non-executable");
    let candidate = dir.path().join("yt-dlp");
    fs::write(&candidate, b"#!/bin/sh\necho should-not-run\n").expect("write candidate");
    let mut permissions = fs::metadata(&candidate).expect("metadata").permissions();
    permissions.set_mode(0o644);
    fs::set_permissions(&candidate, permissions).expect("chmod candidate");

    let manager = EngineManager::new(Arc::new(TokioProcessRunner::new())).with_path_env("");
    let settings = AppSettings {
        yt_dlp_path: Some(candidate.to_string_lossy().into_owned()),
        ffmpeg_path: Some(candidate.to_string_lossy().into_owned()),
        ..AppSettings::default()
    };
    let status = manager.status(&settings).await;
    assert_eq!(status.yt_dlp.state, EngineState::NotExecutable);
    assert_eq!(status.yt_dlp.path.as_deref(), candidate.to_str());
    assert_eq!(status.yt_dlp.version, None);
    assert_eq!(status.yt_dlp.warning, None);
    assert_eq!(status.ffmpeg.state, EngineState::NotExecutable);
    assert_eq!(status.ffmpeg.path.as_deref(), candidate.to_str());
    assert_eq!(status.ffmpeg.version, None);
}

#[tokio::test]
async fn fake_engine_streaming_success_emits_lines_and_captures_output() {
    let dir = TempDir::new("stream-success");
    let output_file = dir.path().join("sample.mp4");
    let observed = Arc::new(Mutex::new(Vec::<ProcessLine>::new()));
    let sink = Arc::clone(&observed);
    let observer: Arc<dyn ProcessObserver> = Arc::new(move |line: ProcessLine| {
        sink.lock().expect("observed lock").push(line);
    });

    let output = TokioProcessRunner::new()
        .run_streaming(
            ProcessRequest::new(fake_engine_binary())
                .args([
                    "--scenario",
                    "success",
                    "--output-file",
                    output_file.to_str().unwrap(),
                    "--print",
                    "after_move:filepath",
                ])
                .timeout(Duration::from_secs(10)),
            observer,
        )
        .await
        .expect("fake engine success runs");
    assert!(output.status.success);
    assert_eq!(output.status.code, Some(0));
    assert!(output_file.is_file());
    assert!(!output.stderr_truncated);
    assert!(output.stderr.is_empty());

    let lines = observed.lock().expect("observed lock").clone();
    assert!(!lines.is_empty());
    assert!(
        lines
            .iter()
            .all(|line| line.stream == ProcessStream::Stdout)
    );
    assert!(
        lines
            .iter()
            .any(|line| line.line.starts_with("downloaded="))
    );
    assert!(lines.iter().any(|line| line.line.starts_with("filepath=")));
    let stdout = String::from_utf8(output.stdout).expect("stdout is UTF-8");
    assert!(stdout.contains("filepath="));
}

#[tokio::test]
async fn fake_engine_failure_returns_nonzero_status_with_captured_stderr() {
    let output = TokioProcessRunner::new()
        .run(
            ProcessRequest::new(fake_engine_binary())
                .args(["--scenario", "failure", "--error", "network"])
                .timeout(Duration::from_secs(10)),
        )
        .await
        .expect("failure scenario still runs to completion");
    assert!(!output.status.success);
    assert_eq!(output.status.code, Some(1));
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.is_empty());
    assert!(!output.stderr_truncated);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("ERROR:"));
    assert!(stderr.contains("name resolution"));
}

#[tokio::test]
async fn fake_engine_timeout_kills_process_tree_without_orphans() {
    let dir = TempDir::new("tree-timeout");
    let pid_file = dir.path().join("pids");
    let parent_file = parent_pid_file(&pid_file);
    let request = ProcessRequest::new(fake_engine_binary())
        .args([
            "--scenario",
            "spawn-child",
            "--pid-file",
            pid_file.to_str().unwrap(),
            "--duration-ms",
            "30000",
        ])
        .timeout(Duration::from_millis(1500));

    let started = Instant::now();
    let runner = TokioProcessRunner::new();
    let handle = tokio::spawn(async move { runner.run(request).await });
    let (child_pid, parent_pid) = wait_for_pids(&pid_file, &parent_file).await;
    let error = handle
        .await
        .expect("runner task joins")
        .expect_err("sleeping process tree must time out");
    assert_eq!(error, ProcessError::Timeout);
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(
        assert_pid_gone(parent_pid),
        "parent process {parent_pid} is still alive after timeout"
    );
    assert!(
        assert_pid_gone(child_pid),
        "child process {child_pid} is still alive after timeout"
    );
}

#[tokio::test]
async fn fake_engine_cancellation_kills_process_tree_without_orphans() {
    let dir = TempDir::new("tree-cancel");
    let pid_file = dir.path().join("pids");
    let parent_file = parent_pid_file(&pid_file);
    let token = CancellationToken::new();
    let canceller = token.clone();
    let watcher_pid_file = pid_file.clone();
    let watcher_parent_file = parent_file.clone();
    let watcher = tokio::spawn(async move {
        let pids = wait_for_pids(&watcher_pid_file, &watcher_parent_file).await;
        canceller.cancel();
        pids
    });

    let request = ProcessRequest::new(fake_engine_binary())
        .args([
            "--scenario",
            "spawn-child",
            "--pid-file",
            pid_file.to_str().unwrap(),
            "--duration-ms",
            "30000",
        ])
        .timeout(Duration::from_secs(30))
        .cancel_token(token);
    let started = Instant::now();
    let error = TokioProcessRunner::new()
        .run(request)
        .await
        .expect_err("sleeping process tree must be canceled");
    assert_eq!(error, ProcessError::Canceled);
    assert!(started.elapsed() < Duration::from_secs(5));

    let (child_pid, parent_pid) = watcher.await.expect("watcher task joins");
    assert!(
        assert_pid_gone(parent_pid),
        "parent process {parent_pid} is still alive after cancellation"
    );
    assert!(
        assert_pid_gone(child_pid),
        "child process {child_pid} is still alive after cancellation"
    );
}
