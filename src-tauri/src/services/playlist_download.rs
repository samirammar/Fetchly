//! Playlist download orchestration, group controls, and summary events
//! (T-402).
//!
//! [`PlaylistDownloadService`] coordinates the T-401 pure planner, the T-303
//! download manager/queue, and the SQLite repositories:
//!
//! - **Start**: validates the playlist input/selection/preset, fetches flat
//!   playlist metadata through T-203 (or an injected test provider), runs the
//!   planner against a fresh jobs/library snapshot, verifies the plan inside
//!   the core-managed download root, and creates all item jobs atomically in
//!   one transaction grouped under the playlist folder and ID. Skipped entries
//!   never become jobs; the persisted group record stores their count. Jobs
//!   are enqueued through the global manager queue, so the global concurrency
//!   setting applies and one failed item never stops the rest.
//! - **Bulk controls**: pause (queued/running -> paused), resume (paused/queued
//!   -> scheduled), cancel (queued/running/paused -> canceled, including
//!   job-owned partial cleanup via the manager), and retry failed (failed items
//!   only, bounded by the manager retry limit). Operations are idempotent and
//!   tolerate jobs whose state changed concurrently.
//! - **Summary**: [`PlaylistSummary`] is computed live from real database
//!   counts (jobs plus skipped entries) and emitted as `playlist://summary`
//!   through [`PlaylistSummaryTracker`]. The tracker observes manager state
//!   and progress updates through the [`JobEventObserver`] hook, emits state
//!   changes promptly, and throttles progress-only refreshes. Skipped items
//!   count as resolved completion for `overall_progress`; completed jobs count
//!   as `1.0`, running/paused jobs contribute their persisted fraction, and
//!   queued/failed/canceled jobs contribute `0.0`.
//!
//! Security boundaries: the UI only sends a playlist ID/URL, optional original
//! entry indexes, and a preset wire value. Paths, templates, and raw engine
//! options are core-managed; errors never include raw stderr, titles, paths,
//! or echoed input.

use std::collections::HashMap;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use fetchly_shared::{
    AppSettings, DownloadJob, DownloadProgressEvent, DownloadStatus, ErrorCode, FormatPreset,
    PlaylistInfo, PlaylistSummary, PlaylistSummaryEvent,
};
use sqlx::SqlitePool;
use tokio::sync::Notify;

use crate::adapters::playlist_metadata::{PlaylistMetadataAdapter, PlaylistMetadataError};
use crate::adapters::process_runner::TokioProcessRunner;
use crate::app::events::EventEmitter;
use crate::app::paths::AppPaths;
use crate::database::DatabaseError;
use crate::domain::youtube_url::{YouTubeUrlError, canonical_playlist_url, parse_youtube_url};
use crate::repositories::{
    DownloadsRepository, LibraryRepository, PlaylistBatchMetadata, PlaylistsRepository,
    SqliteDownloadsRepository, SqliteLibraryRepository, SqlitePlaylistsRepository,
    SqliteSettingsRepository,
};
use crate::services::download_manager::{
    DownloadManager, DownloadManagerError, JobEventObserver, NewDownloadJob, utc_now,
};
use crate::services::engine_manager::{EngineError, EngineKind, resolve_engine_path};
use crate::services::output_planner;
use crate::services::playlist_planner::{self, PlaylistPlanError};
use crate::services::settings_service::{SettingsError, SettingsService};
use crate::services::youtube_session::YouTubeSessionService;

/// Default throttle interval for progress-only playlist summary refreshes
/// (two updates per second, matching T-303's progress throttle).
pub const DEFAULT_SUMMARY_INTERVAL: Duration = Duration::from_millis(500);

/// Safe errors returned by [`PlaylistDownloadService`].
///
/// Variants carry static field/reason categories or delegate to existing
/// sanitized service/adapter errors; they never echo titles, paths, IDs, URLs,
/// or raw engine output.
#[derive(Debug, thiserror::Error)]
pub enum PlaylistDownloadError {
    /// The playlist URL failed T-201 parsing/validation.
    #[error(transparent)]
    InvalidUrl(#[from] YouTubeUrlError),
    /// The input URL is a valid YouTube URL without a playlist ID.
    #[error("the URL does not reference a playlist")]
    NotAPlaylist,
    /// A playlist ID, selection, or other playlist download input failed
    /// validation.
    #[error("invalid playlist download input ({field}): {reason}")]
    InvalidInput {
        /// Stable field category for safe details.
        field: &'static str,
        /// Static reason (never echoes user input).
        reason: &'static str,
    },
    /// Playlist metadata extraction failed.
    #[error(transparent)]
    Metadata(#[from] PlaylistMetadataError),
    /// Playlist planning or root containment failed.
    #[error(transparent)]
    Plan(#[from] PlaylistPlanError),
    /// The download manager rejected a start or control action.
    #[error(transparent)]
    Download(#[from] DownloadManagerError),
    /// SQLite persistence failed.
    #[error(transparent)]
    Database(#[from] DatabaseError),
    /// Settings could not be loaded.
    #[error(transparent)]
    Settings(#[from] SettingsError),
    /// The configured engine could not be resolved for metadata extraction.
    #[error(transparent)]
    Engine(#[from] EngineError),
    /// No download group/jobs exist for the requested playlist ID.
    #[error("playlist download group not found")]
    NotFound,
    /// The group metadata was written but could not be aggregated afterwards.
    #[error("playlist summary unavailable")]
    SummaryUnavailable,
}

/// Injectable playlist metadata provider used by tests (production resolves
/// `yt-dlp` from settings and runs the T-203 adapter).
pub trait PlaylistMetadataProvider: Send + Sync {
    /// Fetches flat playlist metadata for a canonical playlist URL.
    fn fetch_playlist(
        &self,
        canonical_playlist_url: String,
    ) -> Pin<Box<dyn Future<Output = Result<PlaylistInfo, PlaylistMetadataError>> + Send>>;
}

/// Resolves a playlist ID or YouTube URL to a validated playlist ID.
///
/// Bare playlist IDs use the T-201 playlist ID contract
/// (`[A-Za-z0-9_-]{10,64}`). URLs go through the authoritative T-201 parser:
/// `/playlist?list=` and `watch?v=...&list=...` URLs are accepted using their
/// playlist ID; video URLs without a playlist are rejected as
/// [`PlaylistDownloadError::NotAPlaylist`], and malformed/spoofed URLs map to
/// safe T-201 invalid-URL errors without echoing the input.
pub fn resolve_playlist_input(input: &str) -> Result<String, PlaylistDownloadError> {
    if canonical_playlist_url(input).is_ok() {
        return Ok(input.to_owned());
    }
    let parsed = parse_youtube_url(input)?;
    match parsed.playlist_id {
        Some(playlist_id) if canonical_playlist_url(&playlist_id).is_ok() => Ok(playlist_id),
        _ => Err(PlaylistDownloadError::NotAPlaylist),
    }
}

/// Validates a bare playlist ID against the T-201 playlist ID contract.
pub fn validate_playlist_id(playlist_id: &str) -> Result<(), PlaylistDownloadError> {
    if canonical_playlist_url(playlist_id).is_ok() {
        Ok(())
    } else {
        Err(PlaylistDownloadError::InvalidInput {
            field: "playlist_id",
            reason: "YouTube playlist ID is invalid",
        })
    }
}

/// Validates an optional selected-index list.
///
/// `None` selects the whole playlist. An explicit selection must be non-empty
/// and every original 1-based entry index must be at least 1; duplicate and
/// unknown indexes are tolerated by the T-401 planner (deduplicated/ignored).
pub fn validate_selected_indices(
    selected_indices: Option<&[u32]>,
) -> Result<(), PlaylistDownloadError> {
    let Some(indices) = selected_indices else {
        return Ok(());
    };
    if indices.is_empty() {
        return Err(PlaylistDownloadError::InvalidInput {
            field: "selection",
            reason: "select at least one playlist entry",
        });
    }
    if indices.contains(&0) {
        return Err(PlaylistDownloadError::InvalidInput {
            field: "selection",
            reason: "playlist entry indexes must be at least 1",
        });
    }
    Ok(())
}

/// Coordinates playlist job creation, bulk actions, and summary queries.
#[derive(Clone)]
pub struct PlaylistDownloadService {
    pool: SqlitePool,
    settings: SettingsService<SqliteSettingsRepository>,
    paths: AppPaths,
    tracker: Arc<PlaylistSummaryTracker>,
    metadata_provider: Option<Arc<dyn PlaylistMetadataProvider>>,
    youtube_session: Option<Arc<YouTubeSessionService>>,
}

impl PlaylistDownloadService {
    /// Creates a service backed by the application repositories and a shared
    /// summary tracker (the same tracker should be attached to the manager via
    /// `DownloadManager::with_job_observer`).
    pub fn new(
        pool: SqlitePool,
        settings: SettingsService<SqliteSettingsRepository>,
        paths: AppPaths,
        tracker: Arc<PlaylistSummaryTracker>,
    ) -> Self {
        Self {
            pool,
            settings,
            paths,
            tracker,
            metadata_provider: None,
            youtube_session: None,
        }
    }

    /// Overrides metadata extraction with an injected provider (tests).
    pub fn with_metadata_provider(mut self, provider: Arc<dyn PlaylistMetadataProvider>) -> Self {
        self.metadata_provider = Some(provider);
        self
    }

    /// Attaches the app-owned YouTube session cookie handoff service for
    /// authorized private playlist metadata extraction (T-807).
    pub fn with_youtube_session(mut self, session: Arc<YouTubeSessionService>) -> Self {
        self.youtube_session = Some(session);
        self
    }

    async fn fetch_playlist(
        &self,
        canonical_url: &str,
        settings: &AppSettings,
    ) -> Result<PlaylistInfo, PlaylistDownloadError> {
        if let Some(provider) = &self.metadata_provider {
            return provider
                .fetch_playlist(canonical_url.to_owned())
                .await
                .map_err(PlaylistDownloadError::Metadata);
        }
        let binary = resolve_engine_path(EngineKind::YtDlp, settings.yt_dlp_path.as_deref(), None)?;
        let adapter =
            PlaylistMetadataAdapter::new(Arc::new(TokioProcessRunner::new())).with_binary(binary);
        let mut result = adapter
            .fetch_playlist_info_with_session(canonical_url, None, None)
            .await;
        let needs_auth = matches!(
            &result,
            Err(PlaylistMetadataError::EngineFailed {
                code: ErrorCode::PlaylistUnavailable | ErrorCode::YoutubeSignInRequired,
                ..
            })
        );
        if needs_auth
            && let Some(session) = &self.youtube_session
            && let Some(cookie_file) = session.prepare_cookie_file().await
        {
            result = adapter
                .fetch_playlist_info_with_session(canonical_url, None, Some(cookie_file.path()))
                .await;
            drop(cookie_file);
        }
        result.map_err(PlaylistDownloadError::Metadata)
    }

    /// Starts a full or partial playlist download and returns the resulting
    /// group summary.
    ///
    /// Metadata is fetched once (never per item), planning runs over fresh
    /// jobs/library snapshots, the plan folder is verified inside the
    /// core-managed root, and all planned jobs plus playlist/group metadata are
    /// created atomically. Skipped entries produce no jobs. Manager state
    /// events and a summary event are emitted; jobs run through the global
    /// queue.
    pub async fn start_playlist(
        &self,
        downloads: &DownloadManager,
        playlist_id_or_url: &str,
        selected_indices: Option<&[u32]>,
        preset: FormatPreset,
    ) -> Result<PlaylistSummary, PlaylistDownloadError> {
        let playlist_id = resolve_playlist_input(playlist_id_or_url)?;
        validate_selected_indices(selected_indices)?;
        let settings = self.settings.load().await?;
        let download_root = self.paths.resolve_download_dir(&settings);
        let canonical_url = canonical_playlist_url(&playlist_id)?;

        let playlist_info = self.fetch_playlist(&canonical_url, &settings).await?;
        if playlist_info.id != playlist_id {
            return Err(PlaylistDownloadError::Metadata(
                PlaylistMetadataError::PlaylistIdMismatch,
            ));
        }
        if playlist_info.entries.is_empty() {
            return Err(PlaylistDownloadError::Metadata(
                PlaylistMetadataError::EmptyPlaylist,
            ));
        }

        let downloads_repo = SqliteDownloadsRepository::new(self.pool.clone());
        let library_repo = SqliteLibraryRepository::new(self.pool.clone());
        let existing_jobs = downloads_repo.list().await?;
        let library_items = library_repo.list().await?;
        let plan = playlist_planner::plan_playlist(
            &playlist_info,
            selected_indices,
            preset,
            &download_root,
            &existing_jobs,
            &library_items,
            |path| {
                std::fs::metadata(path)
                    .map(|metadata| metadata.is_file())
                    .unwrap_or(false)
            },
        )?;
        playlist_planner::verify_plan_within_root(&download_root, &plan)?;
        let dest_dir =
            output_planner::resolve_inside_root(&download_root, Path::new(&plan.folder_name))
                .map_err(PlaylistPlanError::from)?;

        let metadata = PlaylistBatchMetadata {
            playlist_id: plan.playlist_id.clone(),
            title: playlist_info.title.clone(),
            uploader: playlist_info.channel.clone(),
            item_count: playlist_info.item_count,
            source_url: Some(canonical_url),
            skipped_count: plan.skipped_count,
            updated_at: utc_now(),
        };

        let mut inputs = Vec::with_capacity(plan.items.len());
        for item in &plan.items {
            let mut job = NewDownloadJob::new(item.video_id.clone(), preset)
                .with_title(item.title.clone())
                .with_duration_seconds(item.duration_seconds)
                .with_dest_dir(dest_dir.clone())
                .with_playlist(plan.playlist_id.clone(), item.index);
            if let Some(channel) = &item.channel {
                job = job.with_channel(channel.clone());
            }
            inputs.push(job);
        }

        downloads
            .create_playlist_jobs_batch(metadata, inputs)
            .await?;
        self.tracker.schedule_urgent(&plan.playlist_id);
        self.summary(&plan.playlist_id).await
    }

    /// Returns the live aggregate summary for one playlist download group.
    pub async fn summary(
        &self,
        playlist_id: &str,
    ) -> Result<PlaylistSummary, PlaylistDownloadError> {
        validate_playlist_id(playlist_id)?;
        load_playlist_summary(&self.pool, playlist_id)
            .await?
            .ok_or(PlaylistDownloadError::NotFound)
    }

    async fn list_group_jobs(
        &self,
        playlist_id: &str,
    ) -> Result<Vec<DownloadJob>, PlaylistDownloadError> {
        validate_playlist_id(playlist_id)?;
        let repo = SqliteDownloadsRepository::new(self.pool.clone());
        let jobs = repo.list_by_playlist(playlist_id).await?;
        let group = repo.get_playlist_group(playlist_id).await?;
        if jobs.is_empty() && group.is_none() {
            return Err(PlaylistDownloadError::NotFound);
        }
        Ok(jobs)
    }

    /// Pauses every queued or running item of the group.
    ///
    /// Already paused/terminal jobs are left untouched; operations are
    /// idempotent and tolerate jobs that changed state concurrently. Running
    /// processes are terminated by the manager and partial files are kept for
    /// resume.
    pub async fn pause_playlist(
        &self,
        downloads: &DownloadManager,
        playlist_id: &str,
    ) -> Result<PlaylistSummary, PlaylistDownloadError> {
        let mut jobs = self.list_group_jobs(playlist_id).await?;
        // Pause queued items before running ones so freeing an active permit
        // cannot start a queued group item that has not been paused yet.
        jobs.sort_by_key(|job| match job.status {
            DownloadStatus::Queued => 0,
            DownloadStatus::Running => 1,
            _ => 2,
        });
        for job in jobs {
            if matches!(job.status, DownloadStatus::Queued | DownloadStatus::Running) {
                match downloads.pause(&job.id).await {
                    Ok(_) => {}
                    Err(DownloadManagerError::InvalidState(_) | DownloadManagerError::NotFound) => {
                    }
                    Err(error) => return Err(error.into()),
                }
            }
        }
        self.tracker.schedule_urgent(playlist_id);
        self.summary(playlist_id).await
    }

    /// Resumes the group's paused jobs and ensures queued jobs are scheduled.
    ///
    /// Running and terminal jobs are left untouched; calling this on an
    /// already-active group is a safe no-op.
    pub async fn resume_playlist(
        &self,
        downloads: &DownloadManager,
        playlist_id: &str,
    ) -> Result<PlaylistSummary, PlaylistDownloadError> {
        let mut jobs = self.list_group_jobs(playlist_id).await?;
        jobs.sort_by_key(|job| match job.status {
            DownloadStatus::Paused => 0,
            DownloadStatus::Queued => 1,
            _ => 2,
        });
        for job in jobs {
            if matches!(job.status, DownloadStatus::Paused | DownloadStatus::Queued) {
                match downloads.resume(&job.id).await {
                    Ok(_) => {}
                    Err(DownloadManagerError::InvalidState(_) | DownloadManagerError::NotFound) => {
                    }
                    Err(error) => return Err(error.into()),
                }
            }
        }
        self.tracker.schedule_urgent(playlist_id);
        self.summary(playlist_id).await
    }

    /// Cancels every queued, running, or paused item of the group.
    ///
    /// Completed, failed, and already-canceled items are left untouched.
    /// Running processes are terminated and job-owned partial files removed by
    /// the manager; the operation is idempotent and tolerates concurrent state
    /// changes.
    pub async fn cancel_playlist(
        &self,
        downloads: &DownloadManager,
        playlist_id: &str,
    ) -> Result<PlaylistSummary, PlaylistDownloadError> {
        let mut jobs = self.list_group_jobs(playlist_id).await?;
        // Cancel queued and paused items before running ones so a permit freed
        // by canceling a running process cannot start a still-queued group
        // item while the group cancel is in progress.
        jobs.sort_by_key(|job| match job.status {
            DownloadStatus::Queued => 0,
            DownloadStatus::Paused => 1,
            DownloadStatus::Running => 2,
            _ => 3,
        });
        for job in jobs {
            if matches!(
                job.status,
                DownloadStatus::Queued | DownloadStatus::Running | DownloadStatus::Paused
            ) {
                match downloads.cancel(&job.id).await {
                    Ok(_) => {}
                    Err(DownloadManagerError::InvalidState(_) | DownloadManagerError::NotFound) => {
                    }
                    Err(error) => return Err(error.into()),
                }
            }
        }
        self.tracker.schedule_urgent(playlist_id);
        self.summary(playlist_id).await
    }

    /// Retries the group's failed items through the manager's bounded retry.
    ///
    /// Canceled items are not retried by this group action. Failed items at
    /// the manager retry limit (or that changed state concurrently) are skipped
    /// without stopping the remaining items; the returned summary reflects the
    /// real resulting state.
    pub async fn retry_failed_playlist(
        &self,
        downloads: &DownloadManager,
        playlist_id: &str,
    ) -> Result<PlaylistSummary, PlaylistDownloadError> {
        let jobs = self.list_group_jobs(playlist_id).await?;
        for job in jobs {
            if job.status == DownloadStatus::Failed {
                match downloads.retry(&job.id).await {
                    Ok(_) => {}
                    Err(DownloadManagerError::InvalidState(_) | DownloadManagerError::NotFound) => {
                    }
                    Err(error) => return Err(error.into()),
                }
            }
        }
        self.tracker.schedule_urgent(playlist_id);
        self.summary(playlist_id).await
    }
}

/// Loads and aggregates a live [`PlaylistSummary`] from SQLite.
///
/// Returns `None` when neither group metadata nor any playlist job exists.
pub(crate) async fn load_playlist_summary(
    pool: &SqlitePool,
    playlist_id: &str,
) -> Result<Option<PlaylistSummary>, DatabaseError> {
    let downloads_repo = SqliteDownloadsRepository::new(pool.clone());
    let playlists_repo = SqlitePlaylistsRepository::new(pool.clone());
    let group = downloads_repo.get_playlist_group(playlist_id).await?;
    let aggregate = downloads_repo.aggregate_playlist_jobs(playlist_id).await?;
    let job_count = aggregate.total_jobs();
    if group.is_none() && job_count == 0 {
        return Ok(None);
    }

    let skipped = group.as_ref().map_or(0, |record| record.skipped_count);
    let playlist = playlists_repo.get(playlist_id).await?;
    let title = playlist
        .map(|record| record.title)
        .filter(|title| !title.is_empty());
    let total = job_count.saturating_add(skipped);
    let progress_sum = if aggregate.progress_sum.is_finite() {
        aggregate.progress_sum.clamp(0.0, f64::from(job_count))
    } else {
        0.0
    };
    let overall_progress = if total == 0 {
        None
    } else {
        let numerator = f64::from(skipped) + progress_sum;
        Some((numerator / f64::from(total)).clamp(0.0, 1.0))
    };

    Ok(Some(PlaylistSummary {
        playlist_id: playlist_id.to_owned(),
        title,
        total,
        queued: aggregate.queued,
        running: aggregate.running,
        paused: aggregate.paused,
        completed: aggregate.completed,
        failed: aggregate.failed,
        canceled: aggregate.canceled,
        skipped,
        overall_progress,
        updated_at: utc_now(),
    }))
}

#[derive(Debug, Clone, Copy, Default)]
struct PendingFlags {
    urgent: bool,
    progress: bool,
}

#[derive(Default)]
struct TrackerShared {
    pending: HashMap<String, PendingFlags>,
}

struct TrackerInner {
    pool: SqlitePool,
    events: Arc<dyn EventEmitter>,
    interval: Duration,
    shared: Mutex<TrackerShared>,
    notify: Notify,
}

/// Coalescing/throttling emitter for `playlist://summary` events (T-402).
///
/// Attach a clone to [`DownloadManager::with_job_observer`] so every job state
/// and progress update triggers a summary refresh. State changes flush
/// promptly (bursts for the same playlist coalesce into one summary), while
/// progress-only refreshes are throttled to at most one event per playlist per
/// [`Self::interval`] and always drain to a final accurate summary after the
/// last state change.
pub struct PlaylistSummaryTracker {
    inner: Arc<TrackerInner>,
}

impl Clone for PlaylistSummaryTracker {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl std::fmt::Debug for PlaylistSummaryTracker {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PlaylistSummaryTracker")
            .field("interval", &self.inner.interval)
            .finish_non_exhaustive()
    }
}

impl PlaylistSummaryTracker {
    /// Creates a tracker and starts its background summary worker.
    ///
    /// Must be called inside a Tokio runtime; intervals below 1 ms are clamped.
    pub fn new(pool: SqlitePool, events: Arc<dyn EventEmitter>, interval: Duration) -> Self {
        let inner = Arc::new(TrackerInner {
            pool,
            events,
            interval: interval.max(Duration::from_millis(1)),
            shared: Mutex::new(TrackerShared::default()),
            notify: Notify::new(),
        });
        let worker_inner = Arc::clone(&inner);
        tokio::spawn(async move {
            summary_worker_loop(worker_inner).await;
        });
        Self { inner }
    }

    /// Schedules an immediate (coalesced) summary refresh for a playlist group.
    pub fn schedule_urgent(&self, playlist_id: &str) {
        self.schedule(playlist_id, true);
    }

    fn schedule_progress(&self, playlist_id: &str) {
        self.schedule(playlist_id, false);
    }

    fn schedule(&self, playlist_id: &str, urgent: bool) {
        if playlist_id.is_empty() {
            return;
        }
        {
            let mut shared = lock_mutex(&self.inner.shared);
            let flags = shared.pending.entry(playlist_id.to_owned()).or_default();
            flags.urgent |= urgent;
            flags.progress |= !urgent;
        }
        self.inner.notify.notify_one();
    }
}

impl JobEventObserver for PlaylistSummaryTracker {
    fn on_job_state(&self, job: &DownloadJob) {
        if let Some(playlist_id) = job.playlist_id.as_deref() {
            self.schedule_urgent(playlist_id);
        }
    }

    fn on_job_progress(&self, playlist_id: Option<&str>, _event: &DownloadProgressEvent) {
        if let Some(playlist_id) = playlist_id {
            self.schedule_progress(playlist_id);
        }
    }
}

fn lock_mutex<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

async fn summary_worker_loop(inner: Arc<TrackerInner>) {
    let mut last_emit: HashMap<String, Instant> = HashMap::new();
    let mut local: HashMap<String, PendingFlags> = HashMap::new();

    loop {
        {
            let mut shared = lock_mutex(&inner.shared);
            for (playlist_id, flags) in shared.pending.drain() {
                let entry = local.entry(playlist_id).or_default();
                entry.urgent |= flags.urgent;
                entry.progress |= flags.progress;
            }
        }

        if local.is_empty() {
            inner.notify.notified().await;
            continue;
        }

        let now = Instant::now();
        let mut next_deadline: Option<Instant> = None;
        let playlist_ids: Vec<String> = local.keys().cloned().collect();

        for playlist_id in playlist_ids {
            let flags = local.get(&playlist_id).copied().unwrap_or_default();
            let due = flags.urgent
                || last_emit
                    .get(&playlist_id)
                    .is_none_or(|last| now.saturating_duration_since(*last) >= inner.interval);
            if !due {
                let deadline = last_emit
                    .get(&playlist_id)
                    .map(|last| *last + inner.interval)
                    .unwrap_or(now);
                next_deadline =
                    Some(next_deadline.map_or(deadline, |current| current.min(deadline)));
                continue;
            }

            local.remove(&playlist_id);
            match load_playlist_summary(&inner.pool, &playlist_id).await {
                Ok(Some(summary)) => {
                    let payload = PlaylistSummaryEvent { summary };
                    if inner.events.emit_playlist_summary(&payload).is_err() {
                        tracing::warn!(
                            playlist_id = %playlist_id,
                            reason = "event_emit_failed",
                            "failed to emit playlist summary event"
                        );
                    }
                    last_emit.insert(playlist_id, Instant::now());
                }
                Ok(None) => {
                    last_emit.remove(&playlist_id);
                }
                Err(error) => {
                    tracing::warn!(
                        playlist_id = %playlist_id,
                        error_kind = database_error_kind(&error),
                        "failed to aggregate playlist summary"
                    );
                    last_emit.insert(playlist_id, Instant::now());
                }
            }
        }

        if !local.is_empty() {
            let sleep_until = next_deadline.unwrap_or(now + inner.interval);
            tokio::select! {
                _ = inner.notify.notified() => {}
                _ = tokio::time::sleep_until(tokio::time::Instant::from_std(sleep_until)) => {}
            }
        }
    }
}

fn database_error_kind(error: &DatabaseError) -> &'static str {
    match error {
        DatabaseError::Io(_) => "io",
        DatabaseError::Sqlx(_) => "sqlx",
        DatabaseError::Migration(_) => "migration",
        DatabaseError::InvalidStoredValue { .. } => "invalid_stored_value",
        DatabaseError::NumberOutOfRange { .. } => "number_out_of_range",
        DatabaseError::InvalidValue { .. } => "invalid_value",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_bare_playlist_ids_and_supported_urls() {
        assert_eq!(
            resolve_playlist_input("PLfetchlyTestSmall01").unwrap(),
            "PLfetchlyTestSmall01"
        );
        assert_eq!(
            resolve_playlist_input(
                "https://www.youtube.com/playlist?list=PLfetchlyTestSmall01&si=tracking"
            )
            .unwrap(),
            "PLfetchlyTestSmall01"
        );
        assert_eq!(
            resolve_playlist_input(
                "https://m.youtube.com/watch?v=dQw4w9WgXcQ&list=PLfetchlyTestSmall01&t=5s"
            )
            .unwrap(),
            "PLfetchlyTestSmall01"
        );

        let error = resolve_playlist_input("https://www.youtube.com/watch?v=dQw4w9WgXcQ")
            .expect_err("video URL without playlist must be rejected");
        assert!(matches!(error, PlaylistDownloadError::NotAPlaylist));
        assert_eq!(error.to_string(), "the URL does not reference a playlist");

        let raw = "https://youtube.com.evil.com/playlist?list=PLfetchlyTestSmall01&secret=raw";
        let error = resolve_playlist_input(raw).expect_err("spoofed host must be rejected");
        assert!(matches!(error, PlaylistDownloadError::InvalidUrl(_)));
        let serialized = format!("{error:?} {error}");
        assert!(!serialized.contains("evil.com"));
        assert!(!serialized.contains("secret"));
        assert!(!serialized.contains("raw"));
    }

    #[test]
    fn validates_playlist_ids_and_selections_with_static_errors() {
        assert!(validate_playlist_id("PLfetchlyTestSmall01").is_ok());
        for invalid in ["", "short", "has space", "PLfetchlyTestSmall01\n"] {
            let error = validate_playlist_id(invalid).unwrap_err();
            assert!(matches!(
                error,
                PlaylistDownloadError::InvalidInput {
                    field: "playlist_id",
                    reason: "YouTube playlist ID is invalid"
                }
            ));
            let message = error.to_string();
            assert!(!message.contains("secret"));
            if !invalid.trim().is_empty() {
                assert!(!message.contains(invalid.trim()));
            }
        }

        assert!(validate_selected_indices(None).is_ok());
        assert!(validate_selected_indices(Some(&[1, 2, 2, 99])).is_ok());

        let empty = validate_selected_indices(Some(&[])).unwrap_err();
        assert!(matches!(
            empty,
            PlaylistDownloadError::InvalidInput {
                field: "selection",
                reason: "select at least one playlist entry"
            }
        ));
        let zero = validate_selected_indices(Some(&[0, 1])).unwrap_err();
        assert!(matches!(
            zero,
            PlaylistDownloadError::InvalidInput {
                field: "selection",
                reason: "playlist entry indexes must be at least 1"
            }
        ));
    }
}
