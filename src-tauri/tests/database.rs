//! T-103 integration tests: fresh database initialization, WAL/foreign keys,
//! restart-safe migrations, and repository insert/update/query behavior.
//! All tests use temporary or in-memory databases and never touch the network.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use fetchly_lib::database::{
    DatabaseError, database_path, initialize, initialize_app_database, initialize_in_memory,
    run_migrations,
};
use fetchly_lib::repositories::{
    DownloadsRepository, LibraryRepository, PlaylistRecord, PlaylistsRepository,
    SettingsRepository, SqliteDownloadsRepository, SqliteLibraryRepository,
    SqlitePlaylistsRepository, SqliteSettingsRepository,
};
use fetchly_shared::{
    DownloadJob, DownloadStatus, ErrorCode, FormatPreset, LibraryItem, LibraryItemStatus,
};
use sqlx::SqlitePool;
use uuid::Uuid;

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("fetchly-t103-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&path).expect("create temporary test directory");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn sample_playlist(id: &str, title: &str, created_at: &str) -> PlaylistRecord {
    PlaylistRecord {
        id: id.to_owned(),
        title: title.to_owned(),
        uploader: Some("Example uploader".to_owned()),
        item_count: 367,
        source_url: Some(format!("https://www.youtube.com/playlist?list={id}")),
        created_at: created_at.to_owned(),
    }
}

fn sample_job(
    id: &str,
    playlist_id: Option<&str>,
    playlist_index: Option<u32>,
    created_at: &str,
) -> DownloadJob {
    DownloadJob {
        id: id.to_owned(),
        video_id: "dQw4w9WgXcQ".to_owned(),
        playlist_id: playlist_id.map(str::to_owned),
        playlist_index,
        title: "Example video".to_owned(),
        channel: Some("Example channel".to_owned()),
        duration_seconds: Some(213),
        preset: FormatPreset::P720,
        status: DownloadStatus::Queued,
        progress: None,
        downloaded_bytes: None,
        total_bytes: None,
        speed_bps: None,
        eta_seconds: None,
        dest_dir: Some("/downloads/Example [PL1]".to_owned()),
        file_path: None,
        error_code: None,
        error_message: None,
        retry_count: 0,
        created_at: created_at.to_owned(),
        started_at: None,
        finished_at: None,
    }
}

fn sample_library_item(
    id: &str,
    download_id: Option<&str>,
    playlist_id: Option<&str>,
    playlist_index: Option<u32>,
    downloaded_at: &str,
) -> LibraryItem {
    LibraryItem {
        id: id.to_owned(),
        download_id: download_id.map(str::to_owned),
        video_id: "dQw4w9WgXcQ".to_owned(),
        playlist_id: playlist_id.map(str::to_owned),
        playlist_title: None,
        playlist_index,
        title: "Example video".to_owned(),
        channel: Some("Example channel".to_owned()),
        duration_seconds: Some(213),
        file_path: format!("/downloads/{id}.mp4"),
        file_size_bytes: 21_082_324,
        status: LibraryItemStatus::Available,
        quality: Some("720p".to_owned()),
        format: Some("mp4".to_owned()),
        downloaded_at: downloaded_at.to_owned(),
    }
}

async fn table_names(pool: &SqlitePool) -> Vec<String> {
    sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn migration_versions(pool: &SqlitePool) -> Vec<i64> {
    sqlx::query_scalar("SELECT version FROM _sqlx_migrations ORDER BY version")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn fresh_database_runs_migrations_and_enables_wal_and_foreign_keys() {
    let dir = TestDir::new();
    let db_path = database_path(dir.path());
    let pool = initialize(&db_path).await.unwrap();

    let tables = table_names(&pool).await;
    for expected in [
        "_sqlx_migrations",
        "download_artifacts",
        "download_output_plans",
        "downloads",
        "library_items",
        "playlist_download_groups",
        "playlists",
        "settings",
        "youtube_auth_state",
    ] {
        assert!(
            tables.iter().any(|name| name == expected),
            "missing table {expected} in {tables:?}"
        );
    }
    assert_eq!(migration_versions(&pool).await, vec![1, 2, 3, 4, 5]);

    // Every pooled connection must have WAL + foreign keys enabled, not just
    // the first connection.
    let mut first = pool.acquire().await.unwrap();
    let mut second = pool.acquire().await.unwrap();
    for connection in [&mut *first, &mut *second] {
        let journal_mode: String = sqlx::query_scalar("PRAGMA journal_mode")
            .fetch_one(&mut *connection)
            .await
            .unwrap();
        assert_eq!(journal_mode, "wal");
        let foreign_keys: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
            .fetch_one(&mut *connection)
            .await
            .unwrap();
        assert_eq!(foreign_keys, 1);
    }
    drop(first);
    drop(second);

    let index_names: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'index' AND name LIKE 'idx_%'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    for expected in [
        "idx_download_artifacts_job",
        "idx_downloads_status",
        "idx_downloads_playlist",
        "idx_library_download_id",
        "idx_library_playlist",
        "idx_library_downloaded_at",
        "idx_playlist_download_groups_updated_at",
    ] {
        assert!(
            index_names.iter().any(|name| name == expected),
            "missing index {expected} in {index_names:?}"
        );
    }

    pool.close().await;
}

#[tokio::test]
async fn database_initialization_is_idempotent_and_survives_restart() {
    let dir = TestDir::new();
    let pool = initialize_app_database(dir.path()).await.unwrap();
    let expected_file = dir.path().join("fetchly.db");
    assert_eq!(database_path(dir.path()), expected_file);
    assert!(expected_file.exists());
    assert_eq!(migration_versions(&pool).await, vec![1, 2, 3, 4, 5]);

    let settings = SqliteSettingsRepository::new(pool.clone());
    let playlists = SqlitePlaylistsRepository::new(pool.clone());
    let downloads = SqliteDownloadsRepository::new(pool.clone());
    let library = SqliteLibraryRepository::new(pool.clone());

    settings.set("language", "ar").await.unwrap();
    let playlist = sample_playlist("PL1", "Playlist", "2026-12-21T00:00:00Z");
    playlists.insert(&playlist).await.unwrap();
    let job = sample_job("job-1", Some("PL1"), Some(1), "2026-12-21T00:00:00Z");
    downloads.insert(&job).await.unwrap();
    let mut item = sample_library_item(
        "lib-1",
        Some("job-1"),
        Some("PL1"),
        Some(1),
        "2026-12-21T00:00:05Z",
    );
    item.playlist_title = Some("Playlist".to_owned());
    library.insert(&item).await.unwrap();
    pool.close().await;

    // Simulate starting up again on the exact same database file.
    let reopened = initialize_app_database(dir.path()).await.unwrap();
    assert_eq!(migration_versions(&reopened).await, vec![1, 2, 3, 4, 5]);
    run_migrations(&reopened).await.unwrap();
    assert_eq!(
        SqliteSettingsRepository::new(reopened.clone())
            .get("language")
            .await
            .unwrap()
            .as_deref(),
        Some("ar")
    );
    assert_eq!(
        SqliteDownloadsRepository::new(reopened.clone())
            .get("job-1")
            .await
            .unwrap(),
        Some(job)
    );
    assert_eq!(
        SqliteLibraryRepository::new(reopened.clone())
            .get("lib-1")
            .await
            .unwrap(),
        Some(item)
    );
    reopened.close().await;

    // Opening twice concurrently (two pool handles) is also safe.
    let first = initialize(&expected_file).await.unwrap();
    let second = initialize(&expected_file).await.unwrap();
    assert_eq!(migration_versions(&first).await, vec![1, 2, 3, 4, 5]);
    assert_eq!(migration_versions(&second).await, vec![1, 2, 3, 4, 5]);
    second.close().await;
    first.close().await;
}

#[tokio::test]
async fn in_memory_database_migrates_and_enforces_foreign_keys() {
    let pool = initialize_in_memory().await.unwrap();
    let tables = table_names(&pool).await;
    for expected in [
        "download_artifacts",
        "download_output_plans",
        "downloads",
        "library_items",
        "playlists",
        "settings",
        "youtube_auth_state",
    ] {
        assert!(tables.iter().any(|name| name == expected));
    }
    let foreign_keys: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(foreign_keys, 1);

    let downloads = SqliteDownloadsRepository::new(pool.clone());
    let orphan = sample_job(
        "job-orphan",
        Some("missing-playlist"),
        Some(1),
        "2026-12-21T00:00:00Z",
    );
    assert!(downloads.insert(&orphan).await.is_err());

    pool.close().await;
}

#[tokio::test]
async fn settings_repository_crud_and_atomic_batch() {
    let pool = initialize_in_memory().await.unwrap();
    let repository = SqliteSettingsRepository::new(pool.clone());

    repository.set("language", "ar").await.unwrap();
    let updated_at: String =
        sqlx::query_scalar("SELECT updated_at FROM settings WHERE key = 'language'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        updated_at.ends_with('Z'),
        "timestamp must be UTC ISO-8601: {updated_at}"
    );
    assert!(updated_at.contains('T'));

    repository.set("language", "en").await.unwrap();
    assert_eq!(
        repository.get("language").await.unwrap().as_deref(),
        Some("en")
    );

    let mut batch = BTreeMap::new();
    batch.insert("theme".to_owned(), "dark".to_owned());
    batch.insert("concurrency".to_owned(), "3".to_owned());
    repository.set_many(&batch).await.unwrap();

    let all = repository.get_all().await.unwrap();
    assert_eq!(all.len(), 3);
    assert_eq!(all.get("concurrency").map(String::as_str), Some("3"));
    assert_eq!(all.get("theme").map(String::as_str), Some("dark"));

    assert!(repository.delete("theme").await.unwrap());
    assert!(!repository.delete("theme").await.unwrap());
    assert_eq!(repository.get("theme").await.unwrap(), None);

    pool.close().await;
}

#[tokio::test]
async fn playlists_and_downloads_repositories_support_crud_queries_and_updates() {
    let pool = initialize_in_memory().await.unwrap();
    let playlists = SqlitePlaylistsRepository::new(pool.clone());
    let downloads = SqliteDownloadsRepository::new(pool.clone());

    let playlist = sample_playlist("PL1", "Playlist", "2026-12-21T00:00:00Z");
    playlists.insert(&playlist).await.unwrap();
    assert!(playlists.insert(&playlist).await.is_err());
    assert_eq!(playlists.get("PL1").await.unwrap(), Some(playlist.clone()));
    assert_eq!(playlists.list().await.unwrap(), vec![playlist.clone()]);

    let mut updated_playlist = playlist.clone();
    updated_playlist.title = "Renamed playlist".to_owned();
    updated_playlist.item_count = 5;
    updated_playlist.created_at = "2030-01-01T00:00:00Z".to_owned();
    playlists.upsert(&updated_playlist).await.unwrap();
    let loaded_playlist = playlists.get("PL1").await.unwrap().unwrap();
    assert_eq!(loaded_playlist.title, "Renamed playlist");
    assert_eq!(loaded_playlist.item_count, 5);
    assert_eq!(loaded_playlist.created_at, "2026-12-21T00:00:00Z");

    // Insert index 2 before index 1 to prove ordering queries are explicit.
    let job_2 = sample_job("job-2", Some("PL1"), Some(2), "2026-12-21T00:00:02Z");
    let mut job_1 = sample_job("job-1", Some("PL1"), Some(1), "2026-12-21T00:00:01Z");
    let job_3 = sample_job("job-3", None, None, "2026-12-21T00:00:03Z");
    downloads.insert(&job_2).await.unwrap();
    downloads.insert(&job_1).await.unwrap();
    downloads.insert(&job_3).await.unwrap();

    assert_eq!(downloads.get("job-1").await.unwrap(), Some(job_1.clone()));
    assert_eq!(
        downloads
            .list()
            .await
            .unwrap()
            .into_iter()
            .map(|job| job.id)
            .collect::<Vec<_>>(),
        vec!["job-1", "job-2", "job-3"]
    );

    let by_playlist = downloads.list_by_playlist("PL1").await.unwrap();
    assert_eq!(
        by_playlist
            .iter()
            .map(|job| job.id.as_str())
            .collect::<Vec<_>>(),
        vec!["job-1", "job-2"]
    );
    assert_eq!(
        downloads
            .list_by_status(DownloadStatus::Queued)
            .await
            .unwrap()
            .len(),
        3
    );

    job_1.status = DownloadStatus::Running;
    job_1.progress = Some(0.5);
    job_1.downloaded_bytes = Some(1_024);
    job_1.total_bytes = Some(2_048);
    job_1.speed_bps = Some(256);
    job_1.eta_seconds = Some(4);
    job_1.started_at = Some("2026-12-21T00:00:01Z".to_owned());
    job_1.preset = FormatPreset::AudioM4a;
    assert!(downloads.update(&job_1).await.unwrap());
    assert_eq!(downloads.get("job-1").await.unwrap(), Some(job_1.clone()));
    assert!(
        !downloads
            .update(&sample_job(
                "missing-job",
                None,
                None,
                "2026-12-21T00:00:00Z"
            ))
            .await
            .unwrap()
    );

    // Verify the mirrored audio_only column and update_progress path.
    let audio_only: i64 = sqlx::query_scalar("SELECT audio_only FROM downloads WHERE id = 'job-1'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(audio_only, 1);

    assert!(
        downloads
            .update_progress(
                "job-1",
                Some(0.75),
                Some(3_072),
                Some(4_096),
                Some(512),
                Some(2)
            )
            .await
            .unwrap()
    );
    let progressed = downloads.get("job-1").await.unwrap().unwrap();
    assert_eq!(progressed.status, DownloadStatus::Running);
    assert_eq!(progressed.progress, Some(0.75));
    assert_eq!(progressed.downloaded_bytes, Some(3_072));
    assert_eq!(progressed.total_bytes, Some(4_096));
    assert_eq!(progressed.speed_bps, Some(512));
    assert_eq!(progressed.eta_seconds, Some(2));
    assert!(
        !downloads
            .update_progress("missing", Some(0.1), None, None, None, None)
            .await
            .unwrap()
    );

    let mut failed = job_2.clone();
    failed.status = DownloadStatus::Failed;
    failed.error_code = Some(ErrorCode::EngineTimeout);
    failed.error_message = Some("engine_timeout".to_owned());
    failed.retry_count = 1;
    failed.finished_at = Some("2026-12-21T00:00:10Z".to_owned());
    assert!(downloads.update(&failed).await.unwrap());
    assert_eq!(downloads.get("job-2").await.unwrap(), Some(failed.clone()));
    let failed_jobs = downloads
        .list_by_status(DownloadStatus::Failed)
        .await
        .unwrap();
    assert_eq!(failed_jobs.len(), 1);
    assert_eq!(failed_jobs[0].error_code, Some(ErrorCode::EngineTimeout));

    // Progress/state input validation happens before SQLite constraints.
    let mut invalid_progress = job_3.clone();
    invalid_progress.id = "job-invalid-progress".to_owned();
    invalid_progress.progress = Some(1.5);
    assert!(matches!(
        downloads.insert(&invalid_progress).await,
        Err(DatabaseError::InvalidValue {
            field: "progress",
            ..
        })
    ));
    let mut invalid_index = job_3.clone();
    invalid_index.id = "job-invalid-index".to_owned();
    invalid_index.playlist_index = Some(0);
    assert!(matches!(
        downloads.insert(&invalid_index).await,
        Err(DatabaseError::InvalidValue {
            field: "playlist_index",
            ..
        })
    ));
    assert!(matches!(
        downloads
            .update_progress("job-3", Some(-0.1), None, None, None, None)
            .await,
        Err(DatabaseError::InvalidValue {
            field: "progress",
            ..
        })
    ));

    assert!(downloads.delete("job-3").await.unwrap());
    assert!(!downloads.delete("job-3").await.unwrap());
    assert_eq!(downloads.get("job-3").await.unwrap(), None);

    // A corrupted enum in a stored column is reported as an error, not a panic.
    sqlx::query("UPDATE downloads SET error_code = 'not_a_real_code' WHERE id = 'job-2'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(matches!(
        downloads.get("job-2").await,
        Err(DatabaseError::InvalidStoredValue {
            column: "error_code",
            ..
        })
    ));

    assert!(playlists.delete("PL1").await.unwrap());
    assert!(!playlists.delete("PL1").await.unwrap());
    assert_eq!(playlists.get("PL1").await.unwrap(), None);

    // Deleting a playlist keeps jobs but clears their playlist link.
    let remaining_job_1 = downloads.get("job-1").await.unwrap().unwrap();
    assert_eq!(remaining_job_1.playlist_id, None);

    pool.close().await;
}

#[tokio::test]
async fn library_repository_crud_idempotency_status_and_record_only_delete() {
    let dir = TestDir::new();
    let pool = initialize(&database_path(dir.path())).await.unwrap();
    let playlists = SqlitePlaylistsRepository::new(pool.clone());
    let downloads = SqliteDownloadsRepository::new(pool.clone());
    let library = SqliteLibraryRepository::new(pool.clone());

    playlists
        .insert(&sample_playlist("PL1", "Playlist", "2026-12-21T00:00:00Z"))
        .await
        .unwrap();
    playlists
        .insert(&sample_playlist("PL2", "Other", "2026-12-21T00:00:00Z"))
        .await
        .unwrap();
    for (id, playlist, index, created) in [
        ("job-1", Some("PL1"), Some(2), "2026-12-21T00:00:01Z"),
        ("job-2", None, None, "2026-12-21T00:00:02Z"),
    ] {
        downloads
            .insert(&sample_job(id, playlist, index, created))
            .await
            .unwrap();
    }

    let media_path = dir.path().join("record-only-delete.mp4");
    std::fs::write(&media_path, b"not a real video").unwrap();
    let mut item_a = sample_library_item(
        "lib-a",
        Some("job-1"),
        Some("PL1"),
        Some(2),
        "2026-12-21T00:00:02Z",
    );
    item_a.file_path = media_path.to_string_lossy().into_owned();
    item_a.playlist_title = Some("Playlist".to_owned());
    let item_b = sample_library_item("lib-b", Some("job-2"), None, None, "2026-12-21T00:00:03Z");
    let legacy = sample_library_item("lib-legacy", None, None, None, "2026-12-21T00:00:01Z");
    let mut other_playlist_item = sample_library_item(
        "lib-other",
        None,
        Some("PL2"),
        Some(1),
        "2026-12-21T00:00:04Z",
    );
    other_playlist_item.playlist_title = Some("Other".to_owned());

    library.insert(&item_a).await.unwrap();
    library.insert(&item_b).await.unwrap();
    library.insert(&legacy).await.unwrap();
    library.insert(&other_playlist_item).await.unwrap();
    // `playlist_title` is resolved from the joined `playlists` row (the
    // insert/update statements never write it into `library_items`).
    assert_eq!(library.get("lib-a").await.unwrap(), Some(item_a.clone()));
    assert_eq!(
        library.get_by_download_id("job-1").await.unwrap(),
        Some(item_a.clone())
    );
    assert_eq!(library.get_by_download_id("missing").await.unwrap(), None);
    assert_eq!(
        library
            .list_filtered(None, Some("PL1"))
            .await
            .unwrap()
            .iter()
            .map(|item| (item.id.as_str(), item.playlist_title.as_deref()))
            .collect::<Vec<_>>(),
        vec![("lib-a", Some("Playlist"))]
    );

    // Newest-first global order with joined playlist titles.
    let listed = library.list().await.unwrap();
    assert_eq!(
        listed
            .iter()
            .map(|item| (item.id.as_str(), item.playlist_title.as_deref()))
            .collect::<Vec<_>>(),
        vec![
            ("lib-other", Some("Other")),
            ("lib-b", None),
            ("lib-a", Some("Playlist")),
            ("lib-legacy", None),
        ]
    );
    assert_eq!(
        library
            .list_by_playlist("PL1")
            .await
            .unwrap()
            .into_iter()
            .map(|item| item.id)
            .collect::<Vec<_>>(),
        vec!["lib-a"]
    );

    // One library record per download job.
    let duplicate = sample_library_item(
        "lib-duplicate",
        Some("job-1"),
        Some("PL1"),
        Some(2),
        "2026-12-21T00:00:05Z",
    );
    assert!(matches!(
        library.insert(&duplicate).await,
        Err(DatabaseError::Sqlx(_))
    ));

    // Foreign key on download_id and optional playlist_id.
    let orphan = sample_library_item(
        "lib-orphan",
        Some("missing-job"),
        None,
        None,
        "2026-12-21T00:00:06Z",
    );
    assert!(matches!(
        library.insert(&orphan).await,
        Err(DatabaseError::Sqlx(_))
    ));

    assert!(
        library
            .update_status("lib-a", LibraryItemStatus::Missing)
            .await
            .unwrap()
    );
    assert!(
        !library
            .update_status("missing", LibraryItemStatus::Missing)
            .await
            .unwrap()
    );
    let missing = library.get("lib-a").await.unwrap().unwrap();
    assert_eq!(missing.status, LibraryItemStatus::Missing);

    let mut updated = missing.clone();
    updated.status = LibraryItemStatus::Available;
    updated.title = "Renamed".to_owned();
    updated.file_size_bytes = 2_048;
    assert!(library.update(&updated).await.unwrap());
    assert_eq!(library.get("lib-a").await.unwrap(), Some(updated.clone()));
    let mut absent = updated.clone();
    absent.id = "missing".to_owned();
    assert!(!library.update(&absent).await.unwrap());

    // Empty downloaded_at falls back to an ISO-8601 UTC timestamp.
    let mut timestamped = sample_library_item("lib-timestamp", None, None, None, "");
    timestamped.file_path = "/downloads/timestamped.mp4".to_owned();
    library.insert(&timestamped).await.unwrap();
    let stored_timestamp = library.get("lib-timestamp").await.unwrap().unwrap();
    assert!(stored_timestamp.downloaded_at.ends_with('Z'));
    assert!(stored_timestamp.downloaded_at.contains('T'));

    // Validation before SQLite.
    let mut invalid_path = updated.clone();
    invalid_path.id = "lib-invalid-path".to_owned();
    invalid_path.download_id = None;
    invalid_path.file_path = "  ".to_owned();
    assert!(matches!(
        library.insert(&invalid_path).await,
        Err(DatabaseError::InvalidValue {
            field: "file_path",
            ..
        })
    ));
    let mut invalid_index = updated.clone();
    invalid_index.id = "lib-invalid-index".to_owned();
    invalid_index.download_id = None;
    invalid_index.playlist_index = Some(0);
    assert!(matches!(
        library.insert(&invalid_index).await,
        Err(DatabaseError::InvalidValue {
            field: "playlist_index",
            ..
        })
    ));

    // Record deletion must not touch the media file.
    assert!(library.delete("lib-a").await.unwrap());
    assert!(!library.delete("lib-a").await.unwrap());
    assert!(
        media_path.exists(),
        "repository delete must not remove media"
    );
    assert_eq!(library.get("lib-a").await.unwrap(), None);

    // Deleting a playlist or download preserves library rows and clears links.
    assert!(playlists.delete("PL2").await.unwrap());
    let orphaned_playlist = library.get("lib-other").await.unwrap().unwrap();
    assert_eq!(orphaned_playlist.playlist_id, None);
    assert_eq!(orphaned_playlist.playlist_title, None);
    assert!(downloads.delete("job-2").await.unwrap());
    let orphaned_download = library.get("lib-b").await.unwrap().unwrap();
    assert_eq!(orphaned_download.download_id, None);

    pool.close().await;
}

#[tokio::test]
async fn fresh_database_exposes_foreign_key_relation_and_rejects_orphan_downloads() {
    let dir = TestDir::new();
    let db_file = database_path(dir.path());
    let pool = initialize(&db_file).await.unwrap();
    let downloads = SqliteDownloadsRepository::new(pool.clone());

    let fk_rows = sqlx::query("PRAGMA foreign_key_list('downloads')")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(fk_rows.len(), 1);

    let job = sample_job("job-fk", Some("PL-absent"), Some(1), "2026-12-21T00:00:00Z");
    assert!(matches!(
        downloads.insert(&job).await,
        Err(DatabaseError::Sqlx(_))
    ));

    pool.close().await;
}
