//! Offline integration tests for T-304 quality-aware output planning: safe
//! naming/path guard, conflict avoidance, duplicate detection backed by SQLite
//! repositories, and wiring into the T-303 download manager. Tests use
//! temporary databases/folders and the workspace `fetchly-fake-engine`; no test
//! touches the network or invokes real `yt-dlp`/`FFmpeg`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use fetchly_lib::adapters::download_engine::{DownloadEngineAdapter, DownloadRequest};
use fetchly_lib::adapters::process_runner::TokioProcessRunner;
use fetchly_lib::app::events::NoopEventEmitter;
use fetchly_lib::app::paths::AppPaths;
use fetchly_lib::database::{initialize_app_database, initialize_in_memory};
use fetchly_lib::repositories::{
    DownloadsRepository, LibraryRepository, SqliteDownloadsRepository, SqliteLibraryRepository,
    SqliteSettingsRepository,
};
use fetchly_lib::services::SettingsService;
use fetchly_lib::services::download_manager::{
    DownloadManager, DownloadManagerError, NewDownloadJob,
};
use fetchly_lib::services::output_planner::{
    self, DuplicateCheck, DuplicateReason, check_duplicate_in_repositories, plan_output_template,
    plan_playlist_entry, plan_single_video, verify_within_root,
};
use fetchly_shared::{
    ApiError, DownloadJob, DownloadStatus, ErrorCode, FormatPreset, LibraryItem, LibraryItemStatus,
};
use sqlx::SqlitePool;
use uuid::Uuid;

const VIDEO_ID: &str = "jNQXAC9IVRw";
const VIDEO_B: &str = "BBBBBBBBBBB";
const VIDEO_C: &str = "CCCCCCCCCCC";

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("fetchly-t304-{label}-{}", Uuid::new_v4()));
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

fn fake_download_job(
    video_id: &str,
    status: DownloadStatus,
    dest_dir: &Path,
    file_path: Option<&Path>,
) -> DownloadJob {
    DownloadJob {
        id: Uuid::new_v4().to_string(),
        video_id: video_id.to_owned(),
        playlist_id: None,
        playlist_index: None,
        title: "Test video".to_owned(),
        channel: None,
        duration_seconds: None,
        preset: FormatPreset::P720,
        status,
        progress: None,
        downloaded_bytes: None,
        total_bytes: None,
        speed_bps: None,
        eta_seconds: None,
        dest_dir: Some(dest_dir.to_string_lossy().into_owned()),
        file_path: file_path.map(|path| path.to_string_lossy().into_owned()),
        error_code: None,
        error_message: None,
        retry_count: 0,
        created_at: "2026-12-21T00:00:00.000Z".to_owned(),
        started_at: None,
        finished_at: None,
    }
}

fn sample_library_item(video_id: &str, status: LibraryItemStatus, file_path: &Path) -> LibraryItem {
    LibraryItem {
        id: Uuid::new_v4().to_string(),
        download_id: None,
        video_id: video_id.to_owned(),
        playlist_id: None,
        playlist_title: None,
        playlist_index: None,
        title: "Test video".to_owned(),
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

struct ManagerHarness {
    temp: TempDir,
    pool: SqlitePool,
    manager: DownloadManager,
}

impl ManagerHarness {
    async fn new(label: &str) -> Self {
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
        let manager =
            DownloadManager::new(pool.clone(), settings, paths, Arc::new(NoopEventEmitter))
                .with_yt_dlp_binary(fake_engine_binary())
                .with_ffmpeg_path(fake_engine_binary());
        Self {
            temp,
            pool,
            manager,
        }
    }

    async fn finish(self) {
        self.manager.shutdown().await;
        self.pool.close().await;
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

#[tokio::test]
async fn duplicate_check_reads_repositories_and_existing_files() {
    let temp = TempDir::new("duplicates");
    let pool = initialize_in_memory().await.expect("in-memory database");
    let downloads = SqliteDownloadsRepository::new(pool.clone());
    let library = SqliteLibraryRepository::new(pool.clone());
    let root = temp.path().join("downloads");
    fs::create_dir_all(&root).expect("create root");

    let file_b = root.join("completed.mp4");
    fs::write(&file_b, b"completed").expect("write completed file");
    downloads
        .insert(&fake_download_job(
            VIDEO_B,
            DownloadStatus::Completed,
            &root,
            Some(&file_b),
        ))
        .await
        .expect("insert completed job");

    let file_c = root.join("missing.mp4");
    downloads
        .insert(&fake_download_job(
            VIDEO_C,
            DownloadStatus::Completed,
            &root,
            Some(&file_c),
        ))
        .await
        .expect("insert completed job with missing file");

    let queued_row = fake_download_job(VIDEO_ID, DownloadStatus::Queued, &root, None);
    downloads
        .insert(&queued_row)
        .await
        .expect("insert queued job");

    let failed = fake_download_job("DDDDDDDDDDD", DownloadStatus::Failed, &root, None);
    downloads.insert(&failed).await.expect("insert failed job");
    let canceled = fake_download_job("EEEEEEEEEEE", DownloadStatus::Canceled, &root, None);
    downloads
        .insert(&canceled)
        .await
        .expect("insert canceled job");

    let library_file = root.join("library-owned.mp4");
    fs::write(&library_file, b"library").expect("write library file");
    let library_item =
        sample_library_item("FFFFFFFFFFF", LibraryItemStatus::Available, &library_file);
    library
        .insert(&library_item)
        .await
        .expect("insert library item");
    let missing_library = sample_library_item(
        "GGGGGGGGGGG",
        LibraryItemStatus::Available,
        &root.join("library-missing.mp4"),
    );
    library
        .insert(&missing_library)
        .await
        .expect("insert missing-path library item");

    assert_eq!(
        check_duplicate_in_repositories(&downloads, &library, VIDEO_ID)
            .await
            .expect("duplicate check"),
        DuplicateCheck::Blocked(DuplicateReason::ActiveDownload)
    );
    assert_eq!(
        check_duplicate_in_repositories(&downloads, &library, VIDEO_B)
            .await
            .expect("duplicate check"),
        DuplicateCheck::Blocked(DuplicateReason::CompletedDownload)
    );
    assert_eq!(
        check_duplicate_in_repositories(&downloads, &library, VIDEO_C)
            .await
            .expect("duplicate check"),
        DuplicateCheck::Allowed,
        "completed job whose file is missing allows re-download"
    );
    assert_eq!(
        check_duplicate_in_repositories(&downloads, &library, "DDDDDDDDDDD")
            .await
            .expect("duplicate check"),
        DuplicateCheck::Allowed
    );
    assert_eq!(
        check_duplicate_in_repositories(&downloads, &library, "EEEEEEEEEEE")
            .await
            .expect("duplicate check"),
        DuplicateCheck::Allowed
    );
    assert_eq!(
        check_duplicate_in_repositories(&downloads, &library, "FFFFFFFFFFF")
            .await
            .expect("duplicate check"),
        DuplicateCheck::Blocked(DuplicateReason::LibraryItem)
    );
    assert_eq!(
        check_duplicate_in_repositories(&downloads, &library, "GGGGGGGGGGG")
            .await
            .expect("duplicate check"),
        DuplicateCheck::Allowed,
        "library record with a missing file allows re-download"
    );

    // Removing the completed file or marking the library item missing opens
    // the video for a fresh download.
    fs::remove_file(&file_b).expect("remove completed file");
    assert_eq!(
        check_duplicate_in_repositories(&downloads, &library, VIDEO_B)
            .await
            .expect("duplicate check"),
        DuplicateCheck::Allowed
    );
    library
        .update_status(&library_item.id, LibraryItemStatus::Missing)
        .await
        .expect("mark missing");
    assert_eq!(
        check_duplicate_in_repositories(&downloads, &library, "FFFFFFFFFFF")
            .await
            .expect("duplicate check"),
        DuplicateCheck::Allowed
    );

    pool.close().await;
}

#[tokio::test]
async fn planner_and_fake_engine_avoid_conflicts_and_write_inside_planned_folders() {
    let temp = TempDir::new("planner-engine");
    let root = temp.path().join("planned-root");
    fs::create_dir_all(&root).expect("create root");
    let adapter = DownloadEngineAdapter::new(Arc::new(TokioProcessRunner::new()))
        .with_binary(fake_engine_binary())
        .with_timeout(Duration::from_secs(15));

    // A user-owned file already occupies the default name.
    let user_file = root.join("Me at the zoo [jNQXAC9IVRw].mp4");
    fs::write(&user_file, b"user-owned").expect("write user file");
    let planned_template =
        plan_output_template(&root, "Me at the zoo", VIDEO_ID).expect("conflict template");
    assert_eq!(planned_template.conflict_number, 2);
    assert_eq!(
        planned_template.output_template,
        "%(title)s [%(id)s] (2).%(ext)s"
    );

    let request = DownloadRequest::new(VIDEO_ID, FormatPreset::P720, &root)
        .with_output_template(&planned_template.output_template)
        .with_ffmpeg_path(fake_engine_binary());
    let result = adapter.download(request).await.expect("fake download");
    let expected_new = root.join("Me at the zoo [jNQXAC9IVRw] (2).mp4");
    assert_eq!(result.final_path, expected_new);
    assert!(result.final_path.starts_with(&root));
    assert_eq!(
        verify_within_root(&root, &result.final_path).expect("inside root"),
        expected_new
    );
    assert_eq!(fs::read(&user_file).expect("read user file"), b"user-owned");
    assert_eq!(
        fs::read(&expected_new).expect("read new file"),
        sample_mp4()
    );

    // Planning again sees both files and chooses (3).
    let next = plan_single_video(&root, "Me at the zoo", VIDEO_ID, FormatPreset::P720)
        .expect("next conflict plan");
    assert_eq!(next.conflict_number, 3);
    assert_eq!(next.file_name, "Me at the zoo [jNQXAC9IVRw] (3).mp4");

    // A playlist entry planned into its sanitized folder is created exactly
    // inside that folder.
    let playlist_plan = plan_playlist_entry(
        &root,
        "PLfetchlyTestSmall01",
        "My List: 2026",
        1,
        "Me at the zoo",
        VIDEO_ID,
        FormatPreset::P720,
    )
    .expect("playlist plan");
    assert_eq!(
        playlist_plan.dest_dir,
        root.join("My List_ 2026 [PLfetchlyTestSmall01]")
    );
    fs::create_dir_all(&playlist_plan.dest_dir).expect("create planned playlist folder");
    let request = DownloadRequest::new(VIDEO_ID, FormatPreset::P720, &playlist_plan.dest_dir)
        .with_output_template("001 - %(title)s [%(id)s].%(ext)s")
        .with_ffmpeg_path(fake_engine_binary());
    let result = adapter
        .download(request)
        .await
        .expect("playlist fake download");
    assert_eq!(result.final_path, playlist_plan.file_path);
    assert!(result.final_path.starts_with(&playlist_plan.dest_dir));
    assert!(result.final_path.starts_with(&root));
    assert_eq!(
        verify_within_root(&root, &result.final_path).expect("inside root"),
        playlist_plan.file_path
    );
    assert_eq!(
        fs::read(&result.final_path).expect("playlist file"),
        sample_mp4()
    );
}

#[tokio::test]
async fn download_manager_blocks_duplicates_and_allows_redownload_when_file_is_missing() {
    let h = ManagerHarness::new("manager-duplicates").await;
    let root = h.temp.path().join("out");

    let first = h
        .manager
        .create_job(
            NewDownloadJob::new(VIDEO_ID, FormatPreset::P720)
                .with_title("Me at the zoo")
                .with_dest_dir(&root),
        )
        .await
        .expect("create first job");
    let completed = wait_for_status(
        &h.manager,
        &first.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    let final_path = root.join("Me at the zoo [jNQXAC9IVRw].mp4");
    assert_eq!(
        completed.file_path.as_deref(),
        Some(final_path.to_string_lossy().as_ref())
    );
    assert!(final_path.is_file());

    let duplicate = h
        .manager
        .create_job(
            NewDownloadJob::new(VIDEO_ID, FormatPreset::P720)
                .with_title("Me at the zoo")
                .with_dest_dir(&root),
        )
        .await
        .expect_err("completed download with existing file must be blocked");
    assert!(matches!(
        duplicate,
        DownloadManagerError::DuplicateDownload(DuplicateReason::LibraryItem)
    ));
    let api_error: ApiError = duplicate.into();
    assert_eq!(api_error.code, ErrorCode::DuplicateDownload);
    assert_eq!(api_error.message_key, "download_duplicate");
    assert_eq!(
        api_error.details.as_deref(),
        Some("video: already in library")
    );
    assert_eq!(h.manager.list_jobs().await.unwrap().len(), 1);

    // Removing the final file allows a re-download of the same video.
    fs::remove_file(&final_path).expect("remove downloaded file");
    let redownload = h
        .manager
        .create_job(
            NewDownloadJob::new(VIDEO_ID, FormatPreset::P720)
                .with_title("Me at the zoo")
                .with_dest_dir(&root),
        )
        .await
        .expect("re-download after missing file must be allowed");
    wait_for_status(
        &h.manager,
        &redownload.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    assert!(final_path.is_file());
    assert_eq!(h.manager.list_jobs().await.unwrap().len(), 2);

    // A persisted active job blocks a new job for the same video.
    let repo = SqliteDownloadsRepository::new(h.pool.clone());
    let queued = fake_download_job(VIDEO_B, DownloadStatus::Queued, &root, None);
    repo.insert(&queued).await.expect("insert active job");
    let active_error = h
        .manager
        .create_job(
            NewDownloadJob::new(VIDEO_B, FormatPreset::P720)
                .with_title("Queued elsewhere")
                .with_dest_dir(&root),
        )
        .await
        .expect_err("active job must block new job");
    assert!(matches!(
        active_error,
        DownloadManagerError::DuplicateDownload(DuplicateReason::ActiveDownload)
    ));
    assert_eq!(
        ApiError::from(active_error).details.as_deref(),
        Some("video: already has an active download")
    );

    // An available library item blocks until its file goes missing.
    let library = SqliteLibraryRepository::new(h.pool.clone());
    let owned_file = root.join("library-owned.mp4");
    fs::write(&owned_file, b"library").expect("write library file");
    let library_item = sample_library_item(VIDEO_C, LibraryItemStatus::Available, &owned_file);
    library
        .insert(&library_item)
        .await
        .expect("insert library item");
    let library_error = h
        .manager
        .create_job(
            NewDownloadJob::new(VIDEO_C, FormatPreset::P720)
                .with_title("Me at the zoo")
                .with_dest_dir(&root),
        )
        .await
        .expect_err("available library item must block new job");
    assert!(matches!(
        library_error,
        DownloadManagerError::DuplicateDownload(DuplicateReason::LibraryItem)
    ));
    assert_eq!(
        ApiError::from(library_error).details.as_deref(),
        Some("video: already in library")
    );

    fs::remove_file(&owned_file).expect("remove library file");
    let allowed_after_missing = h
        .manager
        .create_job(
            NewDownloadJob::new(VIDEO_C, FormatPreset::P720)
                .with_title("Me at the zoo")
                .with_dest_dir(&root),
        )
        .await
        .expect("missing library file allows re-download");
    wait_for_status(
        &h.manager,
        &allowed_after_missing.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;

    h.finish().await;
}

#[tokio::test]
async fn download_manager_avoids_overwriting_existing_user_file() {
    let h = ManagerHarness::new("manager-conflict").await;
    let root = h.temp.path().join("out");
    fs::create_dir_all(&root).expect("create root");
    let existing = root.join("Me at the zoo [jNQXAC9IVRw].mp4");
    fs::write(&existing, b"user-owned").expect("write user file");

    let job = h
        .manager
        .create_job(
            NewDownloadJob::new(VIDEO_ID, FormatPreset::P720)
                .with_title("Me at the zoo")
                .with_dest_dir(&root),
        )
        .await
        .expect("create job");
    let completed = wait_for_status(
        &h.manager,
        &job.id,
        DownloadStatus::Completed,
        Duration::from_secs(15),
    )
    .await;
    let alternate = root.join("Me at the zoo [jNQXAC9IVRw] (2).mp4");
    assert_eq!(
        completed.file_path.as_deref(),
        Some(alternate.to_string_lossy().as_ref())
    );
    assert_eq!(fs::read(&existing).expect("read user file"), b"user-owned");
    assert_eq!(
        fs::read(&alternate).expect("read alternate file"),
        sample_mp4()
    );
    assert!(
        output_planner::verify_within_root(&root, &alternate).is_ok(),
        "final file must stay inside the download root"
    );

    h.finish().await;
}
