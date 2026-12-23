//! T-702 offline end-to-end flow tests across core services and command
//! helpers using temporary SQLite databases/folders, the workspace
//! `fetchly-fake-engine`, and injected playlist metadata. No test touches the
//! network or invokes the real `yt-dlp`/`FFmpeg`.
//!
//! Coverage:
//! - Single download → library indexing → `library_list` search → local
//!   `fetchly-media://` GET/HEAD/Range streaming → library delete (file +
//!   record) and 404 afterwards.
//! - Full playlist with one unavailable entry and one failing item →
//!   partial-failure summary → bulk `retry_failed_playlist` recovers only the
//!   failed item → final files/indexed library rows and complete summary.
//! - Pause/resume (`.part` kept, same file continued) and cancel/retry
//!   (process killed, job-owned partials removed, unrelated files preserved)
//!   through the T-305 download command helpers.
//! - Settings update validation + persistence across `AppState` restart,
//!   engine status probing, notification toggle behavior, and download-root
//!   changes driving where completed files land.
//! - Missing `yt-dlp`/`FFmpeg` safe error paths (no raw paths, no files), with
//!   audio-only downloads succeeding without FFmpeg.

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use fetchly_lib::adapters::playlist_metadata::PlaylistMetadataError;
use fetchly_lib::adapters::process_runner::{
    ProcessError, ProcessObserver, ProcessOutput, ProcessRequest, ProcessRunner,
    StreamingProcessRunner, TokioProcessRunner,
};
use fetchly_lib::app::commands::downloads::{
    cancel_download, create_single_download_job, pause_download, resume_download, retry_download,
    start_single_download,
};
use fetchly_lib::app::commands::library::{delete_library_item, list_library};
use fetchly_lib::app::commands::system::{
    apply_settings_patch, decide_notification, read_engine_status, read_settings,
    refresh_engine_status,
};
use fetchly_lib::app::events::{AppEvent, EventEmitter, EventError};
use fetchly_lib::app::paths::AppPaths;
use fetchly_lib::app::state::AppState;
use fetchly_lib::database::initialize_app_database;
use fetchly_lib::media_protocol::{MediaUrlPlatform, handle_media_request, media_item_url_for};
use fetchly_lib::repositories::{
    DownloadsRepository, LibraryRepository, SqliteDownloadsRepository, SqliteLibraryRepository,
    SqliteSettingsRepository,
};
use fetchly_lib::services::download_manager::{
    DownloadManager, REASON_CANCELED_BY_USER, REASON_PAUSED_BY_USER,
};
use fetchly_lib::services::playlist_download::{
    PlaylistDownloadService, PlaylistMetadataProvider, PlaylistSummaryTracker,
};
use fetchly_lib::services::{
    JobEventObserver, NotificationEvent, NotificationJobStatus, SettingsService,
};
use fetchly_shared::{
    AppInfo, AppSettings, DownloadJob, DownloadStateEvent, DownloadStatus, EngineState, ErrorCode,
    FormatPreset, Language, LibraryItemStatus, PlaylistEntry, PlaylistInfo, PlaylistSummary,
    SettingsPatch, Theme,
};
use sqlx::SqlitePool;
use tauri::http::header::RANGE;
use tauri::http::{Method, Request, StatusCode};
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
        let path = std::env::temp_dir().join(format!("fetchly-t702-{label}-{}", Uuid::new_v4()));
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

fn app_info() -> AppInfo {
    AppInfo {
        name: "Fetchly".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        identifier: "com.samirammar.fetchly".to_owned(),
    }
}

fn paths_for(temp: &TempDir) -> AppPaths {
    AppPaths::from_base_dirs(
        temp.path().join("app-data"),
        temp.path().join("logs"),
        temp.path().join("downloads"),
    )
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
/// per video ID while delegating actual spawning and process-tree termination
/// to the production runner.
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

    fn prepare(&self, request: ProcessRequest) -> (ProcessRequest, Vec<(OsString, OsString)>) {
        let behavior = video_id_from_request(&request)
            .and_then(|id| {
                self.behaviors
                    .lock()
                    .expect("behaviors lock")
                    .get(&id)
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

    fn summaries_for(&self, playlist_id: &str) -> Vec<PlaylistSummary> {
        self.events()
            .into_iter()
            .filter_map(|event| match event {
                AppEvent::PlaylistSummary(payload)
                    if payload.summary.playlist_id == playlist_id =>
                {
                    Some(payload.summary)
                }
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

async fn initialized_state(temp: &TempDir) -> (AppState, Arc<TestEmitter>) {
    let emitter = TestEmitter::new();
    let dyn_emitter: Arc<dyn EventEmitter> = emitter.clone();
    let state = AppState::initialize_with(paths_for(temp), dyn_emitter, app_info())
        .await
        .expect("initialize app state");
    (state, emitter)
}

async fn configure_fake_engine(state: &AppState, root: &Path) {
    let fake = fake_engine_binary().to_string_lossy().into_owned();
    state
        .settings()
        .update(&SettingsPatch {
            yt_dlp_path: Some(Some(fake.clone())),
            ffmpeg_path: Some(Some(fake)),
            download_dir: Some(Some(root.to_string_lossy().into_owned())),
            concurrency: Some(1),
            ..SettingsPatch::default()
        })
        .await
        .expect("configure fake engine settings");
}

struct ManagerHarness {
    temp: TempDir,
    pool: SqlitePool,
    settings: SettingsService<SqliteSettingsRepository>,
    paths: AppPaths,
    events: Arc<TestEmitter>,
    runner: Arc<ScenarioRunner>,
    manager: DownloadManager,
    tracker: Arc<PlaylistSummaryTracker>,
    root: PathBuf,
}

impl ManagerHarness {
    async fn finish(self) {
        self.manager.shutdown().await;
        self.pool.close().await;
    }

    fn playlist_service(
        &self,
        provider: Arc<dyn PlaylistMetadataProvider>,
    ) -> PlaylistDownloadService {
        PlaylistDownloadService::new(
            self.pool.clone(),
            self.settings.clone(),
            self.paths.clone(),
            Arc::clone(&self.tracker),
        )
        .with_metadata_provider(provider)
    }
}

async fn manager_harness(label: &str, concurrency: u8) -> ManagerHarness {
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
    let tracker = Arc::new(PlaylistSummaryTracker::new(
        pool.clone(),
        events.clone(),
        Duration::from_millis(30),
    ));
    let observer: Arc<dyn JobEventObserver> = tracker.clone();
    let manager = DownloadManager::new(
        pool.clone(),
        settings.clone(),
        paths.clone(),
        events.clone(),
    )
    .with_yt_dlp_binary(fake_engine_binary())
    .with_ffmpeg_path(fake_engine_binary())
    .with_runner(runner.clone())
    .with_job_observer(observer);
    let root = temp.path().join("downloads-root");
    settings
        .update(&SettingsPatch {
            download_dir: Some(Some(root.to_string_lossy().into_owned())),
            concurrency: Some(concurrency),
            ..SettingsPatch::default()
        })
        .await
        .expect("configure manager settings");
    ManagerHarness {
        temp,
        pool,
        settings,
        paths,
        events,
        runner,
        manager,
        tracker,
        root,
    }
}

struct StaticMetadataProvider {
    playlist: PlaylistInfo,
}

impl PlaylistMetadataProvider for StaticMetadataProvider {
    fn fetch_playlist(
        &self,
        _canonical_playlist_url: String,
    ) -> Pin<Box<dyn Future<Output = Result<PlaylistInfo, PlaylistMetadataError>> + Send>> {
        let playlist = self.playlist.clone();
        Box::pin(async move { Ok(playlist) })
    }
}

fn playlist(id: &str, title: &str, entries: Vec<PlaylistEntry>) -> PlaylistInfo {
    PlaylistInfo {
        id: id.to_owned(),
        title: title.to_owned(),
        channel: Some("Public Domain Stuff".to_owned()),
        item_count: u32::try_from(entries.len()).unwrap_or(u32::MAX),
        entries,
    }
}

fn entry(index: u32, video_id: Option<&str>, title: &str) -> PlaylistEntry {
    PlaylistEntry {
        video_id: video_id.map(str::to_owned),
        index,
        title: title.to_owned(),
        channel: Some("Public Domain Stuff".to_owned()),
        duration_seconds: Some(30 + index),
        available: video_id.is_some(),
        unavailable_reason: if video_id.is_some() {
            None
        } else {
            Some("deleted".to_owned())
        },
    }
}

fn unavailable_entry(index: u32, title: &str, reason: &str) -> PlaylistEntry {
    PlaylistEntry {
        video_id: None,
        index,
        title: title.to_owned(),
        channel: None,
        duration_seconds: None,
        available: false,
        unavailable_reason: Some(reason.to_owned()),
    }
}

const INDEX_FOLDER_TITLE: &str = "Partial Retry Playlist";
const INDEX_PLAYLIST_ID: &str = "PLfetchlyT702E2E1";
const INDEX_PLAYLIST_URL: &str = "https://www.youtube.com/playlist?list=PLfetchlyT702E2E1";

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

fn media_request(method: Method, uri: &str, range: Option<&str>) -> Request<Vec<u8>> {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(range) = range {
        builder = builder.header(RANGE, range);
    }
    builder.body(Vec::new()).expect("build media request")
}

fn header<'a>(response: &'a tauri::http::Response<Vec<u8>>, name: &str) -> &'a str {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_else(|| panic!("expected header {name} in {:?}", response.headers()))
}

async fn wait_for_job(
    downloads: &DownloadManager,
    job_id: &str,
    expected: DownloadStatus,
    timeout: Duration,
) -> DownloadJob {
    let started = Instant::now();
    loop {
        let job = downloads.get_job(job_id).await.expect("get job");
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

async fn wait_for_playlist_jobs(
    repo: &SqliteDownloadsRepository,
    playlist_id: &str,
    predicate: impl Fn(&[DownloadJob]) -> bool,
    timeout: Duration,
) -> Vec<DownloadJob> {
    let started = Instant::now();
    loop {
        let jobs = repo
            .list_by_playlist(playlist_id)
            .await
            .expect("list playlist jobs");
        if predicate(&jobs) {
            return jobs;
        }
        if started.elapsed() > timeout {
            panic!("timed out waiting for playlist jobs; last: {jobs:?}");
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn wait_for_library_repo(
    repo: &SqliteLibraryRepository,
    expected_count: usize,
    timeout: Duration,
) {
    let started = Instant::now();
    loop {
        let items = repo.list().await.expect("list library rows");
        if items.len() >= expected_count {
            return;
        }
        if started.elapsed() > timeout {
            panic!(
                "timed out waiting for {expected_count} indexed library rows; saw {}",
                items.len()
            );
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn wait_for_library(state: &AppState, expected_count: usize, timeout: Duration) {
    let started = Instant::now();
    loop {
        let items = state
            .library()
            .list(None, None)
            .await
            .expect("list library items");
        if items.len() >= expected_count {
            return;
        }
        if started.elapsed() > timeout {
            panic!(
                "timed out waiting for {expected_count} library items; saw {}",
                items.len()
            );
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn wait_for_summary_event(
    events: &TestEmitter,
    playlist_id: &str,
    predicate: impl Fn(&PlaylistSummary) -> bool,
    timeout: Duration,
) -> PlaylistSummary {
    let started = Instant::now();
    loop {
        if let Some(summary) = events
            .summaries_for(playlist_id)
            .into_iter()
            .rev()
            .find(|summary| predicate(summary))
        {
            return summary;
        }
        if started.elapsed() > timeout {
            panic!(
                "timed out waiting for playlist summary event; got {:?}",
                events.summaries_for(playlist_id)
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
    for _ in 0..300 {
        if !pid_alive(pid) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    false
}

#[tokio::test]
async fn single_download_library_media_streaming_and_delete_flow() {
    let temp = TempDir::new("single-library-media");
    let (state, emitter) = initialized_state(&temp).await;
    let root = temp.path().join("media-root");
    configure_fake_engine(&state, &root).await;

    let job = create_single_download_job(
        state.downloads(),
        "https://www.youtube.com/watch?v=AAAAAAAAAAA&list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz&si=tracking",
        "720p",
    )
    .await
    .expect("start single download");
    assert_eq!(job.video_id, VIDEO_A);
    assert_eq!(job.playlist_id, None);
    let completed = wait_for_job(
        state.downloads(),
        &job.id,
        DownloadStatus::Completed,
        Duration::from_secs(20),
    )
    .await;
    let expected = expected_final_path(&root, VIDEO_A);
    assert_eq!(
        completed.file_path.as_deref(),
        Some(expected.to_string_lossy().as_ref())
    );
    assert_eq!(fs::read(&expected).expect("read final file"), sample_mp4());
    assert!(!part_path_for(&expected).exists());

    wait_for_library(&state, 1, Duration::from_secs(5)).await;
    let items = list_library(&state, None, None)
        .await
        .expect("list library");
    assert_eq!(items.len(), 1);
    let item = &items[0];
    assert_eq!(item.video_id, VIDEO_A);
    assert_eq!(item.download_id.as_deref(), Some(job.id.as_str()));
    assert_eq!(item.file_path, expected.to_string_lossy());
    assert_eq!(item.file_size_bytes, SAMPLE_SIZE);
    assert_eq!(item.status, LibraryItemStatus::Available);
    assert_eq!(item.quality.as_deref(), Some("720p"));
    assert_eq!(item.format.as_deref(), Some("mp4"));
    let searched = list_library(&state, Some("AAAAAAAAAAA"), None)
        .await
        .expect("search library");
    assert_eq!(searched.len(), 1);

    // Local playback protocol: full GET, HEAD, and Range reads by record ID.
    let repo = SqliteLibraryRepository::new(state.pool().clone());
    let unix_uri = media_item_url_for(MediaUrlPlatform::Unix, &item.id).expect("unix media url");
    let windows_uri =
        media_item_url_for(MediaUrlPlatform::Windows, &item.id).expect("windows media url");
    let sample = sample_mp4();
    let sample_len = sample.len().to_string();

    let full =
        handle_media_request(&repo, &root, &media_request(Method::GET, &unix_uri, None)).await;
    assert_eq!(full.status(), StatusCode::OK);
    assert_eq!(header(&full, "content-type"), "video/mp4");
    assert_eq!(header(&full, "content-length"), sample_len.as_str());
    assert_eq!(header(&full, "accept-ranges"), "bytes");
    assert_eq!(full.body().as_slice(), sample.as_slice());

    let head = handle_media_request(
        &repo,
        &root,
        &media_request(Method::HEAD, &windows_uri, None),
    )
    .await;
    assert_eq!(head.status(), StatusCode::OK);
    assert_eq!(header(&head, "content-length"), sample_len.as_str());
    assert!(head.body().is_empty());

    let range_request = media_request(Method::GET, &windows_uri, Some("bytes=0-1023"));
    let range = handle_media_request(&repo, &root, &range_request).await;
    assert_eq!(range.status(), StatusCode::PARTIAL_CONTENT);
    let expected_first_range = format!("bytes 0-1023/{SAMPLE_SIZE}");
    assert_eq!(
        header(&range, "content-range"),
        expected_first_range.as_str()
    );
    assert_eq!(header(&range, "content-length"), "1024");
    assert_eq!(range.body().as_slice(), &sample[..1024]);

    let tail_request = media_request(Method::GET, &unix_uri, Some("bytes=-512"));
    let tail = handle_media_request(&repo, &root, &tail_request).await;
    assert_eq!(tail.status(), StatusCode::PARTIAL_CONTENT);
    let expected_tail_range = format!(
        "bytes {}-{}/{}",
        SAMPLE_SIZE - 512,
        SAMPLE_SIZE - 1,
        SAMPLE_SIZE
    );
    assert_eq!(header(&tail, "content-range"), expected_tail_range.as_str());
    assert_eq!(tail.body().as_slice(), &sample[sample.len() - 512..]);

    // Delete the library record and its verified file through the command
    // helper; the local media URL must stop serving it.
    delete_library_item(&state, &item.id, true)
        .await
        .expect("delete library item and file");
    assert!(!expected.exists());
    assert!(
        list_library(&state, None, None)
            .await
            .expect("list library after delete")
            .is_empty()
    );
    let after =
        handle_media_request(&repo, &root, &media_request(Method::GET, &unix_uri, None)).await;
    assert_eq!(after.status(), StatusCode::NOT_FOUND);
    assert!(after.body().is_empty());

    // Download history remains completed, and emitted events never leak raw
    // engine output or binary paths.
    let listed = state.downloads().list_jobs().await.expect("list jobs");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].status, DownloadStatus::Completed);
    let serialized =
        serde_json::to_string(&emitter.state_events_for(&job.id)).expect("serialize events");
    assert!(!serialized.contains("ERROR:"));
    assert!(!serialized.contains("fetchly-fake-engine"));

    state.downloads().shutdown().await;
    state.pool().close().await;
}

#[tokio::test]
async fn playlist_partial_failure_retry_failed_recovers_to_complete_summary() {
    let h = manager_harness("playlist-retry", 2).await;
    let info = playlist(
        INDEX_PLAYLIST_ID,
        INDEX_FOLDER_TITLE,
        vec![
            entry(1, Some(VIDEO_A), "First Video"),
            entry(2, Some(VIDEO_B), "Second Video"),
            entry(3, Some(VIDEO_C), "Third Video"),
            unavailable_entry(4, "[Deleted video]", "deleted"),
        ],
    );
    let service = h.playlist_service(Arc::new(StaticMetadataProvider { playlist: info }));
    h.runner.set_success(VIDEO_A);
    h.runner.set_failure(VIDEO_B, "private");
    h.runner.set_success(VIDEO_C);

    let started = service
        .start_playlist(&h.manager, INDEX_PLAYLIST_URL, None, FormatPreset::P720)
        .await
        .expect("start playlist");
    assert_eq!(started.playlist_id, INDEX_PLAYLIST_ID);
    assert_eq!(started.total, 4);
    assert_eq!(started.skipped, 1);
    assert_eq!(
        started.queued + started.running + started.completed + started.failed,
        3
    );

    let repo = SqliteDownloadsRepository::new(h.pool.clone());
    let jobs = wait_for_playlist_jobs(
        &repo,
        INDEX_PLAYLIST_ID,
        |jobs| jobs.len() == 3 && jobs.iter().all(|job| job.status.is_terminal()),
        Duration::from_secs(20),
    )
    .await;
    let by_video: HashMap<&str, &DownloadJob> = jobs
        .iter()
        .map(|job| (job.video_id.as_str(), job))
        .collect();
    assert_eq!(by_video[VIDEO_A].status, DownloadStatus::Completed);
    assert_eq!(by_video[VIDEO_B].status, DownloadStatus::Failed);
    assert_eq!(by_video[VIDEO_B].error_code, Some(ErrorCode::VideoPrivate));
    assert_eq!(
        by_video[VIDEO_B].error_message.as_deref(),
        Some("video_private")
    );
    assert_eq!(by_video[VIDEO_C].status, DownloadStatus::Completed);
    let failed_job_id = by_video[VIDEO_B].id.clone();

    let folder = h
        .root
        .join(format!("{INDEX_FOLDER_TITLE} [{INDEX_PLAYLIST_ID}]"));
    for (video_id, index) in [(VIDEO_A, 1), (VIDEO_C, 3)] {
        let expected = folder.join(format!("{index:03} - Me at the zoo [{video_id}].mp4"));
        assert_eq!(
            by_video[video_id].file_path.as_deref(),
            Some(expected.to_string_lossy().as_ref())
        );
        assert_eq!(
            fs::read(&expected).expect("read playlist file"),
            sample_mp4()
        );
    }
    let failed_path = folder.join(format!("002 - Me at the zoo [{VIDEO_B}].mp4"));
    assert!(!failed_path.exists());
    assert!(part_files_in(&folder).is_empty());
    let library = SqliteLibraryRepository::new(h.pool.clone());
    wait_for_library_repo(&library, 2, Duration::from_secs(5)).await;
    assert_eq!(
        library.list().await.expect("list library").len(),
        2,
        "completed playlist entries are indexed; failed entry is not"
    );

    let partial_summary = wait_for_summary_event(
        &h.events,
        INDEX_PLAYLIST_ID,
        |summary| {
            summary.total == 4
                && summary.skipped == 1
                && summary.completed == 2
                && summary.failed == 1
                && summary.queued == 0
                && summary.running == 0
        },
        Duration::from_secs(5),
    )
    .await;
    let partial_progress = partial_summary
        .overall_progress
        .expect("partial summary progress");
    assert!((partial_progress - 0.75).abs() < 1e-9, "{partial_progress}");

    // Bulk retry only re-queues the failed item; it now succeeds.
    h.runner.set_success(VIDEO_B);
    let retried = service
        .retry_failed_playlist(&h.manager, INDEX_PLAYLIST_ID)
        .await
        .expect("retry failed playlist items");
    assert_eq!(retried.total, 4);
    let recovered = wait_for_playlist_jobs(
        &repo,
        INDEX_PLAYLIST_ID,
        |jobs| {
            jobs.len() == 3
                && jobs
                    .iter()
                    .all(|job| job.status == DownloadStatus::Completed)
        },
        Duration::from_secs(20),
    )
    .await;
    let recovered_b = recovered
        .iter()
        .find(|job| job.video_id == VIDEO_B)
        .expect("recovered job");
    assert_eq!(recovered_b.retry_count, 1);
    assert_eq!(recovered_b.error_code, None);
    assert_eq!(
        recovered_b.file_path.as_deref(),
        Some(failed_path.to_string_lossy().as_ref())
    );
    assert_eq!(
        fs::read(&failed_path).expect("read recovered file"),
        sample_mp4()
    );
    for video_id in [VIDEO_A, VIDEO_C] {
        let job = recovered
            .iter()
            .find(|job| job.video_id == video_id)
            .expect("completed job");
        assert_eq!(job.retry_count, 0, "completed items must not be retried");
    }
    wait_for_library_repo(&library, 3, Duration::from_secs(5)).await;
    assert_eq!(
        library
            .list()
            .await
            .expect("list library after retry")
            .len(),
        3
    );

    let final_summary = wait_for_summary_event(
        &h.events,
        INDEX_PLAYLIST_ID,
        |summary| {
            summary.total == 4
                && summary.skipped == 1
                && summary.completed == 3
                && summary.failed == 0
                && summary.queued == 0
                && summary.running == 0
        },
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(final_summary.overall_progress, Some(1.0));
    let queried = service
        .summary(INDEX_PLAYLIST_ID)
        .await
        .expect("query summary");
    assert_eq!(queried.total, 4);
    assert_eq!(queried.skipped, 1);
    assert_eq!(queried.completed, 3);
    assert_eq!(queried.failed, 0);
    assert_eq!(queried.overall_progress, Some(1.0));

    let serialized =
        serde_json::to_string(&h.events.state_events_for(&failed_job_id)).expect("serialize");
    assert!(!serialized.contains("ERROR:"));
    assert!(!serialized.contains("Private video"));
    assert!(!serialized.contains("fetchly-fake-engine"));

    h.finish().await;
}

#[tokio::test]
async fn pause_resume_and_cancel_flows_through_download_command_helpers() {
    let h = manager_harness("pause-cancel", 1).await;
    let dest = h.root.clone();

    // Pause keeps the job-owned `.part`; resume continues to completion.
    let pause_pid_file = h.temp.path().join("pause.pid");
    h.runner.set_cancel_with_pid(VIDEO_A, &pause_pid_file);
    let job = create_single_download_job(&h.manager, "https://youtu.be/AAAAAAAAAAA", "720p")
        .await
        .expect("start pausable job");
    wait_for_job(
        &h.manager,
        &job.id,
        DownloadStatus::Running,
        Duration::from_secs(5),
    )
    .await;
    let pid = wait_for_pid(&pause_pid_file, Duration::from_secs(5)).await;
    let final_a = expected_final_path(&dest, VIDEO_A);
    let part_a = part_path_for(&final_a);
    wait_for_path(&part_a, Duration::from_secs(5)).await;
    assert!(fs::metadata(&part_a).expect("partial metadata").len() > 0);

    let paused = pause_download(&h.manager, &job.id)
        .await
        .expect("pause job");
    assert_eq!(paused.status, DownloadStatus::Paused);
    assert!(
        assert_pid_gone(pid).await,
        "paused engine process {pid} is still alive"
    );
    assert!(part_a.is_file(), "pause must keep .part files");
    assert!(!final_a.exists());
    wait_for_state_event(
        &h.events,
        &job.id,
        DownloadStatus::Paused,
        1,
        Duration::from_secs(5),
    )
    .await;
    let paused_event = h
        .events
        .state_events_for(&job.id)
        .into_iter()
        .find(|event| event.job.status == DownloadStatus::Paused)
        .expect("paused state event");
    assert_eq!(paused_event.reason.as_deref(), Some(REASON_PAUSED_BY_USER));
    let stored = SqliteDownloadsRepository::new(h.pool.clone())
        .get(&job.id)
        .await
        .expect("repo get")
        .expect("paused job persisted");
    assert_eq!(stored.status, DownloadStatus::Paused);

    h.runner.set_success(VIDEO_A);
    let resumed = resume_download(&h.manager, &job.id)
        .await
        .expect("resume job");
    assert_eq!(resumed.status, DownloadStatus::Queued);
    let completed = wait_for_job(
        &h.manager,
        &job.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    assert_eq!(completed.retry_count, 0);
    assert_eq!(
        completed.file_path.as_deref(),
        Some(final_a.to_string_lossy().as_ref())
    );
    assert_eq!(fs::read(&final_a).expect("final file"), sample_mp4());
    assert!(!part_a.exists(), "resume completion must remove the .part");
    wait_for_state_event(
        &h.events,
        &job.id,
        DownloadStatus::Completed,
        1,
        Duration::from_secs(5),
    )
    .await;
    let statuses: Vec<DownloadStatus> = h
        .events
        .state_events_for(&job.id)
        .into_iter()
        .map(|event| event.job.status)
        .collect();
    assert_eq!(
        statuses,
        vec![
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Paused,
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Completed
        ]
    );

    // Cancel kills the process, removes only job-owned partials, and retry
    // completes cleanly.
    fs::create_dir_all(&dest).expect("create destination");
    let unrelated_part = dest.join(format!("Other video [{VIDEO_D}].mp4.part"));
    let notes = dest.join("user-notes.txt");
    fs::write(&unrelated_part, b"unrelated partial").expect("write unrelated partial");
    fs::write(&notes, b"keep me").expect("write notes");

    let cancel_pid_file = h.temp.path().join("cancel.pid");
    h.runner.set_cancel_with_pid(VIDEO_B, &cancel_pid_file);
    let job_b = create_single_download_job(&h.manager, VIDEO_B, "1080p")
        .await
        .expect("start cancelable job");
    wait_for_job(
        &h.manager,
        &job_b.id,
        DownloadStatus::Running,
        Duration::from_secs(5),
    )
    .await;
    let pid_b = wait_for_pid(&cancel_pid_file, Duration::from_secs(5)).await;
    let final_b = expected_final_path(&dest, VIDEO_B);
    let part_b = part_path_for(&final_b);
    wait_for_path(&part_b, Duration::from_secs(5)).await;
    assert!(fs::metadata(&part_b).expect("partial metadata").len() > 0);

    let started = Instant::now();
    let canceled = cancel_download(&h.manager, &job_b.id)
        .await
        .expect("cancel job");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "cancel must terminate promptly"
    );
    assert_eq!(canceled.status, DownloadStatus::Canceled);
    assert!(
        assert_pid_gone(pid_b).await,
        "canceled engine process {pid_b} is still alive"
    );
    assert!(!part_b.exists(), "cancel must remove job-owned .part files");
    assert!(!final_b.exists(), "cancel must not leave a final file");
    assert!(unrelated_part.is_file(), "unrelated .part must be kept");
    assert!(notes.is_file(), "unrelated files must be kept");
    wait_for_state_event(
        &h.events,
        &job_b.id,
        DownloadStatus::Canceled,
        1,
        Duration::from_secs(5),
    )
    .await;
    let canceled_event = h
        .events
        .state_events_for(&job_b.id)
        .into_iter()
        .find(|event| event.job.status == DownloadStatus::Canceled)
        .expect("canceled state event");
    assert_eq!(
        canceled_event.reason.as_deref(),
        Some(REASON_CANCELED_BY_USER)
    );

    h.runner.set_success(VIDEO_B);
    let retried = retry_download(&h.manager, &job_b.id)
        .await
        .expect("retry canceled job");
    assert_eq!(retried.status, DownloadStatus::Queued);
    assert_eq!(retried.retry_count, 1);
    let completed_b = wait_for_job(
        &h.manager,
        &job_b.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    assert_eq!(completed_b.retry_count, 1);
    assert_eq!(
        completed_b.file_path.as_deref(),
        Some(final_b.to_string_lossy().as_ref())
    );
    assert_eq!(fs::read(&final_b).expect("final file"), sample_mp4());
    assert!(unrelated_part.is_file());
    assert!(notes.is_file());

    h.finish().await;
}

#[tokio::test]
async fn settings_update_persists_and_drives_engines_notifications_and_paths() {
    let temp = TempDir::new("settings-flow");
    let root_a = temp.path().join("downloads-a");
    let root_b = temp.path().join("downloads-b");
    let fake = fake_engine_binary().to_string_lossy().into_owned();
    let paths = paths_for(&temp);
    let emitter1 = TestEmitter::new();
    let dyn_emitter1: Arc<dyn EventEmitter> = emitter1.clone();
    let state = AppState::initialize_with(paths.clone(), dyn_emitter1, app_info())
        .await
        .expect("initialize app state");
    assert_eq!(
        read_settings(&state).await.expect("read defaults"),
        AppSettings::default()
    );

    // Invalid settings are rejected atomically before any write.
    let invalid = apply_settings_patch(
        &state,
        &SettingsPatch {
            concurrency: Some(4),
            theme: Some(Theme::Dark),
            ..SettingsPatch::default()
        },
    )
    .await
    .expect_err("invalid concurrency must be rejected");
    assert_eq!(invalid.code, ErrorCode::SettingsInvalid);
    assert_eq!(
        invalid.details.as_deref(),
        Some("concurrency: must be between 1 and 3")
    );
    assert_eq!(
        read_settings(&state).await.expect("read after invalid"),
        AppSettings::default()
    );

    let saved = apply_settings_patch(
        &state,
        &SettingsPatch {
            download_dir: Some(Some(root_a.to_string_lossy().into_owned())),
            default_quality: Some(FormatPreset::P480),
            concurrency: Some(1),
            language: Some(Language::En),
            theme: Some(Theme::Dark),
            notifications_enabled: Some(false),
            yt_dlp_path: Some(Some(fake.clone())),
            ffmpeg_path: Some(Some(fake.clone())),
        },
    )
    .await
    .expect("apply settings");
    assert_eq!(
        saved.download_dir.as_deref(),
        Some(root_a.to_string_lossy().as_ref())
    );
    assert_eq!(saved.default_quality, FormatPreset::P480);
    assert_eq!(saved.concurrency, 1);
    assert_eq!(saved.language, Language::En);
    assert_eq!(saved.theme, Theme::Dark);
    assert!(!saved.notifications_enabled);
    assert_eq!(saved.yt_dlp_path.as_deref(), Some(fake.as_str()));
    assert_eq!(saved.ffmpeg_path.as_deref(), Some(fake.as_str()));

    // Notifications disabled: in-app toast only, no system notification.
    let disabled_decision = decide_notification(
        &state,
        NotificationEvent::Download {
            job_id: "t702-job-1".to_owned(),
            video_id: VIDEO_A.to_owned(),
            playlist_id: None,
            title: "First flow".to_owned(),
            status: NotificationJobStatus::Completed,
            error_code: None,
        },
    )
    .await
    .expect("notification decision");
    assert_eq!(disabled_decision.toasts.len(), 1);
    assert!(disabled_decision.system.is_none());

    // Download root follows the updated setting.
    let job_a = create_single_download_job(state.downloads(), VIDEO_A, "720p")
        .await
        .expect("start in root a");
    let completed_a = wait_for_job(
        state.downloads(),
        &job_a.id,
        DownloadStatus::Completed,
        Duration::from_secs(20),
    )
    .await;
    let file_a = expected_final_path(&root_a, VIDEO_A);
    assert_eq!(
        completed_a.file_path.as_deref(),
        Some(file_a.to_string_lossy().as_ref())
    );
    assert!(file_a.is_file());
    assert!(!root_b.exists());

    state.downloads().shutdown().await;
    state.pool().close().await;
    drop(state);

    // Restart: settings and history persist; no jobs auto-start.
    let emitter2 = TestEmitter::new();
    let dyn_emitter2: Arc<dyn EventEmitter> = emitter2.clone();
    let restarted = AppState::initialize_with(paths, dyn_emitter2, app_info())
        .await
        .expect("reinitialize app state");
    assert!(
        emitter2.events().is_empty(),
        "restart must not auto-start jobs or emit events"
    );
    assert_eq!(
        read_settings(&restarted).await.expect("read after restart"),
        saved
    );
    assert_eq!(
        restarted
            .downloads()
            .list_jobs()
            .await
            .expect("list jobs")
            .len(),
        1
    );

    // Update the remaining settings: new download root, notifications enabled,
    // quality/language/theme/concurrency changed; omitted engine paths persist.
    let updated = apply_settings_patch(
        &restarted,
        &SettingsPatch {
            download_dir: Some(Some(root_b.to_string_lossy().into_owned())),
            default_quality: Some(FormatPreset::AudioM4a),
            concurrency: Some(2),
            language: Some(Language::Ar),
            theme: Some(Theme::Light),
            notifications_enabled: Some(true),
            ..SettingsPatch::default()
        },
    )
    .await
    .expect("update settings");
    assert_eq!(
        updated.download_dir.as_deref(),
        Some(root_b.to_string_lossy().as_ref())
    );
    assert_eq!(updated.default_quality, FormatPreset::AudioM4a);
    assert_eq!(updated.concurrency, 2);
    assert_eq!(updated.language, Language::Ar);
    assert_eq!(updated.theme, Theme::Light);
    assert!(updated.notifications_enabled);
    assert_eq!(updated.yt_dlp_path, saved.yt_dlp_path);
    assert_eq!(updated.ffmpeg_path, saved.ffmpeg_path);

    let enabled_decision = decide_notification(
        &restarted,
        NotificationEvent::Download {
            job_id: "t702-job-2".to_owned(),
            video_id: VIDEO_B.to_owned(),
            playlist_id: None,
            title: "Second flow".to_owned(),
            status: NotificationJobStatus::Completed,
            error_code: None,
        },
    )
    .await
    .expect("notification decision enabled");
    assert_eq!(enabled_decision.toasts.len(), 1);
    assert!(enabled_decision.system.is_some());

    let job_b = create_single_download_job(restarted.downloads(), VIDEO_B, "480p")
        .await
        .expect("start in root b");
    let completed_b = wait_for_job(
        restarted.downloads(),
        &job_b.id,
        DownloadStatus::Completed,
        Duration::from_secs(20),
    )
    .await;
    let file_b = expected_final_path(&root_b, VIDEO_B);
    assert_eq!(
        completed_b.file_path.as_deref(),
        Some(file_b.to_string_lossy().as_ref())
    );
    assert_eq!(fs::read(&file_b).expect("read root b file"), sample_mp4());
    assert!(file_a.is_file(), "previous root files remain untouched");
    wait_for_library(&restarted, 2, Duration::from_secs(5)).await;

    restarted.downloads().shutdown().await;
    restarted.pool().close().await;
}

#[tokio::test]
async fn missing_engines_fail_safely_and_audio_only_works_without_ffmpeg() {
    let temp = TempDir::new("missing-engine");
    let (state, emitter) = initialized_state(&temp).await;
    let root = temp.path().join("missing-root");
    let missing_yt_dlp = temp.path().join("missing-yt-dlp");
    let missing_ffmpeg = temp.path().join("missing-ffmpeg");
    apply_settings_patch(
        &state,
        &SettingsPatch {
            download_dir: Some(Some(root.to_string_lossy().into_owned())),
            yt_dlp_path: Some(Some(missing_yt_dlp.to_string_lossy().into_owned())),
            ffmpeg_path: Some(Some(missing_ffmpeg.to_string_lossy().into_owned())),
            concurrency: Some(1),
            ..SettingsPatch::default()
        },
    )
    .await
    .expect("configure missing engines");

    let status = read_engine_status(&state)
        .await
        .expect("engine status with missing engines");
    assert_eq!(status.yt_dlp.state, EngineState::Missing);
    assert_eq!(status.yt_dlp.path, None);
    assert_eq!(status.yt_dlp.warning, None);
    assert_eq!(status.ffmpeg.state, EngineState::Missing);
    assert_eq!(status.ffmpeg.path, None);
    let status_json = serde_json::to_string(&status).expect("serialize status");
    assert!(!status_json.contains("missing-yt-dlp"));
    assert!(!status_json.contains("missing-ffmpeg"));

    let job = create_single_download_job(state.downloads(), VIDEO_A, "720p")
        .await
        .expect("create job even while engine is missing");
    assert_eq!(job.status, DownloadStatus::Queued);
    let failed = wait_for_job(
        state.downloads(),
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
    assert_eq!(failed.file_path, None);
    assert!(!expected_final_path(&root, VIDEO_A).exists());
    assert!(part_files_in(&root).is_empty());
    wait_for_state_event(
        &emitter,
        &job.id,
        DownloadStatus::Failed,
        1,
        Duration::from_secs(5),
    )
    .await;
    let serialized = serde_json::to_string(&emitter.state_events_for(&job.id))
        .expect("serialize missing-engine events");
    assert!(!serialized.contains("missing-yt-dlp"));
    assert!(!serialized.contains("missing-ffmpeg"));
    assert!(!serialized.contains("ERROR:"));

    // Valid yt-dlp + missing FFmpeg: video presets fail with a safe FFmpeg
    // error, while audio-only M4A downloads need no FFmpeg and succeed.
    let fake = fake_engine_binary().to_string_lossy().into_owned();
    apply_settings_patch(
        &state,
        &SettingsPatch {
            yt_dlp_path: Some(Some(fake)),
            ffmpeg_path: Some(Some(missing_ffmpeg.to_string_lossy().into_owned())),
            ..SettingsPatch::default()
        },
    )
    .await
    .expect("configure fake yt-dlp with missing ffmpeg");
    let refreshed = refresh_engine_status(&state)
        .await
        .expect("refresh engine status");
    assert_eq!(refreshed.yt_dlp.state, EngineState::Available);
    assert_eq!(refreshed.ffmpeg.state, EngineState::Missing);

    let video_job = create_single_download_job(state.downloads(), VIDEO_B, "480p")
        .await
        .expect("start video job with missing ffmpeg");
    let video_failed = wait_for_job(
        state.downloads(),
        &video_job.id,
        DownloadStatus::Failed,
        Duration::from_secs(10),
    )
    .await;
    assert_eq!(video_failed.error_code, Some(ErrorCode::FfmpegNotInstalled));
    assert_eq!(
        video_failed.error_message.as_deref(),
        Some("ffmpeg_not_installed")
    );
    assert_eq!(video_failed.file_path, None);

    let audio_job = create_single_download_job(state.downloads(), VIDEO_C, "audioM4a")
        .await
        .expect("start audio-only job without ffmpeg");
    assert_eq!(audio_job.preset, FormatPreset::AudioM4a);
    let audio_completed = wait_for_job(
        state.downloads(),
        &audio_job.id,
        DownloadStatus::Completed,
        Duration::from_secs(20),
    )
    .await;
    let audio_path = PathBuf::from(
        audio_completed
            .file_path
            .as_deref()
            .expect("audio-only final file"),
    );
    assert_eq!(
        fs::read(&audio_path).expect("read audio-only output"),
        sample_mp4()
    );
    assert!(part_files_in(&root).is_empty());

    state.downloads().shutdown().await;
    state.pool().close().await;
}

#[tokio::test]
async fn single_download_resolves_real_title_and_metadata_before_queueing() {
    let temp = TempDir::new("single-title-metadata");
    let (state, _emitter) = initialized_state(&temp).await;
    let root = temp.path().join("single-title-root");
    configure_fake_engine(&state, &root).await;

    let job = start_single_download(
        &state,
        "https://www.youtube.com/watch?v=AAAAAAAAAAA&si=tracking",
        "720p",
    )
    .await
    .expect("start single download with metadata preflight");
    assert_eq!(job.video_id, VIDEO_A);
    assert_eq!(job.title, "Me at the zoo");
    assert_eq!(job.channel.as_deref(), Some("jawed"));
    assert_eq!(job.duration_seconds, Some(19));
    assert_eq!(job.playlist_id, None);
    assert_eq!(job.playlist_index, None);
    assert_eq!(job.status, DownloadStatus::Queued);

    let listed = state.downloads().list_jobs().await.expect("list jobs");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, job.id);
    assert_eq!(listed[0].title, "Me at the zoo");
    assert_eq!(listed[0].channel.as_deref(), Some("jawed"));
    assert_eq!(listed[0].duration_seconds, Some(19));

    let completed = wait_for_job(
        state.downloads(),
        &job.id,
        DownloadStatus::Completed,
        Duration::from_secs(20),
    )
    .await;
    let final_path = expected_final_path(&root, VIDEO_A);
    assert_eq!(
        completed.file_path.as_deref(),
        Some(final_path.to_string_lossy().as_ref())
    );
    assert!(final_path.is_file());

    wait_for_library(&state, 1, Duration::from_secs(5)).await;
    let items = state
        .library()
        .list(None, None)
        .await
        .expect("list library");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].video_id, VIDEO_A);
    assert_eq!(items[0].title, "Me at the zoo");
    assert_eq!(items[0].channel.as_deref(), Some("jawed"));
    assert_eq!(items[0].duration_seconds, Some(19));
    let searched = state
        .library()
        .list(Some("zoo"), None)
        .await
        .expect("search library by real title");
    assert_eq!(searched.len(), 1);
    assert_eq!(searched[0].id, items[0].id);

    state.downloads().shutdown().await;
    state.pool().close().await;
}

#[tokio::test]
async fn single_download_metadata_preflight_fails_safely_without_creating_jobs() {
    let temp = TempDir::new("single-title-preflight-failure");
    let (state, _emitter) = initialized_state(&temp).await;
    let root = temp.path().join("preflight-root");
    let missing_yt_dlp = temp.path().join("missing-yt-dlp");
    apply_settings_patch(
        &state,
        &SettingsPatch {
            yt_dlp_path: Some(Some(missing_yt_dlp.to_string_lossy().into_owned())),
            download_dir: Some(Some(root.to_string_lossy().into_owned())),
            ..SettingsPatch::default()
        },
    )
    .await
    .expect("configure missing yt-dlp");

    let error = start_single_download(&state, VIDEO_A, "720p")
        .await
        .expect_err("metadata preflight must fail when yt-dlp is missing");
    assert_eq!(error.code, ErrorCode::EngineNotInstalled);
    assert_eq!(error.details, None);
    let serialized = serde_json::to_string(&error).expect("serialize error");
    assert!(!serialized.contains("missing-yt-dlp"));
    assert!(state.downloads().list_jobs().await.unwrap().is_empty());
    assert!(!root.exists());

    state.downloads().shutdown().await;
    state.pool().close().await;
}
