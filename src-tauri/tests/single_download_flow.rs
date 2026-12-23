//! Offline end-to-end integration tests for the T-308 single-video flow using
//! temporary SQLite databases/folders and the workspace `fetchly-fake-engine`
//! binary. No test touches the network or invokes the real `yt-dlp`/`FFmpeg`.
//!
//! Coverage:
//! - URL → command helper → queued/running/completed state + live progress
//!   events → verified final file on disk → persisted completion.
//! - Failure (safe error code persisted/emitted, no final file), failure after
//!   the engine wrote a `.part` (partial cleaned, process gone), and retry to
//!   completion.
//! - Cancel of a running download (process-tree kill, job-owned `.part`
//!   cleanup, unrelated files preserved, canceled state persisted, retry).
//! - Duplicate prevention while active and after completion with the file still
//!   present, plus allowed re-download when the completed file is missing.
//! - Bounded retry (default 3) with safe state and no orphan files.
//! - Completed flow persistence across an `AppState` restart without
//!   auto-starting persisted jobs.

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use fetchly_lib::adapters::process_runner::{
    ProcessError, ProcessObserver, ProcessOutput, ProcessRequest, ProcessRunner,
    StreamingProcessRunner, TokioProcessRunner,
};
use fetchly_lib::app::AppState;
use fetchly_lib::app::commands::downloads::{
    cancel_download, create_single_download_job, list_downloads, retry_download,
};
use fetchly_lib::app::events::{AppEvent, EventEmitter, EventError};
use fetchly_lib::app::paths::AppPaths;
use fetchly_lib::database::initialize_app_database;
use fetchly_lib::repositories::{
    DownloadsRepository, SqliteDownloadsRepository, SqliteSettingsRepository,
};
use fetchly_lib::services::SettingsService;
use fetchly_lib::services::download_manager::{DownloadManager, REASON_CANCELED_BY_USER};
use fetchly_shared::{
    AppInfo, DownloadJob, DownloadProgressEvent, DownloadStateEvent, DownloadStatus,
    EVENT_DOWNLOAD_PROGRESS, EVENT_DOWNLOAD_STATE, ErrorCode, FormatPreset, SettingsPatch,
};
use sqlx::SqlitePool;
use uuid::Uuid;

const SCENARIO_ENV: &str = "FETCHLY_FAKE_ENGINE_SCENARIO";
const ERROR_ENV: &str = "FETCHLY_FAKE_ENGINE_ERROR";
const PID_FILE_ENV: &str = "FETCHLY_FAKE_ENGINE_PID_FILE";

const VIDEO_A: &str = "AAAAAAAAAAA";
const VIDEO_B: &str = "BBBBBBBBBBB";
const VIDEO_C: &str = "CCCCCCCCCCC";
const VIDEO_D: &str = "DDDDDDDDDDD";
const SAMPLE_SIZE: u64 = 52_696;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("fetchly-t308-{label}-{}", Uuid::new_v4()));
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

fn sample_mp4() -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("test-assets")
        .join("sample.mp4");
    fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

#[derive(Clone)]
struct ScenarioBehavior {
    scenario: String,
    error: Option<String>,
    pid_file: Option<PathBuf>,
    duration_ms: Option<u64>,
}

impl Default for ScenarioBehavior {
    fn default() -> Self {
        Self {
            scenario: "success".to_owned(),
            error: None,
            pid_file: None,
            duration_ms: None,
        }
    }
}

/// Test-only process runner selecting a fake-engine scenario/error/pid-file
/// (and an optional fake-engine-only duration flag) per video ID while
/// delegating actual spawning, streaming, timeouts, and process-tree
/// termination to the production runner.
struct ScenarioRunner {
    behaviors: Mutex<HashMap<String, ScenarioBehavior>>,
}

impl ScenarioRunner {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            behaviors: Mutex::new(HashMap::new()),
        })
    }

    fn set_scenario(&self, video_id: &str, scenario: &str) {
        self.behaviors.lock().expect("behaviors lock").insert(
            video_id.to_owned(),
            ScenarioBehavior {
                scenario: scenario.to_owned(),
                ..ScenarioBehavior::default()
            },
        );
    }

    fn set_success(&self, video_id: &str) {
        self.set_scenario(video_id, "success");
    }

    fn set_failure(&self, video_id: &str, error_kind: &str) {
        self.behaviors.lock().expect("behaviors lock").insert(
            video_id.to_owned(),
            ScenarioBehavior {
                scenario: "failure".to_owned(),
                error: Some(error_kind.to_owned()),
                pid_file: None,
                duration_ms: None,
            },
        );
    }

    fn set_cancel_with_pid(&self, video_id: &str, pid_file: &Path) {
        self.behaviors.lock().expect("behaviors lock").insert(
            video_id.to_owned(),
            ScenarioBehavior {
                scenario: "cancel".to_owned(),
                error: None,
                pid_file: Some(pid_file.to_path_buf()),
                duration_ms: None,
            },
        );
    }

    /// Runs the fake-engine `cancel` scenario without manager cancellation so
    /// the child writes a real `.part` file, emits progress, then exits 130 on
    /// its own after `duration_ms` (modeling an unexpected engine failure that
    /// leaves a partial file behind).
    fn set_partial_exit_failure(&self, video_id: &str, pid_file: &Path, duration_ms: u64) {
        self.behaviors.lock().expect("behaviors lock").insert(
            video_id.to_owned(),
            ScenarioBehavior {
                scenario: "cancel".to_owned(),
                error: None,
                pid_file: Some(pid_file.to_path_buf()),
                duration_ms: Some(duration_ms),
            },
        );
    }

    fn prepare(&self, mut request: ProcessRequest) -> (ProcessRequest, Vec<(OsString, OsString)>) {
        let video_id = video_id_from_request(&request);
        let behavior = video_id
            .as_deref()
            .and_then(|id| {
                self.behaviors
                    .lock()
                    .expect("behaviors lock")
                    .get(id)
                    .cloned()
            })
            .unwrap_or_default();

        if let Some(duration_ms) = behavior.duration_ms {
            let insert_at = request
                .args
                .iter()
                .position(|arg| arg == "--")
                .unwrap_or(request.args.len());
            request.args.splice(
                insert_at..insert_at,
                [
                    OsString::from("--duration-ms"),
                    OsString::from(duration_ms.to_string()),
                ],
            );
        }

        let mut env = vec![(
            OsString::from(SCENARIO_ENV),
            OsString::from(behavior.scenario),
        )];
        if let Some(error) = behavior.error {
            env.push((OsString::from(ERROR_ENV), OsString::from(error)));
        }
        if let Some(pid_file) = behavior.pid_file {
            env.push((OsString::from(PID_FILE_ENV), pid_file.into_os_string()));
        }
        (request, env)
    }
}

fn video_id_from_request(request: &ProcessRequest) -> Option<String> {
    request.args.iter().rev().find_map(|arg| {
        let raw = arg.to_str()?;
        let position = raw.find("v=")?;
        let candidate: String = raw[position + 2..]
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'))
            .take(11)
            .collect();
        (candidate.len() == 11).then_some(candidate)
    })
}

impl ProcessRunner for ScenarioRunner {
    fn run(
        &self,
        request: ProcessRequest,
    ) -> Pin<Box<dyn Future<Output = Result<ProcessOutput, ProcessError>> + Send + '_>> {
        let (request, env) = self.prepare(request);
        Box::pin(async move {
            let mut inner = TokioProcessRunner::new();
            for (key, value) in env {
                inner = inner.with_env(key, value);
            }
            inner.run(request).await
        })
    }
}

impl StreamingProcessRunner for ScenarioRunner {
    fn run_streaming(
        &self,
        request: ProcessRequest,
        observer: Arc<dyn ProcessObserver>,
    ) -> Pin<Box<dyn Future<Output = Result<ProcessOutput, ProcessError>> + Send + '_>> {
        let (request, env) = self.prepare(request);
        Box::pin(async move {
            let mut inner = TokioProcessRunner::new();
            for (key, value) in env {
                inner = inner.with_env(key, value);
            }
            inner.run_streaming(request, observer).await
        })
    }
}

#[derive(Default)]
struct TestEmitter {
    events: Mutex<Vec<AppEvent>>,
}

impl TestEmitter {
    fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn events(&self) -> Vec<AppEvent> {
        self.events.lock().expect("events lock").clone()
    }

    fn state_events_for(&self, job_id: &str) -> Vec<DownloadStateEvent> {
        self.events()
            .into_iter()
            .filter_map(|event| match event {
                AppEvent::DownloadState(payload) if payload.job.id == job_id => Some(*payload),
                _ => None,
            })
            .collect()
    }

    fn progress_events_for(&self, job_id: &str) -> Vec<DownloadProgressEvent> {
        self.events()
            .into_iter()
            .filter_map(|event| match event {
                AppEvent::DownloadProgress(payload) if payload.job_id == job_id => Some(payload),
                _ => None,
            })
            .collect()
    }
}

impl EventEmitter for TestEmitter {
    fn emit(&self, event: &AppEvent) -> Result<(), EventError> {
        self.events.lock().expect("events lock").push(event.clone());
        Ok(())
    }
}

struct Harness {
    temp: TempDir,
    pool: SqlitePool,
    events: Arc<TestEmitter>,
    runner: Arc<ScenarioRunner>,
    manager: DownloadManager,
}

impl Harness {
    fn out_dir(&self) -> PathBuf {
        self.temp.path().join("downloads-out")
    }
}

async fn setup(label: &str, progress_interval: Option<Duration>) -> Harness {
    let temp = TempDir::new(label);
    let app_data = temp.path().join("app-data");
    let pool = initialize_app_database(&app_data)
        .await
        .expect("initialize temporary database");
    let settings = SettingsService::new(SqliteSettingsRepository::new(pool.clone()));
    settings.load().await.expect("load settings");
    let paths = AppPaths::from_base_dirs(
        app_data,
        temp.path().join("logs"),
        temp.path().join("downloads"),
    );
    let events = TestEmitter::new();
    let runner = ScenarioRunner::new();
    let mut manager = DownloadManager::new(
        pool.clone(),
        settings.clone(),
        paths.clone(),
        events.clone(),
    )
    .with_yt_dlp_binary(fake_engine_binary())
    .with_ffmpeg_path(fake_engine_binary())
    .with_runner(runner.clone());
    if let Some(interval) = progress_interval {
        manager = manager.with_progress_interval(interval);
    }
    let out_dir = temp.path().join("downloads-out");
    settings
        .update(&SettingsPatch {
            download_dir: Some(Some(out_dir.to_string_lossy().into_owned())),
            concurrency: Some(1),
            ..SettingsPatch::default()
        })
        .await
        .expect("configure test download root");
    Harness {
        temp,
        pool,
        events,
        runner,
        manager,
    }
}

impl Harness {
    async fn finish(self) {
        self.manager.shutdown().await;
        self.pool.close().await;
    }
}

fn expected_final_path(dest: &Path, video_id: &str) -> PathBuf {
    dest.join(format!("Me at the zoo [{video_id}].mp4"))
}

fn part_path_for(final_path: &Path) -> PathBuf {
    let mut raw = final_path.as_os_str().to_os_string();
    raw.push(".part");
    PathBuf::from(raw)
}

fn part_files_in(dest: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dest) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".part"))
        .collect()
}

fn statuses_for(events: &[DownloadStateEvent]) -> Vec<DownloadStatus> {
    events.iter().map(|event| event.job.status).collect()
}

/// Waits until at least `min_count` state events with `status` have been
/// emitted for `job_id`. The manager persists a state before emitting its
/// event, so polling the DB can observe a terminal row slightly before the
/// corresponding event is recorded.
async fn wait_for_state_event(
    emitter: &TestEmitter,
    job_id: &str,
    status: DownloadStatus,
    min_count: usize,
    timeout: Duration,
) {
    let started = Instant::now();
    loop {
        let count = emitter
            .state_events_for(job_id)
            .into_iter()
            .filter(|event| event.job.status == status)
            .count();
        if count >= min_count {
            return;
        }
        if started.elapsed() > timeout {
            panic!("timed out waiting for {min_count} {status:?} state event(s) for {job_id}");
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

async fn wait_for_status(
    manager: &DownloadManager,
    job_id: &str,
    expected: DownloadStatus,
    timeout: Duration,
) -> DownloadJob {
    let started = Instant::now();
    loop {
        let job = manager.get_job(job_id).await.expect("get job");
        if job.status == expected {
            return job;
        }
        if started.elapsed() > timeout {
            panic!(
                "timed out waiting for {expected:?}; last status: {:?}",
                job.status
            );
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn wait_for_running_progress(
    manager: &DownloadManager,
    job_id: &str,
    timeout: Duration,
) -> DownloadJob {
    let started = Instant::now();
    loop {
        let job = manager.get_job(job_id).await.expect("get job");
        if job.status == DownloadStatus::Running && job.progress.is_some() {
            return job;
        }
        if job.status.is_terminal() {
            panic!("job finished before live progress was observed: {job:?}");
        }
        if started.elapsed() > timeout {
            panic!("timed out waiting for live running progress: {job:?}");
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn wait_for_path(path: &Path, timeout: Duration) {
    let started = Instant::now();
    while !path.exists() {
        if started.elapsed() > timeout {
            panic!("timed out waiting for path {}", path.display());
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn wait_for_pid(pid_file: &Path, timeout: Duration) -> u32 {
    let started = Instant::now();
    loop {
        if let Some(pid) = fs::read_to_string(pid_file)
            .ok()
            .and_then(|raw| raw.trim().parse::<u32>().ok())
        {
            return pid;
        }
        if started.elapsed() > timeout {
            panic!("timed out waiting for pid file {}", pid_file.display());
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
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

async fn assert_pid_gone(pid: u32) -> bool {
    for _ in 0..200 {
        if !pid_alive(pid) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    false
}

fn assert_final_file_contents(out_dir: &Path, final_path: &Path) {
    let metadata = fs::metadata(final_path).expect("final file metadata");
    assert!(metadata.is_file(), "final path must be a regular file");
    assert_eq!(metadata.len(), SAMPLE_SIZE, "final file byte count");
    assert_eq!(fs::read(final_path).expect("read final file"), sample_mp4());
    let canonical_out = fs::canonicalize(out_dir).expect("canonical output dir");
    let canonical_file = fs::canonicalize(final_path).expect("canonical final file");
    assert!(
        canonical_file.starts_with(&canonical_out) && canonical_file != canonical_out,
        "final file must live inside the download root"
    );
    assert!(
        !part_path_for(final_path).exists(),
        "no .part file may remain after completion"
    );
}

fn assert_final_file_verified(out_dir: &Path, final_path: &Path) {
    assert_final_file_contents(out_dir, final_path);
    assert!(
        part_files_in(out_dir).is_empty(),
        "no .part files may remain in the destination"
    );
}

#[tokio::test]
async fn url_to_final_file_emits_live_events_and_persists_completion() {
    let h = setup("full-flow", Some(Duration::from_millis(50))).await;
    let out_dir = h.out_dir();
    h.runner.set_scenario(VIDEO_A, "slow");

    let job = create_single_download_job(
        &h.manager,
        "https://www.youtube.com/watch?v=AAAAAAAAAAA&list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz&si=tracking",
        "720p",
    )
    .await
    .expect("start from URL");
    assert!(Uuid::parse_str(&job.id).is_ok());
    assert_eq!(job.video_id, VIDEO_A);
    assert_eq!(job.preset, FormatPreset::P720);
    assert_eq!(job.status, DownloadStatus::Queued);
    assert_eq!(job.playlist_id, None);
    assert_eq!(job.playlist_index, None);
    assert_eq!(
        job.dest_dir.as_deref(),
        Some(out_dir.to_string_lossy().as_ref())
    );
    assert_eq!(job.retry_count, 0);

    // Live progress is observable while the job is still running, and events
    // are arriving before the terminal state.
    let running = wait_for_running_progress(&h.manager, &job.id, Duration::from_secs(5)).await;
    assert_eq!(running.status, DownloadStatus::Running);
    let live_progress = running.progress.expect("persisted live progress");
    assert!(
        live_progress > 0.0 && live_progress < 1.0,
        "{live_progress}"
    );

    let completed = wait_for_status(
        &h.manager,
        &job.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    wait_for_state_event(
        &h.events,
        &job.id,
        DownloadStatus::Completed,
        1,
        Duration::from_secs(5),
    )
    .await;

    // Final file on disk is verified: exists, non-empty, exact sample bytes,
    // inside the configured root, no partial artifacts and no extra entries.
    let final_path = expected_final_path(&out_dir, VIDEO_A);
    assert_eq!(
        completed.file_path.as_deref(),
        Some(final_path.to_string_lossy().as_ref())
    );
    assert_final_file_verified(&out_dir, &final_path);
    let names: Vec<String> = fs::read_dir(&out_dir)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names,
        vec![format!("Me at the zoo [{VIDEO_A}].mp4")],
        "only the verified final file should remain"
    );

    // Completed snapshot fields and persistence.
    assert_eq!(completed.status, DownloadStatus::Completed);
    assert_eq!(completed.progress, Some(1.0));
    assert_eq!(completed.downloaded_bytes, Some(SAMPLE_SIZE));
    assert_eq!(completed.total_bytes, Some(SAMPLE_SIZE));
    assert_eq!(completed.error_code, None);
    assert_eq!(completed.error_message, None);
    assert_eq!(completed.retry_count, 0);
    assert!(completed.started_at.is_some());
    assert!(completed.finished_at.is_some());
    let stored = SqliteDownloadsRepository::new(h.pool.clone())
        .get(&job.id)
        .await
        .expect("repository get")
        .expect("job persisted");
    assert_eq!(stored, completed);
    let listed = list_downloads(&h.manager).await.expect("list downloads");
    assert_eq!(listed, vec![completed.clone()]);

    // State and progress events followed the full lifecycle with safe shared
    // wire payloads and never leaked raw stderr or the engine binary path.
    let state_events = h.events.state_events_for(&job.id);
    assert_eq!(
        statuses_for(&state_events),
        vec![
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Completed
        ]
    );
    assert_eq!(state_events[0].reason, None);
    assert_eq!(state_events[1].reason, None);
    assert_eq!(state_events[2].reason, None);
    assert_eq!(state_events[2].job.file_path, completed.file_path);

    let progress_events = h.events.progress_events_for(&job.id);
    assert!(!progress_events.is_empty());
    let fractions: Vec<f64> = progress_events
        .iter()
        .filter_map(|event| event.progress)
        .collect();
    assert!(
        fractions
            .iter()
            .any(|fraction| *fraction > 0.0 && *fraction < 1.0),
        "expected at least one intermediate progress event: {fractions:?}"
    );
    for pair in fractions.windows(2) {
        assert!(
            pair[1] >= pair[0],
            "progress events moved backwards: {} -> {}",
            pair[0],
            pair[1]
        );
    }
    let last = progress_events.last().expect("final progress event");
    assert_eq!(last.job_id, job.id);
    assert_eq!(last.progress, Some(1.0));
    assert_eq!(last.downloaded_bytes, Some(SAMPLE_SIZE));
    assert_eq!(last.total_bytes, Some(SAMPLE_SIZE));

    for event in h.events.events() {
        match event {
            AppEvent::DownloadProgress(_) => assert_eq!(event.name(), EVENT_DOWNLOAD_PROGRESS),
            AppEvent::DownloadState(_) => assert_eq!(event.name(), EVENT_DOWNLOAD_STATE),
            AppEvent::PlaylistSummary(_) => {}
            AppEvent::YouTubeAuth(_) => {}
        }
    }
    let state_json = serde_json::to_value(&state_events).unwrap();
    assert_eq!(state_json[2]["job"]["id"], job.id);
    assert_eq!(state_json[2]["job"]["videoId"], VIDEO_A);
    assert_eq!(state_json[2]["job"]["preset"], "720p");
    assert_eq!(state_json[2]["job"]["status"], "completed");
    assert!(state_json[2]["job"]["filePath"].is_string());
    let progress_json = serde_json::to_value(&progress_events[0]).unwrap();
    assert_eq!(progress_json["jobId"], job.id);
    let serialized_events = serde_json::to_string(&(
        &state_events,
        &progress_events,
        &h.events.progress_events_for(&job.id),
    ))
    .unwrap();
    assert!(!serialized_events.contains("ERROR:"));
    assert!(!serialized_events.contains("fetchly-fake-engine"));
    assert!(!serialized_events.contains("stderr"));

    // Duplicate prevention blocks a new job for the same video while its
    // completed file still exists.
    let duplicate = create_single_download_job(
        &h.manager,
        "https://www.youtube.com/watch?v=AAAAAAAAAAA",
        "best",
    )
    .await
    .expect_err("completed video with existing file must be a duplicate");
    assert_eq!(duplicate.code, ErrorCode::DuplicateDownload);
    assert_eq!(
        duplicate.details.as_deref(),
        Some("video: already in library")
    );
    assert_eq!(list_downloads(&h.manager).await.unwrap().len(), 1);
    assert!(final_path.is_file());

    h.finish().await;
}

#[tokio::test]
async fn failure_is_persisted_safely_cleans_partials_and_retry_recovers() {
    let h = setup("failure-retry", None).await;
    let out_dir = h.out_dir();

    // Failure path: click-from-watch URL → queued/running/failed, safe error
    // code persisted and emitted, no final file, no raw stderr.
    h.runner.set_failure(VIDEO_A, "private");
    let job = create_single_download_job(
        &h.manager,
        "https://youtu.be/AAAAAAAAAAA?si=tracking",
        "480p",
    )
    .await
    .expect("start failing job");
    assert_eq!(job.video_id, VIDEO_A);
    assert_eq!(job.preset, FormatPreset::P480);

    let failed = wait_for_status(
        &h.manager,
        &job.id,
        DownloadStatus::Failed,
        Duration::from_secs(10),
    )
    .await;
    wait_for_state_event(
        &h.events,
        &job.id,
        DownloadStatus::Failed,
        1,
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(failed.error_code, Some(ErrorCode::VideoPrivate));
    assert_eq!(failed.error_message.as_deref(), Some("video_private"));
    assert_eq!(failed.file_path, None);
    assert_eq!(failed.retry_count, 0);
    assert!(failed.finished_at.is_some());
    let final_a = expected_final_path(&out_dir, VIDEO_A);
    assert!(!final_a.exists(), "failed job must not leave a final file");
    assert!(
        part_files_in(&out_dir).is_empty(),
        "failed job must not leave partial files"
    );
    let stored = SqliteDownloadsRepository::new(h.pool.clone())
        .get(&job.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored, failed);
    let state_events = h.events.state_events_for(&job.id);
    assert_eq!(
        statuses_for(&state_events),
        vec![
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Failed
        ]
    );
    let failed_event = state_events.last().expect("failed state event");
    assert_eq!(failed_event.job.error_code, Some(ErrorCode::VideoPrivate));
    assert_eq!(
        failed_event.job.error_message.as_deref(),
        Some("video_private")
    );
    let serialized =
        serde_json::to_string(&(&state_events, &h.events.progress_events_for(&job.id))).unwrap();
    assert!(!serialized.contains("ERROR:"));
    assert!(!serialized.contains("Private video"));
    assert!(!serialized.contains("fetchly-fake-engine"));

    // Retry recovers the failed job and completes with the verified file.
    h.runner.set_success(VIDEO_A);
    let retried = retry_download(&h.manager, &job.id)
        .await
        .expect("retry failed job");
    assert_eq!(retried.status, DownloadStatus::Queued);
    assert_eq!(retried.retry_count, 1);
    assert_eq!(retried.error_code, None);
    assert_eq!(retried.error_message, None);
    assert_eq!(retried.file_path, None);
    let completed = wait_for_status(
        &h.manager,
        &job.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    wait_for_state_event(
        &h.events,
        &job.id,
        DownloadStatus::Completed,
        1,
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(completed.retry_count, 1);
    assert_eq!(completed.error_code, None);
    assert_eq!(
        completed.file_path.as_deref(),
        Some(final_a.to_string_lossy().as_ref())
    );
    assert_final_file_verified(&out_dir, &final_a);
    assert_eq!(
        statuses_for(&h.events.state_events_for(&job.id)),
        vec![
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Failed,
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Completed
        ]
    );

    // Engine failure after writing a partial file: the child exits 130 on its
    // own without manager cancel/pause intent, the manager records a safe
    // failed state, kills nothing because the process already exited, and
    // removes the job-owned `.part` file so no partial remains.
    let pid_file = h.temp.path().join("partial-failure.pid");
    h.runner.set_partial_exit_failure(VIDEO_B, &pid_file, 400);
    let job_b = create_single_download_job(
        &h.manager,
        "https://www.youtube.com/watch?v=BBBBBBBBBBB",
        "360p",
    )
    .await
    .expect("start partial failure job");
    wait_for_status(
        &h.manager,
        &job_b.id,
        DownloadStatus::Running,
        Duration::from_secs(5),
    )
    .await;
    let pid = wait_for_pid(&pid_file, Duration::from_secs(5)).await;
    let final_b = expected_final_path(&out_dir, VIDEO_B);
    let part_b = part_path_for(&final_b);
    wait_for_path(&part_b, Duration::from_secs(5)).await;
    assert!(
        fs::metadata(&part_b).expect("partial metadata").len() > 0,
        "fake engine must have written partial bytes before failing"
    );

    let failed_b = wait_for_status(
        &h.manager,
        &job_b.id,
        DownloadStatus::Failed,
        Duration::from_secs(10),
    )
    .await;
    wait_for_state_event(
        &h.events,
        &job_b.id,
        DownloadStatus::Failed,
        1,
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(failed_b.error_code, Some(ErrorCode::Canceled));
    assert_eq!(failed_b.error_message.as_deref(), Some("canceled"));
    assert_eq!(failed_b.file_path, None);
    assert!(
        assert_pid_gone(pid).await,
        "failed engine process {pid} is still alive"
    );
    assert!(
        !part_b.exists(),
        "failure cleanup must remove job-owned .part files"
    );
    assert!(!final_b.exists(), "failed job must not leave a final file");
    assert!(
        part_files_in(&out_dir).is_empty(),
        "no .part files may remain after failure"
    );
    let stored_b = SqliteDownloadsRepository::new(h.pool.clone())
        .get(&job_b.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored_b.status, DownloadStatus::Failed);
    assert_eq!(stored_b.error_code, Some(ErrorCode::Canceled));
    assert_eq!(
        statuses_for(&h.events.state_events_for(&job_b.id)),
        vec![
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Failed
        ]
    );
    let serialized_b = serde_json::to_string(&(
        h.events.state_events_for(&job_b.id),
        h.events.progress_events_for(&job_b.id),
    ))
    .unwrap();
    assert!(!serialized_b.contains("Interrupted by user"));
    assert!(!serialized_b.contains("ERROR:"));

    h.finish().await;
}

#[tokio::test]
async fn cancel_kills_process_tree_removes_job_partials_and_can_retry() {
    let h = setup("cancel-retry", None).await;
    let out_dir = h.out_dir();
    fs::create_dir_all(&out_dir).expect("create destination");
    let unrelated_part = out_dir.join(format!("Other video [{VIDEO_D}].mp4.part"));
    let notes = out_dir.join("user-notes.txt");
    fs::write(&unrelated_part, b"unrelated partial").expect("write unrelated partial");
    fs::write(&notes, b"keep me").expect("write user notes");

    let pid_file = h.temp.path().join("cancel.pid");
    h.runner.set_cancel_with_pid(VIDEO_C, &pid_file);
    let job = create_single_download_job(
        &h.manager,
        "https://www.youtube.com/watch?v=CCCCCCCCCCC&si=tracking",
        "1080p",
    )
    .await
    .expect("start cancelable job");
    wait_for_status(
        &h.manager,
        &job.id,
        DownloadStatus::Running,
        Duration::from_secs(5),
    )
    .await;
    let pid = wait_for_pid(&pid_file, Duration::from_secs(5)).await;
    let final_c = expected_final_path(&out_dir, VIDEO_C);
    let part_c = part_path_for(&final_c);
    wait_for_path(&part_c, Duration::from_secs(5)).await;
    assert!(fs::metadata(&part_c).unwrap().len() > 0);

    let started = Instant::now();
    let canceled = cancel_download(&h.manager, &job.id)
        .await
        .expect("cancel running job");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "cancel must terminate promptly"
    );
    assert_eq!(canceled.status, DownloadStatus::Canceled);
    assert!(
        assert_pid_gone(pid).await,
        "canceled engine process {pid} is still alive"
    );
    assert!(!part_c.exists(), "cancel must remove job-owned .part files");
    assert!(!final_c.exists(), "cancel must not leave a final file");
    assert!(unrelated_part.is_file(), "unrelated .part must be kept");
    assert!(notes.is_file(), "unrelated files must be kept");
    assert_eq!(canceled.progress, None);
    assert_eq!(canceled.downloaded_bytes, None);
    assert_eq!(canceled.total_bytes, None);
    assert_eq!(canceled.speed_bps, None);
    assert_eq!(canceled.eta_seconds, None);
    assert_eq!(canceled.file_path, None);
    assert_eq!(canceled.error_code, None);
    assert!(canceled.finished_at.is_some());
    let stored = SqliteDownloadsRepository::new(h.pool.clone())
        .get(&job.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.status, DownloadStatus::Canceled);
    assert_eq!(stored.file_path, None);

    let events = h.events.events();
    let canceled_position = events
        .iter()
        .rposition(|event| {
            matches!(event, AppEvent::DownloadState(payload)
                if payload.job.id == job.id && payload.job.status == DownloadStatus::Canceled)
        })
        .expect("canceled state event");
    let canceled_payload = match &events[canceled_position] {
        AppEvent::DownloadState(payload) => payload,
        _ => unreachable!(),
    };
    assert_eq!(
        canceled_payload.reason.as_deref(),
        Some(REASON_CANCELED_BY_USER)
    );
    for event in &events[canceled_position + 1..] {
        if let AppEvent::DownloadProgress(progress) = event {
            assert_ne!(
                progress.job_id, job.id,
                "no progress events may arrive for a canceled job"
            );
        }
    }

    // Retrying a canceled job cleans the canceled state and completes.
    h.runner.set_success(VIDEO_C);
    let retried = retry_download(&h.manager, &job.id)
        .await
        .expect("retry canceled job");
    assert_eq!(retried.status, DownloadStatus::Queued);
    assert_eq!(retried.retry_count, 1);
    assert_eq!(retried.error_code, None);
    let completed = wait_for_status(
        &h.manager,
        &job.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    wait_for_state_event(
        &h.events,
        &job.id,
        DownloadStatus::Completed,
        1,
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(completed.retry_count, 1);
    assert_eq!(
        completed.file_path.as_deref(),
        Some(final_c.to_string_lossy().as_ref())
    );
    assert_final_file_contents(&out_dir, &final_c);
    assert!(!part_c.exists(), "canceled job's .part must stay removed");
    assert!(
        unrelated_part.is_file(),
        "unrelated .part must still be kept"
    );
    assert!(notes.is_file(), "unrelated files must still be kept");
    assert_eq!(
        statuses_for(&h.events.state_events_for(&job.id)),
        vec![
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Canceled,
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Completed
        ]
    );

    h.finish().await;
}

#[tokio::test]
async fn duplicate_prevention_blocks_active_and_completed_but_allows_missing_file_redownload() {
    let h = setup("duplicates", None).await;
    let out_dir = h.out_dir();
    h.runner.set_scenario(VIDEO_D, "slow");

    let first = create_single_download_job(
        &h.manager,
        "https://www.youtube.com/watch?v=DDDDDDDDDDD&si=tracking",
        "720p",
    )
    .await
    .expect("start first job");

    // Active duplicate is rejected before a second row/event is created.
    let active_duplicate = create_single_download_job(&h.manager, "DDDDDDDDDDD", "best")
        .await
        .expect_err("active duplicate must be rejected");
    assert_eq!(active_duplicate.code, ErrorCode::DuplicateDownload);
    assert_eq!(
        active_duplicate.details.as_deref(),
        Some("video: already has an active download")
    );
    assert_eq!(list_downloads(&h.manager).await.unwrap().len(), 1);
    assert!(
        h.events
            .state_events_for(&first.id)
            .iter()
            .any(|event| event.job.status == DownloadStatus::Queued),
        "the original job lifecycle continues unaffected by the rejected duplicate"
    );

    let completed = wait_for_status(
        &h.manager,
        &first.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    let final_path = expected_final_path(&out_dir, VIDEO_D);
    assert_eq!(
        completed.file_path.as_deref(),
        Some(final_path.to_string_lossy().as_ref())
    );
    assert_final_file_verified(&out_dir, &final_path);

    // Completed duplicate with the file still on disk is rejected.
    let completed_duplicate = create_single_download_job(
        &h.manager,
        "https://www.youtube.com/watch?v=DDDDDDDDDDD",
        "360p",
    )
    .await
    .expect_err("completed video with existing file must be rejected");
    assert_eq!(completed_duplicate.code, ErrorCode::DuplicateDownload);
    assert_eq!(
        completed_duplicate.details.as_deref(),
        Some("video: already in library")
    );
    assert_eq!(list_downloads(&h.manager).await.unwrap().len(), 1);
    assert!(final_path.is_file());

    // Removing the completed file allows a fresh re-download.
    fs::remove_file(&final_path).expect("remove completed file");
    h.runner.set_success(VIDEO_D);
    let second = create_single_download_job(
        &h.manager,
        "https://www.youtube.com/watch?v=DDDDDDDDDDD",
        "360p",
    )
    .await
    .expect("re-download allowed when the completed file is missing");
    assert_ne!(second.id, first.id);
    assert_eq!(second.status, DownloadStatus::Queued);
    assert_eq!(second.preset, FormatPreset::P360);
    let completed_second = wait_for_status(
        &h.manager,
        &second.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    assert_eq!(
        completed_second.file_path.as_deref(),
        Some(final_path.to_string_lossy().as_ref())
    );
    assert_final_file_verified(&out_dir, &final_path);
    let listed = list_downloads(&h.manager).await.unwrap();
    assert_eq!(listed.len(), 2);
    assert!(
        listed
            .iter()
            .all(|job| job.status == DownloadStatus::Completed)
    );
    assert!(listed.iter().any(|job| job.id == first.id));
    assert!(listed.iter().any(|job| job.id == second.id));

    h.finish().await;
}

#[tokio::test]
async fn retries_are_bounded_and_persist_safe_failure_state() {
    let h = setup("bounded-retry", None).await;
    let out_dir = h.out_dir();
    h.runner.set_failure(VIDEO_A, "network");

    let job = create_single_download_job(
        &h.manager,
        "https://www.youtube.com/watch?v=AAAAAAAAAAA",
        "480p",
    )
    .await
    .expect("start failing job");
    let initial_failed = wait_for_status(
        &h.manager,
        &job.id,
        DownloadStatus::Failed,
        Duration::from_secs(10),
    )
    .await;
    assert_eq!(initial_failed.error_code, Some(ErrorCode::Network));
    assert_eq!(initial_failed.retry_count, 0);

    for expected_retry_count in 1..=3_u32 {
        let retried = retry_download(&h.manager, &job.id)
            .await
            .expect("retry within the default bound");
        assert_eq!(retried.status, DownloadStatus::Queued);
        assert_eq!(retried.retry_count, expected_retry_count);
        assert_eq!(retried.error_code, None);
        assert_eq!(retried.error_message, None);
        let failed_again = wait_for_status(
            &h.manager,
            &job.id,
            DownloadStatus::Failed,
            Duration::from_secs(10),
        )
        .await;
        assert_eq!(failed_again.retry_count, expected_retry_count);
        assert_eq!(failed_again.error_code, Some(ErrorCode::Network));
        assert_eq!(failed_again.error_message.as_deref(), Some("network_error"));
        assert_eq!(failed_again.file_path, None);
        assert!(failed_again.finished_at.is_some());
    }

    let limit_error = retry_download(&h.manager, &job.id)
        .await
        .expect_err("retry beyond the bound must be rejected");
    assert_eq!(limit_error.code, ErrorCode::InvalidStateTransition);
    assert_eq!(
        limit_error.details.as_deref(),
        Some("retry: retry limit reached (3)")
    );

    let stored = SqliteDownloadsRepository::new(h.pool.clone())
        .get(&job.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.status, DownloadStatus::Failed);
    assert_eq!(stored.retry_count, 3);
    assert_eq!(stored.error_code, Some(ErrorCode::Network));
    assert_eq!(stored.file_path, None);
    assert_eq!(list_downloads(&h.manager).await.unwrap().len(), 1);
    assert!(!expected_final_path(&out_dir, VIDEO_A).exists());
    assert!(part_files_in(&out_dir).is_empty());

    wait_for_state_event(
        &h.events,
        &job.id,
        DownloadStatus::Failed,
        4,
        Duration::from_secs(5),
    )
    .await;
    let state_events = h.events.state_events_for(&job.id);
    assert_eq!(
        state_events
            .iter()
            .filter(|event| event.job.status == DownloadStatus::Failed)
            .count(),
        4,
        "initial failure + three bounded retries"
    );
    let last = state_events.last().expect("last state event");
    assert_eq!(last.job.status, DownloadStatus::Failed);
    assert_eq!(last.job.retry_count, 3);
    let serialized =
        serde_json::to_string(&(&state_events, &h.events.progress_events_for(&job.id))).unwrap();
    assert!(!serialized.contains("ERROR:"));
    assert!(!serialized.contains("fetchly-fake-engine"));
    assert!(!serialized.contains("Unable to download webpage"));

    h.finish().await;
}

#[tokio::test]
async fn completed_flow_persists_across_restart_without_auto_start() {
    let temp = TempDir::new("restart");
    let app_data = temp.path().join("app-data");
    let paths = AppPaths::from_base_dirs(
        app_data,
        temp.path().join("logs"),
        temp.path().join("downloads"),
    );
    let info = AppInfo {
        name: "Fetchly".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        identifier: "com.samirammar.fetchly".to_owned(),
    };
    let fake_engine = fake_engine_binary().to_string_lossy().into_owned();
    let out_dir = temp.path().join("restart-out");

    let emitter1 = TestEmitter::new();
    let emitter_dyn1: Arc<dyn EventEmitter> = emitter1.clone();
    let state = AppState::initialize_with(paths.clone(), emitter_dyn1, info.clone())
        .await
        .expect("initialize app state");
    state
        .settings()
        .update(&SettingsPatch {
            yt_dlp_path: Some(Some(fake_engine.clone())),
            ffmpeg_path: Some(Some(fake_engine)),
            download_dir: Some(Some(out_dir.to_string_lossy().into_owned())),
            concurrency: Some(1),
            ..SettingsPatch::default()
        })
        .await
        .expect("configure fake engine settings");

    let job = create_single_download_job(
        state.downloads(),
        "https://www.youtube.com/watch?v=AAAAAAAAAAA",
        "720p",
    )
    .await
    .expect("start through AppState downloads manager");
    let completed = wait_for_status(
        state.downloads(),
        &job.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    wait_for_state_event(
        &emitter1,
        &job.id,
        DownloadStatus::Completed,
        1,
        Duration::from_secs(5),
    )
    .await;
    let final_path = expected_final_path(&out_dir, VIDEO_A);
    assert_eq!(
        completed.file_path.as_deref(),
        Some(final_path.to_string_lossy().as_ref())
    );
    assert_final_file_verified(&out_dir, &final_path);
    assert_eq!(
        statuses_for(&emitter1.state_events_for(&job.id)),
        vec![
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Completed
        ]
    );
    assert!(!emitter1.progress_events_for(&job.id).is_empty());
    state.downloads().shutdown().await;
    state.pool().close().await;
    drop(state);

    // Restart on the same database/paths: the completed job and its file are
    // still listed, nothing auto-starts, and duplicate checks still hold.
    let emitter2 = TestEmitter::new();
    let emitter_dyn2: Arc<dyn EventEmitter> = emitter2.clone();
    let restarted = AppState::initialize_with(paths, emitter_dyn2, info)
        .await
        .expect("reinitialize app state");
    tokio::time::sleep(Duration::from_millis(250)).await;
    assert!(
        emitter2.events().is_empty(),
        "restart must not auto-start or emit events for persisted jobs"
    );
    let listed = list_downloads(restarted.downloads())
        .await
        .expect("list after restart");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, job.id);
    assert_eq!(listed[0].status, DownloadStatus::Completed);
    assert_eq!(
        listed[0].file_path.as_deref(),
        Some(final_path.to_string_lossy().as_ref())
    );
    assert_eq!(listed[0].retry_count, 0);
    assert_eq!(listed[0].error_code, None);
    assert_eq!(
        restarted.downloads().get_job(&job.id).await.unwrap(),
        listed[0]
    );
    assert!(final_path.is_file());

    let duplicate = create_single_download_job(
        restarted.downloads(),
        "https://www.youtube.com/watch?v=AAAAAAAAAAA",
        "best",
    )
    .await
    .expect_err("persisted completed file must still block duplicates");
    assert_eq!(duplicate.code, ErrorCode::DuplicateDownload);
    assert_eq!(
        duplicate.details.as_deref(),
        Some("video: already in library")
    );
    assert!(
        emitter2.events().is_empty(),
        "duplicate rejection must not create jobs or emit events"
    );

    restarted.downloads().shutdown().await;
    restarted.pool().close().await;
}
