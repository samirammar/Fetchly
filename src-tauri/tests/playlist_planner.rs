//! Offline integration tests for T-401 playlist planning preview:
//! read-only SQLite duplicate detection, command validation/camelCase output,
//! and the guarantee that preview creates no jobs/rows/events/files and starts
//! no engine process. No test touches the network or invokes real `yt-dlp`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use fetchly_lib::app::AppState;
use fetchly_lib::app::commands::downloads::plan_playlist_preview;
use fetchly_lib::app::events::{AppEvent, EventEmitter, EventError};
use fetchly_lib::app::paths::AppPaths;
use fetchly_lib::repositories::{
    DownloadsRepository, LibraryRepository, SqliteDownloadsRepository, SqliteLibraryRepository,
};
use fetchly_shared::{
    AppInfo, AppSettings, DownloadJob, DownloadStatus, FormatPreset, LibraryItem,
    LibraryItemStatus, PlaylistEntry, PlaylistInfo, PlaylistSkipReason, SettingsPatch,
};
use sqlx::SqlitePool;
use uuid::Uuid;

const PLAYLIST_ID: &str = "PLfetchlyTestPlanner1";
const VIDEO_A: &str = "AAAAAAAAAAA";
const VIDEO_B: &str = "BBBBBBBBBBB";
const VIDEO_C: &str = "CCCCCCCCCCC";
const VIDEO_E: &str = "EEEEEEEEEEE";
const VIDEO_F: &str = "FFFFFFFFFFF";

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("fetchly-t401-{label}-{}", Uuid::new_v4()));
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

#[derive(Default)]
struct CountingEmitter {
    events: AtomicUsize,
}

impl EventEmitter for CountingEmitter {
    fn emit(&self, _event: &AppEvent) -> Result<(), EventError> {
        self.events.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

fn sample_job(
    id: &str,
    video_id: &str,
    status: DownloadStatus,
    file_path: Option<&Path>,
) -> DownloadJob {
    DownloadJob {
        id: id.to_owned(),
        video_id: video_id.to_owned(),
        playlist_id: None,
        playlist_index: None,
        title: "Existing job".to_owned(),
        channel: None,
        duration_seconds: None,
        preset: FormatPreset::P720,
        status,
        progress: None,
        downloaded_bytes: None,
        total_bytes: None,
        speed_bps: None,
        eta_seconds: None,
        dest_dir: Some("/tmp/fetchly-t401-test".to_owned()),
        file_path: file_path.map(|path| path.to_string_lossy().into_owned()),
        error_code: None,
        error_message: None,
        retry_count: 0,
        created_at: "2026-12-21T00:00:00.000Z".to_owned(),
        started_at: None,
        finished_at: None,
    }
}

fn sample_library_item(
    id: &str,
    video_id: &str,
    status: LibraryItemStatus,
    file_path: &Path,
) -> LibraryItem {
    LibraryItem {
        id: id.to_owned(),
        download_id: None,
        video_id: video_id.to_owned(),
        playlist_id: None,
        playlist_title: None,
        playlist_index: None,
        title: "Existing library item".to_owned(),
        channel: None,
        duration_seconds: None,
        file_path: file_path.to_string_lossy().into_owned(),
        file_size_bytes: 10,
        status,
        quality: Some("720p".to_owned()),
        format: Some("mp4".to_owned()),
        downloaded_at: "2026-12-21T00:00:00.000Z".to_owned(),
    }
}

fn entry(
    index: u32,
    video_id: Option<&str>,
    title: &str,
    available: bool,
    unavailable_reason: Option<&str>,
) -> PlaylistEntry {
    PlaylistEntry {
        video_id: video_id.map(str::to_owned),
        index,
        title: title.to_owned(),
        channel: Some("Public Domain Stuff".to_owned()),
        duration_seconds: Some(60 + index),
        available,
        unavailable_reason: unavailable_reason.map(str::to_owned),
    }
}

fn sample_playlist() -> PlaylistInfo {
    PlaylistInfo {
        id: PLAYLIST_ID.to_owned(),
        title: "Public Domain: Short Films".to_owned(),
        channel: Some("Public Domain Stuff".to_owned()),
        item_count: 8,
        entries: vec![
            entry(1, Some(VIDEO_A), "Alpha", true, None),
            entry(2, Some(VIDEO_B), "Beta", true, None),
            entry(3, Some(VIDEO_C), "Gamma", true, None),
            entry(4, None, "[Deleted video]", false, Some("deleted")),
            entry(5, Some(VIDEO_A), "Alpha again", true, None),
            entry(6, Some("bad"), "Broken", true, None),
            entry(7, Some(VIDEO_E), "Library", true, None),
            entry(8, Some(VIDEO_F), "Delta", true, None),
        ],
    }
}

async fn snapshot_database(
    pool: &SqlitePool,
    downloads: &SqliteDownloadsRepository,
    library: &SqliteLibraryRepository,
    state: &AppState,
) -> (Vec<DownloadJob>, Vec<LibraryItem>, AppSettings, [i64; 4]) {
    let jobs = downloads.list().await.expect("list jobs");
    let items = library.list().await.expect("list library");
    let settings = state.settings().load().await.expect("load settings");
    let counts = [
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM settings")
            .fetch_one(pool)
            .await
            .expect("settings count"),
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM playlists")
            .fetch_one(pool)
            .await
            .expect("playlists count"),
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM downloads")
            .fetch_one(pool)
            .await
            .expect("downloads count"),
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM library_items")
            .fetch_one(pool)
            .await
            .expect("library count"),
    ];
    (jobs, items, settings, counts)
}

#[tokio::test]
async fn playlist_plan_preview_skips_duplicates_existing_items_and_never_modifies_state() {
    let temp = TempDir::new("preview");
    let app_data = temp.path().join("app-data");
    let root = temp.path().join("planned-downloads");
    let paths = AppPaths::from_base_dirs(
        app_data,
        temp.path().join("logs"),
        temp.path().join("downloads"),
    );
    let emitter = Arc::new(CountingEmitter::default());
    let state = AppState::initialize_with(
        paths,
        emitter.clone(),
        AppInfo {
            name: "Fetchly".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            identifier: "com.samirammar.fetchly".to_owned(),
        },
    )
    .await
    .expect("initialize app state");

    // Configure a core-managed custom download root and deliberately
    // non-existent engine paths: preview must not resolve or probe engines.
    state
        .settings()
        .update(&SettingsPatch {
            download_dir: Some(Some(root.to_string_lossy().into_owned())),
            yt_dlp_path: Some(Some("/nonexistent/fetchly-t401/yt-dlp".to_owned())),
            ffmpeg_path: Some(Some("/nonexistent/fetchly-t401/ffmpeg".to_owned())),
            ..SettingsPatch::default()
        })
        .await
        .expect("configure settings");

    let existing_dir = temp.path().join("existing-files");
    fs::create_dir_all(&existing_dir).expect("create existing files dir");
    let completed_file = existing_dir.join("completed [CCCCCCCCCCC].mp4");
    fs::write(&completed_file, b"completed").expect("write completed file");
    let library_file = existing_dir.join("library [EEEEEEEEEEE].mp4");
    fs::write(&library_file, b"library").expect("write library file");

    let downloads_repo = SqliteDownloadsRepository::new(state.pool().clone());
    let library_repo = SqliteLibraryRepository::new(state.pool().clone());

    downloads_repo
        .insert(&sample_job(
            "11111111-1111-4111-8111-111111111111",
            VIDEO_B,
            DownloadStatus::Queued,
            None,
        ))
        .await
        .expect("insert active job");
    downloads_repo
        .insert(&sample_job(
            "22222222-2222-4222-8222-222222222222",
            VIDEO_C,
            DownloadStatus::Completed,
            Some(&completed_file),
        ))
        .await
        .expect("insert completed job");
    library_repo
        .insert(&sample_library_item(
            "lib-1",
            VIDEO_E,
            LibraryItemStatus::Available,
            &library_file,
        ))
        .await
        .expect("insert library item");
    // A missing-file library record must not block re-download, and a failed
    // job must not block either; both are covered by planned entries below.
    library_repo
        .insert(&sample_library_item(
            "lib-2",
            VIDEO_F,
            LibraryItemStatus::Available,
            &existing_dir.join("missing-library.mp4"),
        ))
        .await
        .expect("insert missing-path library item");

    let before = snapshot_database(
        &state.pool().clone(),
        &downloads_repo,
        &library_repo,
        &state,
    )
    .await;
    assert_eq!(before.0.len(), 2);
    assert_eq!(before.1.len(), 2);
    assert!(!root.exists(), "preview must not create the download root");
    assert_eq!(emitter.events.load(Ordering::SeqCst), 0);

    let playlist = sample_playlist();
    let plan = plan_playlist_preview(&state, &playlist, None, "720p")
        .await
        .expect("preview plan");

    assert_eq!(plan.playlist_id, PLAYLIST_ID);
    assert_eq!(plan.playlist_title, "Public Domain: Short Films");
    assert_eq!(
        plan.folder_name,
        "Public Domain_ Short Films [PLfetchlyTestPlanner1]"
    );
    assert_eq!(plan.preset, FormatPreset::P720);
    assert_eq!(plan.total_selected, 8);
    assert_eq!(plan.planned_count, 2);
    assert_eq!(plan.skipped_count, 6);

    let planned: Vec<(u32, &str, &str)> = plan
        .items
        .iter()
        .map(|item| (item.index, item.video_id.as_str(), item.file_name.as_str()))
        .collect();
    assert_eq!(
        planned,
        vec![
            (1, VIDEO_A, "001 - Alpha [AAAAAAAAAAA].mp4"),
            // VIDEO_F's library record points to a missing file, so it allows
            // a re-download, and the original index 008 is preserved.
            (8, VIDEO_F, "008 - Delta [FFFFFFFFFFF].mp4"),
        ]
    );
    assert_eq!(
        plan.items[0].output_template,
        "001 - %(title)s [%(id)s].%(ext)s"
    );

    let skipped: Vec<(u32, PlaylistSkipReason, Option<&str>, Option<u32>)> = plan
        .skipped
        .iter()
        .map(|item| {
            (
                item.index,
                item.reason,
                item.unavailable_reason.as_deref(),
                item.duplicate_of_index,
            )
        })
        .collect();
    assert_eq!(
        skipped,
        vec![
            (2, PlaylistSkipReason::ActiveDownload, None, None),
            (3, PlaylistSkipReason::CompletedDownload, None, None),
            (4, PlaylistSkipReason::Unavailable, Some("deleted"), None),
            (5, PlaylistSkipReason::DuplicateInPlaylist, None, Some(1)),
            (6, PlaylistSkipReason::MissingVideoId, None, None),
            (7, PlaylistSkipReason::AlreadyInLibrary, None, None),
        ]
    );
    assert!(!plan.skipped[4].title.is_empty());
    assert!(plan.skipped[4].video_id.is_none());

    let value = serde_json::to_value(&plan).expect("plan serializes");
    assert_eq!(value["playlistId"], PLAYLIST_ID);
    assert_eq!(
        value["folderName"],
        "Public Domain_ Short Films [PLfetchlyTestPlanner1]"
    );
    assert_eq!(value["items"][0]["index"], 1);
    assert_eq!(value["items"][0]["videoId"], VIDEO_A);
    assert_eq!(
        value["items"][0]["outputTemplate"],
        "001 - %(title)s [%(id)s].%(ext)s"
    );
    assert_eq!(value["skipped"][0]["reason"], "activeDownload");
    assert_eq!(value["skipped"][1]["reason"], "completedDownload");
    assert_eq!(value["skipped"][2]["reason"], "unavailable");
    assert_eq!(value["skipped"][2]["unavailableReason"], "deleted");
    assert_eq!(value["skipped"][3]["reason"], "duplicateInPlaylist");
    assert_eq!(value["skipped"][3]["duplicateOfIndex"], 1);
    assert_eq!(value["skipped"][4]["reason"], "missingVideoId");
    assert_eq!(value["skipped"][5]["reason"], "alreadyInLibrary");
    assert_eq!(value["totalSelected"], 8);
    assert_eq!(value["plannedCount"], 2);
    assert_eq!(value["skippedCount"], 6);
    assert!(value.get("downloadRoot").is_none());
    assert!(value.get("destDir").is_none());
    assert!(value.get("outputTemplate").is_none());

    // Partial selection keeps original index numbers/gaps and original order.
    // Duplicate detection only applies within the selected entries (index 5
    // duplicates selected index 1; unselected entries never claim an ID).
    let partial = plan_playlist_preview(&state, &playlist, Some(&[8, 4, 5, 1, 8, 99]), "audioM4a")
        .await
        .expect("partial preview");
    assert_eq!(partial.total_selected, 4);
    assert_eq!(partial.planned_count, 2);
    assert_eq!(partial.skipped_count, 2);
    assert_eq!(partial.preset, FormatPreset::AudioM4a);
    let partial_indexes: Vec<u32> = partial.items.iter().map(|item| item.index).collect();
    assert_eq!(partial_indexes, vec![1, 8]);
    assert_eq!(partial.items[0].file_name, "001 - Alpha [AAAAAAAAAAA].m4a");
    assert_eq!(partial.items[1].file_name, "008 - Delta [FFFFFFFFFFF].m4a");
    let partial_skipped: Vec<u32> = partial.skipped.iter().map(|item| item.index).collect();
    assert_eq!(partial_skipped, vec![4, 5]);
    assert_eq!(
        partial.skipped[1].reason,
        PlaylistSkipReason::DuplicateInPlaylist
    );
    assert_eq!(partial.skipped[1].duplicate_of_index, Some(1));

    // Preview never modified the database, emitted events, created the root,
    // or created any files/folders.
    let after = snapshot_database(
        &state.pool().clone(),
        &downloads_repo,
        &library_repo,
        &state,
    )
    .await;
    assert_eq!(before, after, "preview must not mutate database rows");
    assert_eq!(emitter.events.load(Ordering::SeqCst), 0);
    assert!(!root.exists(), "preview must not create the download root");
    assert_eq!(
        fs::read(&completed_file).expect("completed file intact"),
        b"completed"
    );
    assert_eq!(
        fs::read(&library_file).expect("library file intact"),
        b"library"
    );
    assert!(
        state
            .downloads()
            .list_jobs()
            .await
            .expect("list jobs")
            .len()
            == 2
    );
    assert_eq!(
        fs::read_dir(temp.path()).expect("list temp dir").count(),
        2,
        "only app-data and existing-files directories exist"
    );

    state.pool().close().await;
}
