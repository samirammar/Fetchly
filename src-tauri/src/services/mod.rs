//! Application services that orchestrate downloads, library indexing,
//! settings, and metadata flows without exposing engine-specific types.

pub(crate) mod download_artifacts;
pub mod download_manager;
pub mod engine_manager;
pub mod library_files;
pub mod library_service;
pub mod notification_service;
pub mod output_planner;
pub mod playlist_download;
pub mod playlist_planner;
pub mod settings_service;
pub mod updater;
pub mod youtube_auth;
pub mod youtube_session;

pub use download_manager::{
    DEFAULT_PROGRESS_INTERVAL, DownloadManager, DownloadManagerError, JobEventObserver,
    NewDownloadJob, REASON_CANCELED_BY_USER, REASON_INTERRUPTED_BY_SHUTDOWN, REASON_PAUSED_BY_USER,
    StartupReconciliation,
};
pub use engine_manager::{
    DEFAULT_PROBE_TIMEOUT, EngineError, EngineKind, EngineManager, FFMPEG_BINARY_NAME,
    InvalidPathReason, YT_DLP_BINARY_NAME,
};
pub use library_files::{
    FileOpener, FileRevealer, LibraryFiles, LibraryFilesError, OpenError, OpenerFileOpener,
    OpenerRevealer, RevealError,
};
pub use library_service::{
    LibraryService, LibraryServiceError, MAX_LIBRARY_ID_BYTES, MAX_LIBRARY_QUERY_CHARS,
    index_completed_job_with,
};
pub use notification_service::{
    MAX_NOTIFICATION_TITLE_CHARS, MAX_TRACKED_JOBS, MAX_TRACKED_PLAYLISTS, NotificationAggregator,
    NotificationCounts, NotificationDecision, NotificationEvent, NotificationJobStatus,
    NotificationService, NotificationTarget, SystemNotification, SystemNotificationKind, ToastKind,
    ToastNotice,
};
pub use output_planner::{
    BASE_OUTPUT_TEMPLATE, DuplicateCheck, DuplicateReason, OutputPlannerError, PlannedOutput,
    PlannedTemplate, check_duplicate_in_repositories, plan_output_template,
};
pub use playlist_download::{
    DEFAULT_SUMMARY_INTERVAL, PlaylistDownloadError, PlaylistDownloadService,
    PlaylistMetadataProvider, PlaylistSummaryTracker, resolve_playlist_input, validate_playlist_id,
    validate_selected_indices,
};
pub use playlist_planner::{
    PlaylistPlanError, plan_playlist, playlist_entry_output_template,
    playlist_entry_output_template_with_conflict, verify_plan_within_root,
};
pub use settings_service::{SettingsError, SettingsService, validate_settings};
pub use updater::{
    RemoteUpdate, TauriUpdaterBackend, UpdaterBackend, UpdaterBackendError, UpdaterError,
    check_for_update, install_update, map_update_info, sanitize_published_at,
    sanitize_release_notes, validate_version,
};
pub use youtube_auth::{
    AccountNameError, AccountNameFuture, YouTubeAccountNameProvider, YouTubeAuthError,
    YouTubeAuthService, sanitize_account_name, status_from_record,
};
pub use youtube_session::{
    CookieJarError, SessionCookie, SessionFileError, TemporaryCookieFile, YouTubeCookieProvider,
    YouTubeSessionService, format_netscape_cookie_file, validate_cookie_file_path,
};
