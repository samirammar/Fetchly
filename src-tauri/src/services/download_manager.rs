//! Download manager and FIFO queue service (T-303).
//!
//! A single managed [`DownloadManager`] owns:
//!
//! - Job creation (validated single-video requests persisted as `DownloadJob`
//!   rows with UUID IDs and UTC ISO-8601 timestamps).
//! - A background scheduler task that dispatches queued jobs in FIFO order up
//!   to the configured concurrency limit (`1..=3`), using a [`Semaphore`] plus
//!   an active-job map so active downloads never exceed the limit.
//! - Execution through the T-302 [`DownloadEngineAdapter`] with per-job
//!   cancellation tokens, engine binary/FFmpeg resolution through T-301
//!   discovery, and a `ProgressTracker` that aggregates multi-phase progress,
//!   persists it to SQLite throttled to [`DEFAULT_PROGRESS_INTERVAL`] (2
//!   updates/second by default), and emits `download://progress` events.
//! - Every lifecycle transition validated by [`crate::domain::download_state`],
//!   persisted through [`DownloadsRepository`], and announced with a
//!   `download://state` event carrying the full job snapshot.
//! - Pause (terminate process, keep job-owned partial artifacts), resume
//!   (re-enqueue with the adapter's fixed `--continue` flag and the same
//!   persisted output template/path), cancel (terminate process tree, remove
//!   job-owned partial/fragment artifacts, record canceled), failure (remove
//!   job-owned temporary artifacts so no partial files remain), and bounded
//!   retry of failed/canceled jobs (clean start from scratch). Repeated
//!   pause/cancel/resume calls are idempotent where safe and invalid actions
//!   return [`DownloadManagerError::InvalidState`].
//! - Startup reconciliation (T-404): [`DownloadManager::reconcile_startup_state`]
//!   atomically turns persisted `running` jobs into `paused` (interrupted by
//!   app shutdown) without emitting events and without starting or resuming
//!   anything.
//! - Per-job artifact tracking (T-404): temporary artifact file names
//!   (`*.part`, `.f<digits>.*.part`, `*.part-Frag*`, `*.ytdl`) are persisted
//!   in `download_artifacts` as they are discovered, and the planned
//!   conflict-free output template is persisted in `download_output_plans` so
//!   resume reuses the same path and partial file.
//!
//! # Safety and persistence boundaries
//!
//! - No jobs are auto-started on manager startup: the scheduler queue is
//!   in-memory and is only populated by explicit create/resume/retry calls made
//!   through this manager. Persisted jobs from a previous session are never
//!   auto-resumed; startup reconciliation only normalizes stale `running` rows
//!   to `paused`.
//! - No raw stderr, engine output, or engine paths are stored in job error
//!   fields, emitted events, or logs. Errors are mapped to stable shared
//!   [`ErrorCode`] values and their `message_key`.
//! - The UI never supplies paths or templates; `dest_dir` is core-supplied
//!   (T-304/T-305 will pass planned paths) and validated with the T-302 rules.
//!   When omitted, the effective download root from settings/`AppPaths` is used.
//! - Cleanup removes only validated regular files that are tracked for the job
//!   or match its owned `[<video_id>]` marker/planned stem with temporary
//!   suffixes, directly inside the canonical destination directory. Symlinks,
//!   directories, paths outside the destination, tracked artifacts owned by
//!   another job in the same folder, completed final files, and unrelated user
//!   files are never removed. Pause keeps job-owned partials and the persisted
//!   output plan for `--continue`; empty/unsafe partials are discarded safely
//!   before a resumed run, corrupt partials are restarted from scratch by the
//!   engine (or fail safely and are cleaned so a manual retry starts clean).
//! - Progress phase resets (real `yt-dlp` video then audio streams) are
//!   aggregated so the reported overall fraction never moves backwards; muxing
//!   or processing stage transitions report an indeterminate (`None`) fraction.
//!   Progress DB writes/events are throttled, with forced flushes for stage
//!   changes and job completion.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use fetchly_shared::settings::{MAX_CONCURRENCY, MIN_CONCURRENCY};
use fetchly_shared::{
    ApiError, DownloadJob, DownloadProgressEvent, DownloadStage, DownloadStateEvent,
    DownloadStatus, ErrorCode, FormatPreset,
};
use sqlx::SqlitePool;
use tokio::sync::{Notify, OwnedSemaphorePermit, Semaphore, watch};
use uuid::Uuid;

use crate::adapters::download_engine::{
    DownloadEngineAdapter, DownloadEngineError, DownloadEvent, DownloadObserver, DownloadProgress,
    DownloadRequest, DownloadRequestError, validate_dest_dir, validate_output_template,
};
use crate::adapters::process_runner::{
    CancellationToken, StreamingProcessRunner, TokioProcessRunner,
};
use crate::app::events::EventEmitter;
use crate::app::paths::AppPaths;
use crate::database::DatabaseError;
use crate::domain::download_state::{
    self, DEFAULT_MAX_RETRIES, DownloadAction, DownloadStateError,
};
use crate::domain::quality::requires_ffmpeg;
use crate::domain::youtube_url::{
    YouTubeUrlError, canonical_playlist_url, canonical_video_watch_url,
};
use crate::repositories::{
    DownloadOutputPlanRecord, DownloadsRepository, LibraryRepository, PlaylistBatchMetadata,
    SqliteDownloadsRepository, SqliteLibraryRepository, SqliteSettingsRepository,
};
use crate::services::download_artifacts;
use crate::services::engine_manager::{EngineError, EngineKind, resolve_engine_path};
use crate::services::library_service;
use crate::services::output_planner::{self, DuplicateCheck, DuplicateReason, OutputPlannerError};
use crate::services::playlist_planner;
use crate::services::settings_service::{SettingsError, SettingsService};
use crate::services::youtube_session::YouTubeSessionService;

/// Default throttling interval for per-job progress persistence and events
/// (two updates per second).
pub const DEFAULT_PROGRESS_INTERVAL: Duration = Duration::from_millis(500);
/// Stable event reason when the user pauses a job.
pub const REASON_PAUSED_BY_USER: &str = "paused_by_user";
/// Stable event reason when the user cancels a job.
pub const REASON_CANCELED_BY_USER: &str = "canceled_by_user";
/// Stable event reason when the manager shuts down with active jobs.
pub const REASON_INTERRUPTED_BY_SHUTDOWN: &str = "interrupted_by_shutdown";
/// How often the scheduler wakes on its own while work is pending (settings
/// changes, transient capacity waits, shutdown safety).
const SCHEDULER_POLL_INTERVAL: Duration = Duration::from_millis(100);

/// Report returned by [`DownloadManager::reconcile_startup_state`] (T-404).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StartupReconciliation {
    /// IDs of jobs transitioned from `running` to `paused` because they were
    /// interrupted by app shutdown; ordered in FIFO creation order.
    pub paused_job_ids: Vec<String>,
}

impl StartupReconciliation {
    /// Number of reconciled (`running -> paused`) jobs.
    pub fn reconciled_jobs(&self) -> usize {
        self.paused_job_ids.len()
    }

    /// Returns `true` when no stale `running` row was found (including on a
    /// repeated, idempotent call).
    pub fn is_empty(&self) -> bool {
        self.paused_job_ids.is_empty()
    }
}

/// Observer notified synchronously after the manager persists and emits job
/// state/progress updates (T-402).
///
/// Observers must be fast and must not block or perform filesystem/engine work;
/// playlist summary tracking only schedules async coalesced refreshes here.
/// Notifications are delivered after the corresponding `download://state` /
/// `download://progress` event emission and while no async lock is required to
/// be acquired by the observer.
pub trait JobEventObserver: Send + Sync {
    /// Called for every job state snapshot emitted by the manager.
    fn on_job_state(&self, job: &DownloadJob);

    /// Called for every throttled job progress event with the job's playlist
    /// ID (when the job belongs to a playlist group).
    fn on_job_progress(&self, playlist_id: Option<&str>, event: &DownloadProgressEvent);
}

/// Input used to create a new single-video or playlist item download job.
///
/// Metadata fields are optional; `dest_dir` is core-supplied (never exposed to
/// the UI as an input) and defaults to the effective download root when absent.
/// Playlist item jobs set both `playlist_id` and the 1-based original
/// `playlist_index` (T-402).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewDownloadJob {
    /// Validated 11-character YouTube video ID.
    pub video_id: String,
    /// Requested quality preset (closed enum).
    pub preset: FormatPreset,
    /// Video title for display/planning; empty when not known yet.
    pub title: String,
    /// Channel/uploader display name; `None` when unknown.
    pub channel: Option<String>,
    /// Duration in whole seconds; `None` when unknown.
    pub duration_seconds: Option<u32>,
    /// Optional core-supplied destination directory (T-304 planned path).
    pub dest_dir: Option<PathBuf>,
    /// Playlist ID when this job belongs to a playlist batch.
    pub playlist_id: Option<String>,
    /// 1-based original playlist entry index for playlist item jobs.
    pub playlist_index: Option<u32>,
}

impl NewDownloadJob {
    /// Creates a minimal job input for a single video and quality preset.
    pub fn new(video_id: impl Into<String>, preset: FormatPreset) -> Self {
        Self {
            video_id: video_id.into(),
            preset,
            title: String::new(),
            channel: None,
            duration_seconds: None,
            dest_dir: None,
            playlist_id: None,
            playlist_index: None,
        }
    }

    /// Sets the display title.
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// Sets the channel/uploader name.
    pub fn with_channel(mut self, channel: impl Into<String>) -> Self {
        self.channel = Some(channel.into());
        self
    }

    /// Sets the duration in whole seconds.
    pub fn with_duration_seconds(mut self, duration_seconds: Option<u32>) -> Self {
        self.duration_seconds = duration_seconds;
        self
    }

    /// Sets a core-supplied destination directory.
    pub fn with_dest_dir(mut self, dest_dir: impl Into<PathBuf>) -> Self {
        self.dest_dir = Some(dest_dir.into());
        self
    }

    /// Marks the job as an item of a playlist download group.
    pub fn with_playlist(mut self, playlist_id: impl Into<String>, playlist_index: u32) -> Self {
        self.playlist_id = Some(playlist_id.into());
        self.playlist_index = Some(playlist_index);
        self
    }
}

/// Safe errors returned by [`DownloadManager`] operations.
///
/// Raw stderr, engine output, paths, and SQLite messages never appear here;
/// variants carry static/structured categories only. `From` conversions map
/// them to UI-safe [`ApiError`] values in `app/error.rs`.
#[derive(Debug, thiserror::Error)]
pub enum DownloadManagerError {
    /// The requested job ID does not exist.
    #[error("download job not found")]
    NotFound,
    /// The video ID failed T-201 validation.
    #[error(transparent)]
    InvalidVideoId(#[from] YouTubeUrlError),
    /// A core-supplied destination directory or request field was invalid.
    #[error("invalid download request: {0}")]
    InvalidRequest(#[from] DownloadRequestError),
    /// A playlist job input was invalid (missing pairing, index 0, invalid ID,
    /// or playlist fields sent through single-video creation).
    #[error("invalid playlist job input ({field}): {reason}")]
    InvalidPlaylistInput {
        /// Stable field category for safe details.
        field: &'static str,
        /// Static reason (never echoes user input).
        reason: &'static str,
    },
    /// The requested action is not allowed in the job's current state or the
    /// retry bound was reached.
    #[error(transparent)]
    InvalidState(#[from] DownloadStateError),
    /// The manager is shutting down and rejects new work.
    #[error("download manager is shutting down")]
    ShuttingDown,
    /// SQLite persistence failed.
    #[error(transparent)]
    Database(#[from] DatabaseError),
    /// Settings could not be loaded.
    #[error(transparent)]
    Settings(#[from] SettingsError),
    /// The video is already active, completed with an existing file, or
    /// available in the library.
    #[error("duplicate download: {0}")]
    DuplicateDownload(DuplicateReason),
}

#[derive(Clone)]
struct ManagerConfig {
    yt_dlp_binary: Option<PathBuf>,
    ffmpeg_path: Option<PathBuf>,
    runner: Option<Arc<dyn StreamingProcessRunner>>,
    observer: Option<Arc<dyn JobEventObserver>>,
    progress_interval: Duration,
    max_retries: u32,
    download_timeout: Duration,
    youtube_session: Option<Arc<YouTubeSessionService>>,
}

impl Default for ManagerConfig {
    fn default() -> Self {
        Self {
            yt_dlp_binary: None,
            ffmpeg_path: None,
            runner: None,
            observer: None,
            progress_interval: DEFAULT_PROGRESS_INTERVAL,
            max_retries: DEFAULT_MAX_RETRIES,
            download_timeout: crate::adapters::download_engine::DEFAULT_DOWNLOAD_TIMEOUT,
            youtube_session: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JobIntent {
    Running,
    Pause(&'static str),
    Cancel,
}

struct ActiveJob {
    cancel: CancellationToken,
    intent: Mutex<JobIntent>,
    done_tx: watch::Sender<bool>,
}

impl ActiveJob {
    fn new() -> Self {
        let (done_tx, _) = watch::channel(false);
        Self {
            cancel: CancellationToken::new(),
            intent: Mutex::new(JobIntent::Running),
            done_tx,
        }
    }

    fn done_receiver(&self) -> watch::Receiver<bool> {
        self.done_tx.subscribe()
    }

    fn intent(&self) -> JobIntent {
        *lock_mutex(&self.intent)
    }

    fn set_intent(&self, intent: JobIntent) {
        *lock_mutex(&self.intent) = intent;
    }

    fn take_intent(&self) -> JobIntent {
        std::mem::replace(&mut *lock_mutex(&self.intent), JobIntent::Running)
    }
}

#[derive(Default)]
struct ControlState {
    queue: VecDeque<String>,
    active: HashMap<String, Arc<ActiveJob>>,
    shutting_down: bool,
}

struct Inner {
    repo: SqliteDownloadsRepository,
    library: SqliteLibraryRepository,
    settings: SettingsService<SqliteSettingsRepository>,
    paths: AppPaths,
    events: Arc<dyn EventEmitter>,
    config: ManagerConfig,
    state: Mutex<ControlState>,
    transition_lock: tokio::sync::Mutex<()>,
    semaphore: Arc<Semaphore>,
    scheduler_notify: Notify,
}

impl Inner {
    fn runner(&self) -> Arc<dyn StreamingProcessRunner> {
        match &self.config.runner {
            Some(runner) => Arc::clone(runner),
            None => Arc::new(TokioProcessRunner::new()),
        }
    }

    async fn require_job(&self, job_id: &str) -> Result<DownloadJob, DownloadManagerError> {
        self.repo
            .get(job_id)
            .await?
            .ok_or(DownloadManagerError::NotFound)
    }

    fn is_shutting_down(&self) -> bool {
        lock_mutex(&self.state).shutting_down
    }
}

fn lock_mutex<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Managed download queue service (single instance in `AppState`).
pub struct DownloadManager {
    inner: Arc<Inner>,
    scheduler_handle: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl DownloadManager {
    /// Creates a manager backed by the SQLite pool and settings service.
    ///
    /// No background task starts until the first job is enqueued; persisted
    /// jobs are never scanned or auto-started on construction.
    pub fn new(
        pool: SqlitePool,
        settings: SettingsService<SqliteSettingsRepository>,
        paths: AppPaths,
        events: Arc<dyn EventEmitter>,
    ) -> Self {
        let inner = Inner {
            repo: SqliteDownloadsRepository::new(pool.clone()),
            library: SqliteLibraryRepository::new(pool),
            settings,
            paths,
            events,
            config: ManagerConfig::default(),
            state: Mutex::new(ControlState::default()),
            transition_lock: tokio::sync::Mutex::new(()),
            semaphore: Arc::new(Semaphore::new(usize::from(MAX_CONCURRENCY))),
            scheduler_notify: Notify::new(),
        };
        Self {
            inner: Arc::new(inner),
            scheduler_handle: Mutex::new(None),
        }
    }

    /// Reconciles persisted job state after an application restart (T-404).
    ///
    /// Every job left `running` by a previous process becomes `paused` with
    /// the `interrupted_by_shutdown` semantics: progress, downloaded/total
    /// bytes, `started_at`, and `retry_count` are preserved; transient
    /// speed/ETA/error/`finished_at` fields are cleared. Queued, paused,
    /// completed, failed, and canceled jobs are untouched. The transition is a
    /// single SQLite transaction.
    ///
    /// No scheduler is started, no job is auto-started or auto-resumed, and no
    /// `download://state` events are emitted; the UI reads snapshots through
    /// `downloads_list`. Tracked partial artifacts and persisted output plans
    /// are kept, and existing job-owned artifacts are discovered/tracked so a
    /// later explicit resume or cancel can reuse or clean them safely.
    /// Repeated calls are idempotent and return an empty report.
    pub async fn reconcile_startup_state(&self) -> Result<StartupReconciliation, DatabaseError> {
        let _guard = self.inner.transition_lock.lock().await;
        let paused_jobs = self.inner.repo.reconcile_running_to_paused().await?;
        for job in &paused_jobs {
            if let Some(dest_dir) = job.dest_dir.as_deref().map(PathBuf::from) {
                let predicted_stem = self
                    .inner
                    .repo
                    .get_output_plan(&job.id)
                    .await?
                    .map(|plan| plan.predicted_stem);
                sync_job_artifacts_once(
                    &self.inner,
                    &job.id,
                    &job.video_id,
                    &dest_dir,
                    predicted_stem.as_deref(),
                )
                .await?;
            }
        }
        if !paused_jobs.is_empty() {
            tracing::info!(
                reconciled_jobs = paused_jobs.len(),
                reason = REASON_INTERRUPTED_BY_SHUTDOWN,
                "reconciled interrupted download jobs to paused"
            );
        }
        Ok(StartupReconciliation {
            paused_job_ids: paused_jobs.into_iter().map(|job| job.id).collect(),
        })
    }

    fn config_mut(&mut self) -> &mut ManagerConfig {
        &mut Arc::get_mut(&mut self.inner)
            .expect("download manager options must be configured before sharing")
            .config
    }

    /// Overrides the `yt-dlp` executable path (tests/fixed deployments).
    pub fn with_yt_dlp_binary(mut self, binary: impl Into<PathBuf>) -> Self {
        self.config_mut().yt_dlp_binary = Some(binary.into());
        self
    }

    /// Overrides the FFmpeg executable path.
    pub fn with_ffmpeg_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.config_mut().ffmpeg_path = Some(path.into());
        self
    }

    /// Overrides the streaming process runner (tests).
    pub fn with_runner(mut self, runner: Arc<dyn StreamingProcessRunner>) -> Self {
        self.config_mut().runner = Some(runner);
        self
    }

    /// Registers an observer notified after every persisted/emitted job state
    /// or throttled progress update (T-402 playlist summary tracking).
    pub fn with_job_observer(mut self, observer: Arc<dyn JobEventObserver>) -> Self {
        self.config_mut().observer = Some(observer);
        self
    }

    /// Overrides the progress persistence/event throttle interval.
    pub fn with_progress_interval(mut self, interval: Duration) -> Self {
        self.config_mut().progress_interval = interval;
        self
    }

    /// Overrides the maximum retries per job.
    pub fn with_max_retries(mut self, max_retries: u32) -> Self {
        self.config_mut().max_retries = max_retries;
        self
    }

    /// Overrides the per-process download timeout.
    pub fn with_download_timeout(mut self, timeout: Duration) -> Self {
        self.config_mut().download_timeout = timeout;
        self
    }

    /// Attaches the app-owned YouTube session cookie handoff service (T-807).
    /// Authorized private/download runs receive a temporary `--cookies` jar
    /// only while the non-secret connected flag is true; public/no-auth runs
    /// remain unchanged.
    pub fn with_youtube_session(mut self, session: Arc<YouTubeSessionService>) -> Self {
        self.config_mut().youtube_session = Some(session);
        self
    }

    fn ensure_scheduler_started(&self) {
        let mut handle = lock_mutex(&self.scheduler_handle);
        if handle.is_some() {
            return;
        }
        if self.inner.is_shutting_down() {
            return;
        }
        let inner = Arc::clone(&self.inner);
        *handle = Some(tokio::spawn(async move {
            scheduler_loop(inner).await;
        }));
    }

    fn enqueue_job(&self, job_id: String) {
        {
            let mut state = lock_mutex(&self.inner.state);
            if state.shutting_down {
                return;
            }
            if !state.queue.iter().any(|queued| queued == &job_id)
                && !state.active.contains_key(&job_id)
            {
                state.queue.push_back(job_id);
            }
        }
        self.ensure_scheduler_started();
        self.inner.scheduler_notify.notify_one();
    }

    /// Creates and enqueues a single-video job.
    ///
    /// The job is persisted as `Queued`, announced via `download://state`, and
    /// FIFO-scheduled. Returns the initial job snapshot.
    pub async fn create_job(
        &self,
        input: NewDownloadJob,
    ) -> Result<DownloadJob, DownloadManagerError> {
        if input.playlist_id.is_some() || input.playlist_index.is_some() {
            return Err(DownloadManagerError::InvalidPlaylistInput {
                field: "playlist_id",
                reason: "playlist jobs must be created as a batch",
            });
        }
        if self.inner.is_shutting_down() {
            return Err(DownloadManagerError::ShuttingDown);
        }
        let _canonical = canonical_video_watch_url(&input.video_id)?;
        let settings = self.inner.settings.load().await?;
        let raw_dest_dir = match input.dest_dir.clone() {
            Some(path) => path,
            None => self.inner.paths.resolve_download_dir(&settings),
        };
        let dest_dir = validate_dest_dir(&raw_dest_dir)?;

        let job = {
            let _guard = self.inner.transition_lock.lock().await;
            if self.inner.is_shutting_down() {
                return Err(DownloadManagerError::ShuttingDown);
            }
            let duplicate = output_planner::check_duplicate_in_repositories(
                &self.inner.repo,
                &self.inner.library,
                &input.video_id,
            )
            .await?;
            if let DuplicateCheck::Blocked(reason) = duplicate {
                tracing::warn!(
                    reason = reason.as_str(),
                    "download job rejected as duplicate"
                );
                return Err(DownloadManagerError::DuplicateDownload(reason));
            }

            let job = build_job(input, dest_dir, utc_now());
            self.inner.repo.insert(&job).await?;
            emit_state(&self.inner, &job, None);
            job
        };
        self.enqueue_job(job.id.clone());
        Ok(job)
    }

    /// Creates and enqueues a playlist download batch atomically (T-402).
    ///
    /// All inputs are validated before any write. Under the manager transition
    /// lock the fresh persisted job/library snapshot is checked once for
    /// duplicate videos (the planner already skips known duplicates; a race is
    /// rejected atomically with `DuplicateDownload`). The playlist metadata
    /// row, playlist group record (including skipped count), and every item job
    /// are then inserted in one SQLite transaction; any failure rolls back the
    /// whole batch and writes no rows or events. On success every queued job is
    /// announced via `download://state` and enqueued in input order through the
    /// global queue/concurrency limit. An empty batch still persists playlist
    /// group metadata (for example when every selected entry was skipped).
    pub async fn create_playlist_jobs_batch(
        &self,
        metadata: PlaylistBatchMetadata,
        inputs: Vec<NewDownloadJob>,
    ) -> Result<Vec<DownloadJob>, DownloadManagerError> {
        if self.inner.is_shutting_down() {
            return Err(DownloadManagerError::ShuttingDown);
        }
        canonical_playlist_url(&metadata.playlist_id).map_err(|_| {
            DownloadManagerError::InvalidPlaylistInput {
                field: "playlist_id",
                reason: "YouTube playlist ID is invalid",
            }
        })?;
        let settings = self.inner.settings.load().await?;
        let default_dest_dir = self.inner.paths.resolve_download_dir(&settings);

        let mut prepared = Vec::with_capacity(inputs.len());
        let mut seen_video_ids = std::collections::HashSet::with_capacity(inputs.len());
        for input in inputs {
            if input.playlist_id.as_deref() != Some(metadata.playlist_id.as_str()) {
                return Err(DownloadManagerError::InvalidPlaylistInput {
                    field: "playlist_id",
                    reason: "job must belong to the batch playlist",
                });
            }
            match input.playlist_index {
                Some(0) | None => {
                    return Err(DownloadManagerError::InvalidPlaylistInput {
                        field: "playlist_index",
                        reason: "playlist index must be at least 1",
                    });
                }
                Some(_) => {}
            }
            canonical_video_watch_url(&input.video_id)?;
            if !seen_video_ids.insert(input.video_id.clone()) {
                return Err(DownloadManagerError::InvalidPlaylistInput {
                    field: "video_id",
                    reason: "playlist batch contains duplicate video IDs",
                });
            }
            let raw_dest_dir = input
                .dest_dir
                .clone()
                .unwrap_or_else(|| default_dest_dir.clone());
            let dest_dir = validate_dest_dir(&raw_dest_dir)?;
            prepared.push((input, dest_dir));
        }

        let jobs = {
            let _guard = self.inner.transition_lock.lock().await;
            if self.inner.is_shutting_down() {
                return Err(DownloadManagerError::ShuttingDown);
            }
            if !prepared.is_empty() {
                let existing_jobs = self.inner.repo.list().await?;
                let library_items = self.inner.library.list().await?;
                for (input, _) in &prepared {
                    let duplicate = output_planner::check_duplicate_with(
                        &input.video_id,
                        &existing_jobs,
                        &library_items,
                        |path| {
                            fs::metadata(path)
                                .map(|metadata| metadata.is_file())
                                .unwrap_or(false)
                        },
                    );
                    if let DuplicateCheck::Blocked(reason) = duplicate {
                        tracing::warn!(
                            reason = reason.as_str(),
                            "playlist batch rejected as duplicate"
                        );
                        return Err(DownloadManagerError::DuplicateDownload(reason));
                    }
                }
            }

            let created_at = utc_now();
            let jobs: Vec<DownloadJob> = prepared
                .into_iter()
                .map(|(input, dest_dir)| build_job(input, dest_dir, created_at.clone()))
                .collect();
            self.inner
                .repo
                .insert_playlist_batch(&metadata, &jobs)
                .await?;
            for job in &jobs {
                emit_state(&self.inner, job, None);
            }
            jobs
        };
        for job in &jobs {
            self.enqueue_job(job.id.clone());
        }
        Ok(jobs)
    }

    /// Returns a persisted job snapshot.
    pub async fn get_job(&self, job_id: &str) -> Result<DownloadJob, DownloadManagerError> {
        self.inner.require_job(job_id).await
    }

    /// Lists all persisted jobs in FIFO creation order.
    pub async fn list_jobs(&self) -> Result<Vec<DownloadJob>, DownloadManagerError> {
        Ok(self.inner.repo.list().await?)
    }

    /// Pauses a queued or running job.
    ///
    /// Running jobs are terminated via the cancellation token while their
    /// partial files are preserved for `--continue` on resume. Pausing an
    /// already-paused job is an idempotent no-op; other terminal states are
    /// rejected with [`DownloadManagerError::InvalidState`].
    pub async fn pause(&self, job_id: &str) -> Result<DownloadJob, DownloadManagerError> {
        let (waiter, mut snapshot) = {
            let _guard = self.inner.transition_lock.lock().await;
            let mut job = self.inner.require_job(job_id).await?;
            if job.status == DownloadStatus::Paused {
                return Ok(job);
            }
            let paused_status = download_state::transition(
                job.status,
                DownloadAction::Pause,
                job.retry_count,
                self.inner.config.max_retries,
            )?;

            match job.status {
                DownloadStatus::Queued => {
                    job.status = paused_status;
                    job.speed_bps = None;
                    job.eta_seconds = None;
                    self.inner.repo.update(&job).await?;
                    emit_state(&self.inner, &job, Some(REASON_PAUSED_BY_USER));
                    let active = {
                        let mut state = lock_mutex(&self.inner.state);
                        state.queue.retain(|queued| queued != job_id);
                        state.active.get(job_id).cloned()
                    };
                    let waiter = active.map(|active| {
                        set_pause_intent(&active, REASON_PAUSED_BY_USER);
                        active.cancel.cancel();
                        active.done_receiver()
                    });
                    (waiter, job)
                }
                DownloadStatus::Running => {
                    let active = lock_mutex(&self.inner.state).active.get(job_id).cloned();
                    if let Some(active) = active {
                        set_pause_intent(&active, REASON_PAUSED_BY_USER);
                        active.cancel.cancel();
                        let receiver = active.done_receiver();
                        (Some(receiver), job)
                    } else {
                        // Defensive fallback for a running row without an
                        // in-process task (for example legacy data): persist the
                        // paused state directly without spawning anything.
                        job.status = paused_status;
                        job.speed_bps = None;
                        job.eta_seconds = None;
                        self.inner.repo.update(&job).await?;
                        emit_state(&self.inner, &job, Some(REASON_PAUSED_BY_USER));
                        (None, job)
                    }
                }
                _ => unreachable!("transition() rejects terminal states above"),
            }
        };

        if let Some(receiver) = waiter {
            wait_for_active(receiver).await;
            snapshot = self.inner.require_job(job_id).await?;
        }
        Ok(snapshot)
    }

    /// Cancels a queued, running, paused, or already-canceled job.
    ///
    /// Running jobs are terminated via the cancellation token; job-owned
    /// `.part` artifacts are removed before the canceled state is persisted and
    /// announced. Canceling an already-canceled job is an idempotent no-op;
    /// completed and failed jobs are rejected.
    pub async fn cancel(&self, job_id: &str) -> Result<DownloadJob, DownloadManagerError> {
        let (waiter, snapshot) = {
            let _guard = self.inner.transition_lock.lock().await;
            let mut job = self.inner.require_job(job_id).await?;
            if job.status == DownloadStatus::Canceled {
                return Ok(job);
            }
            let canceled_status = download_state::transition(
                job.status,
                DownloadAction::Cancel,
                job.retry_count,
                self.inner.config.max_retries,
            )?;

            match job.status {
                DownloadStatus::Queued | DownloadStatus::Paused => {
                    cleanup_job_artifacts_managed(&self.inner, &job, None, None).await;
                    job.status = canceled_status;
                    job.progress = None;
                    job.downloaded_bytes = None;
                    job.total_bytes = None;
                    job.speed_bps = None;
                    job.eta_seconds = None;
                    job.file_path = None;
                    job.error_code = None;
                    job.error_message = None;
                    job.finished_at = Some(utc_now());
                    self.inner.repo.update(&job).await?;
                    emit_state(&self.inner, &job, Some(REASON_CANCELED_BY_USER));
                    let active = {
                        let mut state = lock_mutex(&self.inner.state);
                        state.queue.retain(|queued| queued != job_id);
                        state.active.get(job_id).cloned()
                    };
                    let waiter = active.map(|active| {
                        active.set_intent(JobIntent::Cancel);
                        active.cancel.cancel();
                        active.done_receiver()
                    });
                    (waiter, job)
                }
                DownloadStatus::Running => {
                    let active = lock_mutex(&self.inner.state).active.get(job_id).cloned();
                    if let Some(active) = active {
                        active.set_intent(JobIntent::Cancel);
                        active.cancel.cancel();
                        let receiver = active.done_receiver();
                        (Some(receiver), job)
                    } else {
                        cleanup_job_artifacts_managed(&self.inner, &job, None, None).await;
                        job.status = canceled_status;
                        job.progress = None;
                        job.downloaded_bytes = None;
                        job.total_bytes = None;
                        job.speed_bps = None;
                        job.eta_seconds = None;
                        job.file_path = None;
                        job.error_code = None;
                        job.error_message = None;
                        job.finished_at = Some(utc_now());
                        self.inner.repo.update(&job).await?;
                        emit_state(&self.inner, &job, Some(REASON_CANCELED_BY_USER));
                        (None, job)
                    }
                }
                _ => unreachable!("transition() rejects terminal states above"),
            }
        };

        if let Some(receiver) = waiter {
            wait_for_active(receiver).await;
            return self.inner.require_job(job_id).await;
        }
        Ok(snapshot)
    }

    /// Resumes a paused job by re-enqueueing it as `Queued`.
    ///
    /// The job keeps its destination directory, persisted conflict-free output
    /// plan, and tracked job-owned partial artifacts; the engine is restarted
    /// with `--continue` on the same path. Empty/unsafe partials are discarded
    /// safely at run start and corrupt/unsupported partials are restarted from
    /// scratch by the engine or fail safely and clean up for a clean retry.
    /// `resume` is idempotent for `Queued` (ensures queue membership) and
    /// `Running` (returns the snapshot unchanged). Terminal states are rejected.
    pub async fn resume(&self, job_id: &str) -> Result<DownloadJob, DownloadManagerError> {
        let (job, should_enqueue) = {
            let _guard = self.inner.transition_lock.lock().await;
            let mut job = self.inner.require_job(job_id).await?;
            match job.status {
                DownloadStatus::Queued => (job, true),
                DownloadStatus::Running => (job, false),
                DownloadStatus::Paused => {
                    let next = download_state::transition(
                        job.status,
                        DownloadAction::Resume,
                        job.retry_count,
                        self.inner.config.max_retries,
                    )?;
                    job.status = next;
                    job.finished_at = None;
                    job.speed_bps = None;
                    job.eta_seconds = None;
                    self.inner.repo.update(&job).await?;
                    emit_state(&self.inner, &job, None);
                    (job, true)
                }
                _ => {
                    // Returns the safe InvalidTransition error for terminal states.
                    download_state::transition(
                        job.status,
                        DownloadAction::Resume,
                        job.retry_count,
                        self.inner.config.max_retries,
                    )?;
                    unreachable!("transition() rejects terminal states above")
                }
            }
        };
        if should_enqueue {
            self.enqueue_job(job.id.clone());
        }
        Ok(job)
    }

    /// Retries a failed or canceled job, incrementing `retry_count` within the
    /// configured bound.
    ///
    /// Any stale job-owned temporary artifacts and the previous output plan are
    /// cleaned safely first so retry starts from scratch without touching
    /// completed or unrelated files; the previous error/progress fields are
    /// cleared, `Queued` is persisted, and the job is re-enqueued. Retry beyond
    /// the bound or from any other status is rejected with
    /// [`DownloadManagerError::InvalidState`].
    pub async fn retry(&self, job_id: &str) -> Result<DownloadJob, DownloadManagerError> {
        let job = {
            let _guard = self.inner.transition_lock.lock().await;
            let mut job = self.inner.require_job(job_id).await?;
            let next = download_state::transition(
                job.status,
                DownloadAction::Retry,
                job.retry_count,
                self.inner.config.max_retries,
            )?;
            // Retry always restarts from scratch: clean any stale job-owned
            // artifacts and discard the previous output plan before replanning.
            cleanup_job_artifacts_managed(&self.inner, &job, None, None).await;
            job.status = next;
            job.retry_count = job.retry_count.saturating_add(1);
            job.progress = None;
            job.downloaded_bytes = None;
            job.total_bytes = None;
            job.speed_bps = None;
            job.eta_seconds = None;
            job.file_path = None;
            job.error_code = None;
            job.error_message = None;
            job.finished_at = None;
            self.inner.repo.update(&job).await?;
            emit_state(&self.inner, &job, None);
            job
        };
        self.enqueue_job(job.id.clone());
        Ok(job)
    }

    /// Stops the scheduler, pauses active jobs (terminating their processes and
    /// keeping partial files), and awaits their final persisted state.
    ///
    /// Queued jobs remain persisted as `Queued` but are never auto-started;
    /// callers must explicitly resume them after a later restart. Safe to call
    /// more than once.
    pub async fn shutdown(&self) {
        let active = {
            let mut state = lock_mutex(&self.inner.state);
            state.shutting_down = true;
            state.queue.clear();
            state.active.values().cloned().collect::<Vec<_>>()
        };
        let receivers = active
            .into_iter()
            .map(|job| {
                if job.intent() == JobIntent::Running {
                    job.set_intent(JobIntent::Pause(REASON_INTERRUPTED_BY_SHUTDOWN));
                }
                job.cancel.cancel();
                job.done_receiver()
            })
            .collect::<Vec<_>>();

        self.inner.scheduler_notify.notify_one();
        let handle = lock_mutex(&self.scheduler_handle).take();
        if let Some(handle) = handle {
            let _ = handle.await;
        }
        for receiver in receivers {
            wait_for_active(receiver).await;
        }
    }
}

impl Drop for DownloadManager {
    fn drop(&mut self) {
        let handle = lock_mutex(&self.scheduler_handle).take();
        if let Some(handle) = handle {
            handle.abort();
        }
        let active = {
            let mut state = lock_mutex(&self.inner.state);
            state.shutting_down = true;
            state.queue.clear();
            state.active.values().cloned().collect::<Vec<_>>()
        };
        for job in active {
            if job.intent() == JobIntent::Running {
                job.set_intent(JobIntent::Pause(REASON_INTERRUPTED_BY_SHUTDOWN));
            }
            job.cancel.cancel();
        }
        self.inner.scheduler_notify.notify_one();
    }
}

fn set_pause_intent(active: &ActiveJob, reason: &'static str) {
    // Cancel is stronger and must not be overwritten; preserve the first pause
    // reason if a second pause request races in.
    if active.intent() == JobIntent::Running {
        active.set_intent(JobIntent::Pause(reason));
    }
}

async fn wait_for_active(mut receiver: watch::Receiver<bool>) {
    let _ = receiver.wait_for(|done| *done).await;
}

fn build_job(input: NewDownloadJob, dest_dir: PathBuf, created_at: String) -> DownloadJob {
    DownloadJob {
        id: Uuid::new_v4().to_string(),
        video_id: input.video_id,
        playlist_id: input.playlist_id,
        playlist_index: input.playlist_index,
        title: input.title,
        channel: input.channel,
        duration_seconds: input.duration_seconds,
        preset: input.preset,
        status: DownloadStatus::Queued,
        progress: None,
        downloaded_bytes: None,
        total_bytes: None,
        speed_bps: None,
        eta_seconds: None,
        dest_dir: Some(dest_dir.to_string_lossy().into_owned()),
        file_path: None,
        error_code: None,
        error_message: None,
        retry_count: 0,
        created_at,
        started_at: None,
        finished_at: None,
    }
}

fn emit_state(inner: &Inner, job: &DownloadJob, reason: Option<&'static str>) {
    let payload = DownloadStateEvent {
        job: job.clone(),
        reason: reason.map(str::to_owned),
    };
    if inner.events.emit_download_state(&payload).is_err() {
        tracing::warn!(
            job_id = %job.id,
            reason = "event_emit_failed",
            "failed to emit download state event"
        );
    }
    if let Some(observer) = &inner.config.observer {
        observer.on_job_state(job);
    }
}

fn emit_progress_payload(
    inner: &Inner,
    playlist_id: Option<&str>,
    payload: &DownloadProgressEvent,
) {
    if inner.events.emit_download_progress(payload).is_err() {
        tracing::warn!(
            job_id = %payload.job_id,
            reason = "event_emit_failed",
            "failed to emit download progress event"
        );
    }
    if let Some(observer) = &inner.config.observer {
        observer.on_job_progress(playlist_id, payload);
    }
}

fn log_database_error(operation: &'static str, error: &DatabaseError) {
    tracing::error!(
        operation,
        error_kind = database_error_kind(error),
        "download manager database operation failed"
    );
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

fn settings_error_kind(error: &SettingsError) -> &'static str {
    match error {
        SettingsError::InvalidSetting { .. } => "invalid_setting",
        SettingsError::Repository(_) => "repository",
    }
}

async fn wait_for_scheduler_wake(inner: &Inner) {
    let idle = {
        let state = lock_mutex(&inner.state);
        state.active.is_empty() && state.queue.is_empty()
    };
    if idle {
        inner.scheduler_notify.notified().await;
    } else {
        let _ =
            tokio::time::timeout(SCHEDULER_POLL_INTERVAL, inner.scheduler_notify.notified()).await;
    }
}

async fn scheduler_loop(inner: Arc<Inner>) {
    loop {
        if inner.is_shutting_down() {
            break;
        }
        let settings = match inner.settings.load().await {
            Ok(settings) => settings,
            Err(error) => {
                tracing::warn!(
                    reason = settings_error_kind(&error),
                    "failed to load settings for download scheduler"
                );
                wait_for_scheduler_wake(&inner).await;
                continue;
            }
        };
        let limit = usize::from(settings.concurrency.clamp(MIN_CONCURRENCY, MAX_CONCURRENCY));

        loop {
            let dispatch = {
                let mut state = lock_mutex(&inner.state);
                if state.shutting_down || state.active.len() >= limit {
                    None
                } else {
                    let mut candidate = None;
                    while let Some(job_id) = state.queue.pop_front() {
                        if !state.active.contains_key(&job_id) {
                            candidate = Some(job_id);
                            break;
                        }
                    }
                    match candidate {
                        None => None,
                        Some(job_id) => match inner.semaphore.clone().try_acquire_owned() {
                            Ok(permit) => {
                                let active = Arc::new(ActiveJob::new());
                                state.active.insert(job_id.clone(), Arc::clone(&active));
                                Some((job_id, active, permit))
                            }
                            Err(_) => {
                                state.queue.push_front(job_id);
                                None
                            }
                        },
                    }
                }
            };
            let Some((job_id, active, permit)) = dispatch else {
                break;
            };
            let task_inner = Arc::clone(&inner);
            tokio::spawn(async move {
                run_job_task(task_inner, job_id, active, permit).await;
            });
        }

        if inner.is_shutting_down() {
            break;
        }
        wait_for_scheduler_wake(&inner).await;
    }
}

async fn run_job_task(
    inner: Arc<Inner>,
    job_id: String,
    active: Arc<ActiveJob>,
    permit: OwnedSemaphorePermit,
) {
    execute_job(&inner, &job_id, &active).await;
    {
        let mut state = lock_mutex(&inner.state);
        if state
            .active
            .get(&job_id)
            .is_some_and(|current| Arc::ptr_eq(current, &active))
        {
            state.active.remove(&job_id);
        }
    }
    drop(permit);
    let _ = active.done_tx.send(true);
    inner.scheduler_notify.notify_one();
}

struct RunOutcome {
    result: Result<PathBuf, ErrorCode>,
    progress: ProgressSnapshot,
    /// Sanitized planned stem when planning completed, used to discover and
    /// clean job-owned artifacts at finalization even if the engine failed.
    planned_stem: Option<String>,
}

impl RunOutcome {
    fn failure(code: ErrorCode) -> Self {
        Self {
            result: Err(code),
            progress: ProgressSnapshot::default(),
            planned_stem: None,
        }
    }
}

async fn execute_job(inner: &Arc<Inner>, job_id: &str, active: &Arc<ActiveJob>) {
    let job = {
        let _guard = inner.transition_lock.lock().await;
        if inner.is_shutting_down() {
            return;
        }
        let mut job = match inner.repo.get(job_id).await {
            Ok(Some(job)) => job,
            Ok(None) => return,
            Err(error) => {
                log_database_error("start", &error);
                return;
            }
        };
        if job.status != DownloadStatus::Queued {
            return;
        }
        let Ok(next) = download_state::transition(
            job.status,
            DownloadAction::Start,
            job.retry_count,
            inner.config.max_retries,
        ) else {
            return;
        };
        job.status = next;
        if job.started_at.is_none() {
            job.started_at = Some(utc_now());
        }
        job.finished_at = None;
        job.error_code = None;
        job.error_message = None;
        job.speed_bps = None;
        job.eta_seconds = None;
        match inner.repo.update(&job).await {
            Ok(true) => {}
            Ok(false) => return,
            Err(error) => {
                log_database_error("start", &error);
                return;
            }
        }
        emit_state(inner, &job, None);
        job
    };

    let outcome = run_job_engine(inner, &job, &active.cancel).await;

    let _guard = inner.transition_lock.lock().await;
    let mut job = match inner.repo.get(job_id).await {
        Ok(Some(job)) => job,
        Ok(None) => return,
        Err(error) => {
            log_database_error("finalize", &error);
            return;
        }
    };
    let intent = active.take_intent();
    let (action, reason): (DownloadAction, Option<&'static str>) = match (&outcome.result, intent) {
        (Ok(_), JobIntent::Cancel) | (Err(_), JobIntent::Cancel) => {
            (DownloadAction::Cancel, Some(REASON_CANCELED_BY_USER))
        }
        (Ok(_), _) => (DownloadAction::Complete, None),
        (Err(code), JobIntent::Pause(reason)) if *code == ErrorCode::Canceled => {
            (DownloadAction::Pause, Some(reason))
        }
        (Err(_), _) => (DownloadAction::Fail, None),
    };
    let Ok(next) = download_state::transition(
        job.status,
        action,
        job.retry_count,
        inner.config.max_retries,
    ) else {
        tracing::warn!(
            job_id = %job.id,
            reason = "invalid_final_transition",
            "download job could not reach its requested final state"
        );
        return;
    };

    job.status = next;
    job.speed_bps = None;
    job.eta_seconds = None;

    // Capture any artifacts created since the last throttled progress flush
    // (for example fragments written just before pause/cancel/failure).
    if let Some(dest_dir) = job.dest_dir.as_deref().map(PathBuf::from)
        && let Err(error) = sync_job_artifacts_once(
            inner,
            &job.id,
            &job.video_id,
            &dest_dir,
            outcome.planned_stem.as_deref(),
        )
        .await
    {
        log_database_error("sync_artifacts", &error);
    }

    match action {
        DownloadAction::Complete => {
            if let Ok(final_path) = &outcome.result {
                // Remove any leftover temporary fragments/partials (never the
                // verified final file) and clear tracking/plan rows.
                cleanup_job_artifacts_managed(inner, &job, None, outcome.planned_stem.as_deref())
                    .await;
                job.file_path = Some(final_path.to_string_lossy().into_owned());
                job.progress = Some(1.0);
                job.downloaded_bytes = outcome.progress.downloaded_bytes;
                job.total_bytes = outcome.progress.db_total_bytes();
                job.error_code = None;
                job.error_message = None;
                job.finished_at = Some(utc_now());
            }
        }
        DownloadAction::Fail => {
            if let Err(code) = &outcome.result {
                tracing::warn!(
                    job_id = %job.id,
                    message_key = code.message_key(),
                    "download job failed"
                );
                // A failed engine run must not leave job-owned temporary files
                // behind (T-308/T-404). Retry restarts from scratch rather than
                // resuming a broken partial; the next run replans fresh.
                cleanup_job_artifacts_managed(inner, &job, None, outcome.planned_stem.as_deref())
                    .await;
                job.progress = outcome.progress.progress;
                job.downloaded_bytes = outcome.progress.downloaded_bytes;
                job.total_bytes = outcome.progress.db_total_bytes();
                job.error_code = Some(*code);
                job.error_message = Some(code.message_key().to_owned());
                job.file_path = None;
                job.finished_at = Some(utc_now());
            }
        }
        DownloadAction::Pause => {
            // Pause keeps tracked artifacts and the persisted output plan so
            // resume reuses the same path and `--continue` can resume the
            // partial file.
            job.progress = outcome.progress.progress;
            job.downloaded_bytes = outcome.progress.downloaded_bytes;
            job.total_bytes = outcome.progress.db_total_bytes();
            job.file_path = None;
            job.error_code = None;
            job.error_message = None;
            job.finished_at = None;
        }
        DownloadAction::Cancel => {
            let extra_final = match &outcome.result {
                Ok(final_path) => Some(final_path.as_path()),
                Err(_) => None,
            };
            cleanup_job_artifacts_managed(
                inner,
                &job,
                extra_final,
                outcome.planned_stem.as_deref(),
            )
            .await;
            job.progress = None;
            job.downloaded_bytes = None;
            job.total_bytes = None;
            job.file_path = None;
            job.error_code = None;
            job.error_message = None;
            job.finished_at = Some(utc_now());
        }
        _ => unreachable!("finalization only uses complete/fail/pause/cancel"),
    }

    match inner.repo.update(&job).await {
        Ok(true) => {
            // T-501: index a verified completion in the local library after the
            // completed job row is persisted and before the completed state
            // event/observer notifications go out, so observers can rely on
            // the library row being present. A library failure is logged with
            // a static category only and never blocks completion emission.
            if action == DownloadAction::Complete
                && let Err(error) =
                    library_service::index_completed_job_with(&inner.library, &job).await
            {
                tracing::error!(
                    job_id = %job.id,
                    error_kind = error.kind(),
                    "failed to index completed download in library"
                );
            }
            emit_state(inner, &job, reason);
        }
        Ok(false) => tracing::warn!(
            job_id = %job.id,
            reason = "missing_final_row",
            "download job row disappeared before finalization"
        ),
        Err(error) => log_database_error("finalize", &error),
    }
}

async fn run_job_engine(
    inner: &Arc<Inner>,
    job: &DownloadJob,
    cancel: &CancellationToken,
) -> RunOutcome {
    let settings = match inner.settings.load().await {
        Ok(settings) => settings,
        Err(error) => {
            tracing::warn!(
                job_id = %job.id,
                reason = settings_error_kind(&error),
                "failed to load settings for download job"
            );
            return RunOutcome::failure(ErrorCode::Internal);
        }
    };

    let Some(dest_dir) = job.dest_dir.as_deref().map(PathBuf::from) else {
        return RunOutcome::failure(ErrorCode::InvalidInput);
    };
    if let Err(error) = fs::create_dir_all(&dest_dir) {
        let code = match crate::errors::classify::classify_io_error(&error) {
            ErrorCode::DiskFull => ErrorCode::DiskFull,
            ErrorCode::PermissionDenied => ErrorCode::PermissionDenied,
            _ => ErrorCode::Internal,
        };
        tracing::warn!(
            job_id = %job.id,
            message_key = code.message_key(),
            "failed to create download destination directory"
        );
        return RunOutcome::failure(code);
    }

    let yt_dlp = match &inner.config.yt_dlp_binary {
        Some(binary) => binary.clone(),
        None => match resolve_engine_path(EngineKind::YtDlp, settings.yt_dlp_path.as_deref(), None)
        {
            Ok(path) => path,
            Err(error) => {
                let code = engine_error_code(error);
                tracing::warn!(
                    job_id = %job.id,
                    message_key = code.message_key(),
                    "download engine could not be resolved"
                );
                return RunOutcome::failure(code);
            }
        },
    };

    let ffmpeg = if let Some(path) = &inner.config.ffmpeg_path {
        Some(path.clone())
    } else if requires_ffmpeg(job.preset) {
        match resolve_engine_path(EngineKind::Ffmpeg, settings.ffmpeg_path.as_deref(), None) {
            Ok(path) => Some(path),
            Err(error) => {
                let code = engine_error_code(error);
                tracing::warn!(
                    job_id = %job.id,
                    message_key = code.message_key(),
                    "FFmpeg could not be resolved for a video download"
                );
                return RunOutcome::failure(code);
            }
        }
    } else {
        resolve_engine_path(EngineKind::Ffmpeg, settings.ffmpeg_path.as_deref(), None).ok()
    };

    if cancel.is_cancelled() {
        return RunOutcome::failure(ErrorCode::Canceled);
    }

    // Plan a conflict-free template immediately before the engine runs, or
    // reuse the persisted plan for a paused/resumed job so the same path and
    // `--continue` partial file are used. The planner ignores `*.part` files.
    let (planned, artifacts) = match prepare_job_output_plan(inner, job, &dest_dir).await {
        Ok(prepared) => prepared,
        Err(code) => {
            tracing::warn!(
                job_id = %job.id,
                message_key = code.message_key(),
                "failed to plan a safe output template"
            );
            return RunOutcome::failure(code);
        }
    };
    let predicted_stem = planned.predicted_stem.clone();

    let mut request = DownloadRequest::new(job.video_id.clone(), job.preset, dest_dir.clone())
        .with_output_template(planned.output_template);
    if let Some(ffmpeg) = ffmpeg {
        request = request.with_ffmpeg_path(ffmpeg);
    }
    let adapter = DownloadEngineAdapter::new(inner.runner())
        .with_binary(yt_dlp)
        .with_timeout(inner.config.download_timeout);

    let tracker = Arc::new(ProgressTracker::new());
    let observer: Arc<dyn DownloadObserver> = {
        let tracker = Arc::clone(&tracker);
        Arc::new(move |event: DownloadEvent| tracker.record_event(event))
    };
    let writer = tokio::spawn(progress_writer_loop(
        Arc::clone(inner),
        job.id.clone(),
        job.playlist_id.clone(),
        Arc::clone(&tracker),
        inner.config.progress_interval,
        Arc::clone(&artifacts),
    ));
    // Try without cookies first so signed-in users keep normal public
    // downloads even without an authenticated-extraction JavaScript runtime.
    // Retry once with the app session for private/membership/paywalled media
    // or anonymous-client extraction/network failures that cookies can fix.
    let mut result = adapter
        .download_with_events(
            request.clone(),
            Some(cancel.clone()),
            Some(Arc::clone(&observer)),
        )
        .await;
    let needs_auth = matches!(
        &result,
        Err(DownloadEngineError::EngineFailed {
            code: ErrorCode::VideoPrivate
                | ErrorCode::YoutubeSignInRequired
                | ErrorCode::VideoUnavailable
                | ErrorCode::Network
                | ErrorCode::EngineProcessFailed,
            ..
        })
    );
    if needs_auth
        && let Some(session) = &inner.config.youtube_session
        && let Some(cookie_file) = session.prepare_cookie_file().await
    {
        let retry_request = request.with_cookies_file(cookie_file.path());
        result = adapter
            .download_with_events(
                retry_request,
                Some(cancel.clone()),
                Some(Arc::clone(&observer)),
            )
            .await;
        drop(cookie_file);
    }
    tracker.stop();
    let _ = writer.await;
    let progress = tracker.snapshot();

    match result {
        Ok(result) => {
            // Final path verification after mux/completion: T-302 already
            // verifies the path inside the request dest dir; re-check with the
            // planner guard so `..`, invalid components, and symlink escapes
            // are rejected with a safe code before the job is marked completed.
            match output_planner::verify_within_root(&dest_dir, &result.final_path) {
                Ok(_) => RunOutcome {
                    result: Ok(result.final_path),
                    progress,
                    planned_stem: Some(predicted_stem),
                },
                Err(error) => {
                    let code = planner_error_code(&error);
                    tracing::warn!(
                        job_id = %job.id,
                        message_key = code.message_key(),
                        "verified download path failed the output path guard"
                    );
                    RunOutcome {
                        result: Err(code),
                        progress,
                        planned_stem: Some(predicted_stem),
                    }
                }
            }
        }
        Err(error) => {
            let code = ApiError::from(error).code;
            RunOutcome {
                result: Err(code),
                progress,
                planned_stem: Some(predicted_stem),
            }
        }
    }
}

fn plan_job_output_template(
    dest_dir: &Path,
    job: &DownloadJob,
) -> Result<output_planner::PlannedTemplate, ErrorCode> {
    if job.playlist_id.is_some() || job.playlist_index.is_some() {
        let Some(index) = job.playlist_index else {
            return Err(ErrorCode::InvalidInput);
        };
        let base_stem = output_planner::playlist_entry_file_stem(index, &job.title, &job.video_id)
            .map_err(|error| planner_error_code(&error))?;
        let unique = output_planner::resolve_unique_stem(dest_dir, &base_stem)
            .map_err(|error| planner_error_code(&error))?;
        let output_template = playlist_planner::playlist_entry_output_template_with_conflict(
            index,
            unique.conflict_number,
        )
        .map_err(|error| error.code())?;
        Ok(output_planner::PlannedTemplate {
            output_template,
            predicted_stem: unique.stem,
            conflict_number: unique.conflict_number,
        })
    } else {
        output_planner::plan_output_template(dest_dir, &job.title, &job.video_id)
            .map_err(|error| planner_error_code(&error))
    }
}

fn engine_error_code(error: EngineError) -> ErrorCode {
    ApiError::from(error).code
}

/// Cached discovery state for one running job's temporary artifacts.
///
/// The run-start scan, throttled progress writer, and finalization all call
/// [`Self::sync`] so job-owned partials/fragments/sidecars are persisted as
/// soon as they appear while avoiding repeated inserts for known names.
struct ArtifactSync {
    job_id: String,
    video_id: String,
    dest_dir: PathBuf,
    predicted_stem: Option<String>,
    known: Mutex<HashSet<String>>,
}

impl ArtifactSync {
    async fn new(
        inner: &Inner,
        job_id: &str,
        video_id: &str,
        dest_dir: &Path,
        predicted_stem: Option<&str>,
    ) -> Self {
        let mut known = HashSet::new();
        match inner.repo.list_artifacts(job_id).await {
            Ok(rows) => {
                for row in rows {
                    known.insert(row.file_name);
                }
            }
            Err(error) => log_database_error("list_artifacts", &error),
        }
        Self {
            job_id: job_id.to_owned(),
            video_id: video_id.to_owned(),
            dest_dir: dest_dir.to_path_buf(),
            predicted_stem: predicted_stem.map(str::to_owned),
            known: Mutex::new(known),
        }
    }

    async fn sync(&self, inner: &Inner) {
        let discovered = download_artifacts::discover_job_artifacts(
            &self.dest_dir,
            &self.video_id,
            self.predicted_stem.as_deref(),
        );
        if discovered.is_empty() {
            return;
        }
        for artifact in discovered {
            if lock_mutex(&self.known).contains(&artifact.file_name) {
                continue;
            }
            let now = utc_now();
            match inner
                .repo
                .insert_artifact(&self.job_id, &artifact.file_name, artifact.kind, &now)
                .await
            {
                Ok(_) => {
                    lock_mutex(&self.known).insert(artifact.file_name);
                }
                Err(error) => {
                    log_database_error("insert_artifact", &error);
                    break;
                }
            }
        }
    }

    fn forget(&self, file_name: &str) {
        lock_mutex(&self.known).remove(file_name);
    }
}

async fn sync_job_artifacts_once(
    inner: &Inner,
    job_id: &str,
    video_id: &str,
    dest_dir: &Path,
    predicted_stem: Option<&str>,
) -> Result<(), DatabaseError> {
    let discovered = download_artifacts::discover_job_artifacts(dest_dir, video_id, predicted_stem);
    if discovered.is_empty() {
        return Ok(());
    }
    let now = utc_now();
    for artifact in discovered {
        inner
            .repo
            .insert_artifact(job_id, &artifact.file_name, artifact.kind, &now)
            .await?;
    }
    Ok(())
}

async fn save_output_plan(
    inner: &Inner,
    job_id: &str,
    planned: &output_planner::PlannedTemplate,
) -> Result<(), DatabaseError> {
    let record = DownloadOutputPlanRecord {
        job_id: job_id.to_owned(),
        output_template: planned.output_template.clone(),
        predicted_stem: planned.predicted_stem.clone(),
        conflict_number: planned.conflict_number,
        updated_at: utc_now(),
    };
    inner.repo.save_output_plan(&record).await
}

/// Resolves the output plan for a run: reuses the persisted plan for a
/// paused/resumed job when its template is valid and its planned final path is
/// still free, otherwise plans fresh, persists the plan, and discovers existing
/// job-owned artifacts.
async fn prepare_job_output_plan(
    inner: &Inner,
    job: &DownloadJob,
    dest_dir: &Path,
) -> Result<(output_planner::PlannedTemplate, Arc<ArtifactSync>), ErrorCode> {
    let mut resumed_plan: Option<output_planner::PlannedTemplate> = None;
    if let Some(record) = inner.repo.get_output_plan(&job.id).await.map_err(|error| {
        log_database_error("load_output_plan", &error);
        ErrorCode::Internal
    })? {
        let plan_valid = validate_output_template(&record.output_template).is_ok()
            && output_planner::validate_path_component(&record.predicted_stem).is_ok()
            && record.conflict_number >= 1;
        if plan_valid
            && !download_artifacts::stem_has_final_conflict(
                dest_dir,
                &job.video_id,
                &record.predicted_stem,
            )
        {
            resumed_plan = Some(output_planner::PlannedTemplate {
                output_template: record.output_template,
                predicted_stem: record.predicted_stem,
                conflict_number: record.conflict_number,
            });
        } else {
            tracing::info!(
                job_id = %job.id,
                reason = if plan_valid {
                    "planned_path_conflict"
                } else {
                    "invalid_output_plan"
                },
                "discarding persisted output plan and restarting from scratch"
            );
            cleanup_job_artifacts_managed(inner, job, None, None).await;
        }
    }

    if let Some(plan) = resumed_plan {
        let sync = Arc::new(
            ArtifactSync::new(
                inner,
                &job.id,
                &job.video_id,
                dest_dir,
                Some(&plan.predicted_stem),
            )
            .await,
        );
        sync.sync(inner).await;
        prepare_resume_artifacts(inner, job, dest_dir, &sync).await?;
        return Ok((plan, sync));
    }

    let planned = plan_job_output_template(dest_dir, job)?;
    save_output_plan(inner, &job.id, &planned)
        .await
        .map_err(|error| {
            log_database_error("save_output_plan", &error);
            ErrorCode::Internal
        })?;
    let sync = Arc::new(
        ArtifactSync::new(
            inner,
            &job.id,
            &job.video_id,
            dest_dir,
            Some(&planned.predicted_stem),
        )
        .await,
    );
    sync.sync(inner).await;
    Ok((planned, sync))
}

/// Validates tracked artifacts before a resumed run.
///
/// Missing, invalid, symlinked, or escaping tracked entries only lose their
/// tracking row (the target is never touched). Zero-byte partial/fragment/
/// metadata files are unusable and are removed safely so the engine starts
/// clean. Non-empty partials are kept for the adapter's fixed `--continue`.
async fn prepare_resume_artifacts(
    inner: &Inner,
    job: &DownloadJob,
    dest_dir: &Path,
    sync: &ArtifactSync,
) -> Result<(), ErrorCode> {
    let tracked = inner.repo.list_artifacts(&job.id).await.map_err(|error| {
        log_database_error("list_artifacts", &error);
        ErrorCode::Internal
    })?;
    for record in tracked {
        match download_artifacts::verify_artifact_path(dest_dir, &record.file_name) {
            None => {
                tracing::info!(
                    job_id = %job.id,
                    reason = "missing_or_unsafe_artifact",
                    "dropping stale tracked artifact reference"
                );
                inner
                    .repo
                    .delete_artifact(&job.id, &record.file_name)
                    .await
                    .map_err(|error| {
                        log_database_error("delete_artifact", &error);
                        ErrorCode::Internal
                    })?;
                sync.forget(&record.file_name);
            }
            Some((path, 0)) => match fs::remove_file(&path) {
                Ok(()) => {
                    tracing::info!(
                        job_id = %job.id,
                        reason = "empty_partial_removed",
                        "removed unusable empty partial before resume"
                    );
                    inner
                        .repo
                        .delete_artifact(&job.id, &record.file_name)
                        .await
                        .map_err(|error| {
                            log_database_error("delete_artifact", &error);
                            ErrorCode::Internal
                        })?;
                    sync.forget(&record.file_name);
                }
                Err(_) => {
                    tracing::warn!(
                        job_id = %job.id,
                        reason = "empty_partial_remove_failed",
                        "could not remove empty partial before resume"
                    );
                }
            },
            Some(_) => {
                // Reusable partial data is kept for `--continue`; corrupt or
                // unsupported data is handled safely by the engine (restart
                // from zero or safe failure + cleanup for a clean retry).
            }
        }
    }
    Ok(())
}

async fn cleanup_artifact_rows(inner: &Inner, job_id: &str) {
    if let Err(error) = inner.repo.delete_artifacts(job_id).await {
        log_database_error("delete_artifacts", &error);
    }
    if let Err(error) = inner.repo.delete_output_plan(job_id).await {
        log_database_error("delete_output_plan", &error);
    }
}

/// Removes job-owned temporary artifacts and clears the job's tracking and
/// output-plan rows. Never removes completed final files, protected artifacts
/// of other jobs, symlinks, directories, or files outside the destination.
async fn cleanup_job_artifacts_managed(
    inner: &Inner,
    job: &DownloadJob,
    extra_final: Option<&Path>,
    predicted_stem: Option<&str>,
) {
    let Some(dest_dir) = job.dest_dir.as_deref().map(PathBuf::from) else {
        cleanup_artifact_rows(inner, &job.id).await;
        return;
    };
    let stem = match predicted_stem {
        Some(stem) => Some(stem.to_owned()),
        None => match inner.repo.get_output_plan(&job.id).await {
            Ok(plan) => plan.map(|plan| plan.predicted_stem),
            Err(error) => {
                log_database_error("load_output_plan", &error);
                None
            }
        },
    };
    let tracked: Vec<String> = match inner.repo.list_artifacts(&job.id).await {
        Ok(rows) => rows.into_iter().map(|row| row.file_name).collect(),
        Err(error) => {
            log_database_error("list_artifacts", &error);
            Vec::new()
        }
    };
    let dest_text = job.dest_dir.clone().unwrap_or_default();
    let protected: Vec<String> = match inner
        .repo
        .list_protected_artifact_names(&job.id, &dest_text)
        .await
    {
        Ok(names) => names,
        Err(error) => {
            log_database_error("list_protected_artifacts", &error);
            Vec::new()
        }
    };
    let outcome = download_artifacts::cleanup_artifacts_fs(
        &dest_dir,
        &job.video_id,
        stem.as_deref(),
        &tracked,
        &protected,
        extra_final,
    );
    if outcome.removed > 0 {
        tracing::info!(
            job_id = %job.id,
            removed_files = outcome.removed,
            "removed job-owned partial artifacts"
        );
    }
    cleanup_artifact_rows(inner, &job.id).await;
}

fn planner_error_code(error: &OutputPlannerError) -> ErrorCode {
    error.code()
}

/// Aggregated progress snapshot persisted in the job row and emitted in events.
#[derive(Debug, Clone, Default, PartialEq)]
struct ProgressSnapshot {
    progress: Option<f64>,
    downloaded_bytes: Option<u64>,
    total_bytes: Option<u64>,
    total_bytes_estimate: Option<u64>,
    speed_bps: Option<u64>,
    eta_seconds: Option<u64>,
    stage: Option<DownloadStage>,
}

impl ProgressSnapshot {
    /// Database `total_bytes` receives the exact total or the estimate fallback
    /// because the schema has a single total column; events carry both fields.
    fn db_total_bytes(&self) -> Option<u64> {
        self.total_bytes.or(self.total_bytes_estimate)
    }
}

/// Pure multi-phase progress aggregator.
///
/// Tracks phase resets (`downloaded_bytes` decreasing marks a new stream phase),
/// commits finished phase bytes, computes never-decreasing overall progress,
/// and reports indeterminate progress during muxing/processing stages.
#[derive(Debug, Default)]
struct ProgressAggregator {
    committed_phase_bytes: u64,
    last_phase_downloaded: Option<u64>,
    max_overall_fraction: Option<f64>,
    stage: Option<DownloadStage>,
    latest: ProgressSnapshot,
}

impl ProgressAggregator {
    fn record_progress(&mut self, progress: &DownloadProgress) {
        if let (Some(previous), Some(current)) =
            (self.last_phase_downloaded, progress.downloaded_bytes)
            && current < previous
        {
            self.committed_phase_bytes = self.committed_phase_bytes.saturating_add(previous);
        }
        if let Some(downloaded) = progress.downloaded_bytes {
            self.last_phase_downloaded = Some(downloaded);
        }

        let aggregate_fraction = match (
            progress.downloaded_bytes,
            progress.total_bytes.or(progress.total_estimate_bytes),
        ) {
            (Some(downloaded), Some(total)) if total > 0 => {
                let numerator = self.committed_phase_bytes as f64 + downloaded as f64;
                let denominator = self.committed_phase_bytes as f64 + total as f64;
                Some((numerator / denominator).clamp(0.0, 1.0))
            }
            _ => progress.fraction,
        };
        let overall = aggregate_fraction
            .map(|fraction| {
                let floored = self
                    .max_overall_fraction
                    .map_or(fraction, |previous| previous.max(fraction));
                self.max_overall_fraction = Some(floored);
                floored
            })
            .or(self.max_overall_fraction);
        let displayed_progress = if self
            .stage
            .is_some_and(|stage| stage != DownloadStage::Downloading)
        {
            None
        } else {
            overall
        };

        self.latest = ProgressSnapshot {
            progress: displayed_progress,
            downloaded_bytes: progress.downloaded_bytes,
            total_bytes: progress.total_bytes,
            total_bytes_estimate: progress.total_estimate_bytes,
            speed_bps: progress.speed_bps,
            eta_seconds: progress.eta_seconds,
            stage: self.stage,
        };
    }

    fn record_stage(&mut self, stage: DownloadStage) {
        self.stage = Some(stage);
        self.latest.stage = Some(stage);
        if stage == DownloadStage::Downloading {
            self.latest.progress = self.max_overall_fraction;
        } else {
            self.latest.progress = None;
            self.latest.speed_bps = None;
            self.latest.eta_seconds = None;
        }
    }

    fn snapshot(&self) -> ProgressSnapshot {
        self.latest.clone()
    }
}

struct ProgressTrackerState {
    aggregator: ProgressAggregator,
    dirty: bool,
    stage_changed: bool,
    stopped: bool,
    last_flush: Option<Instant>,
}

struct ProgressTracker {
    state: Mutex<ProgressTrackerState>,
    notify: Notify,
}

impl ProgressTracker {
    fn new() -> Self {
        Self {
            state: Mutex::new(ProgressTrackerState {
                aggregator: ProgressAggregator::default(),
                dirty: false,
                stage_changed: false,
                stopped: false,
                last_flush: None,
            }),
            notify: Notify::new(),
        }
    }

    fn record_event(&self, event: DownloadEvent) {
        {
            let mut state = lock_mutex(&self.state);
            match event {
                DownloadEvent::Progress(progress) => {
                    state.aggregator.record_progress(&progress);
                    state.dirty = true;
                }
                DownloadEvent::StageChanged(stage) => {
                    state.aggregator.record_stage(stage);
                    state.dirty = true;
                    state.stage_changed = true;
                }
            }
        }
        self.notify.notify_one();
    }

    fn stop(&self) {
        lock_mutex(&self.state).stopped = true;
        self.notify.notify_one();
    }

    fn snapshot(&self) -> ProgressSnapshot {
        lock_mutex(&self.state).aggregator.snapshot()
    }
}

#[derive(Debug)]
enum FlushStep {
    Flush {
        snapshot: ProgressSnapshot,
        stop_after: bool,
    },
    Wait(Duration),
    Exit,
}

fn next_flush_step(
    state: &mut ProgressTrackerState,
    interval: Duration,
    now: Instant,
) -> FlushStep {
    let due = state
        .last_flush
        .is_none_or(|last| now.saturating_duration_since(last) >= interval);
    if state.dirty && (state.stopped || state.stage_changed || due) {
        let snapshot = state.aggregator.snapshot();
        state.dirty = false;
        state.stage_changed = false;
        state.last_flush = Some(now);
        return FlushStep::Flush {
            snapshot,
            stop_after: state.stopped,
        };
    }
    if state.stopped {
        return FlushStep::Exit;
    }
    let wait = if state.dirty {
        let last = state.last_flush.unwrap_or(now);
        interval
            .saturating_sub(now.saturating_duration_since(last))
            .min(SCHEDULER_POLL_INTERVAL)
    } else {
        SCHEDULER_POLL_INTERVAL
    };
    FlushStep::Wait(wait.max(Duration::from_millis(1)))
}

async fn progress_writer_loop(
    inner: Arc<Inner>,
    job_id: String,
    playlist_id: Option<String>,
    tracker: Arc<ProgressTracker>,
    interval: Duration,
    artifacts: Arc<ArtifactSync>,
) {
    loop {
        let step = {
            let mut state = lock_mutex(&tracker.state);
            next_flush_step(&mut state, interval, Instant::now())
        };
        match step {
            FlushStep::Flush {
                snapshot,
                stop_after,
            } => {
                artifacts.sync(&inner).await;
                apply_progress_update(&inner, &job_id, playlist_id.as_deref(), &snapshot).await;
                if stop_after {
                    break;
                }
            }
            FlushStep::Exit => break,
            FlushStep::Wait(duration) => {
                tokio::select! {
                    _ = tracker.notify.notified() => {}
                    _ = tokio::time::sleep(duration) => {}
                }
            }
        }
    }
}

async fn apply_progress_update(
    inner: &Inner,
    job_id: &str,
    playlist_id: Option<&str>,
    snapshot: &ProgressSnapshot,
) {
    match inner
        .repo
        .update_progress(
            job_id,
            snapshot.progress,
            snapshot.downloaded_bytes,
            snapshot.db_total_bytes(),
            snapshot.speed_bps,
            snapshot.eta_seconds,
        )
        .await
    {
        Ok(true) => {}
        Ok(false) => tracing::warn!(
            job_id,
            reason = "progress_row_missing",
            "download progress update matched no job row"
        ),
        Err(error) => tracing::warn!(
            job_id,
            error_kind = database_error_kind(&error),
            "download progress update failed"
        ),
    }
    let payload = DownloadProgressEvent {
        job_id: job_id.to_owned(),
        progress: snapshot.progress,
        downloaded_bytes: snapshot.downloaded_bytes,
        total_bytes: snapshot.total_bytes,
        total_bytes_estimate: snapshot.total_bytes_estimate,
        speed_bps: snapshot.speed_bps,
        eta_seconds: snapshot.eta_seconds,
        stage: snapshot.stage,
    };
    emit_progress_payload(inner, playlist_id, &payload);
}

/// Returns the current UTC time as an ISO-8601 timestamp with milliseconds
/// (for example `2026-12-21T12:00:00.000Z`).
pub(crate) fn utc_now() -> String {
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
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;
    use crate::adapters::download_engine::ParsedStdoutLine;
    use crate::adapters::download_engine::parse_stdout_line;

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let unique = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "fetchly-download-manager-unit-{}-{label}-{unique}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp test directory");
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

    #[test]
    fn utc_timestamp_formats_known_epochs_with_milliseconds() {
        assert_eq!(format_utc_timestamp(0, 0), "1970-01-01T00:00:00.000Z");
        assert_eq!(
            format_utc_timestamp(1_700_000_000, 123),
            "2023-11-14T22:13:20.123Z"
        );
        assert_eq!(
            format_utc_timestamp(1_735_689_600, 999),
            "2025-01-01T00:00:00.999Z"
        );
        let now = utc_now();
        assert_eq!(now.len(), 24);
        assert!(now.ends_with('Z'));
        assert!(now.contains('T'));
        assert_eq!(&now[4..5], "-");
        assert_eq!(&now[10..11], "T");
    }

    #[test]
    fn progress_aggregator_keeps_multi_phase_progress_monotonic_with_fixtures() {
        let fixture = include_str!("../../../test-assets/fixtures/progress-lines.txt");
        let mut aggregator = ProgressAggregator::default();
        let mut fractions = Vec::new();
        let mut saw_progress = false;
        for line in fixture.lines() {
            match parse_stdout_line(line) {
                ParsedStdoutLine::Progress(progress) => {
                    saw_progress = true;
                    aggregator.record_progress(&progress);
                    if let Some(fraction) = aggregator.snapshot().progress {
                        fractions.push(fraction);
                    }
                }
                ParsedStdoutLine::Stage(stage) => aggregator.record_stage(stage),
                ParsedStdoutLine::FilePath(_) | ParsedStdoutLine::Ignored => {}
            }
        }
        assert!(saw_progress, "fixture contains numeric progress lines");
        assert!(!fractions.is_empty());
        for pair in fractions.windows(2) {
            assert!(
                pair[1] >= pair[0],
                "progress moved backwards: {} -> {}",
                pair[0],
                pair[1]
            );
        }
        assert_eq!(fractions.last().copied(), Some(1.0));
        assert!(
            aggregator.committed_phase_bytes > 0,
            "fixture has two stream phases and should commit the first phase"
        );
        let snapshot = aggregator.snapshot();
        assert_eq!(snapshot.downloaded_bytes, Some(3_449_447));
        assert_eq!(snapshot.total_bytes, Some(3_449_447));
        assert_eq!(snapshot.eta_seconds, None);
    }

    #[test]
    fn progress_aggregator_handles_na_stage_changes_and_phase_detection() {
        let mut aggregator = ProgressAggregator::default();
        aggregator.record_progress(&DownloadProgress {
            downloaded_bytes: Some(0),
            total_bytes: None,
            total_estimate_bytes: None,
            speed_bps: None,
            eta_seconds: None,
            fraction: None,
        });
        let snapshot = aggregator.snapshot();
        assert_eq!(snapshot.progress, None);
        assert_eq!(snapshot.downloaded_bytes, Some(0));

        aggregator.record_progress(&DownloadProgress {
            downloaded_bytes: Some(50),
            total_bytes: Some(100),
            total_estimate_bytes: None,
            speed_bps: Some(10),
            eta_seconds: Some(5),
            fraction: Some(0.5),
        });
        assert_eq!(aggregator.snapshot().progress, Some(0.5));

        aggregator.record_progress(&DownloadProgress {
            downloaded_bytes: Some(100),
            total_bytes: Some(100),
            total_estimate_bytes: None,
            speed_bps: Some(10),
            eta_seconds: Some(0),
            fraction: Some(1.0),
        });
        assert_eq!(aggregator.snapshot().progress, Some(1.0));

        // A new phase resets downloaded bytes; overall progress stays monotonic.
        aggregator.record_progress(&DownloadProgress {
            downloaded_bytes: Some(10),
            total_bytes: Some(100),
            total_estimate_bytes: None,
            speed_bps: Some(10),
            eta_seconds: Some(9),
            fraction: Some(0.1),
        });
        assert!(aggregator.committed_phase_bytes >= 100);
        assert_eq!(aggregator.snapshot().progress, Some(1.0));
        assert_eq!(aggregator.snapshot().downloaded_bytes, Some(10));

        aggregator.record_stage(DownloadStage::Muxing);
        let snapshot = aggregator.snapshot();
        assert_eq!(snapshot.progress, None);
        assert_eq!(snapshot.stage, Some(DownloadStage::Muxing));
        assert_eq!(snapshot.speed_bps, None);
        assert_eq!(snapshot.eta_seconds, None);

        aggregator.record_stage(DownloadStage::Processing);
        assert_eq!(aggregator.snapshot().stage, Some(DownloadStage::Processing));
        assert_eq!(aggregator.snapshot().progress, None);
    }

    #[test]
    fn progress_throttle_flushes_first_due_stage_and_final_updates() {
        let mut state = ProgressTrackerState {
            aggregator: ProgressAggregator::default(),
            dirty: false,
            stage_changed: false,
            stopped: false,
            last_flush: None,
        };
        let interval = Duration::from_millis(500);
        let start = Instant::now();

        state.dirty = true;
        let first = next_flush_step(&mut state, interval, start);
        assert!(matches!(
            first,
            FlushStep::Flush {
                stop_after: false,
                ..
            }
        ));

        state.dirty = true;
        let throttled = next_flush_step(&mut state, interval, start + Duration::from_millis(100));
        match throttled {
            FlushStep::Wait(wait) => {
                assert!(wait <= SCHEDULER_POLL_INTERVAL);
                assert!(!wait.is_zero());
            }
            other => panic!("expected throttled wait, got {other:?}"),
        }

        state.stage_changed = true;
        let stage = next_flush_step(&mut state, interval, start + Duration::from_millis(101));
        assert!(matches!(
            stage,
            FlushStep::Flush {
                stop_after: false,
                ..
            }
        ));

        state.dirty = true;
        state.stopped = true;
        let final_flush = next_flush_step(&mut state, interval, start + Duration::from_millis(102));
        assert!(matches!(
            final_flush,
            FlushStep::Flush {
                stop_after: true,
                ..
            }
        ));
        assert!(matches!(
            next_flush_step(&mut state, interval, start + Duration::from_millis(103)),
            FlushStep::Exit
        ));
    }

    #[test]
    fn cleanup_removes_only_job_owned_partials_and_verified_extra_output() {
        use crate::domain::download_artifact::{ArtifactKind, classify_job_artifact_name};

        let temp = TempDir::new("cleanup");
        let dest = temp.path().join("dest");
        fs::create_dir_all(&dest).expect("create dest");
        let video_id = "jNQXAC9IVRw";
        let job_part = dest.join("Me at the zoo [jNQXAC9IVRw].mp4.part");
        let fragment = dest.join("Me at the zoo [jNQXAC9IVRw].f137.mp4.part");
        let other_part = dest.join("Other video [_OBlgSz8sSM].mp4.part");
        let user_file = dest.join("notes.txt");
        let unrelated = temp.path().join("outside.mp4");
        let extra = dest.join("Me at the zoo [jNQXAC9IVRw].mp4");
        fs::write(&job_part, b"partial").expect("write job part");
        fs::write(&fragment, b"fragment").expect("write fragment");
        fs::write(&other_part, b"other").expect("write other part");
        fs::write(&user_file, b"notes").expect("write user file");
        fs::write(&unrelated, b"outside").expect("write outside file");
        fs::write(&extra, b"final").expect("write extra final");

        assert_eq!(
            classify_job_artifact_name("Me at the zoo [jNQXAC9IVRw].mp4.part", video_id, None),
            Some(ArtifactKind::Partial)
        );
        assert_eq!(
            classify_job_artifact_name("Other video [_OBlgSz8sSM].mp4.part", video_id, None),
            None
        );
        assert_eq!(
            classify_job_artifact_name("jNQXAC9IVRw.mp4", video_id, None),
            None
        );

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let link = dest.join("link [jNQXAC9IVRw].mp4.part");
            let _ = symlink(&unrelated, &link);
        }

        let outcome = download_artifacts::cleanup_artifacts_fs(
            &dest,
            video_id,
            Some("Me at the zoo [jNQXAC9IVRw]"),
            &["Me at the zoo [jNQXAC9IVRw].mp4.part".to_owned()],
            &[],
            Some(&extra),
        );
        assert_eq!(outcome.removed, 3, "part + fragment + extra, not symlink");
        assert!(!job_part.exists());
        assert!(!fragment.exists());
        assert!(!extra.exists());
        assert!(other_part.exists());
        assert!(user_file.exists());
        assert!(unrelated.exists());

        // Paths escaping the destination are never removed even when passed as
        // the extra output candidate.
        let escaped = download_artifacts::cleanup_artifacts_fs(
            &dest,
            video_id,
            None,
            &[],
            &[],
            Some(&unrelated),
        );
        assert_eq!(escaped.removed, 0);
        assert!(unrelated.exists());
    }

    #[test]
    fn download_manager_error_variants_map_to_safe_codes() {
        assert_eq!(
            DownloadManagerError::NotFound.to_string(),
            "download job not found"
        );
        assert_eq!(
            DownloadManagerError::InvalidState(DownloadStateError::RetryLimitReached {
                max_retries: 2
            })
            .to_string(),
            "download retry limit reached (2)"
        );
    }
}
