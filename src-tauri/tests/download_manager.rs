//! Offline integration tests for the T-303 download manager and queue using
//! temporary SQLite databases, temporary download folders, and the workspace
//! `fetchly-fake-engine` binary. No test touches the network or invokes the real
//! `yt-dlp`/`FFmpeg`.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use fetchly_lib::adapters::download_engine::DownloadRequestError;
use fetchly_lib::adapters::process_runner::{
    ProcessError, ProcessObserver, ProcessOutput, ProcessRequest, ProcessRunner,
    StreamingProcessRunner, TokioProcessRunner,
};
use fetchly_lib::app::AppState;
use fetchly_lib::app::events::{AppEvent, EventEmitter, EventError};
use fetchly_lib::app::paths::AppPaths;
use fetchly_lib::database::initialize_app_database;
use fetchly_lib::domain::download_state::DownloadStateError;
use fetchly_lib::repositories::{
    DownloadsRepository, SqliteDownloadsRepository, SqliteSettingsRepository,
};
use fetchly_lib::services::SettingsService;
use fetchly_lib::services::download_manager::{
    DownloadManager, DownloadManagerError, NewDownloadJob, REASON_CANCELED_BY_USER,
    REASON_INTERRUPTED_BY_SHUTDOWN, REASON_PAUSED_BY_USER,
};
use fetchly_shared::{
    ApiError, AppInfo, DownloadJob, DownloadProgressEvent, DownloadStateEvent, DownloadStatus,
    ErrorCode, FormatPreset, SettingsPatch,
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
const VIDEO_HOLD: &str = "HHHHHHHHHHH";
const SAMPLE_SIZE: u64 = 52_696;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("fetchly-t303-{label}-{}", Uuid::new_v4()));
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
}

impl Default for ScenarioBehavior {
    fn default() -> Self {
        Self {
            scenario: "success".to_owned(),
            error: None,
            pid_file: None,
        }
    }
}

/// Test-only process runner that selects a fake-engine scenario/error/pid-file
/// environment per video ID while still delegating actual spawning, streaming,
/// timeouts, and process-tree termination to the production runner.
struct ScenarioRunner {
    behaviors: Mutex<HashMap<String, ScenarioBehavior>>,
    calls: Mutex<HashMap<String, usize>>,
}

impl ScenarioRunner {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            behaviors: Mutex::new(HashMap::new()),
            calls: Mutex::new(HashMap::new()),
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

    fn set_failure(&self, video_id: &str, error_kind: &str) {
        self.behaviors.lock().expect("behaviors lock").insert(
            video_id.to_owned(),
            ScenarioBehavior {
                scenario: "failure".to_owned(),
                error: Some(error_kind.to_owned()),
                pid_file: None,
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
            },
        );
    }

    fn set_success(&self, video_id: &str) {
        self.set_scenario(video_id, "success");
    }

    #[allow(dead_code)]
    fn calls(&self, video_id: &str) -> usize {
        self.calls
            .lock()
            .expect("calls lock")
            .get(video_id)
            .copied()
            .unwrap_or(0)
    }

    fn env_for(&self, request: &ProcessRequest) -> Vec<(OsString, OsString)> {
        let video_id = video_id_from_request(request);
        if let Some(video_id) = &video_id {
            *self
                .calls
                .lock()
                .expect("calls lock")
                .entry(video_id.clone())
                .or_insert(0) += 1;
        }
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
        env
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
        let env = self.env_for(&request);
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
        let env = self.env_for(&request);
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

    fn state_events(&self) -> Vec<DownloadStateEvent> {
        self.events()
            .into_iter()
            .filter_map(|event| match event {
                AppEvent::DownloadState(payload) => Some(*payload),
                _ => None,
            })
            .collect()
    }

    fn state_events_for(&self, job_id: &str) -> Vec<DownloadStateEvent> {
        self.state_events()
            .into_iter()
            .filter(|event| event.job.id == job_id)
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

#[derive(Default)]
struct HarnessOptions {
    progress_interval: Option<Duration>,
    max_retries: Option<u32>,
}

struct Harness {
    temp: TempDir,
    pool: SqlitePool,
    settings: SettingsService<SqliteSettingsRepository>,
    paths: AppPaths,
    events: Arc<TestEmitter>,
    runner: Arc<ScenarioRunner>,
    manager: DownloadManager,
}

impl Harness {
    fn dest_dir(&self) -> PathBuf {
        self.temp.path().join("downloads-out")
    }
}

async fn setup(label: &str) -> Harness {
    setup_with_options(label, HarnessOptions::default()).await
}

async fn setup_with_options(label: &str, options: HarnessOptions) -> Harness {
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
    if let Some(interval) = options.progress_interval {
        manager = manager.with_progress_interval(interval);
    }
    if let Some(max_retries) = options.max_retries {
        manager = manager.with_max_retries(max_retries);
    }
    Harness {
        temp,
        pool,
        settings,
        paths,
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

async fn create_job(
    manager: &DownloadManager,
    video_id: &str,
    preset: FormatPreset,
    dest: &Path,
) -> DownloadJob {
    manager
        .create_job(
            NewDownloadJob::new(video_id, preset)
                .with_title("Test video")
                .with_dest_dir(dest),
        )
        .await
        .expect("create job")
}

async fn wait_for_status(
    events: &TestEmitter,
    manager: &DownloadManager,
    job_id: &str,
    expected: DownloadStatus,
    timeout: Duration,
) -> DownloadJob {
    let started = Instant::now();
    loop {
        let job = manager.get_job(job_id).await.expect("get job");
        let event_emitted = events
            .state_events_for(job_id)
            .iter()
            .any(|event| event.job.status == expected);
        // The row is persisted before observers/indexing finish and before
        // the state event is emitted, so tests that inspect the event log must
        // wait for both to avoid racing finalization.
        if job.status == expected && event_emitted {
            return job;
        }
        if started.elapsed() > timeout {
            panic!(
                "timed out waiting for {expected:?}; last status: {:?}, event emitted: {event_emitted}",
                job.status
            );
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn wait_for_progress_visible(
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
            panic!("job finished before progress was observed: {job:?}");
        }
        if started.elapsed() > timeout {
            panic!("timed out waiting for persisted running progress: {job:?}");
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

fn statuses_for(events: &[DownloadStateEvent]) -> Vec<DownloadStatus> {
    events.iter().map(|event| event.job.status).collect()
}

#[tokio::test]
async fn creates_jobs_persists_queued_state_and_schedules_fifo_order() {
    let h = setup("ordering").await;
    h.settings
        .update(&SettingsPatch {
            concurrency: Some(1),
            ..SettingsPatch::default()
        })
        .await
        .expect("set concurrency");
    let dest = h.dest_dir();
    h.runner.set_scenario(VIDEO_A, "slow");
    h.runner.set_success(VIDEO_B);
    h.runner.set_success(VIDEO_C);

    let job_a = create_job(&h.manager, VIDEO_A, FormatPreset::P720, &dest).await;
    let job_b = create_job(&h.manager, VIDEO_B, FormatPreset::P720, &dest).await;
    let job_c = create_job(&h.manager, VIDEO_C, FormatPreset::P720, &dest).await;

    assert!(Uuid::parse_str(&job_a.id).is_ok());
    assert_eq!(job_a.status, DownloadStatus::Queued);
    assert_eq!(job_a.preset, FormatPreset::P720);
    assert_eq!(job_a.retry_count, 0);
    assert!(job_a.created_at.ends_with('Z'));
    assert_eq!(job_a.created_at.len(), 24);
    assert_eq!(
        job_a.dest_dir.as_deref(),
        Some(dest.to_string_lossy().as_ref())
    );

    let repo = SqliteDownloadsRepository::new(h.pool.clone());
    let stored_b = repo
        .get(&job_b.id)
        .await
        .expect("repo get")
        .expect("job_b persisted");
    assert_eq!(stored_b.status, DownloadStatus::Queued);
    assert_eq!(stored_b.video_id, VIDEO_B);
    assert_eq!(stored_b.title, "Test video");
    assert_eq!(stored_b.retry_count, 0);
    assert_eq!(stored_b.progress, None);
    assert_eq!(stored_b.started_at, None);
    assert_eq!(stored_b.finished_at, None);

    let queued_ids: HashSet<String> = h
        .events
        .state_events()
        .into_iter()
        .filter(|event| event.job.status == DownloadStatus::Queued)
        .map(|event| event.job.id)
        .collect();
    for id in [&job_a.id, &job_b.id, &job_c.id] {
        assert!(queued_ids.contains(id), "missing queued event for {id}");
    }

    for id in [&job_a.id, &job_b.id, &job_c.id] {
        wait_for_status(
            &h.events,
            &h.manager,
            id,
            DownloadStatus::Completed,
            Duration::from_secs(15),
        )
        .await;
    }

    let state_events = h.events.state_events();
    let running_order: Vec<String> = state_events
        .iter()
        .filter(|event| event.job.status == DownloadStatus::Running)
        .map(|event| event.job.video_id.clone())
        .collect();
    assert_eq!(running_order, vec![VIDEO_A, VIDEO_B, VIDEO_C]);

    let completed_order: Vec<String> = state_events
        .iter()
        .filter(|event| event.job.status == DownloadStatus::Completed)
        .map(|event| event.job.video_id.clone())
        .collect();
    assert_eq!(completed_order, vec![VIDEO_A, VIDEO_B, VIDEO_C]);

    for id in [VIDEO_A, VIDEO_B, VIDEO_C] {
        let final_path = expected_final_path(&dest, id);
        assert!(final_path.is_file());
        assert_eq!(fs::metadata(&final_path).unwrap().len(), SAMPLE_SIZE);
    }

    h.finish().await;
}

#[tokio::test]
async fn active_downloads_never_exceed_the_configured_concurrency_limit() {
    let h = setup("concurrency").await;
    h.settings
        .update(&SettingsPatch {
            concurrency: Some(2),
            ..SettingsPatch::default()
        })
        .await
        .expect("set concurrency");
    let dest = h.dest_dir();
    for id in [VIDEO_A, VIDEO_B, VIDEO_C, VIDEO_D] {
        h.runner.set_scenario(id, "slow");
    }
    let mut ids = Vec::new();
    for id in [VIDEO_A, VIDEO_B, VIDEO_C, VIDEO_D] {
        let job = create_job(&h.manager, id, FormatPreset::P720, &dest).await;
        ids.push(job.id);
    }
    for id in &ids {
        wait_for_status(
            &h.events,
            &h.manager,
            id,
            DownloadStatus::Completed,
            Duration::from_secs(20),
        )
        .await;
    }

    let mut active: HashSet<String> = HashSet::new();
    let mut max_active = 0;
    let mut running_order = Vec::new();
    for event in h.events.state_events() {
        if !ids.contains(&event.job.id) {
            continue;
        }
        match event.job.status {
            DownloadStatus::Running => {
                assert!(
                    active.insert(event.job.id.clone()),
                    "job ran twice concurrently: {}",
                    event.job.id
                );
                running_order.push(event.job.video_id);
                max_active = max_active.max(active.len());
            }
            DownloadStatus::Completed => {
                assert!(active.remove(&event.job.id));
            }
            _ => {}
        }
    }
    assert_eq!(max_active, 2, "configured concurrency limit must be 2");
    assert!(active.is_empty());
    assert_eq!(&running_order[..2], &[VIDEO_A, VIDEO_B]);
    let mut remaining = running_order[2..].to_vec();
    remaining.sort();
    let mut expected_remaining = vec![VIDEO_C.to_owned(), VIDEO_D.to_owned()];
    expected_remaining.sort();
    assert_eq!(remaining, expected_remaining);

    for (job_id, video_id) in ids.iter().zip([VIDEO_A, VIDEO_B, VIDEO_C, VIDEO_D]) {
        let events = h.events.state_events_for(job_id);
        assert_eq!(
            statuses_for(&events),
            vec![
                DownloadStatus::Queued,
                DownloadStatus::Running,
                DownloadStatus::Completed
            ],
            "state sequence for {video_id}"
        );
    }
    for video_id in [VIDEO_A, VIDEO_B, VIDEO_C, VIDEO_D] {
        assert!(expected_final_path(&dest, video_id).is_file());
    }

    h.finish().await;
}

#[tokio::test]
async fn pause_keeps_partial_files_and_resume_continues_to_completion() {
    let h = setup("pause-resume").await;
    let dest = h.dest_dir();
    let pid_file = h.temp.path().join("pause.pid");
    h.runner.set_cancel_with_pid(VIDEO_A, &pid_file);

    let job = create_job(&h.manager, VIDEO_A, FormatPreset::P720, &dest).await;
    wait_for_status(
        &h.events,
        &h.manager,
        &job.id,
        DownloadStatus::Running,
        Duration::from_secs(5),
    )
    .await;
    let pid = wait_for_pid(&pid_file, Duration::from_secs(5)).await;
    let part = part_path_for(&expected_final_path(&dest, VIDEO_A));
    let final_path = expected_final_path(&dest, VIDEO_A);
    wait_for_path(&part, Duration::from_secs(5)).await;

    let paused = h.manager.pause(&job.id).await.expect("pause job");
    assert_eq!(paused.status, DownloadStatus::Paused);
    assert!(
        assert_pid_gone(pid).await,
        "paused engine process {pid} is still alive"
    );
    assert!(part.is_file(), "pause must keep .part files");
    assert!(fs::metadata(&part).unwrap().len() > 0);
    assert!(!final_path.exists());
    assert!(paused.started_at.is_some());
    assert_eq!(paused.finished_at, None);
    assert_eq!(paused.error_code, None);
    assert_eq!(paused.retry_count, 0);

    let stored = SqliteDownloadsRepository::new(h.pool.clone())
        .get(&job.id)
        .await
        .expect("repo get")
        .expect("paused job persisted");
    assert_eq!(stored.status, DownloadStatus::Paused);
    let paused_events: Vec<_> = h
        .events
        .state_events_for(&job.id)
        .into_iter()
        .filter(|event| event.job.status == DownloadStatus::Paused)
        .collect();
    assert_eq!(paused_events.len(), 1);
    assert_eq!(
        paused_events[0].reason.as_deref(),
        Some(REASON_PAUSED_BY_USER)
    );

    // Pausing an already-paused job is an idempotent no-op.
    let paused_again = h.manager.pause(&job.id).await.expect("idempotent pause");
    assert_eq!(paused_again.status, DownloadStatus::Paused);
    assert_eq!(
        h.events
            .state_events_for(&job.id)
            .iter()
            .filter(|event| event.job.status == DownloadStatus::Paused)
            .count(),
        1,
        "idempotent pause must not emit another state event"
    );

    h.runner.set_success(VIDEO_A);
    let resumed = h.manager.resume(&job.id).await.expect("resume job");
    assert_eq!(resumed.status, DownloadStatus::Queued);
    assert_eq!(resumed.started_at, paused.started_at);
    let completed = wait_for_status(
        &h.events,
        &h.manager,
        &job.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    assert_eq!(
        completed.file_path.as_deref(),
        Some(final_path.to_string_lossy().as_ref())
    );
    assert_eq!(completed.progress, Some(1.0));
    assert_eq!(completed.retry_count, 0);
    assert_eq!(completed.error_code, None);
    assert_eq!(completed.started_at, paused.started_at);
    assert!(completed.finished_at.is_some());
    assert_eq!(fs::read(&final_path).expect("final file"), sample_mp4());
    assert!(!part.exists());
    assert_eq!(
        statuses_for(&h.events.state_events_for(&job.id)),
        vec![
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Paused,
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Completed
        ]
    );

    h.finish().await;
}

#[tokio::test]
async fn cancel_running_job_kills_process_removes_job_partials_and_is_idempotent() {
    let h = setup("cancel-running").await;
    let dest = h.dest_dir();
    fs::create_dir_all(&dest).expect("create dest");
    let unrelated_part = dest.join(format!("Other video [{VIDEO_B}].mp4.part"));
    let notes = dest.join("user-notes.txt");
    fs::write(&unrelated_part, b"unrelated partial").expect("write unrelated partial");
    fs::write(&notes, b"keep me").expect("write notes");

    let pid_file = h.temp.path().join("cancel.pid");
    h.runner.set_cancel_with_pid(VIDEO_A, &pid_file);
    let job = create_job(&h.manager, VIDEO_A, FormatPreset::P720, &dest).await;
    wait_for_status(
        &h.events,
        &h.manager,
        &job.id,
        DownloadStatus::Running,
        Duration::from_secs(5),
    )
    .await;
    let pid = wait_for_pid(&pid_file, Duration::from_secs(5)).await;
    let final_path = expected_final_path(&dest, VIDEO_A);
    let part = part_path_for(&final_path);
    wait_for_path(&part, Duration::from_secs(5)).await;

    let started = Instant::now();
    let canceled = h.manager.cancel(&job.id).await.expect("cancel job");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "cancel must terminate promptly"
    );
    assert_eq!(canceled.status, DownloadStatus::Canceled);
    assert!(
        assert_pid_gone(pid).await,
        "canceled engine process {pid} is still alive"
    );
    assert!(!part.exists(), "cancel must remove job-owned .part files");
    assert!(!final_path.exists(), "cancel must not leave a final file");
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
    assert_eq!(
        h.events
            .state_events_for(&job.id)
            .iter()
            .filter(|event| event.job.status == DownloadStatus::Canceled)
            .count(),
        1
    );

    let canceled_again = h.manager.cancel(&job.id).await.expect("idempotent cancel");
    assert_eq!(canceled_again.status, DownloadStatus::Canceled);
    assert_eq!(
        h.events
            .state_events_for(&job.id)
            .iter()
            .filter(|event| event.job.status == DownloadStatus::Canceled)
            .count(),
        1,
        "idempotent cancel must not emit another state event"
    );
    assert!(matches!(
        h.manager.pause(&job.id).await,
        Err(DownloadManagerError::InvalidState(_))
    ));
    assert!(matches!(
        h.manager.resume(&job.id).await,
        Err(DownloadManagerError::InvalidState(_))
    ));

    h.finish().await;
}

#[tokio::test]
async fn cancel_from_queued_and_paused_states_removes_partial_files() {
    let h = setup("cancel-queued-paused").await;
    h.settings
        .update(&SettingsPatch {
            concurrency: Some(1),
            ..SettingsPatch::default()
        })
        .await
        .expect("set concurrency");
    let dest = h.dest_dir();
    h.runner.set_scenario(VIDEO_A, "slow");
    let job_a = create_job(&h.manager, VIDEO_A, FormatPreset::P720, &dest).await;
    wait_for_status(
        &h.events,
        &h.manager,
        &job_a.id,
        DownloadStatus::Running,
        Duration::from_secs(5),
    )
    .await;

    let job_b = create_job(&h.manager, VIDEO_B, FormatPreset::P720, &dest).await;
    let stored_b = SqliteDownloadsRepository::new(h.pool.clone())
        .get(&job_b.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored_b.status, DownloadStatus::Queued);
    let canceled_b = h.manager.cancel(&job_b.id).await.expect("cancel queued");
    assert_eq!(canceled_b.status, DownloadStatus::Canceled);
    assert_eq!(
        statuses_for(&h.events.state_events_for(&job_b.id)),
        vec![DownloadStatus::Queued, DownloadStatus::Canceled]
    );

    let pid_file_c = h.temp.path().join("cancel-paused.pid");
    h.runner.set_cancel_with_pid(VIDEO_C, &pid_file_c);
    let job_c = create_job(&h.manager, VIDEO_C, FormatPreset::P720, &dest).await;
    wait_for_status(
        &h.events,
        &h.manager,
        &job_c.id,
        DownloadStatus::Running,
        Duration::from_secs(15),
    )
    .await;
    let pid_c = wait_for_pid(&pid_file_c, Duration::from_secs(5)).await;
    let final_c = expected_final_path(&dest, VIDEO_C);
    let part_c = part_path_for(&final_c);
    wait_for_path(&part_c, Duration::from_secs(5)).await;

    let paused_c = h.manager.pause(&job_c.id).await.expect("pause c");
    assert_eq!(paused_c.status, DownloadStatus::Paused);
    assert!(part_c.is_file());
    assert!(assert_pid_gone(pid_c).await);
    let canceled_c = h.manager.cancel(&job_c.id).await.expect("cancel paused");
    assert_eq!(canceled_c.status, DownloadStatus::Canceled);
    assert!(!part_c.exists(), "cancel from paused must remove .part");
    assert!(!final_c.exists());
    assert_eq!(
        statuses_for(&h.events.state_events_for(&job_c.id)),
        vec![
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Paused,
            DownloadStatus::Canceled
        ]
    );

    wait_for_status(
        &h.events,
        &h.manager,
        &job_a.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    assert!(expected_final_path(&dest, VIDEO_A).is_file());

    h.finish().await;
}

#[tokio::test]
async fn retry_is_bounded_and_recovers_failed_and_canceled_jobs() {
    let h = setup_with_options(
        "retry",
        HarnessOptions {
            max_retries: Some(2),
            ..HarnessOptions::default()
        },
    )
    .await;
    let dest = h.dest_dir();

    h.runner.set_failure(VIDEO_A, "private");
    let job_f = create_job(&h.manager, VIDEO_A, FormatPreset::P720, &dest).await;
    let failed = wait_for_status(
        &h.events,
        &h.manager,
        &job_f.id,
        DownloadStatus::Failed,
        Duration::from_secs(10),
    )
    .await;
    assert_eq!(failed.error_code, Some(ErrorCode::VideoPrivate));
    assert_eq!(failed.error_message.as_deref(), Some("video_private"));
    assert_eq!(failed.retry_count, 0);
    assert_eq!(failed.file_path, None);
    assert!(failed.finished_at.is_some());
    let serialized_events = serde_json::to_string(&h.events.state_events()).unwrap();
    assert!(!serialized_events.contains("ERROR:"));
    assert!(!serialized_events.contains("Private video"));

    h.runner.set_success(VIDEO_A);
    let retried = h.manager.retry(&job_f.id).await.expect("retry failed job");
    assert_eq!(retried.status, DownloadStatus::Queued);
    assert_eq!(retried.retry_count, 1);
    assert_eq!(retried.error_code, None);
    assert_eq!(retried.error_message, None);
    assert_eq!(retried.progress, None);
    let completed = wait_for_status(
        &h.events,
        &h.manager,
        &job_f.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    assert_eq!(completed.retry_count, 1);
    assert_eq!(completed.error_code, None);
    let final_a = expected_final_path(&dest, VIDEO_A);
    assert_eq!(
        completed.file_path.as_deref(),
        Some(final_a.to_string_lossy().as_ref())
    );
    assert_eq!(fs::read(&final_a).expect("retried file"), sample_mp4());
    assert_eq!(
        statuses_for(&h.events.state_events_for(&job_f.id)),
        vec![
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Failed,
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Completed
        ]
    );

    // Bounded retry: two retries are allowed, the third is rejected.
    h.runner.set_failure(VIDEO_B, "network");
    let job_b = create_job(&h.manager, VIDEO_B, FormatPreset::P720, &dest).await;
    let failed_b = wait_for_status(
        &h.events,
        &h.manager,
        &job_b.id,
        DownloadStatus::Failed,
        Duration::from_secs(10),
    )
    .await;
    assert_eq!(failed_b.error_code, Some(ErrorCode::Network));
    for expected_retry_count in [1_u32, 2_u32] {
        let retried_b = h
            .manager
            .retry(&job_b.id)
            .await
            .expect("retry within bound");
        assert_eq!(retried_b.status, DownloadStatus::Queued);
        assert_eq!(retried_b.retry_count, expected_retry_count);
        let failed_again = wait_for_status(
            &h.events,
            &h.manager,
            &job_b.id,
            DownloadStatus::Failed,
            Duration::from_secs(10),
        )
        .await;
        assert_eq!(failed_again.retry_count, expected_retry_count);
        assert_eq!(failed_again.error_code, Some(ErrorCode::Network));
    }
    let limit_error = h
        .manager
        .retry(&job_b.id)
        .await
        .expect_err("retry beyond bound must be rejected");
    assert!(matches!(
        limit_error,
        DownloadManagerError::InvalidState(DownloadStateError::RetryLimitReached {
            max_retries: 2
        })
    ));
    let api_error: ApiError = limit_error.into();
    assert_eq!(api_error.code, ErrorCode::InvalidStateTransition);
    assert_eq!(
        api_error.details.as_deref(),
        Some("retry: retry limit reached (2)")
    );
    let stored_b = SqliteDownloadsRepository::new(h.pool.clone())
        .get(&job_b.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored_b.status, DownloadStatus::Failed);
    assert_eq!(stored_b.retry_count, 2);

    // Canceled jobs are also retryable.
    let pid_file_c = h.temp.path().join("retry-cancel.pid");
    h.runner.set_cancel_with_pid(VIDEO_C, &pid_file_c);
    let job_c = create_job(&h.manager, VIDEO_C, FormatPreset::P720, &dest).await;
    wait_for_status(
        &h.events,
        &h.manager,
        &job_c.id,
        DownloadStatus::Running,
        Duration::from_secs(10),
    )
    .await;
    let pid_c = wait_for_pid(&pid_file_c, Duration::from_secs(5)).await;
    let part_c = part_path_for(&expected_final_path(&dest, VIDEO_C));
    wait_for_path(&part_c, Duration::from_secs(5)).await;
    let canceled_c = h.manager.cancel(&job_c.id).await.expect("cancel c");
    assert_eq!(canceled_c.status, DownloadStatus::Canceled);
    assert!(assert_pid_gone(pid_c).await);
    assert!(!part_c.exists());

    h.runner.set_success(VIDEO_C);
    let retried_c = h
        .manager
        .retry(&job_c.id)
        .await
        .expect("retry canceled job");
    assert_eq!(retried_c.status, DownloadStatus::Queued);
    assert_eq!(retried_c.retry_count, 1);
    let completed_c = wait_for_status(
        &h.events,
        &h.manager,
        &job_c.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    assert_eq!(completed_c.retry_count, 1);
    assert!(expected_final_path(&dest, VIDEO_C).is_file());

    h.finish().await;
}

#[tokio::test]
async fn failed_job_does_not_stall_the_queue_and_errors_stay_safe() {
    let h = setup("failure-queue").await;
    h.settings
        .update(&SettingsPatch {
            concurrency: Some(1),
            ..SettingsPatch::default()
        })
        .await
        .expect("set concurrency");
    let dest = h.dest_dir();
    h.runner.set_failure(VIDEO_A, "private");
    h.runner.set_success(VIDEO_B);
    h.runner.set_success(VIDEO_C);

    let job_a = create_job(&h.manager, VIDEO_A, FormatPreset::P720, &dest).await;
    let job_b = create_job(&h.manager, VIDEO_B, FormatPreset::P720, &dest).await;
    let job_c = create_job(&h.manager, VIDEO_C, FormatPreset::P720, &dest).await;

    let failed = wait_for_status(
        &h.events,
        &h.manager,
        &job_a.id,
        DownloadStatus::Failed,
        Duration::from_secs(10),
    )
    .await;
    assert_eq!(failed.error_code, Some(ErrorCode::VideoPrivate));
    assert_eq!(failed.error_message.as_deref(), Some("video_private"));
    assert_eq!(failed.file_path, None);
    wait_for_status(
        &h.events,
        &h.manager,
        &job_b.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    wait_for_status(
        &h.events,
        &h.manager,
        &job_c.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    assert!(!expected_final_path(&dest, VIDEO_A).exists());
    assert!(expected_final_path(&dest, VIDEO_B).is_file());
    assert!(expected_final_path(&dest, VIDEO_C).is_file());

    let running_order: Vec<String> = h
        .events
        .state_events()
        .into_iter()
        .filter(|event| event.job.status == DownloadStatus::Running)
        .map(|event| event.job.video_id)
        .collect();
    assert_eq!(running_order, vec![VIDEO_A, VIDEO_B, VIDEO_C]);

    let serialized = serde_json::to_string(&h.events.state_events()).unwrap();
    assert!(!serialized.contains("ERROR:"));
    assert!(!serialized.contains("Private video"));
    for event in h.events.state_events_for(&job_a.id) {
        if let Some(message) = event.job.error_message {
            assert_eq!(message, "video_private");
        }
    }

    h.finish().await;
}

#[tokio::test]
async fn progress_is_throttled_persisted_and_emitted_with_safe_payloads() {
    let h = setup_with_options(
        "progress",
        HarnessOptions {
            progress_interval: Some(Duration::from_secs(60)),
            ..HarnessOptions::default()
        },
    )
    .await;
    let dest = h.dest_dir();
    h.runner.set_scenario(VIDEO_A, "slow");
    let job = create_job(&h.manager, VIDEO_A, FormatPreset::P720, &dest).await;

    let running = wait_for_progress_visible(&h.manager, &job.id, Duration::from_secs(5)).await;
    let persisted_progress = running.progress.expect("progress persisted while running");
    assert!(
        persisted_progress > 0.0 && persisted_progress < 0.2,
        "first flushed progress should be the 10% step: {persisted_progress}"
    );
    assert_eq!(running.downloaded_bytes, Some(5_269));
    assert_eq!(running.total_bytes, Some(52_696));
    assert_eq!(running.speed_bps, Some(1_048_576));
    assert_eq!(running.eta_seconds, Some(5));

    let completed = wait_for_status(
        &h.events,
        &h.manager,
        &job.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    assert_eq!(completed.progress, Some(1.0));
    assert_eq!(completed.downloaded_bytes, Some(SAMPLE_SIZE));
    assert_eq!(completed.total_bytes, Some(SAMPLE_SIZE));
    let final_path = expected_final_path(&dest, VIDEO_A);
    assert!(final_path.is_file());

    let progress_events = h.events.progress_events_for(&job.id);
    assert_eq!(
        progress_events.len(),
        2,
        "long throttle interval keeps only the first and final progress flushes"
    );
    let first = &progress_events[0];
    assert_eq!(first.job_id, job.id);
    assert!(first.progress.unwrap() > 0.0 && first.progress.unwrap() < 0.2);
    assert_eq!(first.downloaded_bytes, Some(5_269));
    assert_eq!(first.total_bytes, Some(52_696));
    assert_eq!(first.total_bytes_estimate, None);
    assert_eq!(first.speed_bps, Some(1_048_576));
    assert_eq!(first.eta_seconds, Some(5));
    assert_eq!(first.stage, None);
    let last = &progress_events[1];
    assert_eq!(last.job_id, job.id);
    assert_eq!(last.progress, Some(1.0));
    assert_eq!(last.downloaded_bytes, Some(SAMPLE_SIZE));
    assert_eq!(last.total_bytes, Some(SAMPLE_SIZE));
    assert_eq!(last.stage, None);

    h.finish().await;
}

#[tokio::test]
async fn shutdown_pauses_active_jobs_and_terminates_processes_without_auto_starting_queued() {
    let h = setup("shutdown").await;
    h.settings
        .update(&SettingsPatch {
            concurrency: Some(1),
            ..SettingsPatch::default()
        })
        .await
        .expect("set concurrency");
    let dest = h.dest_dir();
    let pid_file = h.temp.path().join("shutdown.pid");
    h.runner.set_cancel_with_pid(VIDEO_A, &pid_file);
    h.runner.set_scenario(VIDEO_B, "slow");

    let job_a = create_job(&h.manager, VIDEO_A, FormatPreset::P720, &dest).await;
    wait_for_status(
        &h.events,
        &h.manager,
        &job_a.id,
        DownloadStatus::Running,
        Duration::from_secs(5),
    )
    .await;
    let pid = wait_for_pid(&pid_file, Duration::from_secs(5)).await;
    let part_a = part_path_for(&expected_final_path(&dest, VIDEO_A));
    wait_for_path(&part_a, Duration::from_secs(5)).await;

    let job_b = create_job(&h.manager, VIDEO_B, FormatPreset::P720, &dest).await;
    let started = Instant::now();
    h.manager.shutdown().await;
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "shutdown must terminate active processes promptly"
    );
    assert!(assert_pid_gone(pid).await);

    let stored_a = SqliteDownloadsRepository::new(h.pool.clone())
        .get(&job_a.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored_a.status, DownloadStatus::Paused);
    assert!(part_a.is_file(), "shutdown pause keeps partial files");
    let paused_event = h
        .events
        .state_events_for(&job_a.id)
        .into_iter()
        .find(|event| event.job.status == DownloadStatus::Paused)
        .expect("paused state event");
    assert_eq!(
        paused_event.reason.as_deref(),
        Some(REASON_INTERRUPTED_BY_SHUTDOWN)
    );

    let stored_b = SqliteDownloadsRepository::new(h.pool.clone())
        .get(&job_b.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored_b.status, DownloadStatus::Queued);
    assert!(
        !h.events
            .state_events_for(&job_b.id)
            .iter()
            .any(|event| event.job.status == DownloadStatus::Running),
        "queued job must not start during shutdown"
    );

    let rejected = h
        .manager
        .create_job(NewDownloadJob::new(VIDEO_C, FormatPreset::P720).with_dest_dir(&dest))
        .await
        .expect_err("shutdown manager must reject new jobs");
    assert!(matches!(rejected, DownloadManagerError::ShuttingDown));
    let api_error: ApiError = rejected.into();
    assert_eq!(api_error.code, ErrorCode::Internal);

    // Safe to call shutdown again.
    h.manager.shutdown().await;
    h.pool.close().await;
}

#[tokio::test]
async fn manager_does_not_auto_start_persisted_jobs_until_explicit_resume() {
    let temp = TempDir::new("no-auto-start");
    let app_data = temp.path().join("app-data");
    let pool = initialize_app_database(&app_data)
        .await
        .expect("initialize database");
    let settings = SettingsService::new(SqliteSettingsRepository::new(pool.clone()));
    settings.load().await.expect("load settings");
    let paths = AppPaths::from_base_dirs(
        app_data,
        temp.path().join("logs"),
        temp.path().join("downloads"),
    );
    let dest = temp.path().join("persisted-out");
    let job = DownloadJob {
        id: Uuid::new_v4().to_string(),
        video_id: VIDEO_A.to_owned(),
        playlist_id: None,
        playlist_index: None,
        title: "Persisted job".to_owned(),
        channel: None,
        duration_seconds: None,
        preset: FormatPreset::P720,
        status: DownloadStatus::Queued,
        progress: None,
        downloaded_bytes: None,
        total_bytes: None,
        speed_bps: None,
        eta_seconds: None,
        dest_dir: Some(dest.to_string_lossy().into_owned()),
        file_path: None,
        error_code: None,
        error_message: None,
        retry_count: 0,
        created_at: "2026-12-21T00:00:00.000Z".to_owned(),
        started_at: None,
        finished_at: None,
    };
    let repo = SqliteDownloadsRepository::new(pool.clone());
    repo.insert(&job).await.expect("insert persisted job");

    let events = TestEmitter::new();
    let runner = ScenarioRunner::new();
    let manager = DownloadManager::new(
        pool.clone(),
        settings.clone(),
        paths.clone(),
        events.clone(),
    )
    .with_yt_dlp_binary(fake_engine_binary())
    .with_ffmpeg_path(fake_engine_binary())
    .with_runner(runner.clone());

    tokio::time::sleep(Duration::from_millis(250)).await;
    let still_queued = repo.get(&job.id).await.unwrap().unwrap();
    assert_eq!(still_queued.status, DownloadStatus::Queued);
    assert!(
        events.events().is_empty(),
        "no events for untouched persisted jobs"
    );
    assert!(
        !dest.exists(),
        "no destination folder created without a run"
    );
    assert_eq!(runner.calls(VIDEO_A), 0);

    // Explicit resume is the only way a persisted queued job starts.
    runner.set_success(VIDEO_A);
    let resumed = manager.resume(&job.id).await.expect("explicit resume");
    assert_eq!(resumed.status, DownloadStatus::Queued);
    let completed = wait_for_status(
        &events,
        &manager,
        &job.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    assert!(completed.file_path.is_some());
    assert!(expected_final_path(&dest, VIDEO_A).is_file());
    assert_eq!(runner.calls(VIDEO_A), 1);

    manager.shutdown().await;
    pool.close().await;
}

#[tokio::test]
async fn app_state_wires_download_manager_and_does_not_auto_start_jobs_on_restart() {
    let temp = TempDir::new("app-state-restart");
    let app_data = temp.path().join("app-data");
    let paths = AppPaths::from_base_dirs(
        app_data.clone(),
        temp.path().join("logs"),
        temp.path().join("downloads"),
    );
    let info = AppInfo {
        name: "Fetchly".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        identifier: "com.samirammar.fetchly".to_owned(),
    };
    let emitter_impl = TestEmitter::new();
    let emitter: Arc<dyn EventEmitter> = emitter_impl.clone();
    let state = AppState::initialize_with(paths.clone(), emitter, info.clone())
        .await
        .expect("initialize app state");
    let dest = temp.path().join("app-state-out");
    let job = DownloadJob {
        id: Uuid::new_v4().to_string(),
        video_id: VIDEO_A.to_owned(),
        playlist_id: None,
        playlist_index: None,
        title: "Persisted queued job".to_owned(),
        channel: None,
        duration_seconds: None,
        preset: FormatPreset::P720,
        status: DownloadStatus::Queued,
        progress: None,
        downloaded_bytes: None,
        total_bytes: None,
        speed_bps: None,
        eta_seconds: None,
        dest_dir: Some(dest.to_string_lossy().into_owned()),
        file_path: None,
        error_code: None,
        error_message: None,
        retry_count: 0,
        created_at: "2026-12-21T00:00:00.000Z".to_owned(),
        started_at: None,
        finished_at: None,
    };
    SqliteDownloadsRepository::new(state.pool().clone())
        .insert(&job)
        .await
        .expect("insert queued job");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        state.downloads().get_job(&job.id).await.unwrap().status,
        DownloadStatus::Queued
    );
    assert!(emitter_impl.events().is_empty());
    state.downloads().shutdown().await;
    state.pool().close().await;
    drop(state);

    let emitter_restarted = TestEmitter::new();
    let emitter_dyn: Arc<dyn EventEmitter> = emitter_restarted.clone();
    let restarted = AppState::initialize_with(paths, emitter_dyn, info)
        .await
        .expect("reinitialize app state");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        restarted.downloads().get_job(&job.id).await.unwrap().status,
        DownloadStatus::Queued,
        "persisted queued jobs must not auto-start after restart"
    );
    assert!(emitter_restarted.events().is_empty());
    assert!(!dest.exists());
    restarted.downloads().shutdown().await;
    restarted.pool().close().await;
}

#[tokio::test]
async fn uses_effective_download_root_when_dest_dir_is_omitted_and_creates_it_lazily() {
    let h = setup("default-dest").await;
    h.settings
        .update(&SettingsPatch {
            concurrency: Some(1),
            ..SettingsPatch::default()
        })
        .await
        .expect("set concurrency");
    let hold_dest = h.temp.path().join("hold-out");
    h.runner.set_scenario(VIDEO_HOLD, "slow");
    let hold_job = create_job(&h.manager, VIDEO_HOLD, FormatPreset::P720, &hold_dest).await;
    wait_for_status(
        &h.events,
        &h.manager,
        &hold_job.id,
        DownloadStatus::Running,
        Duration::from_secs(5),
    )
    .await;

    let default_dir = h.paths.default_download_dir().to_path_buf();
    assert!(!default_dir.exists());
    h.runner.set_success(VIDEO_A);
    let job_a = h
        .manager
        .create_job(NewDownloadJob::new(VIDEO_A, FormatPreset::P720))
        .await
        .expect("create job with default root");
    assert_eq!(
        job_a.dest_dir.as_deref(),
        Some(default_dir.to_string_lossy().as_ref())
    );
    assert!(
        !default_dir.exists(),
        "default download root must not be created eagerly at job creation"
    );
    wait_for_status(
        &h.events,
        &h.manager,
        &job_a.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    assert!(default_dir.is_dir());
    assert!(expected_final_path(&default_dir, VIDEO_A).is_file());

    let custom_dir = h.temp.path().join("custom-root");
    h.settings
        .update(&SettingsPatch {
            download_dir: Some(Some(custom_dir.to_string_lossy().into_owned())),
            ..SettingsPatch::default()
        })
        .await
        .expect("set custom download dir");
    h.runner.set_success(VIDEO_B);
    let job_b = h
        .manager
        .create_job(NewDownloadJob::new(VIDEO_B, FormatPreset::P720))
        .await
        .expect("create job with custom root");
    assert_eq!(
        job_b.dest_dir.as_deref(),
        Some(custom_dir.to_string_lossy().as_ref())
    );
    wait_for_status(
        &h.events,
        &h.manager,
        &job_b.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    assert!(expected_final_path(&custom_dir, VIDEO_B).is_file());

    h.finish().await;
}

#[tokio::test]
async fn create_job_validates_inputs_before_persisting() {
    let h = setup("validation").await;
    let dest = h.dest_dir();
    let error = h
        .manager
        .create_job(NewDownloadJob::new("short", FormatPreset::Best).with_dest_dir(&dest))
        .await
        .expect_err("invalid video ID must be rejected");
    assert!(matches!(error, DownloadManagerError::InvalidVideoId(_)));
    let api_error: ApiError = error.into();
    assert_eq!(api_error.code, ErrorCode::InvalidUrl);

    let error = h
        .manager
        .create_job(
            NewDownloadJob::new(VIDEO_A, FormatPreset::Best)
                .with_dest_dir(PathBuf::from("relative/path")),
        )
        .await
        .expect_err("relative dest dir must be rejected");
    assert!(matches!(
        error,
        DownloadManagerError::InvalidRequest(DownloadRequestError::DestDirNotAbsolute)
    ));
    let api_error: ApiError = error.into();
    assert_eq!(api_error.code, ErrorCode::InvalidInput);
    assert_eq!(
        api_error.details.as_deref(),
        Some("dest_dir: destination directory must be an absolute path")
    );
    assert!(h.manager.list_jobs().await.unwrap().is_empty());
    assert!(h.events.events().is_empty());

    h.finish().await;
}

#[tokio::test]
async fn completed_jobs_reject_invalid_actions_and_missing_job_returns_not_found() {
    let h = setup("invalid-actions").await;
    let dest = h.dest_dir();
    h.runner.set_success(VIDEO_A);
    let job = create_job(&h.manager, VIDEO_A, FormatPreset::P720, &dest).await;
    wait_for_status(
        &h.events,
        &h.manager,
        &job.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;

    for error in [
        h.manager.pause(&job.id).await.expect_err("pause completed"),
        h.manager
            .resume(&job.id)
            .await
            .expect_err("resume completed"),
        h.manager
            .cancel(&job.id)
            .await
            .expect_err("cancel completed"),
        h.manager.retry(&job.id).await.expect_err("retry completed"),
    ] {
        assert!(
            matches!(
                error,
                DownloadManagerError::InvalidState(DownloadStateError::InvalidTransition { .. })
            ),
            "unexpected error: {error:?}"
        );
        let api_error: ApiError = error.into();
        assert_eq!(api_error.code, ErrorCode::InvalidStateTransition);
    }

    let missing = h
        .manager
        .get_job("00000000-0000-0000-0000-000000000000")
        .await
        .expect_err("missing job");
    assert!(matches!(missing, DownloadManagerError::NotFound));
    let api_error: ApiError = missing.into();
    assert_eq!(api_error.code, ErrorCode::NotFound);

    h.finish().await;
}

#[tokio::test]
async fn missing_yt_dlp_fails_job_with_safe_code_without_spawning_engine() {
    let temp = TempDir::new("engine-missing");
    let app_data = temp.path().join("app-data");
    let pool = initialize_app_database(&app_data)
        .await
        .expect("initialize database");
    let settings = SettingsService::new(SqliteSettingsRepository::new(pool.clone()));
    settings.load().await.expect("load settings");
    let missing_binary = temp.path().join("missing-yt-dlp");
    settings
        .update(&SettingsPatch {
            yt_dlp_path: Some(Some(missing_binary.to_string_lossy().into_owned())),
            ..SettingsPatch::default()
        })
        .await
        .expect("set missing yt-dlp path");
    let paths = AppPaths::from_base_dirs(
        app_data,
        temp.path().join("logs"),
        temp.path().join("downloads"),
    );
    let events = TestEmitter::new();
    let manager = DownloadManager::new(
        pool.clone(),
        settings.clone(),
        paths.clone(),
        events.clone(),
    );
    let dest = temp.path().join("out");
    let job = manager
        .create_job(
            NewDownloadJob::new(VIDEO_A, FormatPreset::AudioM4a)
                .with_title("Missing engine job")
                .with_dest_dir(&dest),
        )
        .await
        .expect("create job");
    let failed = wait_for_status(
        &events,
        &manager,
        &job.id,
        DownloadStatus::Failed,
        Duration::from_secs(10),
    )
    .await;
    assert_eq!(failed.error_code, Some(ErrorCode::EngineNotInstalled));
    assert_eq!(
        failed.error_message.as_deref(),
        Some("engine_not_installed")
    );
    assert_eq!(failed.retry_count, 0);
    assert_eq!(failed.file_path, None);
    assert!(!expected_final_path(&dest, VIDEO_A).exists());
    let serialized = serde_json::to_string(&events.state_events()).unwrap();
    assert!(!serialized.contains("missing-yt-dlp"));
    assert!(!serialized.contains("ERROR:"));

    manager.shutdown().await;
    pool.close().await;
}
