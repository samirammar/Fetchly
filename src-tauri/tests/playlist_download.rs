//! Offline integration tests for T-402 playlist download queue and bulk
//! controls using temporary SQLite databases/folders, the workspace
//! `fetchly-fake-engine`, and injected flat metadata. No test touches the
//! network or invokes real `yt-dlp`/`FFmpeg`.

use std::collections::{HashMap, HashSet};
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
    cancel_playlist_downloads, get_playlist_summary, pause_playlist_downloads,
    resume_playlist_downloads, retry_failed_playlist_downloads, start_playlist_download,
};
use fetchly_lib::app::events::{AppEvent, EventEmitter, EventError};
use fetchly_lib::app::paths::AppPaths;
use fetchly_lib::app::state::AppState;
use fetchly_lib::database::{initialize_app_database, initialize_in_memory};
use fetchly_lib::repositories::{
    DownloadsRepository, LibraryRepository, PlaylistBatchMetadata, PlaylistsRepository,
    SqliteDownloadsRepository, SqliteLibraryRepository, SqlitePlaylistsRepository,
    SqliteSettingsRepository,
};
use fetchly_lib::services::download_manager::DownloadManager;
use fetchly_lib::services::playlist_download::{
    PlaylistDownloadService, PlaylistMetadataProvider, PlaylistSummaryTracker,
};
use fetchly_lib::services::{JobEventObserver, SettingsService};
use fetchly_shared::{
    AppInfo, DownloadJob, DownloadProgressEvent, DownloadStateEvent, DownloadStatus, ErrorCode,
    FormatPreset, LibraryItem, LibraryItemStatus, PlaylistEntry, PlaylistInfo, PlaylistSummary,
    SettingsPatch,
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
const VIDEO_E: &str = "EEEEEEEEEEE";
const VIDEO_F: &str = "FFFFFFFFFFF";
const SAMPLE_SIZE: u64 = 52_696;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("fetchly-t402-{label}-{}", Uuid::new_v4()));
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
    step_delay_ms: Option<u64>,
}

impl Default for ScenarioBehavior {
    fn default() -> Self {
        Self {
            scenario: "success".to_owned(),
            error: None,
            pid_file: None,
            step_delay_ms: None,
        }
    }
}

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
        self.set_behavior(video_id, ScenarioBehavior::default());
    }

    fn set_slow(&self, video_id: &str, step_delay_ms: u64) {
        self.set_behavior(
            video_id,
            ScenarioBehavior {
                scenario: "slow".to_owned(),
                step_delay_ms: Some(step_delay_ms),
                ..ScenarioBehavior::default()
            },
        );
    }

    fn set_failure(&self, video_id: &str, error_kind: &str) {
        self.set_behavior(
            video_id,
            ScenarioBehavior {
                scenario: "failure".to_owned(),
                error: Some(error_kind.to_owned()),
                ..ScenarioBehavior::default()
            },
        );
    }

    fn set_cancel_with_pid(&self, video_id: &str, pid_file: &Path) {
        self.set_behavior(
            video_id,
            ScenarioBehavior {
                scenario: "cancel".to_owned(),
                pid_file: Some(pid_file.to_path_buf()),
                ..ScenarioBehavior::default()
            },
        );
    }

    fn set_behavior(&self, video_id: &str, behavior: ScenarioBehavior) {
        self.behaviors
            .lock()
            .expect("behaviors lock")
            .insert(video_id.to_owned(), behavior);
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

        if let Some(delay) = behavior.step_delay_ms {
            let insert_at = request
                .args
                .iter()
                .position(|arg| arg == "--")
                .unwrap_or(request.args.len());
            request.args.splice(
                insert_at..insert_at,
                [
                    OsString::from("--step-delay-ms"),
                    OsString::from(delay.to_string()),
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

    fn progress_events(&self) -> Vec<DownloadProgressEvent> {
        self.events()
            .into_iter()
            .filter_map(|event| match event {
                AppEvent::DownloadProgress(payload) => Some(payload),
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

fn entry(index: u32, video_id: Option<&str>, title: &str) -> PlaylistEntry {
    PlaylistEntry {
        video_id: video_id.map(str::to_owned),
        index,
        title: title.to_owned(),
        channel: Some("Public Domain Stuff".to_owned()),
        duration_seconds: Some(60 + index),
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

fn playlist(id: &str, title: &str, entries: Vec<PlaylistEntry>) -> PlaylistInfo {
    PlaylistInfo {
        id: id.to_owned(),
        title: title.to_owned(),
        channel: Some("Public Domain Stuff".to_owned()),
        item_count: u32::try_from(entries.len()).unwrap_or(u32::MAX),
        entries,
    }
}

#[derive(Default)]
struct HarnessOptions {
    concurrency: Option<u8>,
    summary_interval: Option<Duration>,
    progress_interval: Option<Duration>,
    max_retries: Option<u32>,
}

struct Harness {
    temp: TempDir,
    pool: SqlitePool,
    events: Arc<TestEmitter>,
    runner: Arc<ScenarioRunner>,
    manager: DownloadManager,
    service: PlaylistDownloadService,
}

impl Harness {
    fn root(&self) -> PathBuf {
        self.temp.path().join("downloads-root")
    }

    async fn finish(self) {
        self.manager.shutdown().await;
        self.pool.close().await;
    }
}

async fn setup_with(label: &str, playlist: PlaylistInfo, options: HarnessOptions) -> Harness {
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
    let summary_interval = options
        .summary_interval
        .unwrap_or_else(|| Duration::from_millis(30));
    let tracker = Arc::new(PlaylistSummaryTracker::new(
        pool.clone(),
        events.clone(),
        summary_interval,
    ));
    let observer: Arc<dyn fetchly_lib::services::JobEventObserver> = tracker.clone();
    let mut manager = DownloadManager::new(
        pool.clone(),
        settings.clone(),
        paths.clone(),
        events.clone(),
    )
    .with_yt_dlp_binary(fake_engine_binary())
    .with_ffmpeg_path(fake_engine_binary())
    .with_runner(runner.clone())
    .with_job_observer(observer);
    if let Some(interval) = options.progress_interval {
        manager = manager.with_progress_interval(interval);
    }
    if let Some(max_retries) = options.max_retries {
        manager = manager.with_max_retries(max_retries);
    }
    let service = PlaylistDownloadService::new(
        pool.clone(),
        settings.clone(),
        paths.clone(),
        tracker.clone(),
    )
    .with_metadata_provider(Arc::new(StaticMetadataProvider { playlist }));
    let root = temp.path().join("downloads-root");
    settings
        .update(&SettingsPatch {
            download_dir: Some(Some(root.to_string_lossy().into_owned())),
            concurrency: Some(options.concurrency.unwrap_or(2)),
            ..SettingsPatch::default()
        })
        .await
        .expect("configure settings");
    Harness {
        temp,
        pool,
        events,
        runner,
        manager,
        service,
    }
}

async fn setup(label: &str, playlist: PlaylistInfo, options: HarnessOptions) -> Harness {
    setup_with(label, playlist, options).await
}

fn folder_for(root: &Path, playlist: &PlaylistInfo) -> PathBuf {
    let sanitized_title = playlist.title.replace([':', '/', '\\'], "_");
    root.join(format!("{} [{}]", sanitized_title, playlist.id))
}

fn expected_fake_file(folder: &Path, index: u32, video_id: &str) -> PathBuf {
    folder.join(format!("{index:03} - Me at the zoo [{video_id}].mp4"))
}

fn part_path_for(final_path: &Path) -> PathBuf {
    let mut raw = final_path.as_os_str().to_os_string();
    raw.push(".part");
    PathBuf::from(raw)
}

fn seeded_job(
    video_id: &str,
    playlist_id: Option<&str>,
    playlist_index: Option<u32>,
    status: DownloadStatus,
    file_path: Option<&Path>,
) -> DownloadJob {
    DownloadJob {
        id: Uuid::new_v4().to_string(),
        video_id: video_id.to_owned(),
        playlist_id: playlist_id.map(str::to_owned),
        playlist_index,
        title: "Seeded job".to_owned(),
        channel: None,
        duration_seconds: None,
        preset: FormatPreset::P720,
        status,
        progress: None,
        downloaded_bytes: None,
        total_bytes: None,
        speed_bps: None,
        eta_seconds: None,
        dest_dir: Some("/tmp/fetchly-t402-seeded".to_owned()),
        file_path: file_path.map(|path| path.to_string_lossy().into_owned()),
        error_code: None,
        error_message: None,
        retry_count: 0,
        created_at: "2026-12-21T00:00:00.000Z".to_owned(),
        started_at: None,
        finished_at: None,
    }
}

fn seeded_library_item(video_id: &str, file_path: &Path) -> LibraryItem {
    LibraryItem {
        id: Uuid::new_v4().to_string(),
        download_id: None,
        video_id: video_id.to_owned(),
        playlist_id: None,
        playlist_title: None,
        playlist_index: None,
        title: "Seeded library item".to_owned(),
        channel: None,
        duration_seconds: None,
        file_path: file_path.to_string_lossy().into_owned(),
        file_size_bytes: 10,
        status: LibraryItemStatus::Available,
        quality: Some("720p".to_owned()),
        format: Some("mp4".to_owned()),
        downloaded_at: "2026-12-21T00:00:00.000Z".to_owned(),
    }
}

async fn wait_for_jobs(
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

async fn wait_for_terminal_state_events(
    events: &TestEmitter,
    job_ids: &HashSet<String>,
    timeout: Duration,
) {
    let started = Instant::now();
    loop {
        let mut terminal: HashSet<String> = HashSet::new();
        for event in events.state_events() {
            if !job_ids.contains(&event.job.id) {
                continue;
            }
            if matches!(
                event.job.status,
                DownloadStatus::Completed | DownloadStatus::Failed | DownloadStatus::Canceled
            ) {
                terminal.insert(event.job.id);
            }
        }
        if terminal.len() == job_ids.len() {
            return;
        }
        if started.elapsed() > timeout {
            panic!(
                "timed out waiting for terminal state events; saw {} of {}",
                terminal.len(),
                job_ids.len()
            );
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

fn assert_final_file(folder: &Path, path: &Path) {
    let metadata = fs::metadata(path).expect("final file metadata");
    assert!(metadata.is_file(), "final path must be a regular file");
    assert_eq!(metadata.len(), SAMPLE_SIZE, "final file byte count");
    assert_eq!(fs::read(path).expect("read final file"), sample_mp4());
    let canonical_folder = fs::canonicalize(folder).expect("canonical folder");
    let canonical_file = fs::canonicalize(path).expect("canonical final file");
    assert!(
        canonical_file.starts_with(&canonical_folder) && canonical_file != canonical_folder,
        "final file must live inside the playlist folder"
    );
    assert!(
        !part_path_for(path).exists(),
        "no .part file may remain after completion"
    );
}

fn part_files_in(folder: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(folder) else {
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

#[tokio::test]
async fn five_item_playlist_with_one_failure_completes_others_and_skips_unavailable() {
    let playlist_info = playlist(
        "PLfetchlyT402Five1",
        "Five Item Playlist",
        vec![
            entry(1, Some(VIDEO_A), "First Video"),
            entry(2, Some(VIDEO_B), "Second Video"),
            entry(3, Some(VIDEO_C), "Third Video"),
            unavailable_entry(4, "[Deleted video]", "deleted"),
            entry(5, Some(VIDEO_D), "Fifth Video"),
        ],
    );
    let h = setup(
        "five-failure",
        playlist_info.clone(),
        HarnessOptions {
            concurrency: Some(2),
            ..HarnessOptions::default()
        },
    )
    .await;
    h.runner.set_success(VIDEO_A);
    h.runner.set_failure(VIDEO_B, "private");
    h.runner.set_success(VIDEO_C);
    h.runner.set_success(VIDEO_D);

    let summary = h
        .service
        .start_playlist(
            &h.manager,
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PLfetchlyT402Five1",
            None,
            FormatPreset::P720,
        )
        .await
        .expect("start playlist");
    assert_eq!(summary.playlist_id, "PLfetchlyT402Five1");
    assert_eq!(summary.title.as_deref(), Some("Five Item Playlist"));
    assert_eq!(summary.total, 5);
    assert_eq!(summary.skipped, 1);
    assert_eq!(
        summary.queued
            + summary.running
            + summary.paused
            + summary.completed
            + summary.failed
            + summary.canceled,
        4,
        "only planned entries become jobs"
    );

    let repo = SqliteDownloadsRepository::new(h.pool.clone());
    let jobs = wait_for_jobs(
        &repo,
        "PLfetchlyT402Five1",
        |jobs| jobs.len() == 4 && jobs.iter().all(|job| job.status.is_terminal()),
        Duration::from_secs(20),
    )
    .await;
    let indexes: Vec<u32> = jobs.iter().filter_map(|job| job.playlist_index).collect();
    assert_eq!(indexes, vec![1, 2, 3, 5]);
    assert!(
        jobs.iter()
            .all(|job| job.playlist_id.as_deref() == Some("PLfetchlyT402Five1"))
    );
    assert!(jobs.iter().all(|job| job.preset == FormatPreset::P720));

    let root = h.root();
    let folder = folder_for(&root, &playlist_info);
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
    assert_eq!(by_video[VIDEO_D].status, DownloadStatus::Completed);

    for (video_id, index) in [(VIDEO_A, 1), (VIDEO_C, 3), (VIDEO_D, 5)] {
        let expected = expected_fake_file(&folder, index, video_id);
        assert_eq!(
            by_video[video_id].file_path.as_deref(),
            Some(expected.to_string_lossy().as_ref())
        );
        assert_final_file(&folder, &expected);
    }
    assert!(!expected_fake_file(&folder, 2, VIDEO_B).exists());
    assert!(part_files_in(&folder).is_empty());
    let mut names: Vec<String> = fs::read_dir(&folder)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let mut expected_names = vec![
        "001 - Me at the zoo [AAAAAAAAAAA].mp4".to_owned(),
        "003 - Me at the zoo [CCCCCCCCCCC].mp4".to_owned(),
        "005 - Me at the zoo [DDDDDDDDDDD].mp4".to_owned(),
    ];
    expected_names.sort();
    assert_eq!(names, expected_names);

    // Persistence/repository roundtrip matches the manager snapshots.
    for job in &jobs {
        assert_eq!(&h.manager.get_job(&job.id).await.unwrap(), job);
    }

    let final_summary = wait_for_summary_event(
        &h.events,
        "PLfetchlyT402Five1",
        |summary| {
            summary.total == 5
                && summary.skipped == 1
                && summary.completed == 3
                && summary.failed == 1
                && summary.queued == 0
                && summary.running == 0
                && summary.paused == 0
                && summary.canceled == 0
        },
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(final_summary.title.as_deref(), Some("Five Item Playlist"));
    let progress = final_summary
        .overall_progress
        .expect("overall progress present");
    assert!((progress - 0.8).abs() < 1e-9, "progress={progress}");
    assert_eq!(final_summary.updated_at.len(), 24);
    assert!(final_summary.updated_at.ends_with('Z'));

    let queried = h
        .service
        .summary("PLfetchlyT402Five1")
        .await
        .expect("query summary");
    assert_eq!(queried.total, final_summary.total);
    assert_eq!(queried.skipped, final_summary.skipped);
    assert_eq!(queried.completed, final_summary.completed);
    assert_eq!(queried.failed, final_summary.failed);
    assert_eq!(queried.title, final_summary.title);
    assert_eq!(queried.overall_progress, final_summary.overall_progress);

    let state_events = h.events.state_events_for(&by_video[VIDEO_B].id);
    assert_eq!(
        statuses_for(&state_events),
        vec![
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Failed
        ]
    );
    let serialized = serde_json::to_string(&(
        &state_events,
        h.events.progress_events(),
        h.events.summaries_for("PLfetchlyT402Five1"),
    ))
    .unwrap();
    assert!(!serialized.contains("ERROR:"));
    assert!(!serialized.contains("Private video"));
    assert!(!serialized.contains("fetchly-fake-engine"));

    h.finish().await;
}

#[tokio::test]
async fn partial_selection_keeps_gaps_and_skips_active_completed_library_duplicate_unavailable() {
    let playlist_info = playlist(
        "PLfetchlyT402Skip1",
        "Skipped Entries Playlist",
        vec![
            entry(1, Some(VIDEO_A), "Alpha"),
            entry(2, Some(VIDEO_B), "Beta Active"),
            entry(3, Some(VIDEO_C), "Gamma Completed"),
            unavailable_entry(4, "[Deleted video]", "deleted"),
            entry(5, Some(VIDEO_A), "Alpha Duplicate"),
            PlaylistEntry {
                video_id: Some("bad".to_owned()),
                index: 6,
                title: "Broken ID".to_owned(),
                channel: None,
                duration_seconds: None,
                available: true,
                unavailable_reason: None,
            },
            entry(7, Some(VIDEO_E), "In Library"),
            entry(8, Some(VIDEO_F), "Retryable Failed"),
        ],
    );
    let h = setup(
        "partial-skips",
        playlist_info.clone(),
        HarnessOptions {
            concurrency: Some(2),
            ..HarnessOptions::default()
        },
    )
    .await;
    for id in [VIDEO_A, VIDEO_F] {
        h.runner.set_success(id);
    }

    let repo = SqliteDownloadsRepository::new(h.pool.clone());
    let existing_dir = h.temp.path().join("existing");
    fs::create_dir_all(&existing_dir).expect("create existing dir");
    let completed_file = existing_dir.join("completed.mp4");
    let library_file = existing_dir.join("library.mp4");
    fs::write(&completed_file, b"completed").expect("write completed file");
    fs::write(&library_file, b"library").expect("write library file");

    repo.insert(&seeded_job(
        VIDEO_B,
        None,
        None,
        DownloadStatus::Queued,
        None,
    ))
    .await
    .expect("seed active job");
    repo.insert(&seeded_job(
        VIDEO_C,
        None,
        None,
        DownloadStatus::Completed,
        Some(&completed_file),
    ))
    .await
    .expect("seed completed job");
    repo.insert(&seeded_job(
        VIDEO_F,
        None,
        None,
        DownloadStatus::Failed,
        None,
    ))
    .await
    .expect("seed failed job");
    SqliteLibraryRepository::new(h.pool.clone())
        .insert(&seeded_library_item(VIDEO_E, &library_file))
        .await
        .expect("seed library item");

    let selection = [8, 4, 5, 1, 2, 3, 7, 6, 8, 99];
    let summary = h
        .service
        .start_playlist(
            &h.manager,
            "PLfetchlyT402Skip1",
            Some(&selection),
            FormatPreset::AudioM4a,
        )
        .await
        .expect("start partial playlist");
    assert_eq!(summary.total, 8);
    assert_eq!(summary.skipped, 6);
    assert_eq!(
        summary.completed + summary.failed + summary.queued + summary.running + summary.paused,
        2
    );

    let jobs = wait_for_jobs(
        &repo,
        "PLfetchlyT402Skip1",
        |jobs| {
            jobs.len() == 2
                && jobs
                    .iter()
                    .all(|job| job.status == DownloadStatus::Completed)
        },
        Duration::from_secs(20),
    )
    .await;
    let indexes: Vec<u32> = jobs.iter().filter_map(|job| job.playlist_index).collect();
    assert_eq!(indexes, vec![1, 8]);
    let video_ids: Vec<&str> = jobs.iter().map(|job| job.video_id.as_str()).collect();
    assert_eq!(video_ids, vec![VIDEO_A, VIDEO_F]);
    assert!(jobs.iter().all(|job| job.preset == FormatPreset::AudioM4a));

    let root = h.root();
    let folder = folder_for(&root, &playlist_info);
    for (video_id, index) in [(VIDEO_A, 1), (VIDEO_F, 8)] {
        let expected = folder.join(format!("{index:03} - Me at the zoo [{video_id}].mp4"));
        assert!(expected.is_file(), "missing {}", expected.display());
        assert_eq!(fs::metadata(&expected).unwrap().len(), SAMPLE_SIZE);
        assert_eq!(fs::read(&expected).unwrap(), sample_mp4());
    }
    let mut names: Vec<String> = fs::read_dir(&folder)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let mut expected_names = vec![
        "001 - Me at the zoo [AAAAAAAAAAA].mp4".to_owned(),
        "008 - Me at the zoo [FFFFFFFFFFF].mp4".to_owned(),
    ];
    expected_names.sort();
    assert_eq!(names, expected_names);
    assert_eq!(
        repo.list_by_playlist("PLfetchlyT402Skip1")
            .await
            .unwrap()
            .len(),
        2
    );
    assert_eq!(fs::read(&completed_file).unwrap(), b"completed");
    assert_eq!(fs::read(&library_file).unwrap(), b"library");

    let final_summary = wait_for_summary_event(
        &h.events,
        "PLfetchlyT402Skip1",
        |summary| {
            summary.total == 8
                && summary.skipped == 6
                && summary.completed == 2
                && summary.queued == 0
                && summary.running == 0
                && summary.failed == 0
        },
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(
        final_summary.title.as_deref(),
        Some("Skipped Entries Playlist")
    );
    assert_eq!(final_summary.overall_progress, Some(1.0));
    let queried = h
        .service
        .summary("PLfetchlyT402Skip1")
        .await
        .expect("query summary");
    assert_eq!(queried.playlist_id, final_summary.playlist_id);
    assert_eq!(queried.title, final_summary.title);
    assert_eq!(queried.total, final_summary.total);
    assert_eq!(queried.skipped, final_summary.skipped);
    assert_eq!(queried.completed, final_summary.completed);
    assert_eq!(queried.failed, final_summary.failed);
    assert_eq!(queried.queued, 0);
    assert_eq!(queried.running, 0);
    assert_eq!(queried.paused, 0);
    assert_eq!(queried.canceled, 0);
    assert_eq!(queried.overall_progress, final_summary.overall_progress);

    h.finish().await;
}

#[tokio::test]
async fn playlist_job_conflict_planning_uses_numbered_template_and_preserves_existing_files() {
    let playlist_info = playlist(
        "PLfetchlyT402Conf01",
        "Conflict Playlist",
        vec![entry(1, Some(VIDEO_A), "First Video")],
    );
    let h = setup(
        "playlist-conflict",
        playlist_info.clone(),
        HarnessOptions {
            concurrency: Some(1),
            ..HarnessOptions::default()
        },
    )
    .await;
    h.runner.set_success(VIDEO_A);
    let root = h.root();
    let folder = folder_for(&root, &playlist_info);
    fs::create_dir_all(&folder).expect("create playlist folder");
    let existing = folder.join(format!("001 - First Video [{VIDEO_A}].mp4"));
    fs::write(&existing, b"user file").expect("write conflicting user file");

    h.service
        .start_playlist(&h.manager, "PLfetchlyT402Conf01", None, FormatPreset::P720)
        .await
        .expect("start playlist with conflict");
    let repo = SqliteDownloadsRepository::new(h.pool.clone());
    let jobs = wait_for_jobs(
        &repo,
        "PLfetchlyT402Conf01",
        |jobs| jobs.len() == 1 && jobs[0].status == DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    let final_path = folder.join(format!("001 - Me at the zoo [{VIDEO_A}] (2).mp4"));
    assert_eq!(
        jobs[0].file_path.as_deref(),
        Some(final_path.to_string_lossy().as_ref())
    );
    assert_final_file(&folder, &final_path);
    assert_eq!(
        fs::read(&existing).expect("existing file preserved"),
        b"user file"
    );
    wait_for_summary_event(
        &h.events,
        "PLfetchlyT402Conf01",
        |summary| summary.completed == 1 && summary.total == 1,
        Duration::from_secs(5),
    )
    .await;

    h.finish().await;
}

#[tokio::test]
async fn group_pause_and_resume_control_running_and_queued_items() {
    let playlist_info = playlist(
        "PLfetchlyT402Pause1",
        "Pause Resume",
        vec![
            entry(1, Some(VIDEO_A), "One"),
            entry(2, Some(VIDEO_B), "Two"),
            entry(3, Some(VIDEO_C), "Three"),
        ],
    );
    let h = setup(
        "pause-resume",
        playlist_info.clone(),
        HarnessOptions {
            concurrency: Some(1),
            ..HarnessOptions::default()
        },
    )
    .await;
    let pid_file = h.temp.path().join("pause-a.pid");
    let pid_b = h.temp.path().join("pause-b.pid");
    let pid_c = h.temp.path().join("pause-c.pid");
    h.runner.set_cancel_with_pid(VIDEO_A, &pid_file);
    h.runner.set_cancel_with_pid(VIDEO_B, &pid_b);
    h.runner.set_cancel_with_pid(VIDEO_C, &pid_c);

    h.service
        .start_playlist(&h.manager, "PLfetchlyT402Pause1", None, FormatPreset::P720)
        .await
        .expect("start playlist");
    let repo = SqliteDownloadsRepository::new(h.pool.clone());
    let initial = wait_for_jobs(
        &repo,
        "PLfetchlyT402Pause1",
        |jobs| jobs.len() == 3,
        Duration::from_secs(5),
    )
    .await;
    let job_a = initial
        .iter()
        .find(|job| job.video_id == VIDEO_A)
        .expect("job A")
        .clone();
    wait_for_status(
        &h.manager,
        &job_a.id,
        DownloadStatus::Running,
        Duration::from_secs(5),
    )
    .await;
    let pid = wait_for_pid(&pid_file, Duration::from_secs(5)).await;
    let folder = folder_for(&h.root(), &playlist_info);
    let part_a = part_path_for(&expected_fake_file(&folder, 1, VIDEO_A));
    wait_for_path(&part_a, Duration::from_secs(5)).await;

    let paused = h
        .service
        .pause_playlist(&h.manager, "PLfetchlyT402Pause1")
        .await
        .expect("pause group");
    assert_eq!(paused.paused, 3);
    assert_eq!(paused.running, 0);
    assert_eq!(paused.queued, 0);
    assert_eq!(paused.total, 3);
    assert!(
        assert_pid_gone(pid).await,
        "paused engine process {pid} is still alive"
    );
    assert!(part_a.is_file(), "pause must keep partial files");
    let jobs_after_pause = repo.list_by_playlist("PLfetchlyT402Pause1").await.unwrap();
    assert!(
        jobs_after_pause
            .iter()
            .all(|job| job.status == DownloadStatus::Paused)
    );
    let paused_events = h.events.state_events_for(&job_a.id);
    assert_eq!(
        paused_events
            .iter()
            .filter(|event| event.job.status == DownloadStatus::Paused)
            .count(),
        1
    );
    assert!(
        paused_events
            .iter()
            .any(|event| event.job.status == DownloadStatus::Paused
                && event.reason.as_deref() == Some("paused_by_user"))
    );
    wait_for_summary_event(
        &h.events,
        "PLfetchlyT402Pause1",
        |summary| summary.paused == 3 && summary.total == 3,
        Duration::from_secs(5),
    )
    .await;

    // Pausing again is idempotent and emits no extra job state changes.
    let paused_again = h
        .service
        .pause_playlist(&h.manager, "PLfetchlyT402Pause1")
        .await
        .expect("idempotent pause");
    assert_eq!(paused_again.paused, 3);
    assert_eq!(
        h.events
            .state_events_for(&job_a.id)
            .iter()
            .filter(|event| event.job.status == DownloadStatus::Paused)
            .count(),
        1
    );

    for id in [VIDEO_A, VIDEO_B, VIDEO_C] {
        h.runner.set_success(id);
    }
    h.service
        .resume_playlist(&h.manager, "PLfetchlyT402Pause1")
        .await
        .expect("resume group");
    let completed_jobs = wait_for_jobs(
        &repo,
        "PLfetchlyT402Pause1",
        |jobs| {
            jobs.len() == 3
                && jobs
                    .iter()
                    .all(|job| job.status == DownloadStatus::Completed)
        },
        Duration::from_secs(20),
    )
    .await;
    assert_eq!(completed_jobs.len(), 3);
    for (video_id, index) in [(VIDEO_A, 1), (VIDEO_B, 2), (VIDEO_C, 3)] {
        let expected = expected_fake_file(&folder, index, video_id);
        assert_final_file(&folder, &expected);
    }
    assert!(part_files_in(&folder).is_empty());
    let final_summary = wait_for_summary_event(
        &h.events,
        "PLfetchlyT402Pause1",
        |summary| {
            summary.completed == 3
                && summary.paused == 0
                && summary.queued == 0
                && summary.running == 0
                && summary.total == 3
        },
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(final_summary.overall_progress, Some(1.0));
    assert_eq!(
        statuses_for(&h.events.state_events_for(&job_a.id)),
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
async fn group_cancel_cancels_running_queued_and_paused_items_without_orphans() {
    let playlist_info = playlist(
        "PLfetchlyT402Cancel",
        "Cancel Group",
        vec![
            entry(1, Some(VIDEO_A), "One"),
            entry(2, Some(VIDEO_B), "Two"),
            entry(3, Some(VIDEO_C), "Three"),
            entry(4, Some(VIDEO_D), "Four"),
        ],
    );
    let h = setup(
        "group-cancel",
        playlist_info.clone(),
        HarnessOptions {
            concurrency: Some(2),
            ..HarnessOptions::default()
        },
    )
    .await;
    let pid_a = h.temp.path().join("cancel-a.pid");
    let pid_b = h.temp.path().join("cancel-b.pid");
    let pid_c = h.temp.path().join("cancel-c.pid");
    h.runner.set_cancel_with_pid(VIDEO_A, &pid_a);
    h.runner.set_cancel_with_pid(VIDEO_B, &pid_b);
    h.runner.set_cancel_with_pid(VIDEO_C, &pid_c);
    h.runner.set_success(VIDEO_D);

    h.service
        .start_playlist(&h.manager, "PLfetchlyT402Cancel", None, FormatPreset::P720)
        .await
        .expect("start playlist");
    let repo = SqliteDownloadsRepository::new(h.pool.clone());
    let jobs = wait_for_jobs(
        &repo,
        "PLfetchlyT402Cancel",
        |jobs| jobs.len() == 4,
        Duration::from_secs(5),
    )
    .await;
    let job_a = jobs
        .iter()
        .find(|job| job.video_id == VIDEO_A)
        .unwrap()
        .clone();
    let job_b = jobs
        .iter()
        .find(|job| job.video_id == VIDEO_B)
        .unwrap()
        .clone();
    let job_c = jobs
        .iter()
        .find(|job| job.video_id == VIDEO_C)
        .unwrap()
        .clone();
    let job_d = jobs
        .iter()
        .find(|job| job.video_id == VIDEO_D)
        .unwrap()
        .clone();

    wait_for_status(
        &h.manager,
        &job_a.id,
        DownloadStatus::Running,
        Duration::from_secs(5),
    )
    .await;
    wait_for_status(
        &h.manager,
        &job_b.id,
        DownloadStatus::Running,
        Duration::from_secs(5),
    )
    .await;
    let expected_pid_a = wait_for_pid(&pid_a, Duration::from_secs(5)).await;
    let expected_pid_b = wait_for_pid(&pid_b, Duration::from_secs(5)).await;
    let folder = folder_for(&h.root(), &playlist_info);
    let part_a = part_path_for(&expected_fake_file(&folder, 1, VIDEO_A));
    let part_b = part_path_for(&expected_fake_file(&folder, 2, VIDEO_B));
    wait_for_path(&part_a, Duration::from_secs(5)).await;
    wait_for_path(&part_b, Duration::from_secs(5)).await;

    // Pause B (running -> paused, partial kept), letting C start and become
    // the second running job while D remains queued.
    let paused_b = h.manager.pause(&job_b.id).await.expect("pause B");
    assert_eq!(paused_b.status, DownloadStatus::Paused);
    assert!(assert_pid_gone(expected_pid_b).await);
    assert!(part_b.is_file());
    wait_for_status(
        &h.manager,
        &job_c.id,
        DownloadStatus::Running,
        Duration::from_secs(10),
    )
    .await;
    let expected_pid_c = wait_for_pid(&pid_c, Duration::from_secs(5)).await;
    let part_c = part_path_for(&expected_fake_file(&folder, 3, VIDEO_C));
    wait_for_path(&part_c, Duration::from_secs(5)).await;
    assert_eq!(
        repo.get(&job_d.id).await.unwrap().unwrap().status,
        DownloadStatus::Queued
    );

    let unrelated_part = folder.join("Other video [ZZZZZZZZZZZ].mp4.part");
    let notes = folder.join("user-notes.txt");
    fs::write(&unrelated_part, b"unrelated partial").expect("write unrelated partial");
    fs::write(&notes, b"keep me").expect("write notes");

    let summary = h
        .service
        .cancel_playlist(&h.manager, "PLfetchlyT402Cancel")
        .await
        .expect("cancel group");
    assert_eq!(summary.canceled, 4);
    assert_eq!(summary.queued, 0);
    assert_eq!(summary.running, 0);
    assert_eq!(summary.paused, 0);
    assert_eq!(summary.completed, 0);
    assert_eq!(summary.failed, 0);
    assert_eq!(summary.total, 4);
    assert!(
        assert_pid_gone(expected_pid_a).await,
        "canceled running process A is still alive"
    );
    assert!(
        assert_pid_gone(expected_pid_c).await,
        "canceled running process C is still alive"
    );
    assert!(!part_a.exists(), "cancel must remove A partial");
    assert!(!part_b.exists(), "cancel from paused must remove B partial");
    assert!(!part_c.exists(), "cancel must remove C partial");
    assert!(unrelated_part.is_file(), "unrelated .part must be kept");
    assert!(notes.is_file(), "unrelated files must be kept");
    for (video_id, index) in [(VIDEO_A, 1), (VIDEO_B, 2), (VIDEO_C, 3), (VIDEO_D, 4)] {
        assert!(!expected_fake_file(&folder, index, video_id).exists());
    }
    let canceled_jobs = repo.list_by_playlist("PLfetchlyT402Cancel").await.unwrap();
    assert!(
        canceled_jobs
            .iter()
            .all(|job| job.status == DownloadStatus::Canceled)
    );
    assert!(canceled_jobs.iter().all(|job| job.file_path.is_none()
        && job.error_code.is_none()
        && job.finished_at.is_some()));

    let final_summary = wait_for_summary_event(
        &h.events,
        "PLfetchlyT402Cancel",
        |summary| summary.canceled == 4 && summary.running == 0 && summary.queued == 0,
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(final_summary.total, 4);
    assert_eq!(final_summary.overall_progress, Some(0.0));

    // Cancel is idempotent and group retry-failed does not retry canceled items.
    let canceled_again = h
        .service
        .cancel_playlist(&h.manager, "PLfetchlyT402Cancel")
        .await
        .expect("idempotent cancel");
    assert_eq!(canceled_again.canceled, 4);
    let retried = h
        .service
        .retry_failed_playlist(&h.manager, "PLfetchlyT402Cancel")
        .await
        .expect("retry failed on canceled group");
    assert_eq!(retried.canceled, 4);
    assert_eq!(retried.failed, 0);
    assert!(
        repo.list_by_playlist("PLfetchlyT402Cancel")
            .await
            .unwrap()
            .iter()
            .all(|job| job.status == DownloadStatus::Canceled)
    );

    h.finish().await;
}

#[tokio::test]
async fn group_retry_failed_retries_only_failed_items_within_the_retry_bound() {
    let playlist_info = playlist(
        "PLfetchlyT402Retry1",
        "Retry Group",
        vec![
            entry(1, Some(VIDEO_A), "A"),
            entry(2, Some(VIDEO_B), "B"),
            entry(3, Some(VIDEO_C), "C"),
        ],
    );
    let h = setup(
        "group-retry",
        playlist_info,
        HarnessOptions {
            concurrency: Some(3),
            ..HarnessOptions::default()
        },
    )
    .await;
    h.runner.set_failure(VIDEO_A, "private");
    h.runner.set_success(VIDEO_B);
    h.runner.set_failure(VIDEO_C, "network");

    h.service
        .start_playlist(&h.manager, "PLfetchlyT402Retry1", None, FormatPreset::P720)
        .await
        .expect("start playlist");
    let repo = SqliteDownloadsRepository::new(h.pool.clone());
    let jobs = wait_for_jobs(
        &repo,
        "PLfetchlyT402Retry1",
        |jobs| jobs.len() == 3 && jobs.iter().all(|job| job.status.is_terminal()),
        Duration::from_secs(15),
    )
    .await;
    let job_a = jobs
        .iter()
        .find(|job| job.video_id == VIDEO_A)
        .unwrap()
        .clone();
    let job_b = jobs
        .iter()
        .find(|job| job.video_id == VIDEO_B)
        .unwrap()
        .clone();
    let job_c = jobs
        .iter()
        .find(|job| job.video_id == VIDEO_C)
        .unwrap()
        .clone();
    assert_eq!(job_a.status, DownloadStatus::Failed);
    assert_eq!(job_b.status, DownloadStatus::Completed);
    assert_eq!(job_c.status, DownloadStatus::Failed);
    wait_for_summary_event(
        &h.events,
        "PLfetchlyT402Retry1",
        |summary| summary.failed == 2 && summary.completed == 1 && summary.total == 3,
        Duration::from_secs(5),
    )
    .await;

    // A recovers; C keeps failing up to the bounded retry limit (3).
    h.runner.set_success(VIDEO_A);
    let retried = h
        .service
        .retry_failed_playlist(&h.manager, "PLfetchlyT402Retry1")
        .await
        .expect("retry failed group");
    assert_eq!(
        retried.failed + retried.queued + retried.running + retried.completed,
        3
    );
    let after_first_retry = wait_for_jobs(
        &repo,
        "PLfetchlyT402Retry1",
        |jobs| {
            jobs.iter().all(|job| {
                matches!(
                    job.status,
                    DownloadStatus::Completed | DownloadStatus::Failed
                )
            })
        },
        Duration::from_secs(15),
    )
    .await;
    let a_after = after_first_retry
        .iter()
        .find(|job| job.video_id == VIDEO_A)
        .unwrap()
        .clone();
    let b_after = after_first_retry
        .iter()
        .find(|job| job.video_id == VIDEO_B)
        .unwrap()
        .clone();
    let c_after = after_first_retry
        .iter()
        .find(|job| job.video_id == VIDEO_C)
        .unwrap()
        .clone();
    assert_eq!(a_after.status, DownloadStatus::Completed);
    assert_eq!(a_after.retry_count, 1);
    assert_eq!(b_after.status, DownloadStatus::Completed);
    assert_eq!(b_after.retry_count, 0);
    assert_eq!(c_after.status, DownloadStatus::Failed);
    assert_eq!(c_after.retry_count, 1);
    assert_eq!(c_after.error_code, Some(ErrorCode::Network));

    // B completed once and is never retried by the group action.
    assert_eq!(
        statuses_for(&h.events.state_events_for(&job_b.id)),
        vec![
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Completed
        ]
    );

    // Retry C twice more to reach the default bound of 3.
    for expected_retry_count in 2..=3_u32 {
        let summary_now = h
            .service
            .retry_failed_playlist(&h.manager, "PLfetchlyT402Retry1")
            .await
            .expect("retry failed within bound");
        assert_eq!(summary_now.total, 3);
        let settled = wait_for_jobs(
            &repo,
            "PLfetchlyT402Retry1",
            |jobs| {
                jobs.iter().all(|job| {
                    matches!(
                        job.status,
                        DownloadStatus::Completed | DownloadStatus::Failed
                    )
                })
            },
            Duration::from_secs(15),
        )
        .await;
        let c = settled.iter().find(|job| job.video_id == VIDEO_C).unwrap();
        assert_eq!(c.status, DownloadStatus::Failed);
        assert_eq!(c.retry_count, expected_retry_count);
    }

    // The next group retry attempts C, the manager rejects the limit, and the
    // command still succeeds with C left failed (other items unaffected).
    let summary_after_limit = h
        .service
        .retry_failed_playlist(&h.manager, "PLfetchlyT402Retry1")
        .await
        .expect("retry at limit is tolerated");
    assert_eq!(summary_after_limit.failed, 1);
    assert_eq!(summary_after_limit.completed, 2);
    assert_eq!(summary_after_limit.total, 3);
    let c_stored = repo.get(&job_c.id).await.unwrap().unwrap();
    assert_eq!(c_stored.status, DownloadStatus::Failed);
    assert_eq!(c_stored.retry_count, 3);
    assert_eq!(
        h.manager.get_job(&job_a.id).await.unwrap().status,
        DownloadStatus::Completed
    );

    let final_summary = wait_for_summary_event(
        &h.events,
        "PLfetchlyT402Retry1",
        |summary| {
            summary.failed == 1
                && summary.completed == 2
                && summary.total == 3
                && summary.skipped == 0
        },
        Duration::from_secs(5),
    )
    .await;
    let progress = final_summary.overall_progress.unwrap();
    assert!((progress - (2.0 / 3.0)).abs() < 1e-9, "progress={progress}");

    h.finish().await;
}

#[tokio::test]
async fn playlist_jobs_honor_the_global_concurrency_limit_from_settings() {
    for limit in [1_u8, 2_u8] {
        let playlist_info = playlist(
            &format!("PLfetchlyT402Conc{limit}"),
            "Concurrency Playlist",
            vec![
                entry(1, Some(VIDEO_A), "A"),
                entry(2, Some(VIDEO_B), "B"),
                entry(3, Some(VIDEO_C), "C"),
                entry(4, Some(VIDEO_D), "D"),
            ],
        );
        let h = setup(
            &format!("concurrency-{limit}"),
            playlist_info.clone(),
            HarnessOptions {
                concurrency: Some(limit),
                ..HarnessOptions::default()
            },
        )
        .await;
        for id in [VIDEO_A, VIDEO_B, VIDEO_C, VIDEO_D] {
            h.runner.set_slow(id, 25);
        }
        let playlist_id = playlist_info.id.clone();
        h.service
            .start_playlist(&h.manager, &playlist_id, None, FormatPreset::P720)
            .await
            .expect("start playlist");
        let repo = SqliteDownloadsRepository::new(h.pool.clone());
        let jobs = wait_for_jobs(
            &repo,
            &playlist_id,
            |jobs| {
                jobs.len() == 4
                    && jobs
                        .iter()
                        .all(|job| job.status == DownloadStatus::Completed)
            },
            Duration::from_secs(30),
        )
        .await;
        let job_ids: HashSet<String> = jobs.iter().map(|job| job.id.clone()).collect();
        // The DB row is persisted before the completed state event is emitted
        // (after library indexing), so wait for the terminal events before
        // reconstructing the active set from the event log.
        wait_for_terminal_state_events(&h.events, &job_ids, Duration::from_secs(5)).await;

        let mut active: HashSet<String> = HashSet::new();
        let mut max_active = 0usize;
        let mut running_order = Vec::new();
        for event in h.events.state_events() {
            if !job_ids.contains(&event.job.id) {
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
                DownloadStatus::Completed | DownloadStatus::Failed | DownloadStatus::Canceled => {
                    assert!(active.remove(&event.job.id));
                }
                _ => {}
            }
        }
        assert_eq!(
            max_active,
            usize::from(limit),
            "configured concurrency limit must be {limit}"
        );
        assert!(active.is_empty());
        let expected_first = &[VIDEO_A, VIDEO_B, VIDEO_C, VIDEO_D][..usize::from(limit)];
        assert_eq!(&running_order[..usize::from(limit)], expected_first);
        let mut remaining = running_order[usize::from(limit)..].to_vec();
        remaining.sort();
        let mut expected_remaining: Vec<String> = [VIDEO_A, VIDEO_B, VIDEO_C, VIDEO_D]
            [usize::from(limit)..]
            .iter()
            .map(|id| (*id).to_owned())
            .collect();
        expected_remaining.sort();
        assert_eq!(remaining, expected_remaining);

        let folder = folder_for(&h.root(), &playlist_info);
        for (video_id, index) in [(VIDEO_A, 1), (VIDEO_B, 2), (VIDEO_C, 3), (VIDEO_D, 4)] {
            assert_final_file(&folder, &expected_fake_file(&folder, index, video_id));
        }
        wait_for_summary_event(
            &h.events,
            &playlist_id,
            |summary| {
                summary.completed == 4
                    && summary.total == 4
                    && summary.running == 0
                    && summary.queued == 0
            },
            Duration::from_secs(5),
        )
        .await;
        h.finish().await;
    }
}

#[tokio::test]
async fn transaction_integrity_rolls_back_partial_batches_and_metadata() {
    let playlist_info = playlist(
        "PLfetchlyT402Tx0001",
        "Transaction Playlist",
        vec![entry(1, Some(VIDEO_A), "A"), entry(2, Some(VIDEO_B), "B")],
    );
    let h = setup(
        "transaction",
        playlist_info,
        HarnessOptions {
            concurrency: Some(1),
            ..HarnessOptions::default()
        },
    )
    .await;
    let repo = SqliteDownloadsRepository::new(h.pool.clone());

    // Direct transactional batch insert: a duplicate primary key in the second
    // row rolls back the first row too.
    let mut first = seeded_job(VIDEO_A, None, None, DownloadStatus::Queued, None);
    first.id = "11111111-1111-4111-8111-111111111111".to_owned();
    let mut duplicate = seeded_job(VIDEO_B, None, None, DownloadStatus::Queued, None);
    duplicate.id = first.id.clone();
    let error = repo
        .insert_batch(&[first.clone(), duplicate])
        .await
        .expect_err("duplicate primary key must fail the batch");
    assert!(matches!(
        error,
        fetchly_lib::database::DatabaseError::Sqlx(_)
    ));
    assert!(repo.list().await.unwrap().is_empty());
    assert!(repo.get(&first.id).await.unwrap().is_none());

    // Transactional playlist batch: a failing job row (index 0) rolls back the
    // playlist metadata row, group row, and any earlier job rows.
    let metadata = PlaylistBatchMetadata {
        playlist_id: "PLfetchlyT402Tx0001".to_owned(),
        title: "Transaction Playlist".to_owned(),
        uploader: Some("Public Domain Stuff".to_owned()),
        item_count: 2,
        source_url: Some("https://www.youtube.com/playlist?list=PLfetchlyT402Tx0001".to_owned()),
        skipped_count: 1,
        updated_at: "2026-12-21T00:00:00.000Z".to_owned(),
    };
    let good_job = seeded_job(
        VIDEO_A,
        Some("PLfetchlyT402Tx0001"),
        Some(1),
        DownloadStatus::Queued,
        None,
    );
    let mut bad_job = seeded_job(
        VIDEO_B,
        Some("PLfetchlyT402Tx0001"),
        Some(0),
        DownloadStatus::Queued,
        None,
    );
    bad_job.id = Uuid::new_v4().to_string();
    let error = repo
        .insert_playlist_batch(&metadata, &[good_job, bad_job])
        .await
        .expect_err("invalid second job must roll back the batch");
    assert!(matches!(
        error,
        fetchly_lib::database::DatabaseError::InvalidValue {
            field: "playlist_index",
            ..
        }
    ));
    assert!(repo.list().await.unwrap().is_empty());
    assert!(
        repo.get_playlist_group("PLfetchlyT402Tx0001")
            .await
            .unwrap()
            .is_none()
    );
    let playlists = SqlitePlaylistsRepository::new(h.pool.clone());
    assert!(
        playlists
            .get("PLfetchlyT402Tx0001")
            .await
            .unwrap()
            .is_none()
    );

    // Manager validation failure writes nothing and emits no events.
    let invalid_inputs = vec![
        fetchly_lib::services::NewDownloadJob::new(VIDEO_A, FormatPreset::P720)
            .with_dest_dir(h.root())
            .with_playlist("PLfetchlyT402Tx0001", 1),
        fetchly_lib::services::NewDownloadJob::new("short", FormatPreset::P720)
            .with_dest_dir(h.root())
            .with_playlist("PLfetchlyT402Tx0001", 2),
    ];
    let error = h
        .manager
        .create_playlist_jobs_batch(metadata.clone(), invalid_inputs)
        .await
        .expect_err("invalid video ID must reject the batch");
    assert!(matches!(
        error,
        fetchly_lib::services::DownloadManagerError::InvalidVideoId(_)
    ));
    assert!(repo.list().await.unwrap().is_empty());
    assert!(
        repo.get_playlist_group("PLfetchlyT402Tx0001")
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        playlists
            .get("PLfetchlyT402Tx0001")
            .await
            .unwrap()
            .is_none()
    );
    assert!(h.events.events().is_empty());

    // Duplicate re-check inside batch creation rejects atomically.
    repo.insert(&seeded_job(
        VIDEO_A,
        None,
        None,
        DownloadStatus::Queued,
        None,
    ))
    .await
    .unwrap();
    let duplicate_input = vec![
        fetchly_lib::services::NewDownloadJob::new(VIDEO_A, FormatPreset::P720)
            .with_dest_dir(h.root())
            .with_playlist("PLfetchlyT402Tx0001", 1),
    ];
    let error = h
        .manager
        .create_playlist_jobs_batch(metadata.clone(), duplicate_input)
        .await
        .expect_err("duplicate video must reject the batch");
    assert!(matches!(
        error,
        fetchly_lib::services::DownloadManagerError::DuplicateDownload(_)
    ));
    assert_eq!(
        repo.list().await.unwrap().len(),
        1,
        "only seeded row remains"
    );
    assert!(
        repo.get_playlist_group("PLfetchlyT402Tx0001")
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        playlists
            .get("PLfetchlyT402Tx0001")
            .await
            .unwrap()
            .is_none()
    );

    h.finish().await;
}

#[tokio::test]
async fn all_skipped_selection_persists_group_metadata_and_emits_summary_without_jobs() {
    let playlist_info = playlist(
        "PLfetchlyT402SkipAll",
        "All Skipped Playlist",
        vec![
            unavailable_entry(1, "[Deleted video]", "deleted"),
            unavailable_entry(2, "[Private video]", "private"),
        ],
    );
    let h = setup(
        "all-skipped",
        playlist_info.clone(),
        HarnessOptions::default(),
    )
    .await;
    let summary = h
        .service
        .start_playlist(
            &h.manager,
            &playlist_info.id,
            Some(&[1]),
            FormatPreset::P720,
        )
        .await
        .expect("all-skipped start succeeds");
    assert_eq!(summary.total, 1);
    assert_eq!(summary.skipped, 1);
    assert_eq!(summary.queued, 0);
    assert_eq!(summary.completed, 0);
    assert_eq!(summary.overall_progress, Some(1.0));

    let repo = SqliteDownloadsRepository::new(h.pool.clone());
    assert!(
        repo.list_by_playlist(&playlist_info.id)
            .await
            .unwrap()
            .is_empty()
    );
    let group = repo
        .get_playlist_group(&playlist_info.id)
        .await
        .unwrap()
        .expect("group metadata persisted");
    assert_eq!(group.skipped_count, 1);
    let playlists = SqlitePlaylistsRepository::new(h.pool.clone());
    let record = playlists
        .get(&playlist_info.id)
        .await
        .unwrap()
        .expect("playlist metadata persisted");
    assert_eq!(record.title, "All Skipped Playlist");
    assert!(!h.root().exists(), "no folder is created when no job runs");

    let final_summary = wait_for_summary_event(
        &h.events,
        &playlist_info.id,
        |summary| summary.total == 1 && summary.skipped == 1 && summary.completed == 0,
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(final_summary.title.as_deref(), Some("All Skipped Playlist"));
    assert_eq!(h.events.state_events().len(), 0);

    h.finish().await;
}

#[tokio::test]
async fn summary_events_throttle_progress_and_end_with_real_counts() {
    let playlist_info = playlist(
        "PLfetchlyT402Summ01",
        "Summary Events",
        vec![entry(1, Some(VIDEO_A), "A"), entry(2, Some(VIDEO_B), "B")],
    );
    let h = setup(
        "summary-events",
        playlist_info,
        HarnessOptions {
            concurrency: Some(1),
            summary_interval: Some(Duration::from_millis(200)),
            progress_interval: Some(Duration::from_millis(20)),
            ..HarnessOptions::default()
        },
    )
    .await;
    h.runner.set_slow(VIDEO_A, 30);
    h.runner.set_slow(VIDEO_B, 30);

    h.service
        .start_playlist(&h.manager, "PLfetchlyT402Summ01", None, FormatPreset::P720)
        .await
        .expect("start playlist");
    let repo = SqliteDownloadsRepository::new(h.pool.clone());
    let jobs = wait_for_jobs(
        &repo,
        "PLfetchlyT402Summ01",
        |jobs| {
            jobs.len() == 2
                && jobs
                    .iter()
                    .all(|job| job.status == DownloadStatus::Completed)
        },
        Duration::from_secs(20),
    )
    .await;
    let job_ids: HashSet<&str> = jobs.iter().map(|job| job.id.as_str()).collect();

    let final_event = wait_for_summary_event(
        &h.events,
        "PLfetchlyT402Summ01",
        |summary| {
            summary.completed == 2
                && summary.total == 2
                && summary.skipped == 0
                && summary.running == 0
                && summary.queued == 0
        },
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(final_event.overall_progress, Some(1.0));

    let summaries = h.events.summaries_for("PLfetchlyT402Summ01");
    assert!(!summaries.is_empty());
    let state_count = h
        .events
        .state_events()
        .into_iter()
        .filter(|event| job_ids.contains(event.job.id.as_str()))
        .count();
    let progress_count = h
        .events
        .progress_events()
        .into_iter()
        .filter(|event| job_ids.contains(event.job_id.as_str()))
        .count();
    assert!(progress_count >= 2, "expected live progress events");
    assert!(
        summaries.len() < state_count + progress_count,
        "summary events should be coalesced: {} summaries vs {} state + {} progress",
        summaries.len(),
        state_count,
        progress_count
    );

    // Bounded staleness: the last summary stays the accurate final state with
    // no stale lower-count summary arriving afterwards.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let latest = h
        .events
        .summaries_for("PLfetchlyT402Summ01")
        .into_iter()
        .last()
        .expect("summary event");
    assert_eq!(latest.completed, 2);
    assert_eq!(latest.total, 2);
    let queried = h
        .service
        .summary("PLfetchlyT402Summ01")
        .await
        .expect("query summary");
    assert_eq!(queried.completed, 2);
    assert_eq!(queried.total, 2);
    assert_eq!(queried.overall_progress, Some(1.0));

    h.finish().await;
}

#[tokio::test]
async fn app_state_command_helpers_run_playlist_flow_with_fake_engine_metadata() {
    let temp = TempDir::new("app-state-command");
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
    let events = TestEmitter::new();
    let state = AppState::initialize_with(paths, events.clone(), info)
        .await
        .expect("initialize app state");
    let root = temp.path().join("command-root");
    let fake_engine = fake_engine_binary().to_string_lossy().into_owned();
    state
        .settings()
        .update(&SettingsPatch {
            yt_dlp_path: Some(Some(fake_engine.clone())),
            ffmpeg_path: Some(Some(fake_engine)),
            download_dir: Some(Some(root.to_string_lossy().into_owned())),
            concurrency: Some(1),
            ..SettingsPatch::default()
        })
        .await
        .expect("configure fake engine settings");

    let playlist_id = "PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz";
    let summary = start_playlist_download(
        &state,
        "https://www.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz",
        Some(&[1]),
        "720p",
    )
    .await
    .expect("start playlist via command helper");
    assert_eq!(summary.playlist_id, playlist_id);
    assert_eq!(summary.total, 1);
    assert_eq!(summary.skipped, 0);
    assert_eq!(summary.completed + summary.queued + summary.running, 1);

    let repo = SqliteDownloadsRepository::new(state.pool().clone());
    let jobs = wait_for_jobs(
        &repo,
        playlist_id,
        |jobs| jobs.len() == 1 && jobs[0].status == DownloadStatus::Completed,
        Duration::from_secs(20),
    )
    .await;
    let job = &jobs[0];
    assert_eq!(job.video_id, "B-yqjttO1_Q");
    assert_eq!(job.playlist_index, Some(1));
    assert_eq!(job.title, "The Private Life of a Cat (1947)");
    let folder = root.join("Public Domain Short Films [PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz]");
    let final_path = folder.join("001 - Me at the zoo [B-yqjttO1_Q].mp4");
    assert_eq!(
        job.file_path.as_deref(),
        Some(final_path.to_string_lossy().as_ref())
    );
    assert_final_file(&folder, &final_path);

    let queried = get_playlist_summary(&state, playlist_id)
        .await
        .expect("summary query command helper");
    assert_eq!(queried.total, 1);
    assert_eq!(queried.completed, 1);
    assert_eq!(queried.overall_progress, Some(1.0));
    assert_eq!(queried.title.as_deref(), Some("Public Domain Short Films"));
    wait_for_summary_event(
        &events,
        playlist_id,
        |summary| summary.completed == 1 && summary.total == 1,
        Duration::from_secs(5),
    )
    .await;

    // Group actions on a completed group are safe idempotent no-ops.
    for result in [
        pause_playlist_downloads(&state, playlist_id).await,
        resume_playlist_downloads(&state, playlist_id).await,
        cancel_playlist_downloads(&state, playlist_id).await,
        retry_failed_playlist_downloads(&state, playlist_id).await,
    ] {
        let summary = result.expect("no-op group action");
        assert_eq!(summary.total, 1);
        assert_eq!(summary.completed, 1);
        assert_eq!(summary.failed, 0);
        assert_eq!(summary.canceled, 0);
        assert_eq!(summary.paused, 0);
    }
    assert_eq!(
        state.downloads().get_job(&job.id).await.unwrap().status,
        DownloadStatus::Completed
    );

    state.downloads().shutdown().await;
    state.pool().close().await;
}

#[tokio::test]
async fn repository_aggregation_and_summary_tracker_coalesce_updates() {
    let pool = initialize_in_memory().await.expect("in-memory db");
    let repo = SqliteDownloadsRepository::new(pool.clone());
    let metadata = PlaylistBatchMetadata {
        playlist_id: "PLfetchlyT402Repo01".to_owned(),
        title: "Repo Summary".to_owned(),
        uploader: None,
        item_count: 4,
        source_url: None,
        skipped_count: 1,
        updated_at: "2026-12-21T00:00:00.000Z".to_owned(),
    };
    let mut running = seeded_job(
        VIDEO_A,
        Some("PLfetchlyT402Repo01"),
        Some(1),
        DownloadStatus::Running,
        None,
    );
    running.progress = Some(0.5);
    let completed = seeded_job(
        VIDEO_B,
        Some("PLfetchlyT402Repo01"),
        Some(2),
        DownloadStatus::Completed,
        None,
    );
    let failed = seeded_job(
        VIDEO_C,
        Some("PLfetchlyT402Repo01"),
        Some(3),
        DownloadStatus::Failed,
        None,
    );
    repo.insert_playlist_batch(&metadata, &[running.clone(), completed, failed])
        .await
        .expect("insert playlist batch");

    let aggregate = repo
        .aggregate_playlist_jobs("PLfetchlyT402Repo01")
        .await
        .unwrap();
    assert_eq!(aggregate.running, 1);
    assert_eq!(aggregate.completed, 1);
    assert_eq!(aggregate.failed, 1);
    assert_eq!(aggregate.total_jobs(), 3);
    assert!((aggregate.progress_sum - 1.5).abs() < 1e-9);

    let group = repo
        .get_playlist_group("PLfetchlyT402Repo01")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(group.skipped_count, 1);
    assert_eq!(repo.list_playlist_groups().await.unwrap(), vec![group]);
    assert!(
        repo.get_playlist_group("PLmissingGroup001")
            .await
            .unwrap()
            .is_none()
    );

    // Tracker coalesces a burst of progress notifications and flushes an
    // urgent state change promptly.
    let recording = TestEmitter::new();
    let tracker =
        PlaylistSummaryTracker::new(pool.clone(), recording.clone(), Duration::from_millis(500));
    let progress = DownloadProgressEvent {
        job_id: running.id.clone(),
        progress: Some(0.75),
        downloaded_bytes: None,
        total_bytes: None,
        total_bytes_estimate: None,
        speed_bps: None,
        eta_seconds: None,
        stage: None,
    };
    // A burst of progress notifications coalesces into one immediate summary.
    for _ in 0..10 {
        JobEventObserver::on_job_progress(&tracker, Some("PLfetchlyT402Repo01"), &progress);
    }
    let started = Instant::now();
    while recording.summaries_for("PLfetchlyT402Repo01").is_empty() {
        if started.elapsed() > Duration::from_secs(2) {
            panic!("timed out waiting for initial summary event");
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    tokio::time::sleep(Duration::from_millis(60)).await;
    assert_eq!(
        recording.summaries_for("PLfetchlyT402Repo01").len(),
        1,
        "progress burst must coalesce into one summary event"
    );
    // Progress-only refresh is throttled inside the interval.
    JobEventObserver::on_job_progress(&tracker, Some("PLfetchlyT402Repo01"), &progress);
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert_eq!(recording.summaries_for("PLfetchlyT402Repo01").len(), 1);
    // Urgent state refresh flushes promptly with current real counts.
    tracker.schedule_urgent("PLfetchlyT402Repo01");
    let started = Instant::now();
    while recording.summaries_for("PLfetchlyT402Repo01").len() < 2 {
        if started.elapsed() > Duration::from_secs(2) {
            panic!("timed out waiting for urgent summary event");
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let summaries = recording.summaries_for("PLfetchlyT402Repo01");
    let summary = summaries.last().expect("summary event");
    assert_eq!(summary.total, 4);
    assert_eq!(summary.skipped, 1);
    assert_eq!(summary.running, 1);
    assert_eq!(summary.completed, 1);
    assert_eq!(summary.failed, 1);
    assert_eq!(summary.title.as_deref(), Some("Repo Summary"));
    // overall = (running 0.5 + completed 1.0 + skipped 1) / 4 = 0.625
    assert!((summary.overall_progress.unwrap() - 0.625).abs() < 1e-9);

    // Large batches (100+ rows) insert in a single transaction without
    // per-row independent commits.
    let mut bulk = Vec::with_capacity(150);
    for _ in 0..150 {
        bulk.push(seeded_job(
            VIDEO_A,
            None,
            None,
            DownloadStatus::Queued,
            None,
        ));
    }
    repo.insert_batch(&bulk)
        .await
        .expect("insert 150-row batch");
    let all_jobs = repo.list().await.unwrap();
    assert_eq!(all_jobs.len(), 153);
    let bulk_count = all_jobs
        .iter()
        .filter(|job| job.playlist_id.is_none())
        .count();
    assert_eq!(bulk_count, 150);

    pool.close().await;
}
