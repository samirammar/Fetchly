//! Local library indexing and verification service (T-501).
//!
//! [`LibraryService`] owns the application-level rules for the local library:
//!
//! - **Completion indexing**: a completed download job with a verified final
//!   file path is recorded in `library_items` exactly once, idempotently keyed
//!   by the job ID (`download_id`). Re-indexing the same job updates/verifies
//!   the existing row instead of creating a duplicate. Only completed jobs with
//!   a final path are indexed; there is no scanning of pre-existing download
//!   folders.
//! - **Queries**: newest-first listing with SQLite-backed title/channel search
//!   and playlist filtering. File availability and size are verified on
//!   request without deleting records or touching files.
//! - **Verification**: probes every recorded file, updating the status between
//!   `available` and `missing` and storing the actual file size when present.
//! - **Record removal**: removes only the database row; the file on disk is
//!   never deleted here (safe file operations belong to T-505).
//!
//! # Safety boundaries
//!
//! Errors carry only static categories/reasons, never raw file paths, SQL, or
//! user input. Files are probed with `std::fs::metadata` and any missing,
//! non-regular, unreadable, or permission-denied entry is reported as
//! `missing` rather than failing the request. Logs contain only static kinds.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use fetchly_shared::{DownloadJob, DownloadStatus, LibraryItem, LibraryItemStatus};
use sqlx::SqlitePool;
use uuid::Uuid;

use crate::database::DatabaseError;
use crate::domain::youtube_url::canonical_playlist_url;
use crate::repositories::{LibraryRepository, SqliteLibraryRepository};

/// Maximum accepted character length of a library search query.
pub const MAX_LIBRARY_QUERY_CHARS: usize = 200;
/// Maximum accepted byte length of a library record ID input.
pub const MAX_LIBRARY_ID_BYTES: usize = 128;

/// Safe errors returned by [`LibraryService`] operations.
///
/// Variants carry only static field/reason categories or delegate to the
/// sanitized [`DatabaseError`]; raw paths, SQL, and user input are never
/// included. Errors map to UI-safe [`fetchly_shared::ApiError`] values in
/// `app/error.rs`.
#[derive(Debug, thiserror::Error)]
pub enum LibraryServiceError {
    /// The requested library record ID does not exist.
    #[error("library item not found")]
    NotFound,
    /// A library query, playlist filter, or record ID failed validation.
    #[error("invalid library input ({field}): {reason}")]
    InvalidInput {
        /// Stable field category for safe details.
        field: &'static str,
        /// Static reason (never echoes user input).
        reason: &'static str,
    },
    /// Only completed download jobs may be indexed in the library.
    #[error("download job is not completed")]
    JobNotCompleted,
    /// The completed download job has no final file path to index.
    #[error("download job has no final file path")]
    MissingFilePath,
    /// SQLite persistence failed.
    #[error(transparent)]
    Database(#[from] DatabaseError),
}

impl LibraryServiceError {
    /// Stable, non-sensitive error category for sanitized logs.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::InvalidInput { .. } => "invalid_input",
            Self::JobNotCompleted => "job_not_completed",
            Self::MissingFilePath => "missing_file_path",
            Self::Database(_) => "database",
        }
    }
}

/// Local library service backed by SQLite.
#[derive(Debug, Clone)]
pub struct LibraryService {
    repo: SqliteLibraryRepository,
}

impl LibraryService {
    /// Creates a library service for the application SQLite pool.
    pub fn new(pool: SqlitePool) -> Self {
        Self {
            repo: SqliteLibraryRepository::new(pool),
        }
    }

    /// Creates a library service around an existing repository.
    pub fn from_repository(repo: SqliteLibraryRepository) -> Self {
        Self { repo }
    }

    /// Returns the underlying library repository.
    pub fn repository(&self) -> &SqliteLibraryRepository {
        &self.repo
    }

    /// Records a completed download job in the library exactly once.
    ///
    /// The job must be `completed` and carry its verified final `file_path`.
    /// Indexing is idempotent per download job ID: a repeated call updates and
    /// re-verifies the existing row while preserving its stable library ID.
    /// The recorded status/size reflect the file's actual state on disk.
    pub async fn index_completed_job(
        &self,
        job: &DownloadJob,
    ) -> Result<LibraryItem, LibraryServiceError> {
        index_completed_job_with(&self.repo, job).await
    }

    /// Lists library items newest first with optional search and playlist
    /// filter, refreshing file availability/size for the returned records.
    ///
    /// `query` is an optional title/channel search term; `playlist_id` is an
    /// optional validated YouTube playlist ID. Both filters execute in SQLite.
    pub async fn list(
        &self,
        query: Option<&str>,
        playlist_id: Option<&str>,
    ) -> Result<Vec<LibraryItem>, LibraryServiceError> {
        let query = normalize_query(query)?;
        let playlist_id = validate_optional_playlist_filter(playlist_id)?;
        let mut items = self
            .repo
            .list_filtered(query.as_deref(), playlist_id)
            .await?;
        refresh_items(&self.repo, &mut items).await?;
        Ok(items)
    }

    /// Lists one playlist's library items ordered by original playlist index,
    /// refreshing file availability/size for the returned records.
    pub async fn list_by_playlist(
        &self,
        playlist_id: &str,
    ) -> Result<Vec<LibraryItem>, LibraryServiceError> {
        validate_playlist_filter(playlist_id)?;
        let mut items = self.repo.list_by_playlist(playlist_id).await?;
        refresh_items(&self.repo, &mut items).await?;
        Ok(items)
    }

    /// Verifies every library record's file on disk, updating `status` and
    /// `file_size_bytes` when they changed and returning the updated records
    /// newest first. Records are never deleted and files are never touched.
    pub async fn verify(&self) -> Result<Vec<LibraryItem>, LibraryServiceError> {
        let mut items = self.repo.list().await?;
        refresh_items(&self.repo, &mut items).await?;
        Ok(items)
    }

    /// Returns one library record by ID without probing its file.
    pub async fn get(&self, item_id: &str) -> Result<Option<LibraryItem>, LibraryServiceError> {
        validate_item_id(item_id)?;
        Ok(self.repo.get(item_id).await?)
    }

    /// Removes only the library database record; the file on disk is kept.
    ///
    /// Returns [`LibraryServiceError::NotFound`] when no row had the given ID.
    pub async fn remove_record(&self, item_id: &str) -> Result<(), LibraryServiceError> {
        validate_item_id(item_id)?;
        if self.repo.delete(item_id).await? {
            Ok(())
        } else {
            Err(LibraryServiceError::NotFound)
        }
    }
}

/// Indexes a completed job through any [`LibraryRepository`] implementation.
///
/// This helper has no dependency on the download manager: the manager passes
/// its library repository and the completed shared [`DownloadJob`] snapshot.
pub async fn index_completed_job_with<L: LibraryRepository>(
    repo: &L,
    job: &DownloadJob,
) -> Result<LibraryItem, LibraryServiceError> {
    if job.status != DownloadStatus::Completed {
        return Err(LibraryServiceError::JobNotCompleted);
    }
    let Some(file_path) = job
        .file_path
        .as_deref()
        .filter(|path| !path.trim().is_empty())
    else {
        return Err(LibraryServiceError::MissingFilePath);
    };

    let probe = probe_file(file_path);
    let existing = repo.get_by_download_id(&job.id).await?;
    let finished_at = job
        .finished_at
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let downloaded_at = match (finished_at, existing.as_ref()) {
        (Some(finished_at), _) => finished_at.to_owned(),
        (None, Some(existing)) if !existing.downloaded_at.trim().is_empty() => {
            existing.downloaded_at.clone()
        }
        _ => utc_now_iso8601(),
    };

    let mut item = LibraryItem {
        id: existing
            .as_ref()
            .map(|existing| existing.id.clone())
            .unwrap_or_else(|| Uuid::new_v4().to_string()),
        download_id: Some(job.id.clone()),
        video_id: job.video_id.clone(),
        playlist_id: job.playlist_id.clone(),
        playlist_title: existing
            .as_ref()
            .and_then(|item| item.playlist_title.clone()),
        playlist_index: job.playlist_index,
        title: library_title(job),
        channel: library_channel(job.channel.as_deref()),
        duration_seconds: job.duration_seconds,
        file_path: file_path.to_owned(),
        file_size_bytes: probe.size_bytes,
        status: probe.status,
        quality: Some(job.preset.as_str().to_owned()),
        format: format_from_path(file_path),
        downloaded_at,
    };

    // If the row vanished between the lookup and update, fall through to
    // insert a fresh row instead of failing completion.
    if existing.is_some() && repo.update(&item).await? {
        return Ok(item);
    }

    match repo.insert(&item).await {
        Ok(()) => Ok(item),
        Err(insert_error) => {
            // A concurrent completion may have inserted the row first; the
            // unique partial index on `download_id` guarantees one row per job.
            if let Some(existing) = repo.get_by_download_id(&job.id).await? {
                item.id = existing.id;
                if repo.update(&item).await? {
                    return Ok(item);
                }
            }
            Err(LibraryServiceError::Database(insert_error))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileProbe {
    status: LibraryItemStatus,
    size_bytes: u64,
}

/// Probes a recorded path without following any destructive action.
///
/// Missing entries, directories, unreadable/permission-denied files, and any
/// other I/O failure are reported as `missing` with size 0; no error is
/// surfaced to the UI and nothing on disk is modified.
fn probe_file(path: &str) -> FileProbe {
    if path.trim().is_empty() {
        return FileProbe {
            status: LibraryItemStatus::Missing,
            size_bytes: 0,
        };
    }
    match std::fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => FileProbe {
            status: LibraryItemStatus::Available,
            size_bytes: metadata.len(),
        },
        _ => FileProbe {
            status: LibraryItemStatus::Missing,
            size_bytes: 0,
        },
    }
}

async fn refresh_items<L: LibraryRepository>(
    repo: &L,
    items: &mut [LibraryItem],
) -> Result<(), LibraryServiceError> {
    for item in items {
        refresh_item(repo, item).await?;
    }
    Ok(())
}

async fn refresh_item<L: LibraryRepository>(
    repo: &L,
    item: &mut LibraryItem,
) -> Result<(), LibraryServiceError> {
    let probe = probe_file(&item.file_path);
    if probe.status != item.status || probe.size_bytes != item.file_size_bytes {
        item.status = probe.status;
        item.file_size_bytes = probe.size_bytes;
        let _ = repo.update(item).await?;
    }
    Ok(())
}

/// Validates and normalizes an optional search query.
///
/// Control characters are rejected, the length is capped at
/// [`MAX_LIBRARY_QUERY_CHARS`] characters, and leading/trailing whitespace is
/// trimmed; an empty/blank query means "no search filter".
fn normalize_query(query: Option<&str>) -> Result<Option<String>, LibraryServiceError> {
    let Some(raw) = query else {
        return Ok(None);
    };
    if raw.chars().any(char::is_control) {
        return Err(LibraryServiceError::InvalidInput {
            field: "query",
            reason: "search query must not contain control characters",
        });
    }
    if raw.chars().count() > MAX_LIBRARY_QUERY_CHARS {
        return Err(LibraryServiceError::InvalidInput {
            field: "query",
            reason: "search query must be at most 200 characters",
        });
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        Ok(None)
    } else {
        Ok(Some(trimmed.to_owned()))
    }
}

fn validate_playlist_filter(playlist_id: &str) -> Result<(), LibraryServiceError> {
    if canonical_playlist_url(playlist_id).is_ok() {
        Ok(())
    } else {
        Err(LibraryServiceError::InvalidInput {
            field: "playlist_id",
            reason: "YouTube playlist ID is invalid",
        })
    }
}

fn validate_optional_playlist_filter(
    playlist_id: Option<&str>,
) -> Result<Option<&str>, LibraryServiceError> {
    match playlist_id {
        Some(playlist_id) => {
            validate_playlist_filter(playlist_id)?;
            Ok(Some(playlist_id))
        }
        None => Ok(None),
    }
}

fn validate_item_id(item_id: &str) -> Result<(), LibraryServiceError> {
    if item_id.is_empty()
        || item_id.len() > MAX_LIBRARY_ID_BYTES
        || item_id.trim() != item_id
        || item_id.chars().any(char::is_control)
    {
        return Err(LibraryServiceError::InvalidInput {
            field: "item_id",
            reason: "invalid library item ID",
        });
    }
    Ok(())
}

/// Title fallback: trimmed job title, or the video ID when unavailable.
fn library_title(job: &DownloadJob) -> String {
    let title = job.title.trim();
    if title.is_empty() {
        job.video_id.clone()
    } else {
        title.to_owned()
    }
}

fn library_channel(channel: Option<&str>) -> Option<String> {
    channel
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

/// Returns the lowercased file extension (format token) of a recorded path.
fn format_from_path(file_path: &str) -> Option<String> {
    Path::new(file_path)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.trim().to_ascii_lowercase())
        .filter(|extension| !extension.is_empty())
}

/// Current UTC time as an ISO-8601 timestamp with milliseconds
/// (for example `2026-12-21T12:00:00.000Z`).
fn utc_now_iso8601() -> String {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format_utc_timestamp(duration.as_secs(), duration.subsec_millis())
}

fn format_utc_timestamp(unix_seconds: u64, millis: u32) -> String {
    let days = (unix_seconds / 86_400).min(i64::MAX as u64) as i64;
    let seconds_of_day = unix_seconds % 86_400;
    let hour = seconds_of_day / 3600;
    let minute = (seconds_of_day % 3600) / 60;
    let second = seconds_of_day % 60;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{:03}Z",
        millis.min(999)
    )
}

/// Converts days since 1970-01-01 to a proleptic Gregorian `(year, month, day)`
/// using Howard Hinnant's civil-from-days algorithm.
fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    (year, month as u32, day as u32)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use fetchly_shared::{DownloadStatus, FormatPreset};
    use uuid::Uuid;

    use super::*;
    use crate::database::initialize_in_memory;
    use crate::repositories::{DownloadsRepository, SqliteDownloadsRepository};

    fn sample_completed_job(id: &str, file_path: &str) -> DownloadJob {
        DownloadJob {
            id: id.to_owned(),
            video_id: "dQw4w9WgXcQ".to_owned(),
            playlist_id: None,
            playlist_index: None,
            title: "Example video".to_owned(),
            channel: Some("Example channel".to_owned()),
            duration_seconds: Some(213),
            preset: FormatPreset::P720,
            status: DownloadStatus::Completed,
            progress: Some(1.0),
            downloaded_bytes: None,
            total_bytes: None,
            speed_bps: None,
            eta_seconds: None,
            dest_dir: None,
            file_path: Some(file_path.to_owned()),
            error_code: None,
            error_message: None,
            retry_count: 0,
            created_at: "2026-12-21T00:00:00.000Z".to_owned(),
            started_at: Some("2026-12-21T00:00:01.000Z".to_owned()),
            finished_at: Some("2026-12-21T00:00:02.000Z".to_owned()),
        }
    }

    #[test]
    fn format_extraction_lowercases_the_final_extension() {
        assert_eq!(
            format_from_path("/downloads/Video.MP4").as_deref(),
            Some("mp4")
        );
        assert_eq!(
            format_from_path("/downloads/Audio.M4a").as_deref(),
            Some("m4a")
        );
        assert_eq!(format_from_path("/downloads/noext"), None);
        assert_eq!(
            format_from_path("/downloads/archive.tar.gz").as_deref(),
            Some("gz")
        );
        assert_eq!(format_from_path("/downloads/trailing."), None);
        assert_eq!(format_from_path(""), None);
    }

    #[test]
    fn title_and_channel_use_trimmed_fallbacks() {
        let mut job = sample_completed_job("job-1", "/tmp/video.mp4");
        assert_eq!(library_title(&job), "Example video");
        assert_eq!(
            library_channel(job.channel.as_deref()).as_deref(),
            Some("Example channel")
        );

        job.title = "   ".to_owned();
        assert_eq!(library_title(&job), "dQw4w9WgXcQ");
        job.title = "  Padded title  ".to_owned();
        assert_eq!(library_title(&job), "Padded title");

        job.channel = Some("  ".to_owned());
        assert_eq!(library_channel(job.channel.as_deref()), None);
        job.channel = Some("  Trimmed  ".to_owned());
        assert_eq!(
            library_channel(job.channel.as_deref()).as_deref(),
            Some("Trimmed")
        );
    }

    #[test]
    fn query_normalization_validates_without_echoing_input() {
        assert_eq!(normalize_query(None).unwrap(), None);
        assert_eq!(normalize_query(Some("")).unwrap(), None);
        assert_eq!(normalize_query(Some("   ")).unwrap(), None);
        assert_eq!(
            normalize_query(Some("  real  ")).unwrap().as_deref(),
            Some("real")
        );
        assert_eq!(
            normalize_query(Some("فيديو")).unwrap().as_deref(),
            Some("فيديو")
        );

        let error = normalize_query(Some("bad\nquery")).unwrap_err();
        assert!(matches!(
            error,
            LibraryServiceError::InvalidInput {
                field: "query",
                reason: "search query must not contain control characters"
            }
        ));
        assert!(!error.to_string().contains("bad"));

        let too_long = "x".repeat(MAX_LIBRARY_QUERY_CHARS + 1);
        let error = normalize_query(Some(&too_long)).unwrap_err();
        assert!(matches!(
            error,
            LibraryServiceError::InvalidInput {
                field: "query",
                reason: "search query must be at most 200 characters"
            }
        ));
        assert!(!error.to_string().contains(&too_long));
        assert!(normalize_query(Some(&"y".repeat(MAX_LIBRARY_QUERY_CHARS))).is_ok());
    }

    #[test]
    fn playlist_and_item_id_validation_rejects_unsafe_values() {
        let valid_playlist = "PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz";
        assert_eq!(
            validate_optional_playlist_filter(Some(valid_playlist)).unwrap(),
            Some(valid_playlist)
        );
        assert_eq!(validate_optional_playlist_filter(None).unwrap(), None);
        for invalid in ["", "short", "PLsecret\nid", "PL with spaces"] {
            let error = validate_optional_playlist_filter(Some(invalid)).unwrap_err();
            assert!(matches!(
                error,
                LibraryServiceError::InvalidInput {
                    field: "playlist_id",
                    reason: "YouTube playlist ID is invalid"
                }
            ));
            if !invalid.is_empty() {
                assert!(!error.to_string().contains(invalid));
            }
        }

        assert!(validate_item_id("lib-1").is_ok());
        for invalid in [
            String::new(),
            " padded ".to_owned(),
            "line\nbreak".to_owned(),
            "x".repeat(MAX_LIBRARY_ID_BYTES + 1),
        ] {
            let error = validate_item_id(&invalid).unwrap_err();
            assert!(matches!(
                error,
                LibraryServiceError::InvalidInput {
                    field: "item_id",
                    reason: "invalid library item ID"
                }
            ));
            assert_eq!(error.kind(), "invalid_input");
        }
    }

    #[test]
    fn probe_file_handles_regular_files_missing_entries_and_directories() {
        let root = std::env::temp_dir().join(format!("fetchly-t501-probe-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).expect("create temp dir");
        let file = root.join("video.mp4");
        fs::write(&file, b"123456789").expect("write probe file");

        let available = probe_file(file.to_string_lossy().as_ref());
        assert_eq!(available.status, LibraryItemStatus::Available);
        assert_eq!(available.size_bytes, 9);

        let missing = probe_file(root.join("absent.mp4").to_string_lossy().as_ref());
        assert_eq!(missing.status, LibraryItemStatus::Missing);
        assert_eq!(missing.size_bytes, 0);

        let directory = probe_file(root.to_string_lossy().as_ref());
        assert_eq!(directory.status, LibraryItemStatus::Missing);
        assert_eq!(directory.size_bytes, 0);

        assert_eq!(probe_file("   ").status, LibraryItemStatus::Missing);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn utc_timestamp_formatter_produces_iso8601_utc_text() {
        assert_eq!(format_utc_timestamp(0, 0), "1970-01-01T00:00:00.000Z");
        assert_eq!(
            format_utc_timestamp(1_700_000_000, 123),
            "2023-11-14T22:13:20.123Z"
        );
        let now = utc_now_iso8601();
        assert!(now.ends_with('Z'));
        assert_eq!(now.len(), 24);
    }

    #[tokio::test]
    async fn service_indexes_idempotently_and_verifies_without_deleting_records() {
        let pool = initialize_in_memory().await.expect("in-memory db");
        let downloads = SqliteDownloadsRepository::new(pool.clone());
        let service = LibraryService::new(pool.clone());

        let root = std::env::temp_dir().join(format!("fetchly-t501-service-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).expect("create temp dir");
        let file = root.join("Example video [dQw4w9WgXcQ].m4a");
        fs::write(&file, b"sample-audio").expect("write media file");
        let path = file.to_string_lossy().into_owned();

        let mut job = sample_completed_job(&Uuid::new_v4().to_string(), &path);
        job.preset = FormatPreset::AudioM4a;
        job.title = "  ".to_owned();
        downloads.insert(&job).await.expect("insert completed job");

        let first = service
            .index_completed_job(&job)
            .await
            .expect("first index");
        assert_eq!(first.download_id.as_deref(), Some(job.id.as_str()));
        assert_eq!(first.video_id, job.video_id);
        assert_eq!(first.title, "dQw4w9WgXcQ");
        assert_eq!(first.channel.as_deref(), Some("Example channel"));
        assert_eq!(first.duration_seconds, Some(213));
        assert_eq!(first.file_path, path);
        assert_eq!(first.file_size_bytes, 12);
        assert_eq!(first.status, LibraryItemStatus::Available);
        assert_eq!(first.quality.as_deref(), Some("audioM4a"));
        assert_eq!(first.format.as_deref(), Some("m4a"));
        assert_eq!(first.downloaded_at, "2026-12-21T00:00:02.000Z");
        assert!(Uuid::parse_str(&first.id).is_ok());

        let second = service
            .index_completed_job(&job)
            .await
            .expect("repeat index");
        assert_eq!(second, first);
        assert_eq!(
            service.repository().list().await.unwrap().len(),
            1,
            "repeated completion must not duplicate rows"
        );

        assert_eq!(service.list(None, None).await.unwrap(), vec![first.clone()]);
        assert_eq!(
            service
                .list(Some("example"), None)
                .await
                .unwrap()
                .iter()
                .map(|item| item.id.as_str())
                .collect::<Vec<_>>(),
            vec![first.id.as_str()]
        );
        assert!(
            service
                .list(Some("no-match"), None)
                .await
                .unwrap()
                .is_empty()
        );

        // Externally deleted file becomes missing (size 0) without deleting
        // the record; restoring the file makes verify report it available.
        fs::remove_file(&file).expect("remove media file");
        let missing = service.verify().await.expect("verify missing");
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].status, LibraryItemStatus::Missing);
        assert_eq!(missing[0].file_size_bytes, 0);
        assert_eq!(missing[0].id, first.id);
        assert!(service.repository().get(&first.id).await.unwrap().is_some());

        fs::write(&file, b"restored-media").expect("restore media file");
        let restored = service.list(None, None).await.expect("list restored");
        assert_eq!(restored[0].status, LibraryItemStatus::Available);
        assert_eq!(restored[0].file_size_bytes, 14);

        // Removing a record never deletes the file on disk.
        service
            .remove_record(&first.id)
            .await
            .expect("remove record");
        assert!(file.is_file(), "record removal must keep the file");
        assert!(service.repository().get(&first.id).await.unwrap().is_none());
        assert!(matches!(
            service.remove_record(&first.id).await,
            Err(LibraryServiceError::NotFound)
        ));

        let _ = fs::remove_dir_all(&root);
        pool.close().await;
    }

    #[tokio::test]
    async fn indexing_rejects_incomplete_jobs_and_jobs_without_final_paths() {
        let pool = initialize_in_memory().await.expect("in-memory db");
        let service = LibraryService::new(pool.clone());

        let mut running = sample_completed_job(&Uuid::new_v4().to_string(), "/tmp/out.mp4");
        running.status = DownloadStatus::Running;
        assert!(matches!(
            service.index_completed_job(&running).await,
            Err(LibraryServiceError::JobNotCompleted)
        ));
        assert_eq!(
            LibraryServiceError::JobNotCompleted.kind(),
            "job_not_completed"
        );

        let mut no_path = sample_completed_job(&Uuid::new_v4().to_string(), "/tmp/out.mp4");
        no_path.file_path = None;
        assert!(matches!(
            service.index_completed_job(&no_path).await,
            Err(LibraryServiceError::MissingFilePath)
        ));
        no_path.file_path = Some("   ".to_owned());
        assert!(matches!(
            service.index_completed_job(&no_path).await,
            Err(LibraryServiceError::MissingFilePath)
        ));
        assert!(service.repository().list().await.unwrap().is_empty());

        pool.close().await;
    }
}
