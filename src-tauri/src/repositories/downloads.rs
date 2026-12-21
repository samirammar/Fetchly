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

/// Persistence contract for download jobs.
pub trait DownloadsRepository: Send + Sync {
    /// Inserts a new job row; fails if the ID already exists or a referenced
    /// playlist does not exist.
    fn insert(&self, job: &DownloadJob) -> impl Future<Output = RepositoryResult<()>> + Send;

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

impl DownloadsRepository for SqliteDownloadsRepository {
    async fn insert(&self, job: &DownloadJob) -> RepositoryResult<()> {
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
        .execute(&self.pool)
        .await?;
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
