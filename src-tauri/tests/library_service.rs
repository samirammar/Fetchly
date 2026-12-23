//! Offline integration tests for T-501 (library service and file indexing)
//! using temporary SQLite databases/folders and the workspace
//! `fetchly-fake-engine` binary. No test touches the network or invokes the
//! real `yt-dlp`/`FFmpeg`.
//!
//! Coverage:
//! - Single-video completion through the AppState command helper indexes one
//!   verified library row with file size/path/status/quality/format.
//! - Playlist completion preserves `playlist_id`/`playlist_index` and supports
//!   newest-first listing, playlist filtering, and ordered playlist listing.
//! - Externally deleted files become `missing` without deleting the record and
//!   restore to `available` on verify/list.
//! - Restart persistence and repeated completion indexing never duplicate rows.
//! - SQLite title/channel search (case-insensitive ASCII + Arabic), literal
//!   wildcard handling, validation, and safe error responses without paths.
//! - Record removal deletes only the database row and keeps the file on disk.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use fetchly_lib::app::AppState;
use fetchly_lib::app::commands::downloads::{create_single_download_job, start_playlist_download};
use fetchly_lib::app::commands::library::{
    COMMAND_LIBRARY_LIST, COMMAND_LIBRARY_REMOVE_RECORD, COMMAND_LIBRARY_VERIFY, list_library,
    remove_library_record, verify_library,
};
use fetchly_lib::app::events::{AppEvent, EventEmitter, EventError};
use fetchly_lib::app::paths::AppPaths;
use fetchly_lib::database::initialize_in_memory;
use fetchly_lib::repositories::{DownloadsRepository, SqliteDownloadsRepository};
use fetchly_lib::services::LibraryService;
use fetchly_shared::{
    ApiError, AppInfo, DownloadJob, DownloadStatus, ErrorCode, FormatPreset, LibraryItem,
    LibraryItemStatus, SettingsPatch,
};
use uuid::Uuid;

const SAMPLE_SIZE: u64 = 52_696;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("fetchly-t501-{label}-{}", Uuid::new_v4()));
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
}

impl EventEmitter for TestEmitter {
    fn emit(&self, event: &AppEvent) -> Result<(), EventError> {
        self.events.lock().expect("events lock").push(event.clone());
        Ok(())
    }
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

async fn configure_fake_engine(state: &AppState, root: &Path) {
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
}

async fn initialized_state(temp: &TempDir, emitter: Arc<TestEmitter>) -> AppState {
    AppState::initialize_with(paths_for(temp), emitter, app_info())
        .await
        .expect("initialize app state")
}

async fn wait_for_job(
    state: &AppState,
    job_id: &str,
    expected: DownloadStatus,
    timeout: Duration,
) -> DownloadJob {
    let deadline = Instant::now() + timeout;
    loop {
        let job = state
            .downloads()
            .get_job(job_id)
            .await
            .expect("load download job");
        if job.status == expected {
            return job;
        }
        if Instant::now() >= deadline {
            panic!(
                "timed out waiting for job {job_id} to reach {expected:?}; last status {:?}",
                job.status
            );
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn wait_for_playlist_jobs(
    state: &AppState,
    playlist_id: &str,
    expected_count: usize,
    timeout: Duration,
) -> Vec<DownloadJob> {
    let repo = SqliteDownloadsRepository::new(state.pool().clone());
    let deadline = Instant::now() + timeout;
    loop {
        let jobs = repo
            .list_by_playlist(playlist_id)
            .await
            .expect("list playlist jobs");
        if jobs.len() == expected_count
            && jobs
                .iter()
                .all(|job| job.status == DownloadStatus::Completed)
        {
            return jobs;
        }
        if Instant::now() >= deadline {
            panic!(
                "timed out waiting for {expected_count} completed playlist jobs; last: {:?}",
                jobs.iter()
                    .map(|job| (job.playlist_index, job.status))
                    .collect::<Vec<_>>()
            );
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn wait_for_library(
    state: &AppState,
    expected_count: usize,
    timeout: Duration,
) -> Vec<LibraryItem> {
    let deadline = Instant::now() + timeout;
    loop {
        let items = state
            .library()
            .list(None, None)
            .await
            .expect("list library items");
        if items.len() >= expected_count {
            return items;
        }
        if Instant::now() >= deadline {
            panic!(
                "timed out waiting for {expected_count} library items; saw {}",
                items.len()
            );
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn completed_job(
    video_id: &str,
    title: &str,
    channel: Option<&str>,
    duration_seconds: Option<u32>,
    preset: FormatPreset,
    file_path: &Path,
    finished_at: &str,
) -> DownloadJob {
    DownloadJob {
        id: Uuid::new_v4().to_string(),
        video_id: video_id.to_owned(),
        playlist_id: None,
        playlist_index: None,
        title: title.to_owned(),
        channel: channel.map(str::to_owned),
        duration_seconds,
        preset,
        status: DownloadStatus::Completed,
        progress: Some(1.0),
        downloaded_bytes: None,
        total_bytes: None,
        speed_bps: None,
        eta_seconds: None,
        dest_dir: file_path
            .parent()
            .map(|path| path.to_string_lossy().into_owned()),
        file_path: Some(file_path.to_string_lossy().into_owned()),
        error_code: None,
        error_message: None,
        retry_count: 0,
        created_at: finished_at.to_owned(),
        started_at: Some(finished_at.to_owned()),
        finished_at: Some(finished_at.to_owned()),
    }
}

async fn shutdown(state: AppState) {
    state.downloads().shutdown().await;
    state.pool().close().await;
}

#[tokio::test]
async fn single_download_completion_appears_once_in_library_with_verified_fields() {
    let temp = TempDir::new("single");
    let emitter = TestEmitter::new();
    let state = initialized_state(&temp, emitter).await;
    let root = temp.path().join("single-root");
    configure_fake_engine(&state, &root).await;

    let job = create_single_download_job(
        state.downloads(),
        "https://www.youtube.com/watch?v=AAAAAAAAAAA",
        "720p",
    )
    .await
    .expect("start single download");
    let completed = wait_for_job(
        &state,
        &job.id,
        DownloadStatus::Completed,
        Duration::from_secs(20),
    )
    .await;
    let final_path = completed.file_path.clone().expect("completed final path");
    assert_eq!(
        fs::read(&final_path).expect("read final file"),
        sample_mp4()
    );
    assert_eq!(fs::metadata(&final_path).unwrap().len(), SAMPLE_SIZE);

    let items = wait_for_library(&state, 1, Duration::from_secs(5)).await;
    assert_eq!(items.len(), 1);
    let item = &items[0];
    assert!(Uuid::parse_str(&item.id).is_ok());
    assert_eq!(item.download_id.as_deref(), Some(job.id.as_str()));
    assert_eq!(item.video_id, "AAAAAAAAAAA");
    assert_eq!(item.playlist_id, None);
    assert_eq!(item.playlist_index, None);
    assert_eq!(item.title, "AAAAAAAAAAA");
    assert_eq!(item.channel, None);
    assert_eq!(item.duration_seconds, None);
    assert_eq!(item.file_path, final_path);
    assert_eq!(item.file_size_bytes, SAMPLE_SIZE);
    assert_eq!(item.status, LibraryItemStatus::Available);
    assert_eq!(item.quality.as_deref(), Some("720p"));
    assert_eq!(item.format.as_deref(), Some("mp4"));
    assert_eq!(item.downloaded_at, completed.finished_at.clone().unwrap());
    assert!(!item.downloaded_at.is_empty());

    // Exactly one persisted row exists; command helpers return it.
    let repo = SqliteDownloadsRepository::new(state.pool().clone());
    assert_eq!(repo.list().await.unwrap().len(), 1);
    let listed = list_library(&state, None, None).await.unwrap();
    assert_eq!(listed, vec![item.clone()]);
    assert_eq!(verify_library(&state).await.unwrap(), vec![item.clone()]);

    // Repeated completion indexing is idempotent and preserves the row ID.
    let reindexed = state
        .library()
        .index_completed_job(&completed)
        .await
        .expect("re-index completed job");
    assert_eq!(reindexed, *item);
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM library_items")
        .fetch_one(state.pool())
        .await
        .unwrap();
    assert_eq!(count, 1);

    shutdown(state).await;
}

#[tokio::test]
async fn playlist_completion_preserves_metadata_and_supports_search_filter_and_order() {
    let temp = TempDir::new("playlist");
    let emitter = TestEmitter::new();
    let state = initialized_state(&temp, emitter).await;
    let root = temp.path().join("playlist-root");
    configure_fake_engine(&state, &root).await;

    let playlist_id = "PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz";
    let summary = start_playlist_download(&state, playlist_id, Some(&[3, 1]), "720p")
        .await
        .expect("start partial playlist download");
    assert_eq!(summary.playlist_id, playlist_id);
    assert_eq!(summary.total, 2);
    assert_eq!(summary.skipped, 0);

    let jobs = wait_for_playlist_jobs(&state, playlist_id, 2, Duration::from_secs(25)).await;
    let mut job_indexes: Vec<u32> = jobs.iter().filter_map(|job| job.playlist_index).collect();
    job_indexes.sort_unstable();
    assert_eq!(job_indexes, vec![1, 3]);

    let items = wait_for_library(&state, 2, Duration::from_secs(5)).await;
    assert_eq!(items.len(), 2);
    for item in &items {
        assert_eq!(item.playlist_id.as_deref(), Some(playlist_id));
        assert_eq!(
            item.playlist_title.as_deref(),
            Some("Public Domain Short Films"),
            "library rows join the stored playlist title"
        );
        assert!(matches!(item.playlist_index, Some(1) | Some(3)));
        assert_eq!(item.quality.as_deref(), Some("720p"));
        assert_eq!(item.format.as_deref(), Some("mp4"));
        assert_eq!(item.status, LibraryItemStatus::Available);
        assert_eq!(item.file_size_bytes, SAMPLE_SIZE);
        assert_eq!(
            item.channel.as_deref(),
            Some("Public Domain Stuff"),
            "playlist entry channel should be mapped"
        );
        assert!(Path::new(&item.file_path).is_file());
        assert!(Path::new(&item.file_path).starts_with(&root));
        assert_eq!(fs::metadata(&item.file_path).unwrap().len(), SAMPLE_SIZE);
        assert!(item.downloaded_at.ends_with('Z'));
    }
    let by_index = |index: u32| {
        items
            .iter()
            .find(|item| item.playlist_index == Some(index))
            .expect("item for playlist index")
    };
    let first = by_index(1);
    let third = by_index(3);
    assert_eq!(first.video_id, "B-yqjttO1_Q");
    assert_eq!(first.title, "The Private Life of a Cat (1947)");
    assert_eq!(first.duration_seconds, Some(1322));
    assert_eq!(third.video_id, "Xf7gMgah3W0");
    assert_eq!(third.title, "3rd Ave. El (1955)");
    assert_eq!(third.duration_seconds, Some(635));

    // Newest-first list is ordered by downloaded_at descending.
    let newest_first = list_library(&state, None, None).await.unwrap();
    assert_eq!(newest_first.len(), 2);
    for pair in newest_first.windows(2) {
        assert!(
            pair[0].downloaded_at >= pair[1].downloaded_at,
            "list must be newest first: {} < {}",
            pair[0].downloaded_at,
            pair[1].downloaded_at
        );
    }

    // Playlist filter returns only that playlist; ordered listing sorts by
    // original playlist index.
    let filtered = list_library(&state, None, Some(playlist_id))
        .await
        .expect("filter by playlist");
    assert_eq!(filtered.len(), 2);
    assert!(
        filtered
            .iter()
            .all(|item| item.playlist_id.as_deref() == Some(playlist_id))
    );
    assert!(
        filtered
            .iter()
            .all(|item| item.playlist_title.as_deref() == Some("Public Domain Short Films"))
    );
    assert!(
        list_library(&state, None, Some("PLfetchlyTestSmall01"))
            .await
            .unwrap()
            .is_empty()
    );
    let ordered = state
        .library()
        .list_by_playlist(playlist_id)
        .await
        .expect("ordered playlist listing");
    let ordered_indexes: Vec<u32> = ordered
        .iter()
        .filter_map(|item| item.playlist_index)
        .collect();
    assert_eq!(ordered_indexes, vec![1, 3]);
    assert!(
        ordered
            .iter()
            .all(|item| item.playlist_title.as_deref() == Some("Public Domain Short Films"))
    );

    // Search by title/channel runs against stored SQLite data and combines with
    // the playlist filter.
    let by_title = list_library(&state, Some("3rd ave"), Some(playlist_id))
        .await
        .unwrap();
    assert_eq!(by_title.len(), 1);
    assert_eq!(by_title[0].playlist_index, Some(3));
    let by_title_case = list_library(&state, Some("PRIVATE LIFE"), Some(playlist_id))
        .await
        .unwrap();
    assert_eq!(by_title_case.len(), 1);
    assert_eq!(by_title_case[0].playlist_index, Some(1));
    let by_channel = list_library(&state, Some("public domain stuff"), None)
        .await
        .unwrap();
    assert_eq!(by_channel.len(), 2);

    shutdown(state).await;
}

#[tokio::test]
async fn externally_deleted_file_becomes_missing_and_restores_on_verify() {
    let temp = TempDir::new("missing");
    let emitter = TestEmitter::new();
    let state = initialized_state(&temp, emitter).await;
    let root = temp.path().join("missing-root");
    configure_fake_engine(&state, &root).await;

    let job = create_single_download_job(state.downloads(), "BBBBBBBBBBB", "480p")
        .await
        .expect("start download");
    let completed = wait_for_job(
        &state,
        &job.id,
        DownloadStatus::Completed,
        Duration::from_secs(20),
    )
    .await;
    let items = wait_for_library(&state, 1, Duration::from_secs(5)).await;
    let item = items[0].clone();
    let final_path = completed.file_path.expect("final path");
    assert_eq!(item.file_path, final_path);
    assert_eq!(item.status, LibraryItemStatus::Available);

    // Externally delete the file: list/verify flag it missing without removing
    // the database record or touching other data.
    fs::remove_file(&final_path).expect("delete downloaded file externally");
    let listed = list_library(&state, None, None).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, item.id);
    assert_eq!(listed[0].file_path, final_path);
    assert_eq!(listed[0].status, LibraryItemStatus::Missing);
    assert_eq!(listed[0].file_size_bytes, 0);
    assert_eq!(listed[0].download_id, item.download_id);
    assert_eq!(listed[0].title, item.title);

    let verified = verify_library(&state).await.unwrap();
    assert_eq!(verified.len(), 1);
    assert_eq!(verified[0].status, LibraryItemStatus::Missing);
    assert_eq!(verified[0].id, item.id);
    let stored = state
        .library()
        .get(&item.id)
        .await
        .expect("get record")
        .expect("record retained");
    assert_eq!(stored.status, LibraryItemStatus::Missing);
    assert_eq!(stored.file_size_bytes, 0);

    // Restoring the file makes verify/list report it available again with its
    // actual size.
    let restored_bytes = b"restored media bytes";
    fs::write(&final_path, restored_bytes).expect("restore file");
    let verified = verify_library(&state).await.unwrap();
    assert_eq!(verified.len(), 1);
    assert_eq!(verified[0].id, item.id);
    assert_eq!(verified[0].status, LibraryItemStatus::Available);
    assert_eq!(verified[0].file_size_bytes, restored_bytes.len() as u64);
    let listed = list_library(&state, None, None).await.unwrap();
    assert_eq!(listed[0].status, LibraryItemStatus::Available);
    assert_eq!(listed[0].file_size_bytes, restored_bytes.len() as u64);

    shutdown(state).await;
}

#[tokio::test]
async fn restart_preserves_library_rows_and_repeated_completion_never_duplicates() {
    let temp = TempDir::new("restart");
    let paths = paths_for(&temp);
    let emitter = TestEmitter::new();
    let state = AppState::initialize_with(paths.clone(), emitter.clone(), app_info())
        .await
        .expect("initialize app state");
    let root = temp.path().join("restart-root");
    configure_fake_engine(&state, &root).await;

    let job = create_single_download_job(state.downloads(), "CCCCCCCCCCC", "360p")
        .await
        .expect("start download");
    let completed = wait_for_job(
        &state,
        &job.id,
        DownloadStatus::Completed,
        Duration::from_secs(20),
    )
    .await;
    let items = wait_for_library(&state, 1, Duration::from_secs(5)).await;
    assert_eq!(items.len(), 1);
    let item = items[0].clone();
    assert_eq!(item.status, LibraryItemStatus::Available);
    let final_path = completed.file_path.clone().expect("final path");
    assert!(Path::new(&final_path).is_file());

    shutdown(state).await;
    drop(emitter);

    // Restart on the same database/paths: the library row persists, nothing
    // auto-starts, and no events are emitted.
    let emitter2 = TestEmitter::new();
    let restarted = AppState::initialize_with(paths, emitter2.clone(), app_info())
        .await
        .expect("reinitialize app state");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(
        emitter2.events().is_empty(),
        "restart must not auto-start jobs or emit events"
    );
    let listed = list_library(&restarted, None, None).await.unwrap();
    assert_eq!(listed, vec![item.clone()]);
    let jobs = restarted.downloads().list_jobs().await.unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].id, job.id);
    assert_eq!(jobs[0].status, DownloadStatus::Completed);

    // Repeated completion indexing after restart updates the same row.
    let reindexed = restarted
        .library()
        .index_completed_job(&jobs[0])
        .await
        .expect("re-index after restart");
    assert_eq!(reindexed.id, item.id);
    assert_eq!(reindexed.file_path, item.file_path);
    assert_eq!(
        restarted.library().verify().await.unwrap(),
        vec![item.clone()]
    );
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM library_items")
        .fetch_one(restarted.pool())
        .await
        .unwrap();
    assert_eq!(count, 1);

    shutdown(restarted).await;
}

#[tokio::test]
async fn search_handles_case_arabic_and_literal_wildcards_and_order_is_newest_first() {
    let pool = initialize_in_memory().await.expect("in-memory db");
    let downloads = SqliteDownloadsRepository::new(pool.clone());
    let service = LibraryService::new(pool.clone());
    let temp = TempDir::new("search");
    let root = temp.path();
    let file_one = root.join("one.mp4");
    let file_two = root.join("two.M4A");
    let file_three = root.join("three.mp4");
    fs::write(&file_one, b"one-1").unwrap();
    fs::write(&file_two, b"two-22").unwrap();
    fs::write(&file_three, b"three-333").unwrap();

    let job_one = completed_job(
        "AAAAAAAAAAA",
        "The 100% Real Video",
        Some("Alpha Channel"),
        Some(10),
        FormatPreset::P720,
        &file_one,
        "2026-12-21T00:00:01.000Z",
    );
    let job_two = completed_job(
        "BBBBBBBBBBB",
        "فيديو تجريبي",
        Some("قناة عربية"),
        Some(20),
        FormatPreset::AudioM4a,
        &file_two,
        "2026-12-21T00:00:03.000Z",
    );
    let job_three = completed_job(
        "CCCCCCCCCCC",
        "Under_score Test",
        Some("Beta"),
        Some(30),
        FormatPreset::P1080,
        &file_three,
        "2026-12-21T00:00:02.000Z",
    );
    for job in [&job_one, &job_two, &job_three] {
        downloads.insert(job).await.expect("insert completed job");
    }
    let item_one = service.index_completed_job(&job_one).await.unwrap();
    let item_two = service.index_completed_job(&job_two).await.unwrap();
    let item_three = service.index_completed_job(&job_three).await.unwrap();

    assert_eq!(item_one.quality.as_deref(), Some("720p"));
    assert_eq!(item_one.format.as_deref(), Some("mp4"));
    assert_eq!(item_one.file_size_bytes, 5);
    assert_eq!(item_one.channel.as_deref(), Some("Alpha Channel"));
    assert_eq!(item_one.duration_seconds, Some(10));
    assert_eq!(item_two.quality.as_deref(), Some("audioM4a"));
    assert_eq!(item_two.format.as_deref(), Some("m4a"));
    assert_eq!(item_two.file_size_bytes, 6);
    assert_eq!(item_three.quality.as_deref(), Some("1080p"));

    // Newest first: job_two (00:03), job_three (00:02), job_one (00:01).
    let all = service.list(None, None).await.unwrap();
    let ids: Vec<&str> = all.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            item_two.id.as_str(),
            item_three.id.as_str(),
            item_one.id.as_str()
        ]
    );
    assert_eq!(service.list(Some("   "), None).await.unwrap().len(), 3);
    assert_eq!(service.list(Some(""), None).await.unwrap().len(), 3);

    // ASCII case-insensitive title and channel search.
    assert_eq!(
        service
            .list(Some("real"), None)
            .await
            .unwrap()
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        vec![item_one.id.as_str()]
    );
    assert_eq!(
        service
            .list(Some("  ALPHA CHANNEL  "), None)
            .await
            .unwrap()
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        vec![item_one.id.as_str()]
    );

    // Arabic substring search in title and channel.
    assert_eq!(
        service
            .list(Some("فيديو"), None)
            .await
            .unwrap()
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        vec![item_two.id.as_str()]
    );
    assert_eq!(
        service
            .list(Some("عربية"), None)
            .await
            .unwrap()
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        vec![item_two.id.as_str()]
    );

    // SQL wildcard characters are matched literally, not as wildcards.
    assert_eq!(
        service
            .list(Some("%"), None)
            .await
            .unwrap()
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        vec![item_one.id.as_str()]
    );
    assert_eq!(
        service
            .list(Some("_"), None)
            .await
            .unwrap()
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        vec![item_three.id.as_str()]
    );
    assert!(
        service
            .list(Some("no such title"), None)
            .await
            .unwrap()
            .is_empty()
    );

    // Validation errors map to safe API errors with no echoed input or paths.
    let too_long = "x".repeat(201);
    let error: ApiError = service
        .list(Some(&too_long), None)
        .await
        .unwrap_err()
        .into();
    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert_eq!(
        error.details.as_deref(),
        Some("query: search query must be at most 200 characters")
    );
    let error: ApiError = service
        .list(Some("bad\nquery"), None)
        .await
        .unwrap_err()
        .into();
    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert_eq!(
        error.details.as_deref(),
        Some("query: search query must not contain control characters")
    );
    let error: ApiError = service.list(None, Some("short")).await.unwrap_err().into();
    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert_eq!(
        error.details.as_deref(),
        Some("playlist_id: YouTube playlist ID is invalid")
    );
    let serialized = serde_json::to_string(&(error, &too_long)).unwrap();
    assert!(!serialized.contains(root.to_string_lossy().as_ref()));
    assert!(!serialized.contains("short"));

    // Externally removed file becomes missing while latest order is preserved.
    fs::remove_file(&file_three).unwrap();
    let after_delete = service.list(None, None).await.unwrap();
    assert_eq!(after_delete.len(), 3);
    let missing = after_delete
        .iter()
        .find(|item| item.id == item_three.id)
        .expect("missing record retained");
    assert_eq!(missing.status, LibraryItemStatus::Missing);
    assert_eq!(missing.file_size_bytes, 0);
    assert_eq!(
        after_delete
            .iter()
            .filter(|item| item.status == LibraryItemStatus::Available)
            .count(),
        2
    );

    // Removing a record deletes only the DB row; the file stays on disk.
    service
        .remove_record(&item_two.id)
        .await
        .expect("remove record");
    assert!(
        file_two.is_file(),
        "removing a record must not delete the file"
    );
    assert!(service.get(&item_two.id).await.unwrap().is_none());
    let missing_error: ApiError = service
        .remove_record(&item_two.id)
        .await
        .unwrap_err()
        .into();
    assert_eq!(missing_error.code, ErrorCode::NotFound);
    assert_eq!(missing_error.details, None);

    pool.close().await;
}

#[tokio::test]
async fn command_helpers_validate_inputs_and_database_failures_stay_safe() {
    let temp = TempDir::new("commands");
    let emitter = TestEmitter::new();
    let state = initialized_state(&temp, emitter).await;
    let root = temp.path().join("command-root");

    assert_eq!(COMMAND_LIBRARY_LIST, "library_list");
    assert_eq!(COMMAND_LIBRARY_VERIFY, "library_verify");
    assert_eq!(COMMAND_LIBRARY_REMOVE_RECORD, "library_remove_record");

    assert!(list_library(&state, None, None).await.unwrap().is_empty());
    assert!(verify_library(&state).await.unwrap().is_empty());

    let error = list_library(&state, Some("secret\nquery"), None)
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert_eq!(
        error.details.as_deref(),
        Some("query: search query must not contain control characters")
    );
    assert!(!serde_json::to_string(&error).unwrap().contains("secret"));

    let error = list_library(&state, None, Some("bad playlist"))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert_eq!(
        error.details.as_deref(),
        Some("playlist_id: YouTube playlist ID is invalid")
    );
    assert!(
        !serde_json::to_string(&error)
            .unwrap()
            .contains("bad playlist")
    );

    let error = remove_library_record(&state, "not-a-uuid\nsecret")
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert_eq!(
        error.details.as_deref(),
        Some("item_id: invalid library item ID")
    );
    assert!(!serde_json::to_string(&error).unwrap().contains("secret"));

    let missing_id = "44444444-4444-4444-8444-444444444444";
    let error = remove_library_record(&state, missing_id).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    assert_eq!(error.details, None);

    // Simulated database failure maps to a safe error with no raw path/SQL.
    let final_path = root.to_string_lossy().into_owned();
    drop(root);
    state.downloads().shutdown().await;
    state.pool().close().await;
    let error = list_library(&state, None, None).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::DatabaseError);
    assert_eq!(error.details, None);
    let serialized = serde_json::to_string(&error).unwrap();
    assert!(!serialized.contains(&final_path));
    assert!(!serialized.contains("sqlite"));
}
