//! Offline integration tests for T-305 download IPC command helpers using
//! temporary SQLite databases/folders and the workspace `fetchly-fake-engine`
//! binary. No test touches the network or invokes real `yt-dlp`/`FFmpeg`.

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
    cancel_download, create_single_download_job, list_downloads, pause_download,
    resolve_single_video_id, resume_download, retry_download, validate_job_id,
};
use fetchly_lib::app::events::{AppEvent, EventEmitter, EventError, NoopEventEmitter};
use fetchly_lib::app::paths::AppPaths;
use fetchly_lib::database::initialize_app_database;
use fetchly_lib::repositories::SqliteSettingsRepository;
use fetchly_lib::services::SettingsService;
use fetchly_lib::services::download_manager::{
    DownloadManager, REASON_CANCELED_BY_USER, REASON_PAUSED_BY_USER,
};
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
const SAMPLE_SIZE: u64 = 52_696;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("fetchly-t305-{label}-{}", Uuid::new_v4()));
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

/// Test-only process runner selecting a fake-engine scenario/error/pid-file
/// environment per video ID while delegating actual spawning/streaming to the
/// production runner.
struct ScenarioRunner {
    behaviors: Mutex<HashMap<String, ScenarioBehavior>>,
}

impl ScenarioRunner {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            behaviors: Mutex::new(HashMap::new()),
        })
    }

    fn set_success(&self, video_id: &str) {
        self.behaviors
            .lock()
            .expect("behaviors lock")
            .insert(video_id.to_owned(), ScenarioBehavior::default());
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
    settings: SettingsService<SqliteSettingsRepository>,
    events: Arc<TestEmitter>,
    runner: Arc<ScenarioRunner>,
    manager: DownloadManager,
}

impl Harness {
    fn out_dir(&self) -> PathBuf {
        self.temp.path().join("downloads-out")
    }
}

async fn setup(label: &str) -> Harness {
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
    let manager = DownloadManager::new(
        pool.clone(),
        settings.clone(),
        paths.clone(),
        events.clone(),
    )
    .with_yt_dlp_binary(fake_engine_binary())
    .with_ffmpeg_path(fake_engine_binary())
    .with_runner(runner.clone());
    let h = Harness {
        temp,
        pool,
        settings,
        events,
        runner,
        manager,
    };
    h.settings
        .update(&SettingsPatch {
            download_dir: Some(Some(h.out_dir().to_string_lossy().into_owned())),
            concurrency: Some(1),
            ..SettingsPatch::default()
        })
        .await
        .expect("configure test download root");
    h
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

fn statuses_for(events: &[DownloadStateEvent]) -> Vec<DownloadStatus> {
    events.iter().map(|event| event.job.status).collect()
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
fn pid_alive_for_test(pid: u32) -> bool {
    // SAFETY: signal 0 performs only an existence/permission check and does not
    // deliver a signal.
    let result = unsafe { libc::kill(pid as i32, 0) };
    result == 0 || std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
}

#[cfg(windows)]
fn pid_alive_for_test(pid: u32) -> bool {
    let filter = format!("PID eq {pid}");
    Command::new("tasklist")
        .args(["/FI", &filter, "/NH"])
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).contains(&pid.to_string()))
        .unwrap_or(false)
}

#[cfg(not(any(unix, windows)))]
fn pid_alive_for_test(_pid: u32) -> bool {
    false
}

async fn assert_pid_gone(pid: u32) -> bool {
    for _ in 0..200 {
        if !pid_alive_for_test(pid) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    false
}

#[tokio::test]
async fn start_list_and_events_flow_through_command_helpers_with_fake_engine() {
    let h = setup("start-list").await;
    h.runner.set_success(VIDEO_A);
    h.runner.set_success(VIDEO_B);
    let out_dir = h.out_dir();

    let job_a = create_single_download_job(&h.manager, VIDEO_A, "720p")
        .await
        .expect("start from bare video ID");
    assert!(Uuid::parse_str(&job_a.id).is_ok());
    assert_eq!(job_a.video_id, VIDEO_A);
    assert_eq!(job_a.preset, FormatPreset::P720);
    assert_eq!(job_a.status, DownloadStatus::Queued);
    assert_eq!(job_a.playlist_id, None);
    assert_eq!(job_a.playlist_index, None);
    assert_eq!(
        job_a.dest_dir.as_deref(),
        Some(out_dir.to_string_lossy().as_ref())
    );
    assert_eq!(job_a.retry_count, 0);

    let completed_a = wait_for_status(
        &h.manager,
        &job_a.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    let final_a = expected_final_path(&out_dir, VIDEO_A);
    assert_eq!(
        completed_a.file_path.as_deref(),
        Some(final_a.to_string_lossy().as_ref())
    );
    assert_eq!(completed_a.progress, Some(1.0));
    assert_eq!(completed_a.error_code, None);
    assert_eq!(fs::metadata(&final_a).unwrap().len(), SAMPLE_SIZE);
    assert_eq!(fs::read(&final_a).unwrap(), sample_mp4());

    // Supported URL (with playlist/tracking context ignored for a single video)
    // and audio-only preset.
    let job_b = create_single_download_job(
        &h.manager,
        "https://www.youtube.com/watch?v=BBBBBBBBBBB&list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz&si=tracking",
        "audioM4a",
    )
    .await
    .expect("start from watch URL");
    assert_eq!(job_b.video_id, VIDEO_B);
    assert_eq!(job_b.preset, FormatPreset::AudioM4a);
    assert_eq!(job_b.playlist_id, None);
    wait_for_status(
        &h.manager,
        &job_b.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    assert!(expected_final_path(&out_dir, VIDEO_B).is_file());

    // Initial snapshots for opening Downloads contain the persisted jobs in
    // FIFO creation order.
    let listed = list_downloads(&h.manager).await.expect("list downloads");
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].id, job_a.id);
    assert_eq!(listed[1].id, job_b.id);
    assert_eq!(listed[0].status, DownloadStatus::Completed);
    assert_eq!(listed[1].status, DownloadStatus::Completed);
    assert!(listed[0].file_path.is_some());
    assert!(listed[1].file_path.is_some());

    // State and progress events are emitted with shared wire payload shapes.
    let states_a = h.events.state_events_for(&job_a.id);
    assert_eq!(
        statuses_for(&states_a),
        vec![
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Completed
        ]
    );
    let progress_a = h.events.progress_events_for(&job_a.id);
    assert!(!progress_a.is_empty());
    assert_eq!(progress_a.last().unwrap().progress, Some(1.0));
    assert_eq!(
        progress_a.last().unwrap().downloaded_bytes,
        Some(SAMPLE_SIZE)
    );

    let serialized_state = serde_json::to_value(&states_a[0]).unwrap();
    assert_eq!(serialized_state["job"]["id"], job_a.id);
    assert_eq!(serialized_state["job"]["videoId"], VIDEO_A);
    assert_eq!(serialized_state["job"]["preset"], "720p");
    let serialized_progress = serde_json::to_value(&progress_a[0]).unwrap();
    assert_eq!(serialized_progress["jobId"], job_a.id);

    let all_events = h.events.events();
    for event in &all_events {
        match event {
            AppEvent::DownloadProgress(_) => assert_eq!(event.name(), EVENT_DOWNLOAD_PROGRESS),
            AppEvent::DownloadState(_) => assert_eq!(event.name(), EVENT_DOWNLOAD_STATE),
            AppEvent::PlaylistSummary(_) => {}
            AppEvent::YouTubeAuth(_) => {}
        }
    }
    let serialized_events = serde_json::to_string(&(
        h.events.state_events_for(&job_a.id),
        h.events.state_events_for(&job_b.id),
        h.events.progress_events_for(&job_a.id),
        h.events.progress_events_for(&job_b.id),
    ))
    .unwrap();
    assert!(!serialized_events.contains("ERROR:"));
    assert!(!serialized_events.contains("fetchly-fake-engine"));

    h.finish().await;
}

#[tokio::test]
async fn invalid_start_inputs_and_job_ids_are_rejected_before_side_effects() {
    let h = setup("validation").await;
    let out_dir = h.out_dir();

    for (input, preset, expected_code, expected_details) in [
        (
            "https://www.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz",
            "720p",
            ErrorCode::InvalidUrl,
            Some("url: URL does not reference a video"),
        ),
        (
            "https://www.youtube.com/live/AAAAAAAAAAA",
            "720p",
            ErrorCode::LiveUnsupported,
            Some("url: live streams cannot be downloaded in v1"),
        ),
        (
            "https://youtube.com.evil.com/watch?v=AAAAAAAAAAA&secret=raw",
            "720p",
            ErrorCode::InvalidUrl,
            Some("url: URL host is not a supported YouTube domain"),
        ),
        (
            "not a valid video id",
            "720p",
            ErrorCode::InvalidUrl,
            Some("url: URL must not contain whitespace or control characters"),
        ),
        (
            "AAAAAAAAAAA",
            "4k",
            ErrorCode::InvalidInput,
            Some("preset: unknown quality preset"),
        ),
        (
            "AAAAAAAAAAA",
            "audio_m4a",
            ErrorCode::InvalidInput,
            Some("preset: unknown quality preset"),
        ),
    ] {
        let error = create_single_download_job(&h.manager, input, preset)
            .await
            .expect_err("invalid start input must be rejected");
        assert_eq!(error.code, expected_code, "input: {input}");
        assert_eq!(error.details.as_deref(), expected_details);
        let serialized = serde_json::to_string(&error).unwrap();
        assert!(!serialized.contains("secret"));
        assert!(!serialized.contains("evil.com"));
        assert!(!serialized.contains("not a valid"));
    }

    let missing = "99999999-9999-4999-8999-999999999999";
    for error in [
        pause_download(&h.manager, "").await.unwrap_err(),
        resume_download(&h.manager, "not-a-uuid").await.unwrap_err(),
        cancel_download(&h.manager, "secret\njob")
            .await
            .unwrap_err(),
        retry_download(&h.manager, "11111111111141118111111111111111")
            .await
            .unwrap_err(),
    ] {
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some("job_id: invalid download job ID")
        );
        assert!(!serde_json::to_string(&error).unwrap().contains("secret"));
    }
    for error in [
        pause_download(&h.manager, missing).await.unwrap_err(),
        resume_download(&h.manager, missing).await.unwrap_err(),
        cancel_download(&h.manager, missing).await.unwrap_err(),
        retry_download(&h.manager, missing).await.unwrap_err(),
    ] {
        assert_eq!(error.code, ErrorCode::NotFound);
        assert_eq!(error.details, None);
    }

    // Input validation helpers agree with the command helpers.
    assert_eq!(resolve_single_video_id("AAAAAAAAAAA").unwrap(), VIDEO_A);
    assert_eq!(
        validate_job_id("99999999-9999-4999-8999-999999999999"),
        Ok(())
    );

    assert!(list_downloads(&h.manager).await.unwrap().is_empty());
    assert!(h.events.events().is_empty());
    assert!(
        !out_dir.exists(),
        "no destination folder or job was created"
    );

    h.finish().await;
}

#[tokio::test]
async fn pause_resume_cancel_retry_and_invalid_transitions_work_through_helpers() {
    let h = setup("lifecycle").await;
    let out_dir = h.out_dir();

    // Pause a running job (fake-engine cancel scenario keeps a `.part` file),
    // then resume to completion.
    let pause_pid_file = h.temp.path().join("pause.pid");
    h.runner.set_cancel_with_pid(VIDEO_A, &pause_pid_file);
    let job_a = create_single_download_job(&h.manager, VIDEO_A, "720p")
        .await
        .expect("start pause job");
    wait_for_status(
        &h.manager,
        &job_a.id,
        DownloadStatus::Running,
        Duration::from_secs(5),
    )
    .await;
    let pause_pid = wait_for_pid(&pause_pid_file, Duration::from_secs(5)).await;
    let final_a = expected_final_path(&out_dir, VIDEO_A);
    let part_a = part_path_for(&final_a);
    wait_for_path(&part_a, Duration::from_secs(5)).await;

    let paused = pause_download(&h.manager, &job_a.id)
        .await
        .expect("pause command helper");
    assert_eq!(paused.status, DownloadStatus::Paused);
    assert!(assert_pid_gone(pause_pid).await);
    assert!(part_a.is_file(), "pause must keep .part files");
    assert!(!final_a.exists());
    let paused_event = h
        .events
        .state_events_for(&job_a.id)
        .into_iter()
        .find(|event| event.job.status == DownloadStatus::Paused)
        .expect("paused state event");
    assert_eq!(paused_event.reason.as_deref(), Some(REASON_PAUSED_BY_USER));

    h.runner.set_success(VIDEO_A);
    let resumed = resume_download(&h.manager, &job_a.id)
        .await
        .expect("resume command helper");
    assert_eq!(resumed.status, DownloadStatus::Queued);
    let completed_a = wait_for_status(
        &h.manager,
        &job_a.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    assert_eq!(
        completed_a.file_path.as_deref(),
        Some(final_a.to_string_lossy().as_ref())
    );
    assert_eq!(fs::read(&final_a).unwrap(), sample_mp4());
    assert!(!part_a.exists());

    // Completed jobs reject every control action with safe details.
    for (error, action) in [
        (
            pause_download(&h.manager, &job_a.id).await.unwrap_err(),
            "pause",
        ),
        (
            resume_download(&h.manager, &job_a.id).await.unwrap_err(),
            "resume",
        ),
        (
            cancel_download(&h.manager, &job_a.id).await.unwrap_err(),
            "cancel",
        ),
        (
            retry_download(&h.manager, &job_a.id).await.unwrap_err(),
            "retry",
        ),
    ] {
        assert_eq!(error.code, ErrorCode::InvalidStateTransition);
        assert_eq!(
            error.details,
            Some(format!(
                "state: download action `{action}` is not allowed from status `Completed`"
            ))
        );
    }

    // Starting the same video again is a safe duplicate error while the file
    // exists.
    let duplicate = create_single_download_job(&h.manager, VIDEO_A, "best")
        .await
        .expect_err("completed video with existing file is a duplicate");
    assert_eq!(duplicate.code, ErrorCode::DuplicateDownload);
    assert_eq!(
        duplicate.details.as_deref(),
        Some("video: already in library")
    );
    assert!(final_a.is_file());

    // Failed job -> retry -> success.
    h.runner.set_failure(VIDEO_B, "private");
    let job_b = create_single_download_job(&h.manager, VIDEO_B, "480p")
        .await
        .expect("start failing job");
    let failed_b = wait_for_status(
        &h.manager,
        &job_b.id,
        DownloadStatus::Failed,
        Duration::from_secs(10),
    )
    .await;
    assert_eq!(failed_b.error_code, Some(ErrorCode::VideoPrivate));
    assert_eq!(failed_b.error_message.as_deref(), Some("video_private"));

    h.runner.set_success(VIDEO_B);
    let retried_b = retry_download(&h.manager, &job_b.id)
        .await
        .expect("retry failed job");
    assert_eq!(retried_b.status, DownloadStatus::Queued);
    assert_eq!(retried_b.retry_count, 1);
    assert_eq!(retried_b.error_code, None);
    wait_for_status(
        &h.manager,
        &job_b.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    assert!(expected_final_path(&out_dir, VIDEO_B).is_file());

    // Canceled job -> cancel removes job-owned partials and can be retried.
    let cancel_pid_file = h.temp.path().join("cancel.pid");
    h.runner.set_cancel_with_pid(VIDEO_C, &cancel_pid_file);
    let job_c = create_single_download_job(&h.manager, VIDEO_C, "360p")
        .await
        .expect("start cancel job");
    wait_for_status(
        &h.manager,
        &job_c.id,
        DownloadStatus::Running,
        Duration::from_secs(5),
    )
    .await;
    let cancel_pid = wait_for_pid(&cancel_pid_file, Duration::from_secs(5)).await;
    let final_c = expected_final_path(&out_dir, VIDEO_C);
    let part_c = part_path_for(&final_c);
    wait_for_path(&part_c, Duration::from_secs(5)).await;

    let canceled = cancel_download(&h.manager, &job_c.id)
        .await
        .expect("cancel command helper");
    assert_eq!(canceled.status, DownloadStatus::Canceled);
    assert!(assert_pid_gone(cancel_pid).await);
    assert!(!part_c.exists());
    assert!(!final_c.exists());
    let canceled_event = h
        .events
        .state_events_for(&job_c.id)
        .into_iter()
        .find(|event| event.job.status == DownloadStatus::Canceled)
        .expect("canceled state event");
    assert_eq!(
        canceled_event.reason.as_deref(),
        Some(REASON_CANCELED_BY_USER)
    );

    h.runner.set_success(VIDEO_C);
    let retried_c = retry_download(&h.manager, &job_c.id)
        .await
        .expect("retry canceled job");
    assert_eq!(retried_c.status, DownloadStatus::Queued);
    assert_eq!(retried_c.retry_count, 1);
    let completed_c = wait_for_status(
        &h.manager,
        &job_c.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    assert_eq!(completed_c.retry_count, 1);
    assert!(final_c.is_file());

    let listed = list_downloads(&h.manager).await.unwrap();
    let listed_ids: Vec<&str> = listed.iter().map(|job| job.id.as_str()).collect();
    assert_eq!(
        listed_ids,
        vec![job_a.id.as_str(), job_b.id.as_str(), job_c.id.as_str()]
    );
    assert!(
        listed
            .iter()
            .all(|job| job.status == DownloadStatus::Completed)
    );

    h.finish().await;
}

#[tokio::test]
async fn app_state_settings_fake_engine_flow_completes_through_command_helpers() {
    let temp = TempDir::new("app-state");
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
    let state = AppState::initialize_with(paths, Arc::new(NoopEventEmitter), info)
        .await
        .expect("initialize app state");
    let out_dir = temp.path().join("app-state-out");
    let fake_engine = fake_engine_binary().to_string_lossy().into_owned();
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
        "https://youtu.be/jNQXAC9IVRw?si=tracking",
        "best",
    )
    .await
    .expect("start download through AppState downloads manager");
    assert_eq!(job.video_id, "jNQXAC9IVRw");
    assert_eq!(job.preset, FormatPreset::Best);
    let completed = wait_for_status(
        state.downloads(),
        &job.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    let final_path = expected_final_path(&out_dir, "jNQXAC9IVRw");
    assert_eq!(
        completed.file_path.as_deref(),
        Some(final_path.to_string_lossy().as_ref())
    );
    assert!(final_path.is_file());
    assert_eq!(list_downloads(state.downloads()).await.unwrap().len(), 1);

    state.downloads().shutdown().await;
    state.pool().close().await;
}
