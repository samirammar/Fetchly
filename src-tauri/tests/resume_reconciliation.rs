//! Offline integration tests for T-404 (resume and startup state
//! reconciliation) using temporary SQLite databases/folders and the workspace
//! `fetchly-fake-engine` binary. No test touches the network or invokes the
//! real `yt-dlp`/`FFmpeg`.
//!
//! Coverage:
//! - Startup reconciliation invoked through `AppState::initialize_with`:
//!   `running -> paused` (interrupted by app shutdown), other statuses
//!   untouched, no events, no auto-start/spawn, idempotent re-run, and artifact
//!   discovery/tracking preserved.
//! - Graceful shutdown interrupts an active job keeping `.part`; re-initializing
//!   on the same DB/folder keeps it paused without auto-start; explicit resume
//!   reuses the same destination/template with `--continue` and completes.
//! - Hard-crash simulation (engine killed, old manager stalled) leaves DB
//!   `running`; new manager reconciles to paused and explicit resume completes.
//! - Corrupt/unsupported partial resume restarts safely from scratch or fails
//!   cleanly for a fresh retry without touching unrelated files; zero-byte
//!   partials are discarded before resume.
//! - Cancel cleanup removes tracked `.part`/fragment/sidecar artifacts, keeps
//!   completed files, unrelated user files, other jobs' tracked partials
//!   (including playlist folder peers), and never follows symlinks; artifact
//!   persistence/path-validation roundtrips are verified.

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
use fetchly_lib::app::events::{AppEvent, EventEmitter, EventError};
use fetchly_lib::app::paths::AppPaths;
use fetchly_lib::database::initialize_app_database;
use fetchly_lib::domain::download_artifact::ArtifactKind;
use fetchly_lib::repositories::{
    DownloadOutputPlanRecord, DownloadsRepository, PlaylistRecord, PlaylistsRepository,
    SqliteDownloadsRepository, SqlitePlaylistsRepository, SqliteSettingsRepository,
};
use fetchly_lib::services::SettingsService;
use fetchly_lib::services::download_manager::{
    DownloadManager, NewDownloadJob as NewJobInput, REASON_INTERRUPTED_BY_SHUTDOWN,
    StartupReconciliation,
};
use fetchly_shared::{
    AppInfo, DownloadJob, DownloadProgressEvent, DownloadStateEvent, DownloadStatus, ErrorCode,
    FormatPreset, SettingsPatch,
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
        let path = std::env::temp_dir().join(format!("fetchly-t404-{label}-{}", Uuid::new_v4()));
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

fn test_paths(root: &Path) -> AppPaths {
    AppPaths::from_base_dirs(
        root.join("app-data"),
        root.join("logs"),
        root.join("Downloads"),
    )
}

fn test_app_info() -> AppInfo {
    AppInfo {
        name: "Fetchly".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        identifier: "com.samirammar.fetchly".to_owned(),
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

/// Test-only streaming runner selecting a fake-engine scenario per video ID
/// while recording the exact argument arrays (to verify resume keeps the same
/// destination/template and `--continue`).
struct ScenarioRunner {
    behaviors: Mutex<HashMap<String, ScenarioBehavior>>,
    requests: Mutex<Vec<Vec<String>>>,
}

impl ScenarioRunner {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            behaviors: Mutex::new(HashMap::new()),
            requests: Mutex::new(Vec::new()),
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

    fn requests(&self) -> Vec<Vec<String>> {
        self.requests.lock().expect("requests lock").clone()
    }

    fn requests_for_video(&self, video_id: &str) -> Vec<Vec<String>> {
        let marker = format!("v={video_id}");
        self.requests()
            .into_iter()
            .filter(|args| args.iter().any(|arg| arg.contains(&marker)))
            .collect()
    }

    fn env_for(&self, request: &ProcessRequest) -> Vec<(OsString, OsString)> {
        let video_id = video_id_from_request(request);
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
        let recorded: Vec<String> = request
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        self.requests.lock().expect("requests lock").push(recorded);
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

/// Wrapper that delegates to a [`ScenarioRunner`] but never resolves after the
/// process exits, simulating a crashed application whose job task never got to
/// persist a final state (leaving the DB row `running`).
struct StallingRunner {
    inner: Arc<ScenarioRunner>,
}

impl ProcessRunner for StallingRunner {
    fn run(
        &self,
        request: ProcessRequest,
    ) -> Pin<Box<dyn Future<Output = Result<ProcessOutput, ProcessError>> + Send + '_>> {
        self.inner.run(request)
    }
}

impl StreamingProcessRunner for StallingRunner {
    fn run_streaming(
        &self,
        request: ProcessRequest,
        observer: Arc<dyn ProcessObserver>,
    ) -> Pin<Box<dyn Future<Output = Result<ProcessOutput, ProcessError>> + Send + '_>> {
        let inner = Arc::clone(&self.inner);
        Box::pin(async move {
            let _ = inner.run_streaming(request, observer).await;
            std::future::pending::<Result<ProcessOutput, ProcessError>>().await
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

async fn open_db(paths: &AppPaths) -> (SqlitePool, SettingsService<SqliteSettingsRepository>) {
    let pool = initialize_app_database(paths.app_data_dir())
        .await
        .expect("initialize temporary database");
    let settings = SettingsService::new(SqliteSettingsRepository::new(pool.clone()));
    settings.load().await.expect("load settings");
    (pool, settings)
}

fn new_manager(
    pool: &SqlitePool,
    settings: &SettingsService<SqliteSettingsRepository>,
    paths: &AppPaths,
    events: Arc<TestEmitter>,
    runner: Arc<dyn StreamingProcessRunner>,
) -> DownloadManager {
    DownloadManager::new(pool.clone(), settings.clone(), paths.clone(), events)
        .with_yt_dlp_binary(fake_engine_binary())
        .with_ffmpeg_path(fake_engine_binary())
        .with_runner(runner)
        .with_progress_interval(Duration::from_millis(10))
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
            NewJobInput::new(video_id, preset)
                .with_title("Me at the zoo")
                .with_dest_dir(dest),
        )
        .await
        .expect("create job")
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

async fn wait_for_nonempty_file(path: &Path, timeout: Duration) -> u64 {
    let started = Instant::now();
    loop {
        if let Ok(metadata) = fs::metadata(path)
            && metadata.len() > 0
        {
            return metadata.len();
        }
        if started.elapsed() > timeout {
            panic!("timed out waiting for non-empty path {}", path.display());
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

fn arg_value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|arg| arg == flag)
        .and_then(|index| args.get(index + 1))
        .cloned()
}

fn download_plan_template() -> &'static str {
    "%(title)s [%(id)s].%(ext)s"
}

fn output_plan_for(job_id: &str, predicted_stem: &str) -> DownloadOutputPlanRecord {
    DownloadOutputPlanRecord {
        job_id: job_id.to_owned(),
        output_template: download_plan_template().to_owned(),
        predicted_stem: predicted_stem.to_owned(),
        conflict_number: 1,
        updated_at: "2026-12-21T00:00:00.000Z".to_owned(),
    }
}

fn sample_job(
    id: &str,
    video_id: &str,
    status: DownloadStatus,
    dest_dir: Option<&Path>,
    created_at: &str,
) -> DownloadJob {
    DownloadJob {
        id: id.to_owned(),
        video_id: video_id.to_owned(),
        playlist_id: None,
        playlist_index: None,
        title: "Me at the zoo".to_owned(),
        channel: None,
        duration_seconds: Some(19),
        preset: FormatPreset::P720,
        status,
        progress: None,
        downloaded_bytes: None,
        total_bytes: None,
        speed_bps: None,
        eta_seconds: None,
        dest_dir: dest_dir.map(|path| path.to_string_lossy().into_owned()),
        file_path: None,
        error_code: None,
        error_message: None,
        retry_count: 0,
        created_at: created_at.to_owned(),
        started_at: None,
        finished_at: None,
    }
}

async fn start_and_pause_with_partial(
    manager: &DownloadManager,
    runner: &Arc<ScenarioRunner>,
    temp: &TempDir,
    dest: &Path,
    video_id: &str,
) -> (DownloadJob, PathBuf, u64) {
    let pid_file = temp.path().join(format!("{video_id}-pause.pid"));
    runner.set_cancel_with_pid(video_id, &pid_file);
    let job = create_job(manager, video_id, FormatPreset::P720, dest).await;
    wait_for_status(
        manager,
        &job.id,
        DownloadStatus::Running,
        Duration::from_secs(5),
    )
    .await;
    let pid = wait_for_pid(&pid_file, Duration::from_secs(5)).await;
    let final_path = expected_final_path(dest, video_id);
    let part = part_path_for(&final_path);
    wait_for_nonempty_file(&part, Duration::from_secs(5)).await;
    // Let at least one throttled progress/artifact flush happen; pause itself
    // also syncs tracked artifacts during finalization.
    tokio::time::sleep(Duration::from_millis(30)).await;
    let paused = manager.pause(&job.id).await.expect("pause job");
    assert_eq!(paused.status, DownloadStatus::Paused);
    assert!(
        assert_pid_gone(pid).await,
        "paused engine process still alive"
    );
    let part_len = fs::metadata(&part).expect("part metadata").len();
    assert!(part_len > 0 && part_len < SAMPLE_SIZE);
    assert!(!final_path.exists());
    (paused, part, part_len)
}

#[tokio::test]
async fn startup_reconciliation_pauses_running_jobs_without_events_or_auto_start() {
    let temp = TempDir::new("startup-reconcile");
    let paths = test_paths(temp.path());
    let (pool, settings) = open_db(&paths).await;
    settings
        .update(&SettingsPatch {
            yt_dlp_path: Some(Some("/nonexistent/fetchly-missing-yt-dlp".to_owned())),
            ffmpeg_path: Some(Some("/nonexistent/fetchly-missing-ffmpeg".to_owned())),
            ..SettingsPatch::default()
        })
        .await
        .expect("set nonexistent engine paths");

    let dest_running = temp.path().join("running-dest");
    let dest_queued = temp.path().join("queued-dest");
    let dest_completed = temp.path().join("completed-dest");
    fs::create_dir_all(&dest_running).expect("create running dest");
    fs::create_dir_all(&dest_completed).expect("create completed dest");

    let repo = SqliteDownloadsRepository::new(pool.clone());
    let mut running = sample_job(
        "11111111-1111-4111-8111-111111111111",
        VIDEO_A,
        DownloadStatus::Running,
        Some(&dest_running),
        "2026-12-21T00:00:00.000Z",
    );
    running.progress = Some(0.42);
    running.downloaded_bytes = Some(22_132);
    running.total_bytes = Some(SAMPLE_SIZE);
    running.speed_bps = Some(1_234);
    running.eta_seconds = Some(7);
    running.started_at = Some("2026-12-21T00:00:01.000Z".to_owned());
    running.error_code = Some(ErrorCode::Network);
    running.error_message = Some("network_error".to_owned());
    running.finished_at = Some("2026-12-21T00:00:02.000Z".to_owned());
    running.retry_count = 2;
    let queued = sample_job(
        "22222222-2222-4222-8222-222222222222",
        VIDEO_B,
        DownloadStatus::Queued,
        Some(&dest_queued),
        "2026-12-21T00:00:03.000Z",
    );
    let mut paused = sample_job(
        "33333333-3333-4333-8333-333333333333",
        VIDEO_C,
        DownloadStatus::Paused,
        Some(&dest_running),
        "2026-12-21T00:00:04.000Z",
    );
    paused.progress = Some(0.1);
    paused.started_at = Some("2026-12-21T00:00:04.500Z".to_owned());
    let mut completed = sample_job(
        "44444444-4444-4444-8444-444444444444",
        VIDEO_D,
        DownloadStatus::Completed,
        Some(&dest_completed),
        "2026-12-21T00:00:05.000Z",
    );
    let completed_file = expected_final_path(&dest_completed, VIDEO_D);
    fs::write(&completed_file, b"completed media").expect("write completed file");
    completed.file_path = Some(completed_file.to_string_lossy().into_owned());
    completed.progress = Some(1.0);
    completed.finished_at = Some("2026-12-21T00:00:06.000Z".to_owned());
    let mut failed = sample_job(
        "55555555-5555-4555-8555-555555555555",
        "EEEEEEEEEEE",
        DownloadStatus::Failed,
        Some(&dest_running),
        "2026-12-21T00:00:07.000Z",
    );
    failed.error_code = Some(ErrorCode::VideoPrivate);
    failed.error_message = Some("video_private".to_owned());
    failed.finished_at = Some("2026-12-21T00:00:08.000Z".to_owned());
    let mut canceled = sample_job(
        "66666666-6666-4666-8666-666666666666",
        "FFFFFFFFFFF",
        DownloadStatus::Canceled,
        Some(&dest_running),
        "2026-12-21T00:00:09.000Z",
    );
    canceled.finished_at = Some("2026-12-21T00:00:10.000Z".to_owned());

    for job in [&running, &queued, &paused, &completed, &failed, &canceled] {
        repo.insert(job).await.expect("insert seeded job");
    }
    repo.save_output_plan(&output_plan_for(
        &running.id,
        &format!("Me at the zoo [{VIDEO_A}]"),
    ))
    .await
    .expect("save output plan");
    // Existing job-owned partial file is discovered and tracked during startup
    // reconciliation without being removed.
    let running_part = part_path_for(&expected_final_path(&dest_running, VIDEO_A));
    fs::write(&running_part, b"partial").expect("write running partial");
    pool.close().await;

    let events = TestEmitter::new();
    let state = AppState::initialize_with(paths.clone(), events.clone(), test_app_info())
        .await
        .expect("initialize app state");

    let reconciled = state
        .downloads()
        .get_job(&running.id)
        .await
        .expect("get running job");
    assert_eq!(reconciled.status, DownloadStatus::Paused);
    assert_eq!(reconciled.progress, Some(0.42));
    assert_eq!(reconciled.downloaded_bytes, Some(22_132));
    assert_eq!(reconciled.total_bytes, Some(SAMPLE_SIZE));
    assert_eq!(
        reconciled.started_at.as_deref(),
        Some("2026-12-21T00:00:01.000Z")
    );
    assert_eq!(reconciled.retry_count, 2);
    assert_eq!(reconciled.speed_bps, None);
    assert_eq!(reconciled.eta_seconds, None);
    assert_eq!(reconciled.error_code, None);
    assert_eq!(reconciled.error_message, None);
    assert_eq!(reconciled.finished_at, None);
    assert!(running_part.is_file(), "startup reconciliation keeps .part");
    assert!(!dest_running.join("final.mp4").exists());

    let repo = SqliteDownloadsRepository::new(state.pool().clone());
    let artifacts = repo
        .list_artifacts(&running.id)
        .await
        .expect("list artifacts");
    assert_eq!(artifacts.len(), 1);
    assert_eq!(
        artifacts[0].file_name,
        format!("Me at the zoo [{VIDEO_A}].mp4.part")
    );
    assert_eq!(artifacts[0].kind, ArtifactKind::Partial);
    assert_eq!(
        repo.get_output_plan(&running.id).await.expect("get plan"),
        Some(output_plan_for(
            &running.id,
            &format!("Me at the zoo [{VIDEO_A}]")
        ))
    );

    // Every other status is byte-for-byte untouched.
    assert_eq!(
        state.downloads().get_job(&queued.id).await.expect("queued"),
        queued
    );
    assert_eq!(
        state.downloads().get_job(&paused.id).await.expect("paused"),
        paused
    );
    assert_eq!(
        state
            .downloads()
            .get_job(&completed.id)
            .await
            .expect("completed"),
        completed
    );
    assert_eq!(
        state.downloads().get_job(&failed.id).await.expect("failed"),
        failed
    );
    assert_eq!(
        state
            .downloads()
            .get_job(&canceled.id)
            .await
            .expect("canceled"),
        canceled
    );

    // No state/progress events are emitted during startup reconciliation and
    // nothing starts automatically (no folder/file creation, queued stays
    // queued after more than a scheduler poll interval).
    assert!(events.events().is_empty());
    assert!(!dest_queued.exists());
    assert!(!paths.default_download_dir().exists());
    tokio::time::sleep(Duration::from_millis(250)).await;
    assert_eq!(
        state
            .downloads()
            .get_job(&queued.id)
            .await
            .expect("queued after wait")
            .status,
        DownloadStatus::Queued
    );
    assert!(events.events().is_empty());

    // Repeated reconciliation is idempotent and reports an empty result.
    let repeated = state
        .downloads()
        .reconcile_startup_state()
        .await
        .expect("repeat reconciliation");
    assert_eq!(repeated, StartupReconciliation::default());
    assert!(repeated.is_empty());
    assert_eq!(repeated.reconciled_jobs(), 0);
    assert_eq!(events.events(), Vec::<AppEvent>::new());

    // A newly seeded running row is reconciled with its ID reported in FIFO
    // order on the next call, while paused rows remain untouched.
    let mut late_running = sample_job(
        "77777777-7777-4777-8777-777777777777",
        "GGGGGGGGGGG",
        DownloadStatus::Running,
        Some(&dest_running),
        "2026-12-21T00:00:11.000Z",
    );
    late_running.started_at = Some("2026-12-21T00:00:12.000Z".to_owned());
    repo.insert(&late_running)
        .await
        .expect("insert late running");
    let second = state
        .downloads()
        .reconcile_startup_state()
        .await
        .expect("reconcile late running");
    assert_eq!(second.paused_job_ids, vec![late_running.id.clone()]);
    assert_eq!(second.reconciled_jobs(), 1);
    assert_eq!(
        state
            .downloads()
            .get_job(&late_running.id)
            .await
            .expect("late running")
            .status,
        DownloadStatus::Paused
    );
    assert!(events.events().is_empty());
    assert_eq!(
        state
            .downloads()
            .reconcile_startup_state()
            .await
            .expect("third reconciliation"),
        StartupReconciliation::default()
    );

    state.downloads().shutdown().await;
    state.pool().close().await;
}

#[tokio::test]
async fn shutdown_then_reinit_keeps_partial_paused_and_explicit_resume_completes_same_plan() {
    let temp = TempDir::new("shutdown-reinit");
    let paths = test_paths(temp.path());
    let (pool, settings) = open_db(&paths).await;
    let events1 = TestEmitter::new();
    let runner1 = ScenarioRunner::new();
    let manager1 = new_manager(&pool, &settings, &paths, events1.clone(), runner1.clone());
    let dest = temp.path().join("downloads-out");
    let pid_file = temp.path().join("shutdown.pid");
    runner1.set_cancel_with_pid(VIDEO_A, &pid_file);
    let job = create_job(&manager1, VIDEO_A, FormatPreset::P720, &dest).await;
    wait_for_status(
        &manager1,
        &job.id,
        DownloadStatus::Running,
        Duration::from_secs(5),
    )
    .await;
    let pid = wait_for_pid(&pid_file, Duration::from_secs(5)).await;
    let final_path = expected_final_path(&dest, VIDEO_A);
    let part = part_path_for(&final_path);
    let part_len = wait_for_nonempty_file(&part, Duration::from_secs(5)).await;
    tokio::time::sleep(Duration::from_millis(30)).await;

    manager1.shutdown().await;
    assert!(
        assert_pid_gone(pid).await,
        "shutdown engine process still alive"
    );
    let repo1 = SqliteDownloadsRepository::new(pool.clone());
    let paused = repo1.get(&job.id).await.expect("get").expect("row");
    assert_eq!(paused.status, DownloadStatus::Paused);
    assert!(part.is_file(), "shutdown pause keeps .part");
    assert_eq!(fs::metadata(&part).expect("part metadata").len(), part_len);
    assert!(!final_path.exists());
    let paused_event = events1
        .state_events()
        .into_iter()
        .find(|event| event.job.id == job.id && event.job.status == DownloadStatus::Paused)
        .expect("paused state event");
    assert_eq!(
        paused_event.reason.as_deref(),
        Some(REASON_INTERRUPTED_BY_SHUTDOWN)
    );
    let artifacts = repo1.list_artifacts(&job.id).await.expect("artifacts");
    assert_eq!(artifacts.len(), 1);
    assert_eq!(artifacts[0].kind, ArtifactKind::Partial);
    assert!(
        repo1
            .get_output_plan(&job.id)
            .await
            .expect("plan")
            .is_some()
    );
    let first_requests = runner1.requests_for_video(VIDEO_A);
    assert_eq!(first_requests.len(), 1);
    let first_args = &first_requests[0];
    assert!(first_args.iter().any(|arg| arg == "--continue"));
    let first_dest = arg_value(first_args, "-P").expect("first -P destination");
    let first_template = arg_value(first_args, "-o").expect("first -o template");

    drop(manager1);
    pool.close().await;
    drop(settings);

    // New service instance on the exact same DB/folder.
    let (pool2, settings2) = open_db(&paths).await;
    let events2 = TestEmitter::new();
    let runner2 = ScenarioRunner::new();
    runner2.set_success(VIDEO_A);
    let manager2 = new_manager(&pool2, &settings2, &paths, events2.clone(), runner2.clone());
    let reconciliation = manager2
        .reconcile_startup_state()
        .await
        .expect("reconcile after graceful shutdown");
    assert!(reconciliation.is_empty());
    let repo2 = SqliteDownloadsRepository::new(pool2.clone());
    let still_paused = repo2.get(&job.id).await.expect("get").expect("row");
    assert_eq!(still_paused.status, DownloadStatus::Paused);
    assert!(part.is_file());
    assert!(events2.events().is_empty());

    // No auto-start/auto-resume after re-initialization.
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        manager2.get_job(&job.id).await.expect("get").status,
        DownloadStatus::Paused
    );
    assert!(runner2.requests_for_video(VIDEO_A).is_empty());
    assert!(events2.events().is_empty());
    assert!(
        repo2
            .list_artifacts(&job.id)
            .await
            .expect("artifacts")
            .len()
            == 1
    );
    assert!(
        repo2
            .get_output_plan(&job.id)
            .await
            .expect("plan")
            .is_some()
    );

    // Explicit resume keeps the same destination/template and uses
    // `--continue`; the fake engine resumes the existing prefix and completes.
    let resumed = manager2.resume(&job.id).await.expect("resume");
    assert_eq!(resumed.status, DownloadStatus::Queued);
    let completed = wait_for_status(
        &manager2,
        &job.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    assert_eq!(
        completed.file_path.as_deref(),
        Some(final_path.to_string_lossy().as_ref())
    );
    assert_eq!(fs::read(&final_path).expect("final file"), sample_mp4());
    assert!(!part.exists(), "completed resume must not leave .part");
    assert!(
        repo2
            .list_artifacts(&job.id)
            .await
            .expect("artifacts after")
            .is_empty()
    );
    assert!(
        repo2
            .get_output_plan(&job.id)
            .await
            .expect("plan after")
            .is_none()
    );

    let second_requests = runner2.requests_for_video(VIDEO_A);
    assert_eq!(second_requests.len(), 1);
    let second_args = &second_requests[0];
    assert!(second_args.iter().any(|arg| arg == "--continue"));
    assert_eq!(
        arg_value(second_args, "-P").as_deref(),
        Some(first_dest.as_str())
    );
    assert_eq!(
        arg_value(second_args, "-o").as_deref(),
        Some(first_template.as_str())
    );
    let progress = events2.progress_events_for(&job.id);
    let first_progress = progress.first().expect("resume progress event");
    assert!(
        first_progress
            .downloaded_bytes
            .is_some_and(|bytes| bytes > part_len),
        "resumed fake engine should start beyond the reused partial: {first_progress:?} (part_len {part_len})"
    );

    manager2.shutdown().await;
    pool2.close().await;
}

#[tokio::test]
async fn corrupt_partial_resume_and_failed_resume_restart_safely_without_touching_unrelated_files()
{
    let temp = TempDir::new("corrupt-resume");
    let paths = test_paths(temp.path());
    let (pool, settings) = open_db(&paths).await;
    let events = TestEmitter::new();
    let runner = ScenarioRunner::new();
    let manager = new_manager(&pool, &settings, &paths, events.clone(), runner.clone());
    let dest = temp.path().join("downloads-out");
    fs::create_dir_all(&dest).expect("create dest");
    let unrelated_part = dest.join("Other video [ZZZZZZZZZZZ].mp4.part");
    let untracked_part = dest.join("Untracked [YYYYYYYYYYY].mp4.part");
    let user_notes = dest.join("user-notes.txt");
    let user_final = dest.join("My personal video.mp4");
    fs::write(&unrelated_part, b"unrelated partial").expect("write unrelated partial");
    fs::write(&untracked_part, b"untracked partial").expect("write untracked partial");
    fs::write(&user_notes, b"keep notes").expect("write notes");
    fs::write(&user_final, b"keep final").expect("write user final");

    // 1) Corrupt non-prefix partial: resume restarts from scratch.
    let (paused_a, part_a, _) =
        start_and_pause_with_partial(&manager, &runner, &temp, &dest, VIDEO_A).await;
    fs::write(&part_a, b"corrupt non-prefix partial bytes").expect("corrupt partial");
    runner.set_success(VIDEO_A);
    manager.resume(&paused_a.id).await.expect("resume corrupt");
    let completed_a = wait_for_status(
        &manager,
        &paused_a.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    let final_a = expected_final_path(&dest, VIDEO_A);
    assert_eq!(
        completed_a.file_path.as_deref(),
        Some(final_a.to_string_lossy().as_ref())
    );
    assert_eq!(fs::read(&final_a).expect("final a"), sample_mp4());
    assert!(!part_a.exists());
    let repo = SqliteDownloadsRepository::new(pool.clone());
    assert!(
        repo.list_artifacts(&paused_a.id)
            .await
            .expect("artifacts a")
            .is_empty()
    );
    assert!(
        repo.get_output_plan(&paused_a.id)
            .await
            .expect("plan a")
            .is_none()
    );

    // 2) Resume attempt failing (unsupported/corrupt partial handled as a safe
    // failure): owned partials are cleaned, unrelated files untouched, and a
    // manual retry starts clean from scratch.
    let (paused_b, part_b, _) =
        start_and_pause_with_partial(&manager, &runner, &temp, &dest, VIDEO_B).await;
    runner.set_failure(VIDEO_B, "network");
    manager.resume(&paused_b.id).await.expect("resume failing");
    let failed_b = wait_for_status(
        &manager,
        &paused_b.id,
        DownloadStatus::Failed,
        Duration::from_secs(15),
    )
    .await;
    assert_eq!(failed_b.error_code, Some(ErrorCode::Network));
    assert!(!part_b.exists(), "failed resume cleans job-owned partial");
    assert!(
        repo.list_artifacts(&paused_b.id)
            .await
            .expect("artifacts b")
            .is_empty()
    );
    assert!(
        repo.get_output_plan(&paused_b.id)
            .await
            .expect("plan b")
            .is_none()
    );
    runner.set_success(VIDEO_B);
    manager
        .retry(&paused_b.id)
        .await
        .expect("retry after failed resume");
    let completed_b = wait_for_status(
        &manager,
        &paused_b.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    assert_eq!(completed_b.retry_count, 1);
    let final_b = expected_final_path(&dest, VIDEO_B);
    assert_eq!(fs::read(&final_b).expect("final b"), sample_mp4());
    assert!(!part_b.exists());

    // 3) Zero-byte seeded partial is discarded safely before resume and the
    // job completes from scratch.
    let job_c_id = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
    let mut job_c = sample_job(
        job_c_id,
        VIDEO_C,
        DownloadStatus::Paused,
        Some(&dest),
        "2026-12-21T00:00:00.000Z",
    );
    job_c.started_at = Some("2026-12-21T00:00:01.000Z".to_owned());
    repo.insert(&job_c).await.expect("insert paused job c");
    let part_c = part_path_for(&expected_final_path(&dest, VIDEO_C));
    fs::write(&part_c, b"").expect("write zero-byte partial");
    repo.insert_artifact(
        job_c_id,
        &format!("Me at the zoo [{VIDEO_C}].mp4.part"),
        ArtifactKind::Partial,
        "2026-12-21T00:00:02.000Z",
    )
    .await
    .expect("track zero-byte partial");
    repo.save_output_plan(&output_plan_for(
        job_c_id,
        &format!("Me at the zoo [{VIDEO_C}]"),
    ))
    .await
    .expect("save plan c");
    runner.set_success(VIDEO_C);
    manager.resume(job_c_id).await.expect("resume zero partial");
    let completed_c = wait_for_status(
        &manager,
        job_c_id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    assert_eq!(
        completed_c.file_path.as_deref(),
        Some(
            expected_final_path(&dest, VIDEO_C)
                .to_string_lossy()
                .as_ref()
        )
    );
    assert_eq!(
        fs::read(expected_final_path(&dest, VIDEO_C)).expect("final c"),
        sample_mp4()
    );
    assert!(!part_c.exists());

    // Every unrelated/user/completed file remained untouched throughout.
    assert_eq!(
        fs::read(&unrelated_part).expect("unrelated part"),
        b"unrelated partial"
    );
    assert_eq!(
        fs::read(&untracked_part).expect("untracked part"),
        b"untracked partial"
    );
    assert_eq!(fs::read(&user_notes).expect("user notes"), b"keep notes");
    assert_eq!(fs::read(&user_final).expect("user final"), b"keep final");

    manager.shutdown().await;
    pool.close().await;
}

#[tokio::test]
async fn cancel_cleanup_removes_tracked_fragments_and_preserves_other_jobs_and_playlist_peers() {
    let temp = TempDir::new("cancel-cleanup");
    let paths = test_paths(temp.path());
    let (pool, settings) = open_db(&paths).await;
    let events = TestEmitter::new();
    let runner = ScenarioRunner::new();
    let manager = new_manager(&pool, &settings, &paths, events.clone(), runner.clone());
    let dest = temp.path().join("Playlist Folder [PLfetchlyTestSmall01]");
    fs::create_dir_all(&dest).expect("create playlist folder");
    let repo = SqliteDownloadsRepository::new(pool.clone());
    let playlists = SqlitePlaylistsRepository::new(pool.clone());
    playlists
        .insert(&PlaylistRecord {
            id: "PLfetchlyTestSmall01".to_owned(),
            title: "Playlist Folder".to_owned(),
            uploader: None,
            item_count: 2,
            source_url: None,
            created_at: "2026-12-21T00:00:00.000Z".to_owned(),
        })
        .await
        .expect("insert playlist");

    let job_a_id = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let job_b_id = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let mut job_a = sample_job(
        job_a_id,
        VIDEO_A,
        DownloadStatus::Paused,
        Some(&dest),
        "2026-12-21T00:00:01.000Z",
    );
    job_a.playlist_id = Some("PLfetchlyTestSmall01".to_owned());
    job_a.playlist_index = Some(1);
    job_a.started_at = Some("2026-12-21T00:00:01.500Z".to_owned());
    let mut job_b = sample_job(
        job_b_id,
        VIDEO_B,
        DownloadStatus::Paused,
        Some(&dest),
        "2026-12-21T00:00:02.000Z",
    );
    job_b.playlist_id = Some("PLfetchlyTestSmall01".to_owned());
    job_b.playlist_index = Some(2);
    job_b.started_at = Some("2026-12-21T00:00:02.500Z".to_owned());
    repo.insert(&job_a).await.expect("insert job a");
    repo.insert(&job_b).await.expect("insert job b");

    let a_names = [
        format!("001 - First [{VIDEO_A}].mp4.part"),
        format!("001 - First [{VIDEO_A}].f137.mp4.part"),
        format!("001 - First [{VIDEO_A}].f140.m4a.part"),
        format!("001 - First [{VIDEO_A}].mp4.part-Frag3"),
        format!("001 - First [{VIDEO_A}].mp4.ytdl"),
    ];
    let b_names = [
        format!("002 - Second [{VIDEO_B}].mp4.part"),
        format!("002 - Second [{VIDEO_B}].f137.mp4.part"),
    ];
    for name in &a_names {
        fs::write(dest.join(name), b"job a artifact").expect("write a artifact");
    }
    for name in &b_names {
        fs::write(dest.join(name), b"job b artifact").expect("write b artifact");
    }
    let completed_final = dest.join(format!("001 - First [{VIDEO_A}].mp4"));
    let untracked_other = dest.join(format!("003 - Third [{VIDEO_C}].mp4.part"));
    let notes = dest.join("user-notes.txt");
    fs::write(&completed_final, b"completed final media").expect("write completed final");
    fs::write(&untracked_other, b"other untracked partial").expect("write untracked");
    fs::write(&notes, b"notes").expect("write notes");

    let outside_target = temp.path().join("outside-target.mp4");
    fs::write(&outside_target, b"outside target").expect("write outside target");
    let symlink_name = format!("004 - Link [{VIDEO_A}].mp4.part");
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(&outside_target, dest.join(&symlink_name)).expect("create symlink artifact");
    }

    // Tracking persistence roundtrip + kinds + safe name validation.
    for name in &a_names {
        let kind = if name.contains(".f") || name.contains("Frag") {
            ArtifactKind::Fragment
        } else if name.ends_with(".ytdl") {
            ArtifactKind::Metadata
        } else {
            ArtifactKind::Partial
        };
        assert!(
            repo.insert_artifact(job_a_id, name, kind, "2026-12-21T00:00:03.000Z")
                .await
                .expect("track a artifact")
        );
        // Re-insert is idempotent.
        assert!(
            !repo
                .insert_artifact(job_a_id, name, kind, "2026-12-21T00:00:03.000Z")
                .await
                .expect("re-track a artifact")
        );
    }
    for name in &b_names {
        repo.insert_artifact(
            job_b_id,
            name,
            ArtifactKind::Partial,
            "2026-12-21T00:00:03.000Z",
        )
        .await
        .expect("track b artifact");
    }
    #[cfg(unix)]
    {
        repo.insert_artifact(
            job_a_id,
            &symlink_name,
            ArtifactKind::Partial,
            "2026-12-21T00:00:03.000Z",
        )
        .await
        .expect("track symlink name");
    }
    let tracked_a = repo.list_artifacts(job_a_id).await.expect("list a");
    assert_eq!(tracked_a.len(), a_names.len() + usize::from(cfg!(unix)));
    assert_eq!(
        repo.list_artifacts(job_b_id).await.expect("list b").len(),
        b_names.len()
    );
    let invalid = repo
        .insert_artifact(
            job_a_id,
            "../outside.part",
            ArtifactKind::Partial,
            "2026-12-21T00:00:03.000Z",
        )
        .await
        .expect_err("path traversal artifact name must be rejected");
    assert!(matches!(
        invalid,
        fetchly_lib::database::DatabaseError::InvalidValue {
            field: "file_name",
            ..
        }
    ));
    assert!(
        repo.insert_artifact(
            job_a_id,
            "nested/inside.part",
            ArtifactKind::Partial,
            "2026-12-21T00:00:03.000Z"
        )
        .await
        .is_err()
    );
    repo.save_output_plan(&DownloadOutputPlanRecord {
        job_id: job_a_id.to_owned(),
        output_template: "001 - %(title)s [%(id)s].%(ext)s".to_owned(),
        predicted_stem: format!("001 - First [{VIDEO_A}]"),
        conflict_number: 1,
        updated_at: "2026-12-21T00:00:04.000Z".to_owned(),
    })
    .await
    .expect("save plan a");
    repo.save_output_plan(&DownloadOutputPlanRecord {
        job_id: job_b_id.to_owned(),
        output_template: "002 - %(title)s [%(id)s].%(ext)s".to_owned(),
        predicted_stem: format!("002 - Second [{VIDEO_B}]"),
        conflict_number: 1,
        updated_at: "2026-12-21T00:00:04.000Z".to_owned(),
    })
    .await
    .expect("save plan b");

    // Cancel job A only: all tracked/discovered A artifacts go, B artifacts and
    // rows, completed final, untracked other partial, notes, and symlink target
    // all remain.
    let canceled_a = manager.cancel(job_a_id).await.expect("cancel job a");
    assert_eq!(canceled_a.status, DownloadStatus::Canceled);
    for name in &a_names {
        assert!(
            !dest.join(name).exists(),
            "job A artifact should be removed: {name}"
        );
    }
    for name in &b_names {
        assert!(
            dest.join(name).is_file(),
            "job B artifact must be preserved: {name}"
        );
    }
    assert!(completed_final.is_file(), "completed final file preserved");
    assert_eq!(
        fs::read(&completed_final).expect("completed final"),
        b"completed final media"
    );
    assert!(untracked_other.is_file(), "unrelated .part preserved");
    assert!(notes.is_file());
    #[cfg(unix)]
    {
        assert!(
            fs::symlink_metadata(dest.join(&symlink_name)).is_ok(),
            "symlink artifact itself must not be deleted"
        );
        assert_eq!(
            fs::read(&outside_target).expect("outside target"),
            b"outside target"
        );
    }
    assert!(
        repo.list_artifacts(job_a_id)
            .await
            .expect("a artifacts gone")
            .is_empty()
    );
    assert!(
        repo.get_output_plan(job_a_id)
            .await
            .expect("a plan")
            .is_none()
    );
    assert_eq!(
        repo.get_output_plan(job_b_id).await.expect("b plan"),
        Some(DownloadOutputPlanRecord {
            job_id: job_b_id.to_owned(),
            output_template: "002 - %(title)s [%(id)s].%(ext)s".to_owned(),
            predicted_stem: format!("002 - Second [{VIDEO_B}]"),
            conflict_number: 1,
            updated_at: "2026-12-21T00:00:04.000Z".to_owned(),
        })
    );
    assert_eq!(
        repo.list_artifacts(job_b_id)
            .await
            .expect("b artifacts")
            .len(),
        b_names.len()
    );
    assert_eq!(
        manager.get_job(job_b_id).await.expect("job b").status,
        DownloadStatus::Paused
    );
    // Idempotent cancel keeps everything as-is.
    let canceled_again = manager.cancel(job_a_id).await.expect("idempotent cancel");
    assert_eq!(canceled_again.status, DownloadStatus::Canceled);
    for name in &b_names {
        assert!(dest.join(name).is_file());
    }
    assert!(completed_final.is_file());

    manager.shutdown().await;
    pool.close().await;
}

#[cfg(unix)]
#[tokio::test]
async fn hard_crash_running_job_reconciles_paused_and_explicit_resume_uses_continue() {
    let temp = TempDir::new("hard-crash");
    let paths = test_paths(temp.path());
    let (pool, settings) = open_db(&paths).await;
    let events1 = TestEmitter::new();
    let runner1 = ScenarioRunner::new();
    let stalling: Arc<dyn StreamingProcessRunner> = Arc::new(StallingRunner {
        inner: runner1.clone(),
    });
    let manager1 = new_manager(&pool, &settings, &paths, events1.clone(), stalling);
    let dest = temp.path().join("downloads-out");
    let pid_file = temp.path().join("crash.pid");
    runner1.set_cancel_with_pid(VIDEO_A, &pid_file);
    let job = create_job(&manager1, VIDEO_A, FormatPreset::P720, &dest).await;
    wait_for_status(
        &manager1,
        &job.id,
        DownloadStatus::Running,
        Duration::from_secs(5),
    )
    .await;
    let pid = wait_for_pid(&pid_file, Duration::from_secs(5)).await;
    let final_path = expected_final_path(&dest, VIDEO_A);
    let part = part_path_for(&final_path);
    let part_len = wait_for_nonempty_file(&part, Duration::from_secs(5)).await;
    tokio::time::sleep(Duration::from_millis(30)).await;

    // Simulate a hard crash: kill the engine process directly and leave the
    // stalled old manager task unable to persist any final state, so the DB
    // row remains `running`.
    // SAFETY: SIGKILL is sent to the test-owned fake-engine child PID read from
    // the PID file; no other process is targeted.
    let killed = unsafe { libc::kill(pid as i32, libc::SIGKILL) };
    assert_eq!(killed, 0, "kill fake engine child");
    assert!(assert_pid_gone(pid).await, "killed engine pid still alive");
    tokio::time::sleep(Duration::from_millis(50)).await;
    let repo1 = SqliteDownloadsRepository::new(pool.clone());
    assert_eq!(
        repo1
            .get(&job.id)
            .await
            .expect("get job")
            .expect("row")
            .status,
        DownloadStatus::Running,
        "stalled old manager must not finalize the crashed job"
    );
    let first_requests = runner1.requests_for_video(VIDEO_A);
    assert_eq!(first_requests.len(), 1);
    let first_args = &first_requests[0];
    assert!(first_args.iter().any(|arg| arg == "--continue"));
    let first_dest = arg_value(first_args, "-P").expect("first -P destination");
    let first_template = arg_value(first_args, "-o").expect("first -o template");

    // Reinitialize a new manager/service on the same DB and folder. The old
    // manager/pool is intentionally abandoned (no shutdown) to keep modeling a
    // hard crash; the stalled task never touches storage again.
    let events2 = TestEmitter::new();
    let runner2 = ScenarioRunner::new();
    runner2.set_success(VIDEO_A);
    let manager2 = new_manager(&pool, &settings, &paths, events2.clone(), runner2.clone());
    let reconciliation = manager2
        .reconcile_startup_state()
        .await
        .expect("reconcile startup state");
    assert_eq!(reconciliation.paused_job_ids, vec![job.id.clone()]);
    assert_eq!(
        repo1
            .get(&job.id)
            .await
            .expect("get job")
            .expect("row")
            .status,
        DownloadStatus::Paused
    );
    assert!(part.is_file(), "crashed job keeps its partial file");
    assert!(
        events2.events().is_empty(),
        "reconciliation emits no events"
    );
    assert!(runner2.requests_for_video(VIDEO_A).is_empty());
    let artifacts = repo1.list_artifacts(&job.id).await.expect("artifacts");
    assert_eq!(artifacts.len(), 1);
    assert_eq!(artifacts[0].kind, ArtifactKind::Partial);
    assert!(
        repo1
            .get_output_plan(&job.id)
            .await
            .expect("plan")
            .is_some()
    );

    // No auto-start/auto-resume: the job stays paused and no process spawns.
    tokio::time::sleep(Duration::from_millis(250)).await;
    assert_eq!(
        manager2.get_job(&job.id).await.expect("get").status,
        DownloadStatus::Paused
    );
    assert!(runner2.requests_for_video(VIDEO_A).is_empty());
    assert!(events2.events().is_empty());

    // Explicit resume reuses the same destination/template with `--continue`,
    // resumes the partial prefix (first raw progress event is beyond the
    // reused bytes), and verifies the completed final file without a `.part`.
    let resumed = manager2.resume(&job.id).await.expect("resume");
    assert_eq!(resumed.status, DownloadStatus::Queued);
    let completed = wait_for_status(
        &manager2,
        &job.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    assert_eq!(
        completed.file_path.as_deref(),
        Some(final_path.to_string_lossy().as_ref())
    );
    assert_eq!(fs::read(&final_path).expect("final file"), sample_mp4());
    assert!(!part.exists(), "completed resume must not leave .part");
    assert!(
        repo1
            .list_artifacts(&job.id)
            .await
            .expect("artifacts after")
            .is_empty()
    );
    assert!(
        repo1
            .get_output_plan(&job.id)
            .await
            .expect("plan after")
            .is_none()
    );

    let second_requests = runner2.requests_for_video(VIDEO_A);
    assert_eq!(second_requests.len(), 1);
    let second_args = &second_requests[0];
    assert!(second_args.iter().any(|arg| arg == "--continue"));
    assert_eq!(
        arg_value(second_args, "-P").as_deref(),
        Some(first_dest.as_str())
    );
    assert_eq!(
        arg_value(second_args, "-o").as_deref(),
        Some(first_template.as_str())
    );
    let progress = events2.progress_events_for(&job.id);
    let first_progress = progress.first().expect("resume progress event");
    assert!(
        first_progress
            .downloaded_bytes
            .is_some_and(|bytes| bytes > part_len),
        "resumed fake engine should start beyond the reused partial: {first_progress:?} (part_len {part_len})"
    );
    let state_events = events2.state_events();
    assert!(
        state_events
            .iter()
            .any(|event| event.job.id == job.id && event.job.status == DownloadStatus::Completed)
    );

    // The first job's request record remains captured for sanity.
    assert_eq!(runner1.requests_for_video(VIDEO_A).len(), 1);
    drop(manager2);
    pool.close().await;
}
