//! Download job repository backed by the `downloads` table.
//!
//! Stores persisted [`DownloadJob`] snapshots plus throttled progress updates
//! and playlist-group queries used by the queue and playlist services. State
//! transition rules and engine orchestration stay in the domain/service layers
//! (T-303/T-404), not here.

use std::future::Future;

use fetchly_shared::{DownloadJob, DownloadStatus, ErrorCode, FormatPreset};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};

use super::{
    RepositoryResult, enum_from_db, enum_to_db, opt_u32, opt_u64, opt_u64_to_db, u32_from_db,
};
use crate::database::DatabaseError;

/// Persisted metadata for one playlist download group (T-402).
///
/// Per-status job counters are aggregated from `downloads` rows; this record
/// stores the planning-time skipped count and the last metadata update time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistGroupRecord {
    /// Playlist ID identifying the group.
    pub playlist_id: String,
    /// Entries skipped during the latest planning pass for the group.
    pub skipped_count: u32,
    /// Last metadata update time (UTC ISO-8601).
    pub updated_at: String,
}

/// Metadata written atomically with a playlist job batch (T-402).
///
/// The playlist row is upserted (preserving an existing `created_at`), the
/// group record is upserted, and all jobs are inserted in the same SQLite
/// transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistBatchMetadata {
    /// Playlist ID; must also match every job's `playlist_id`.
    pub playlist_id: String,
    /// Playlist title from flat metadata.
    pub title: String,
    /// Playlist channel/uploader when known.
    pub uploader: Option<String>,
    /// Source-reported total item count (may exceed the returned entries).
    pub item_count: u32,
    /// Canonical playlist URL when available.
    pub source_url: Option<String>,
    /// Entries skipped during planning (no jobs are created for them).
    pub skipped_count: u32,
    /// Batch timestamp (UTC ISO-8601) used for created/updated metadata.
    pub updated_at: String,
}

/// Aggregated job status counters and progress sum for one playlist group.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaylistJobAggregate {
    /// Jobs waiting in the queue.
    pub queued: u32,
    /// Jobs currently running.
    pub running: u32,
    /// Jobs paused and resumable.
    pub paused: u32,
    /// Jobs completed and verified.
    pub completed: u32,
    /// Jobs that failed.
    pub failed: u32,
    /// Jobs canceled by the user.
    pub canceled: u32,
    /// Sum of completion fractions: completed jobs count as `1.0`, running
    /// and paused jobs contribute their persisted fraction (or `0.0` when
    /// unknown), and queued/failed/canceled jobs contribute `0.0`.
    pub progress_sum: f64,
}

impl PlaylistJobAggregate {
    /// Total number of persisted jobs in the group.
    pub fn total_jobs(&self) -> u32 {
        self.queued
            .saturating_add(self.running)
            .saturating_add(self.paused)
            .saturating_add(self.completed)
            .saturating_add(self.failed)
            .saturating_add(self.canceled)
    }
}

/// Persistence contract for download jobs.
pub trait DownloadsRepository: Send + Sync {
    /// Inserts a new job row; fails if the ID already exists or a referenced
    /// playlist does not exist.
    fn insert(&self, job: &DownloadJob) -> impl Future<Output = RepositoryResult<()>> + Send;

    /// Inserts all jobs in a single SQLite transaction; any failure rolls back
    /// every row from the batch.
    fn insert_batch(
        &self,
        jobs: &[DownloadJob],
    ) -> impl Future<Output = RepositoryResult<()>> + Send;

    /// Atomically upserts the playlist metadata row, upserts the playlist
    /// download group record, and inserts all batch jobs in one SQLite
    /// transaction. Any failure rolls back every write, including metadata.
    fn insert_playlist_batch(
        &self,
        metadata: &PlaylistBatchMetadata,
        jobs: &[DownloadJob],
    ) -> impl Future<Output = RepositoryResult<()>> + Send;

    /// Returns a job by ID.
    fn get(&self, id: &str) -> impl Future<Output = RepositoryResult<Option<DownloadJob>>> + Send;

    /// Returns all jobs in FIFO insertion/creation order.
    fn list(&self) -> impl Future<Output = RepositoryResult<Vec<DownloadJob>>> + Send;

    /// Returns jobs with the given status in FIFO order.
    fn list_by_status(
        &self,
        status: DownloadStatus,
    ) -> impl Future<Output = RepositoryResult<Vec<DownloadJob>>> + Send;

    /// Returns all jobs belonging to a playlist group ordered by their
    /// original playlist index.
    fn list_by_playlist(
        &self,
        playlist_id: &str,
    ) -> impl Future<Output = RepositoryResult<Vec<DownloadJob>>> + Send;

    /// Updates all mutable job fields by ID, leaving `created_at` and the
    /// original insertion order intact. Returns `true` when a row was updated.
    fn update(&self, job: &DownloadJob) -> impl Future<Output = RepositoryResult<bool>> + Send;

    /// Updates only the throttled progress columns for an active job without
    /// rewriting the whole row. Returns `true` when a row was updated.
    fn update_progress(
        &self,
        job_id: &str,
        progress: Option<f64>,
        downloaded_bytes: Option<u64>,
        total_bytes: Option<u64>,
        speed_bps: Option<u64>,
        eta_seconds: Option<u64>,
    ) -> impl Future<Output = RepositoryResult<bool>> + Send;

    /// Deletes a job by ID. A linked library row keeps existing with its
    /// `download_id` cleared by the foreign key. Never touches media files.
    fn delete(&self, id: &str) -> impl Future<Output = RepositoryResult<bool>> + Send;

    /// Returns the persisted group metadata for a playlist ID.
    fn get_playlist_group(
        &self,
        playlist_id: &str,
    ) -> impl Future<Output = RepositoryResult<Option<PlaylistGroupRecord>>> + Send;

    /// Returns all persisted playlist group records ordered by playlist ID.
    fn list_playlist_groups(
        &self,
    ) -> impl Future<Output = RepositoryResult<Vec<PlaylistGroupRecord>>> + Send;

    /// Aggregates real per-status job counts and the progress sum for one
    /// playlist ID in a single SQL query.
    fn aggregate_playlist_jobs(
        &self,
        playlist_id: &str,
    ) -> impl Future<Output = RepositoryResult<PlaylistJobAggregate>> + Send;
}

/// SQLite-backed [`DownloadsRepository`].
#[derive(Debug, Clone)]
pub struct SqliteDownloadsRepository {
    pool: SqlitePool,
}

impl SqliteDownloadsRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }
}

const DOWNLOAD_COLUMNS: &str = "id, video_id, playlist_id, playlist_index, title, channel, \
duration_sec, preset, status, progress, downloaded_bytes, total_bytes, speed_bps, eta_sec, \
dest_dir, file_path, error_code, error_message, retry_count, created_at, started_at, finished_at";

fn validate_progress(progress: Option<f64>) -> RepositoryResult<Option<f64>> {
    if let Some(value) = progress
        && (!value.is_finite() || !(0.0..=1.0).contains(&value))
    {
        return Err(DatabaseError::InvalidValue {
            field: "progress",
            reason: "must be a finite fraction between 0.0 and 1.0",
        });
    }
    Ok(progress)
}

fn playlist_index_to_db(value: Option<u32>) -> RepositoryResult<Option<i64>> {
    match value {
        Some(0) => Err(DatabaseError::InvalidValue {
            field: "playlist_index",
            reason: "must be 1-based",
        }),
        Some(index) => Ok(Some(i64::from(index))),
        None => Ok(None),
    }
}

fn row_to_job(row: &SqliteRow) -> RepositoryResult<DownloadJob> {
    let preset_raw: String = row.try_get("preset")?;
    let preset: FormatPreset = enum_from_db("preset", preset_raw)?;
    let status_raw: String = row.try_get("status")?;
    let status: DownloadStatus = enum_from_db("status", status_raw)?;
    let error_code_raw: Option<String> = row.try_get("error_code")?;
    let error_code = error_code_raw
        .map(|raw| enum_from_db::<ErrorCode>("error_code", raw))
        .transpose()?;

    let playlist_index: Option<i64> = row.try_get("playlist_index")?;
    let duration_sec: Option<i64> = row.try_get("duration_sec")?;
    let downloaded_bytes: Option<i64> = row.try_get("downloaded_bytes")?;
    let total_bytes: Option<i64> = row.try_get("total_bytes")?;
    let speed_bps: Option<i64> = row.try_get("speed_bps")?;
    let eta_sec: Option<i64> = row.try_get("eta_sec")?;
    let retry_count: i64 = row.try_get("retry_count")?;
    let progress: Option<f64> = row.try_get("progress")?;
    if let Some(value) = progress
        && (!value.is_finite() || !(0.0..=1.0).contains(&value))
    {
        return Err(DatabaseError::InvalidStoredValue {
            column: "progress",
            value: value.to_string(),
        });
    }

    Ok(DownloadJob {
        id: row.try_get("id")?,
        video_id: row.try_get("video_id")?,
        playlist_id: row.try_get("playlist_id")?,
        playlist_index: opt_u32("playlist_index", playlist_index)?,
        title: row.try_get("title")?,
        channel: row.try_get("channel")?,
        duration_seconds: opt_u32("duration_sec", duration_sec)?,
        preset,
        status,
        progress,
        downloaded_bytes: opt_u64("downloaded_bytes", downloaded_bytes)?,
        total_bytes: opt_u64("total_bytes", total_bytes)?,
        speed_bps: opt_u64("speed_bps", speed_bps)?,
        eta_seconds: opt_u64("eta_sec", eta_sec)?,
        dest_dir: row.try_get("dest_dir")?,
        file_path: row.try_get("file_path")?,
        error_code,
        error_message: row.try_get("error_message")?,
        retry_count: u32_from_db("retry_count", retry_count)?,
        created_at: row.try_get("created_at")?,
        started_at: row.try_get("started_at")?,
        finished_at: row.try_get("finished_at")?,
    })
}

async fn insert_job_on(
    connection: &mut sqlx::SqliteConnection,
    job: &DownloadJob,
) -> RepositoryResult<()> {
    let status = enum_to_db(&job.status, "status")?;
    let error_code = job
        .error_code
        .as_ref()
        .map(|code| enum_to_db(code, "error_code"))
        .transpose()?;
    let progress = validate_progress(job.progress)?;
    let playlist_index = playlist_index_to_db(job.playlist_index)?;
    let downloaded_bytes = opt_u64_to_db("downloaded_bytes", job.downloaded_bytes)?;
    let total_bytes = opt_u64_to_db("total_bytes", job.total_bytes)?;
    let speed_bps = opt_u64_to_db("speed_bps", job.speed_bps)?;
    let eta_sec = opt_u64_to_db("eta_sec", job.eta_seconds)?;
    let audio_only = if job.preset.is_audio_only() {
        1_i64
    } else {
        0_i64
    };

    sqlx::query(
        "INSERT INTO downloads (id, video_id, playlist_id, playlist_index, title, channel, \
         duration_sec, preset, audio_only, status, progress, downloaded_bytes, total_bytes, \
         speed_bps, eta_sec, dest_dir, file_path, error_code, error_message, retry_count, \
         created_at, started_at, finished_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&job.id)
    .bind(&job.video_id)
    .bind(&job.playlist_id)
    .bind(playlist_index)
    .bind(&job.title)
    .bind(&job.channel)
    .bind(job.duration_seconds.map(i64::from))
    .bind(job.preset.as_str())
    .bind(audio_only)
    .bind(status)
    .bind(progress)
    .bind(downloaded_bytes)
    .bind(total_bytes)
    .bind(speed_bps)
    .bind(eta_sec)
    .bind(&job.dest_dir)
    .bind(&job.file_path)
    .bind(error_code)
    .bind(&job.error_message)
    .bind(i64::from(job.retry_count))
    .bind(&job.created_at)
    .bind(&job.started_at)
    .bind(&job.finished_at)
    .execute(&mut *connection)
    .await?;
    Ok(())
}

fn row_to_playlist_group(row: &SqliteRow) -> RepositoryResult<PlaylistGroupRecord> {
    let skipped_count: i64 = row.try_get("skipped_count")?;
    Ok(PlaylistGroupRecord {
        playlist_id: row.try_get("playlist_id")?,
        skipped_count: u32_from_db("skipped_count", skipped_count)?,
        updated_at: row.try_get("updated_at")?,
    })
}

impl DownloadsRepository for SqliteDownloadsRepository {
    async fn insert(&self, job: &DownloadJob) -> RepositoryResult<()> {
        let mut connection = self.pool.acquire().await?;
        insert_job_on(&mut connection, job).await
    }

    async fn insert_batch(&self, jobs: &[DownloadJob]) -> RepositoryResult<()> {
        let mut transaction = self.pool.begin().await?;
        for job in jobs {
            insert_job_on(&mut transaction, job).await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    async fn insert_playlist_batch(
        &self,
        metadata: &PlaylistBatchMetadata,
        jobs: &[DownloadJob],
    ) -> RepositoryResult<()> {
        for job in jobs {
            if job.playlist_id.as_deref() != Some(metadata.playlist_id.as_str()) {
                return Err(DatabaseError::InvalidValue {
                    field: "playlist_id",
                    reason: "job must belong to the batch playlist",
                });
            }
        }

        let mut transaction = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO playlists (id, title, uploader, item_count, source_url, created_at) \
             VALUES (?, ?, ?, ?, ?, ?) \
             ON CONFLICT(id) DO UPDATE SET \
                 title = excluded.title, \
                 uploader = excluded.uploader, \
                 item_count = excluded.item_count, \
                 source_url = excluded.source_url",
        )
        .bind(&metadata.playlist_id)
        .bind(&metadata.title)
        .bind(&metadata.uploader)
        .bind(i64::from(metadata.item_count))
        .bind(&metadata.source_url)
        .bind(&metadata.updated_at)
        .execute(&mut *transaction)
        .await?;

        sqlx::query(
            "INSERT INTO playlist_download_groups (playlist_id, skipped_count, updated_at) \
             VALUES (?, ?, ?) \
             ON CONFLICT(playlist_id) DO UPDATE SET \
                 skipped_count = excluded.skipped_count, \
                 updated_at = excluded.updated_at",
        )
        .bind(&metadata.playlist_id)
        .bind(i64::from(metadata.skipped_count))
        .bind(&metadata.updated_at)
        .execute(&mut *transaction)
        .await?;

        for job in jobs {
            insert_job_on(&mut transaction, job).await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    async fn get(&self, id: &str) -> RepositoryResult<Option<DownloadJob>> {
        let query = format!("SELECT {DOWNLOAD_COLUMNS} FROM downloads WHERE id = ?");
        let row = sqlx::query(&query)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(row_to_job).transpose()
    }

    async fn list(&self) -> RepositoryResult<Vec<DownloadJob>> {
        let query =
            format!("SELECT {DOWNLOAD_COLUMNS} FROM downloads ORDER BY created_at ASC, rowid ASC");
        let rows = sqlx::query(&query).fetch_all(&self.pool).await?;
        rows.iter().map(row_to_job).collect()
    }

    async fn list_by_status(&self, status: DownloadStatus) -> RepositoryResult<Vec<DownloadJob>> {
        let status = enum_to_db(&status, "status")?;
        let query = format!(
            "SELECT {DOWNLOAD_COLUMNS} FROM downloads WHERE status = ? \
             ORDER BY created_at ASC, rowid ASC"
        );
        let rows = sqlx::query(&query)
            .bind(status)
            .fetch_all(&self.pool)
            .await?;
        rows.iter().map(row_to_job).collect()
    }

    async fn list_by_playlist(&self, playlist_id: &str) -> RepositoryResult<Vec<DownloadJob>> {
        let query = format!(
            "SELECT {DOWNLOAD_COLUMNS} FROM downloads WHERE playlist_id = ? \
             ORDER BY playlist_index IS NULL, playlist_index ASC, created_at ASC, rowid ASC"
        );
        let rows = sqlx::query(&query)
            .bind(playlist_id)
            .fetch_all(&self.pool)
            .await?;
        rows.iter().map(row_to_job).collect()
    }

    async fn update(&self, job: &DownloadJob) -> RepositoryResult<bool> {
        let status = enum_to_db(&job.status, "status")?;
        let error_code = job
            .error_code
            .as_ref()
            .map(|code| enum_to_db(code, "error_code"))
            .transpose()?;
        let progress = validate_progress(job.progress)?;
        let playlist_index = playlist_index_to_db(job.playlist_index)?;
        let downloaded_bytes = opt_u64_to_db("downloaded_bytes", job.downloaded_bytes)?;
        let total_bytes = opt_u64_to_db("total_bytes", job.total_bytes)?;
        let speed_bps = opt_u64_to_db("speed_bps", job.speed_bps)?;
        let eta_sec = opt_u64_to_db("eta_sec", job.eta_seconds)?;
        let audio_only = if job.preset.is_audio_only() {
            1_i64
        } else {
            0_i64
        };

        let result = sqlx::query(
            "UPDATE downloads SET \
                 video_id = ?, playlist_id = ?, playlist_index = ?, title = ?, channel = ?, \
                 duration_sec = ?, preset = ?, audio_only = ?, status = ?, progress = ?, \
                 downloaded_bytes = ?, total_bytes = ?, speed_bps = ?, eta_sec = ?, dest_dir = ?, \
                 file_path = ?, error_code = ?, error_message = ?, retry_count = ?, started_at = ?, \
                 finished_at = ? \
             WHERE id = ?",
        )
        .bind(&job.video_id)
        .bind(&job.playlist_id)
        .bind(playlist_index)
        .bind(&job.title)
        .bind(&job.channel)
        .bind(job.duration_seconds.map(i64::from))
        .bind(job.preset.as_str())
        .bind(audio_only)
        .bind(status)
        .bind(progress)
        .bind(downloaded_bytes)
        .bind(total_bytes)
        .bind(speed_bps)
        .bind(eta_sec)
        .bind(&job.dest_dir)
        .bind(&job.file_path)
        .bind(error_code)
        .bind(&job.error_message)
        .bind(i64::from(job.retry_count))
        .bind(&job.started_at)
        .bind(&job.finished_at)
        .bind(&job.id)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    async fn update_progress(
        &self,
        job_id: &str,
        progress: Option<f64>,
        downloaded_bytes: Option<u64>,
        total_bytes: Option<u64>,
        speed_bps: Option<u64>,
        eta_seconds: Option<u64>,
    ) -> RepositoryResult<bool> {
        let progress = validate_progress(progress)?;
        let downloaded_bytes = opt_u64_to_db("downloaded_bytes", downloaded_bytes)?;
        let total_bytes = opt_u64_to_db("total_bytes", total_bytes)?;
        let speed_bps = opt_u64_to_db("speed_bps", speed_bps)?;
        let eta_sec = opt_u64_to_db("eta_sec", eta_seconds)?;

        let result = sqlx::query(
            "UPDATE downloads SET \
                 progress = ?, downloaded_bytes = ?, total_bytes = ?, speed_bps = ?, eta_sec = ? \
             WHERE id = ?",
        )
        .bind(progress)
        .bind(downloaded_bytes)
        .bind(total_bytes)
        .bind(speed_bps)
        .bind(eta_sec)
        .bind(job_id)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    async fn delete(&self, id: &str) -> RepositoryResult<bool> {
        let result = sqlx::query("DELETE FROM downloads WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    async fn get_playlist_group(
        &self,
        playlist_id: &str,
    ) -> RepositoryResult<Option<PlaylistGroupRecord>> {
        let row = sqlx::query(
            "SELECT playlist_id, skipped_count, updated_at \
             FROM playlist_download_groups WHERE playlist_id = ?",
        )
        .bind(playlist_id)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(row_to_playlist_group).transpose()
    }

    async fn list_playlist_groups(&self) -> RepositoryResult<Vec<PlaylistGroupRecord>> {
        let rows = sqlx::query(
            "SELECT playlist_id, skipped_count, updated_at \
             FROM playlist_download_groups ORDER BY playlist_id ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(row_to_playlist_group).collect()
    }

    async fn aggregate_playlist_jobs(
        &self,
        playlist_id: &str,
    ) -> RepositoryResult<PlaylistJobAggregate> {
        let row = sqlx::query(
            "SELECT \
                 COALESCE(SUM(CASE WHEN status = 'queued' THEN 1 ELSE 0 END), 0) AS queued, \
                 COALESCE(SUM(CASE WHEN status = 'running' THEN 1 ELSE 0 END), 0) AS running, \
                 COALESCE(SUM(CASE WHEN status = 'paused' THEN 1 ELSE 0 END), 0) AS paused, \
                 COALESCE(SUM(CASE WHEN status = 'completed' THEN 1 ELSE 0 END), 0) AS completed, \
                 COALESCE(SUM(CASE WHEN status = 'failed' THEN 1 ELSE 0 END), 0) AS failed, \
                 COALESCE(SUM(CASE WHEN status = 'canceled' THEN 1 ELSE 0 END), 0) AS canceled, \
                 CAST(COALESCE(SUM(CASE \
                     WHEN status = 'completed' THEN 1.0 \
                     WHEN status IN ('running', 'paused') THEN COALESCE(progress, 0.0) \
                     ELSE 0.0 \
                 END), 0.0) AS REAL) AS progress_sum \
             FROM downloads WHERE playlist_id = ?",
        )
        .bind(playlist_id)
        .fetch_one(&self.pool)
        .await?;

        let queued: i64 = row.try_get("queued")?;
        let running: i64 = row.try_get("running")?;
        let paused: i64 = row.try_get("paused")?;
        let completed: i64 = row.try_get("completed")?;
        let failed: i64 = row.try_get("failed")?;
        let canceled: i64 = row.try_get("canceled")?;
        let progress_sum: f64 = row.try_get("progress_sum")?;
        Ok(PlaylistJobAggregate {
            queued: u32_from_db("queued", queued)?,
            running: u32_from_db("running", running)?,
            paused: u32_from_db("paused", paused)?,
            completed: u32_from_db("completed", completed)?,
            failed: u32_from_db("failed", failed)?,
            canceled: u32_from_db("canceled", canceled)?,
            progress_sum: if progress_sum.is_finite() {
                progress_sum.max(0.0)
            } else {
                0.0
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation_rejects_invalid_progress_and_zero_playlist_index() {
        assert!(validate_progress(Some(0.0)).unwrap() == Some(0.0));
        assert!(validate_progress(Some(1.0)).unwrap() == Some(1.0));
        assert!(validate_progress(None).unwrap().is_none());
        assert!(matches!(
            validate_progress(Some(1.5)),
            Err(DatabaseError::InvalidValue {
                field: "progress",
                ..
            })
        ));
        assert!(matches!(
            validate_progress(Some(f64::NAN)),
            Err(DatabaseError::InvalidValue {
                field: "progress",
                ..
            })
        ));
        assert_eq!(playlist_index_to_db(Some(3)).unwrap(), Some(3));
        assert!(matches!(
            playlist_index_to_db(Some(0)),
            Err(DatabaseError::InvalidValue {
                field: "playlist_index",
                ..
            })
        ));
    }
}
