//! Conversion from internal core errors to UI-safe [`ApiError`] values
//! (T-105).
//!
//! Every conversion logs a sanitized diagnostic through `tracing` and returns
//! only a stable code, message key, suggested action key, and safe static
//! details. Raw SQLite messages, stored values, filesystem paths, and engine
//! output never reach the UI or logs through this module.

use fetchly_shared::{ApiError, ErrorCode};

use crate::adapters::download_engine::DownloadEngineError;
use crate::adapters::playlist_metadata::PlaylistMetadataError;
use crate::adapters::process_runner::ProcessError;
use crate::adapters::search::SearchError;
use crate::adapters::youtube_metadata::VideoMetadataError;
use crate::app::events::EventError;
use crate::app::paths::PathError;
use crate::app::state::AppInitError;
use crate::database::DatabaseError;
use crate::domain::download_state::DownloadStateError;
use crate::domain::youtube_url::YouTubeUrlError;
use crate::errors::classify::classify_process_error;
use crate::services::{
    DownloadManagerError, DuplicateReason, EngineError, LibraryFilesError, LibraryServiceError,
    OpenError, OutputPlannerError, PlaylistDownloadError, PlaylistPlanError, RevealError,
    SettingsError, YouTubeAuthError,
};

fn duplicate_download_api_error(reason: DuplicateReason) -> ApiError {
    tracing::warn!(reason = reason.as_str(), "duplicate download rejected");
    ApiError::new(ErrorCode::DuplicateDownload).with_details(format!("video: {}", reason.detail()))
}

impl From<VideoMetadataError> for ApiError {
    fn from(error: VideoMetadataError) -> Self {
        match error {
            VideoMetadataError::InvalidUrl(url_error) => url_error.into(),
            VideoMetadataError::NotAVideo => {
                tracing::warn!(reason = "not_a_video", "YouTube video metadata rejected");
                ApiError::new(ErrorCode::InvalidUrl)
                    .with_details("url: URL does not reference a video")
            }
            VideoMetadataError::Process(process_error) => process_error.into(),
            VideoMetadataError::EngineFailed { code, exit_code } => {
                tracing::warn!(
                    message_key = code.message_key(),
                    exit_code = ?exit_code,
                    "video metadata engine reported an error"
                );
                ApiError::new(code)
            }
            VideoMetadataError::Parse => {
                tracing::warn!(
                    reason = "parse",
                    "video metadata output could not be parsed"
                );
                ApiError::new(ErrorCode::EngineParseError)
            }
            VideoMetadataError::VideoIdMismatch => {
                tracing::warn!(
                    reason = "video_id_mismatch",
                    "video metadata described a different video"
                );
                ApiError::new(ErrorCode::EngineParseError)
            }
            VideoMetadataError::SessionFile(error) => {
                tracing::warn!(
                    category = error.category(),
                    "video metadata session cookie file rejected"
                );
                ApiError::new(ErrorCode::Internal)
            }
        }
    }
}

impl From<PlaylistMetadataError> for ApiError {
    fn from(error: PlaylistMetadataError) -> Self {
        match error {
            PlaylistMetadataError::InvalidUrl(url_error) => url_error.into(),
            PlaylistMetadataError::NotAPlaylist => {
                tracing::warn!(
                    reason = "not_a_playlist",
                    "YouTube playlist metadata rejected"
                );
                ApiError::new(ErrorCode::InvalidUrl)
                    .with_details("url: URL does not reference a playlist")
            }
            PlaylistMetadataError::Process(process_error) => process_error.into(),
            PlaylistMetadataError::EngineFailed { code, exit_code } => {
                tracing::warn!(
                    message_key = code.message_key(),
                    exit_code = ?exit_code,
                    "playlist metadata engine reported an error"
                );
                ApiError::new(code)
            }
            PlaylistMetadataError::Parse => {
                tracing::warn!(
                    reason = "parse",
                    "playlist metadata output could not be parsed"
                );
                ApiError::new(ErrorCode::EngineParseError)
            }
            PlaylistMetadataError::PlaylistIdMismatch => {
                tracing::warn!(
                    reason = "playlist_id_mismatch",
                    "playlist metadata described a different playlist"
                );
                ApiError::new(ErrorCode::EngineParseError)
            }
            PlaylistMetadataError::EmptyPlaylist => {
                tracing::info!(reason = "empty", "playlist has no entries");
                ApiError::new(ErrorCode::PlaylistEmpty)
            }
            PlaylistMetadataError::SessionFile(error) => {
                tracing::warn!(
                    category = error.category(),
                    "playlist metadata session cookie file rejected"
                );
                ApiError::new(ErrorCode::Internal)
            }
        }
    }
}

impl From<SearchError> for ApiError {
    fn from(error: SearchError) -> Self {
        match error {
            SearchError::EmptyQuery => {
                tracing::warn!(reason = "empty_query", "YouTube search rejected");
                ApiError::new(ErrorCode::InvalidInput)
                    .with_details("query: search query must not be empty")
            }
            SearchError::QueryTooLong { max_chars } => {
                tracing::warn!(reason = "query_too_long", "YouTube search rejected");
                ApiError::new(ErrorCode::InvalidInput).with_details(format!(
                    "query: search query must be at most {max_chars} characters"
                ))
            }
            SearchError::InvalidLimit { min, max } => {
                tracing::warn!(reason = "invalid_limit", "YouTube search rejected");
                ApiError::new(ErrorCode::InvalidInput).with_details(format!(
                    "limit: search result limit must be between {min} and {max}"
                ))
            }
            SearchError::Process(process_error) => process_error.into(),
            SearchError::EngineFailed { code, exit_code } => {
                tracing::warn!(
                    message_key = code.message_key(),
                    exit_code = ?exit_code,
                    "search engine reported an error"
                );
                ApiError::new(code)
            }
            SearchError::Parse => {
                tracing::warn!(reason = "parse", "search output could not be parsed");
                ApiError::new(ErrorCode::EngineParseError)
            }
        }
    }
}

impl From<DownloadEngineError> for ApiError {
    fn from(error: DownloadEngineError) -> Self {
        match error {
            DownloadEngineError::InvalidVideoId(url_error) => url_error.into(),
            DownloadEngineError::FfmpegRequired => {
                tracing::warn!(reason = "ffmpeg_required", "video download requires FFmpeg");
                ApiError::new(ErrorCode::FfmpegNotInstalled)
            }
            DownloadEngineError::InvalidRequest(request_error) => {
                tracing::warn!(field = request_error.field(), "download request rejected");
                ApiError::new(ErrorCode::InvalidInput)
                    .with_details(format!("{}: {request_error}", request_error.field()))
            }
            DownloadEngineError::Process(process_error) => process_error.into(),
            DownloadEngineError::EngineFailed { code, exit_code } => {
                tracing::warn!(
                    message_key = code.message_key(),
                    exit_code = ?exit_code,
                    "download engine reported an error"
                );
                ApiError::new(code)
            }
            DownloadEngineError::MissingFinalPath => {
                tracing::warn!(
                    reason = "missing_final_path",
                    "download engine did not report a final path"
                );
                ApiError::new(ErrorCode::EngineParseError)
            }
            DownloadEngineError::PathOutsideRoot => {
                tracing::warn!(reason = "path_outside_root", "download final path rejected");
                ApiError::new(ErrorCode::PathOutsideRoot)
            }
            DownloadEngineError::FinalFileInvalid => {
                tracing::warn!(
                    reason = "final_file_invalid",
                    "download final file is missing or invalid"
                );
                ApiError::new(ErrorCode::EngineProcessFailed)
            }
        }
    }
}

impl From<DownloadManagerError> for ApiError {
    fn from(error: DownloadManagerError) -> Self {
        match error {
            DownloadManagerError::NotFound => {
                tracing::warn!(reason = "not_found", "download job not found");
                ApiError::new(ErrorCode::NotFound)
            }
            DownloadManagerError::InvalidVideoId(url_error) => url_error.into(),
            DownloadManagerError::InvalidRequest(request_error) => {
                tracing::warn!(field = request_error.field(), "download request rejected");
                ApiError::new(ErrorCode::InvalidInput)
                    .with_details(format!("{}: {request_error}", request_error.field()))
            }
            DownloadManagerError::InvalidPlaylistInput { field, reason } => {
                tracing::warn!(field, reason, "playlist job input rejected");
                ApiError::new(ErrorCode::InvalidInput).with_details(format!("{field}: {reason}"))
            }
            DownloadManagerError::InvalidState(DownloadStateError::InvalidTransition {
                from,
                action,
            }) => {
                tracing::warn!(
                    from = ?from,
                    action = action.as_str(),
                    "download state transition rejected"
                );
                ApiError::new(ErrorCode::InvalidStateTransition).with_details(format!(
                    "state: download action `{}` is not allowed from status `{from:?}`",
                    action.as_str()
                ))
            }
            DownloadManagerError::InvalidState(DownloadStateError::RetryLimitReached {
                max_retries,
            }) => {
                tracing::warn!(
                    reason = "retry_limit",
                    max_retries,
                    "download retry limit reached"
                );
                ApiError::new(ErrorCode::InvalidStateTransition)
                    .with_details(format!("retry: retry limit reached ({max_retries})"))
            }
            DownloadManagerError::ShuttingDown => {
                tracing::warn!(
                    reason = "shutting_down",
                    "download manager rejected work during shutdown"
                );
                ApiError::new(ErrorCode::Internal)
            }
            DownloadManagerError::Database(error) => error.into(),
            DownloadManagerError::Settings(error) => error.into(),
            DownloadManagerError::DuplicateDownload(reason) => duplicate_download_api_error(reason),
        }
    }
}

impl From<OutputPlannerError> for ApiError {
    fn from(error: OutputPlannerError) -> Self {
        let code = error.code();
        match error {
            OutputPlannerError::InvalidVideoId => {
                tracing::warn!(
                    reason = "invalid_video_id",
                    "output planner rejected video ID"
                );
                ApiError::new(code).with_details(
                    "url: YouTube video ID must be 11 characters using A-Z, a-z, 0-9, _ or -",
                )
            }
            OutputPlannerError::InvalidPlaylistId => {
                tracing::warn!(
                    reason = "invalid_playlist_id",
                    "output planner rejected playlist ID"
                );
                ApiError::new(code).with_details("playlist_id: YouTube playlist ID is invalid")
            }
            OutputPlannerError::InvalidPlaylistIndex => {
                tracing::warn!(
                    reason = "invalid_playlist_index",
                    "output planner rejected playlist index"
                );
                ApiError::new(code).with_details("index: playlist index must be at least 1")
            }
            OutputPlannerError::InvalidInput { field, reason } => {
                tracing::warn!(field, reason, "output planner rejected input");
                ApiError::new(code).with_details(format!("{field}: {reason}"))
            }
            OutputPlannerError::PathOutsideRoot => {
                tracing::warn!(
                    reason = "path_outside_root",
                    "output planner rejected a path outside the download root"
                );
                ApiError::new(code).with_details("path: generated path escapes the download root")
            }
            OutputPlannerError::TooManyConflicts => {
                tracing::warn!(
                    reason = "too_many_conflicts",
                    "output planner exhausted conflict alternates"
                );
                ApiError::new(code)
                    .with_details("file: too many conflicting files with the same name")
            }
            OutputPlannerError::DuplicateDownload(reason) => duplicate_download_api_error(reason),
            OutputPlannerError::Io { permission_denied } => {
                tracing::warn!(
                    reason = if permission_denied {
                        "permission_denied"
                    } else {
                        "io_error"
                    },
                    "output planner filesystem access failed"
                );
                ApiError::new(code)
            }
        }
    }
}

impl From<PlaylistDownloadError> for ApiError {
    fn from(error: PlaylistDownloadError) -> Self {
        match error {
            PlaylistDownloadError::InvalidUrl(url_error) => url_error.into(),
            PlaylistDownloadError::NotAPlaylist => {
                tracing::warn!(
                    reason = "not_a_playlist",
                    "playlist download rejected URL without a playlist"
                );
                ApiError::new(ErrorCode::InvalidUrl)
                    .with_details("url: URL does not reference a playlist")
            }
            PlaylistDownloadError::InvalidInput { field, reason } => {
                tracing::warn!(field, reason, "playlist download input rejected");
                ApiError::new(ErrorCode::InvalidInput).with_details(format!("{field}: {reason}"))
            }
            PlaylistDownloadError::Metadata(error) => error.into(),
            PlaylistDownloadError::Plan(error) => error.into(),
            PlaylistDownloadError::Download(error) => error.into(),
            PlaylistDownloadError::Database(error) => error.into(),
            PlaylistDownloadError::Settings(error) => error.into(),
            PlaylistDownloadError::Engine(error) => error.into(),
            PlaylistDownloadError::NotFound => {
                tracing::warn!(reason = "not_found", "playlist download group not found");
                ApiError::new(ErrorCode::NotFound)
            }
            PlaylistDownloadError::SummaryUnavailable => {
                tracing::error!(
                    reason = "summary_unavailable",
                    "playlist summary could not be aggregated after batch creation"
                );
                ApiError::new(ErrorCode::Internal)
            }
        }
    }
}

impl From<PlaylistPlanError> for ApiError {
    fn from(error: PlaylistPlanError) -> Self {
        match error {
            PlaylistPlanError::InvalidInput { field, reason } => {
                tracing::warn!(field, reason, "playlist planner rejected input");
                ApiError::new(ErrorCode::InvalidInput).with_details(format!("{field}: {reason}"))
            }
            PlaylistPlanError::PathOutsideRoot => {
                tracing::warn!(
                    reason = "path_outside_root",
                    "playlist planner rejected a path outside the download root"
                );
                ApiError::new(ErrorCode::PathOutsideRoot)
                    .with_details("path: generated path escapes the download root")
            }
            PlaylistPlanError::InvalidOutputTemplate => {
                tracing::error!(
                    reason = "invalid_output_template",
                    "playlist planner generated an invalid output template"
                );
                ApiError::new(ErrorCode::Internal)
            }
            PlaylistPlanError::OutputPlanner(planner_error) => planner_error.into(),
        }
    }
}

impl From<LibraryServiceError> for ApiError {
    fn from(error: LibraryServiceError) -> Self {
        match error {
            LibraryServiceError::NotFound => {
                tracing::warn!(reason = "not_found", "library item not found");
                ApiError::new(ErrorCode::NotFound)
            }
            LibraryServiceError::InvalidInput { field, reason } => {
                tracing::warn!(field, reason, "library input rejected");
                ApiError::new(ErrorCode::InvalidInput).with_details(format!("{field}: {reason}"))
            }
            LibraryServiceError::JobNotCompleted => {
                tracing::warn!(
                    reason = "job_not_completed",
                    "library indexing rejected job"
                );
                ApiError::new(ErrorCode::InvalidInput)
                    .with_details("job: download job is not completed")
            }
            LibraryServiceError::MissingFilePath => {
                tracing::warn!(
                    reason = "missing_file_path",
                    "library indexing rejected job"
                );
                ApiError::new(ErrorCode::InvalidInput)
                    .with_details("file_path: download job has no final file path")
            }
            LibraryServiceError::Database(error) => error.into(),
        }
    }
}

impl From<LibraryFilesError> for ApiError {
    fn from(error: LibraryFilesError) -> Self {
        match error {
            LibraryFilesError::NotFound => {
                tracing::warn!(reason = "not_found", "library file operation rejected");
                ApiError::new(ErrorCode::NotFound)
            }
            LibraryFilesError::InvalidInput { field, reason } => {
                tracing::warn!(field, reason, "library file input rejected");
                ApiError::new(ErrorCode::InvalidInput).with_details(format!("{field}: {reason}"))
            }
            LibraryFilesError::PathOutsideRoot => {
                tracing::warn!(reason = "path_outside_root", "library file path rejected");
                ApiError::new(ErrorCode::PathOutsideRoot)
            }
            LibraryFilesError::PermissionDenied => {
                tracing::warn!(
                    reason = "permission_denied",
                    "library file operation permission denied"
                );
                ApiError::new(ErrorCode::PermissionDenied)
            }
            LibraryFilesError::RevealFailed(reveal_error) => {
                let (reason, code) = match reveal_error {
                    RevealError::PermissionDenied => {
                        ("permission_denied", ErrorCode::PermissionDenied)
                    }
                    RevealError::NotFound => ("not_found", ErrorCode::NotFound),
                    RevealError::Unsupported => ("unsupported", ErrorCode::Internal),
                    RevealError::Failed => ("failed", ErrorCode::Internal),
                };
                tracing::warn!(reason, "library file reveal failed");
                ApiError::new(code)
            }
            LibraryFilesError::OpenFailed(open_error) => {
                let (reason, code) = match open_error {
                    OpenError::PermissionDenied => {
                        ("permission_denied", ErrorCode::PermissionDenied)
                    }
                    OpenError::NotFound => ("not_found", ErrorCode::NotFound),
                    OpenError::Unsupported => ("unsupported", ErrorCode::Internal),
                    OpenError::Failed => ("failed", ErrorCode::Internal),
                };
                tracing::warn!(reason, "library file system-player open failed");
                ApiError::new(code)
            }
            LibraryFilesError::FileIo => {
                tracing::warn!(reason = "file_io", "library file operation failed");
                ApiError::new(ErrorCode::Internal)
            }
            LibraryFilesError::Database(error) => error.into(),
        }
    }
}

impl From<ProcessError> for ApiError {
    fn from(error: ProcessError) -> Self {
        let code = classify_process_error(&error);
        match &error {
            ProcessError::NotInstalled => {
                tracing::warn!(
                    message_key = code.message_key(),
                    reason = "not_installed",
                    "external engine was not found"
                );
            }
            ProcessError::NotExecutable => {
                tracing::warn!(
                    message_key = code.message_key(),
                    reason = "not_executable",
                    "external engine is not executable"
                );
            }
            ProcessError::Timeout => {
                tracing::warn!(
                    message_key = code.message_key(),
                    reason = "timeout",
                    "external engine timed out"
                );
            }
            ProcessError::Canceled => {
                tracing::info!(
                    message_key = code.message_key(),
                    reason = "canceled",
                    "external engine operation canceled"
                );
            }
            ProcessError::OutputLimitExceeded { stream } => {
                tracing::warn!(
                    message_key = code.message_key(),
                    stream = ?stream,
                    "external engine output exceeded limit"
                );
            }
            ProcessError::Io { stage } => {
                tracing::warn!(
                    message_key = code.message_key(),
                    stage,
                    "external engine process I/O failed"
                );
            }
        }
        ApiError::new(code)
    }
}

impl From<YouTubeUrlError> for ApiError {
    fn from(error: YouTubeUrlError) -> Self {
        tracing::warn!(reason = error.reason(), "YouTube URL rejected");
        ApiError::new(ErrorCode::InvalidUrl).with_details(format!("url: {error}"))
    }
}

impl From<EngineError> for ApiError {
    fn from(error: EngineError) -> Self {
        let engine = error.engine().binary_name();
        match error {
            EngineError::InvalidCustomPath {
                engine: kind,
                reason,
            } => {
                tracing::warn!(
                    engine = engine,
                    reason = reason.key(),
                    "configured engine path is invalid"
                );
                ApiError::new(ErrorCode::SettingsInvalid).with_details(format!(
                    "{}: {}",
                    kind.settings_field(),
                    reason.message()
                ))
            }
            EngineError::NotInstalled { engine: kind } => {
                tracing::warn!(
                    engine = engine,
                    reason = "not_installed",
                    "external engine was not found"
                );
                ApiError::new(kind.not_installed_code())
            }
            EngineError::NotExecutable { .. } => {
                tracing::warn!(
                    engine = engine,
                    reason = "not_executable",
                    "external engine is not executable"
                );
                ApiError::new(ErrorCode::EngineNotExecutable)
            }
            EngineError::ProbeFailed {
                engine: kind,
                process,
                ..
            } => {
                let code = match &process {
                    ProcessError::NotInstalled => kind.not_installed_code(),
                    other => classify_process_error(other),
                };
                tracing::warn!(
                    engine = engine,
                    reason = "version_probe_failed",
                    message_key = code.message_key(),
                    "external engine version probe failed"
                );
                ApiError::new(code)
            }
            EngineError::ProbeExited { exit_code, .. } => {
                tracing::warn!(
                    engine = engine,
                    reason = "version_probe_exited",
                    exit_code = ?exit_code,
                    "external engine exited while reporting its version"
                );
                ApiError::new(ErrorCode::EngineProcessFailed)
            }
            EngineError::ProbeUnrecognized { .. } => {
                tracing::warn!(
                    engine = engine,
                    reason = "version_unrecognized",
                    "external engine reported an unrecognized version"
                );
                ApiError::new(ErrorCode::EngineParseError)
            }
        }
    }
}

impl From<YouTubeAuthError> for ApiError {
    fn from(error: YouTubeAuthError) -> Self {
        tracing::warn!(
            category = error.category(),
            "YouTube authentication state failed"
        );
        match error {
            YouTubeAuthError::Database(error) => error.into(),
        }
    }
}

impl From<SettingsError> for ApiError {
    fn from(error: SettingsError) -> Self {
        match error {
            SettingsError::InvalidSetting { field, reason } => {
                tracing::warn!(setting = field, reason, "settings validation failed");
                ApiError::new(ErrorCode::SettingsInvalid).with_details(format!("{field}: {reason}"))
            }
            SettingsError::Repository(error) => error.into(),
        }
    }
}

impl From<DatabaseError> for ApiError {
    fn from(error: DatabaseError) -> Self {
        if let DatabaseError::InvalidValue { field, reason } = &error {
            tracing::warn!(field, reason, "repository rejected input");
            return ApiError::new(ErrorCode::InvalidInput)
                .with_details(format!("{field}: {reason}"));
        }

        tracing::error!(
            error_kind = database_error_kind(&error),
            "database operation failed"
        );
        ApiError::new(ErrorCode::DatabaseError)
    }
}

impl From<PathError> for ApiError {
    fn from(error: PathError) -> Self {
        match error {
            PathError::Unavailable(directory) => {
                tracing::error!(directory, "platform directory unavailable");
                ApiError::new(ErrorCode::Internal)
                    .with_details(format!("platform directory unavailable: {directory}"))
            }
        }
    }
}

impl From<EventError> for ApiError {
    fn from(error: EventError) -> Self {
        match error {
            EventError::Emit { event } => {
                tracing::warn!(event, "event emission failed");
            }
        }
        ApiError::new(ErrorCode::Internal)
    }
}

impl From<AppInitError> for ApiError {
    fn from(error: AppInitError) -> Self {
        match error {
            AppInitError::Path(error) => error.into(),
            AppInitError::Database(error) => error.into(),
            AppInitError::Settings(error) => error.into(),
        }
    }
}

/// Stable, non-sensitive category used to log database failures.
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
    use serde_json::Value;

    use super::*;
    use crate::app::paths::PathError;

    #[test]
    fn invalid_settings_map_to_settings_invalid_with_safe_details() {
        let error: ApiError = SettingsError::InvalidSetting {
            field: "concurrency",
            reason: "must be between 1 and 3",
        }
        .into();
        assert_eq!(error.code, ErrorCode::SettingsInvalid);
        assert_eq!(error.message_key, "settings_invalid");
        assert_eq!(error.suggested_action_key, "action_fix_input");
        assert_eq!(
            error.details.as_deref(),
            Some("concurrency: must be between 1 and 3")
        );

        let value = serde_json::to_value(&error).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "code": "settingsInvalid",
                "messageKey": "settings_invalid",
                "suggestedActionKey": "action_fix_input",
                "details": "concurrency: must be between 1 and 3"
            })
        );
    }

    #[test]
    fn repository_validation_errors_map_to_invalid_input() {
        let error: ApiError = SettingsError::Repository(DatabaseError::InvalidValue {
            field: "preset",
            reason: "unknown preset",
        })
        .into();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(error.message_key, "invalid_input");
        assert_eq!(error.details.as_deref(), Some("preset: unknown preset"));
    }

    #[test]
    fn database_failures_hide_internal_messages_and_stored_values() {
        let error: ApiError = DatabaseError::InvalidStoredValue {
            column: "status",
            value: "raw-secret-value".into(),
        }
        .into();
        assert_eq!(error.code, ErrorCode::DatabaseError);
        assert_eq!(error.message_key, "database_error");
        assert_eq!(error.suggested_action_key, "action_retry");
        assert_eq!(error.details, None);
        let serialized = serde_json::to_string(&error).unwrap();
        assert!(!serialized.contains("raw-secret-value"));
        assert!(!serialized.contains("sqlite"));

        let path_sql_error: ApiError = DatabaseError::NumberOutOfRange {
            column: "duration_sec",
        }
        .into();
        assert_eq!(path_sql_error.code, ErrorCode::DatabaseError);
        assert_eq!(path_sql_error.details, None);
    }

    #[test]
    fn path_errors_map_to_internal_with_static_category_only() {
        let error: ApiError = PathError::Unavailable("app data").into();
        assert_eq!(error.code, ErrorCode::Internal);
        assert_eq!(error.message_key, "internal_error");
        assert_eq!(
            error.details.as_deref(),
            Some("platform directory unavailable: app data")
        );
    }

    #[test]
    fn event_errors_map_to_internal_without_details() {
        let error: ApiError = EventError::Emit {
            event: "download://progress",
        }
        .into();
        assert_eq!(error.code, ErrorCode::Internal);
        assert_eq!(error.details, None);
    }

    #[test]
    fn app_init_errors_delegate_to_inner_mappings() {
        let error: ApiError = AppInitError::Path(PathError::Unavailable("logs")).into();
        assert_eq!(error.code, ErrorCode::Internal);
        assert_eq!(
            error.details.as_deref(),
            Some("platform directory unavailable: logs")
        );

        let error: ApiError =
            AppInitError::Database(DatabaseError::NumberOutOfRange { column: "x" }).into();
        assert_eq!(error.code, ErrorCode::DatabaseError);

        let error: ApiError = AppInitError::Settings(SettingsError::InvalidSetting {
            field: "concurrency",
            reason: "must be between 1 and 3",
        })
        .into();
        assert_eq!(error.code, ErrorCode::SettingsInvalid);

        let value = serde_json::to_value(&error).unwrap();
        assert_eq!(value["code"], Value::String("settingsInvalid".into()));
    }

    #[test]
    fn youtube_url_errors_map_to_invalid_url_with_static_details() {
        let error: ApiError = YouTubeUrlError::UnsupportedHost.into();
        assert_eq!(error.code, ErrorCode::InvalidUrl);
        assert_eq!(error.message_key, "invalid_url");
        assert_eq!(error.suggested_action_key, "action_fix_input");
        assert_eq!(
            error.details.as_deref(),
            Some("url: URL host is not a supported YouTube domain")
        );

        let error: ApiError = YouTubeUrlError::InvalidPlaylistId.into();
        assert_eq!(error.code, ErrorCode::InvalidUrl);
        assert_eq!(
            error.details.as_deref(),
            Some(
                "url: YouTube playlist ID must be 10 to 64 characters using A-Z, a-z, 0-9, _ or -"
            )
        );
    }

    #[test]
    fn video_metadata_errors_map_to_safe_api_errors() {
        let error: ApiError =
            VideoMetadataError::InvalidUrl(YouTubeUrlError::UnsupportedHost).into();
        assert_eq!(error.code, ErrorCode::InvalidUrl);
        assert_eq!(
            error.details.as_deref(),
            Some("url: URL host is not a supported YouTube domain")
        );

        let error: ApiError = VideoMetadataError::NotAVideo.into();
        assert_eq!(error.code, ErrorCode::InvalidUrl);
        assert_eq!(
            error.details.as_deref(),
            Some("url: URL does not reference a video")
        );

        let engine_codes = [
            (ErrorCode::VideoUnavailable, ErrorCode::VideoUnavailable),
            (ErrorCode::VideoPrivate, ErrorCode::VideoPrivate),
            (ErrorCode::VideoDeleted, ErrorCode::VideoDeleted),
            (ErrorCode::GeoBlocked, ErrorCode::GeoBlocked),
            (ErrorCode::LiveUnsupported, ErrorCode::LiveUnsupported),
            (ErrorCode::Network, ErrorCode::Network),
            (
                ErrorCode::YoutubeSignInRequired,
                ErrorCode::YoutubeSignInRequired,
            ),
            (
                ErrorCode::EngineProcessFailed,
                ErrorCode::EngineProcessFailed,
            ),
        ];
        for (classified, expected) in engine_codes {
            let error: ApiError = VideoMetadataError::EngineFailed {
                code: classified,
                exit_code: Some(1),
            }
            .into();
            assert_eq!(error.code, expected);
            assert_eq!(error.details, None);
            assert_eq!(error.message_key, expected.message_key());
            assert_eq!(error.suggested_action_key, expected.suggested_action_key());
        }

        let process_codes = [
            (ProcessError::NotInstalled, ErrorCode::EngineNotInstalled),
            (ProcessError::NotExecutable, ErrorCode::EngineNotExecutable),
            (ProcessError::Timeout, ErrorCode::EngineTimeout),
            (ProcessError::Canceled, ErrorCode::Canceled),
            (
                ProcessError::Io { stage: "spawn" },
                ErrorCode::EngineIoError,
            ),
            (
                ProcessError::OutputLimitExceeded {
                    stream: crate::adapters::process_runner::ProcessStream::Stdout,
                },
                ErrorCode::EngineParseError,
            ),
        ];
        for (process_error, expected) in process_codes {
            let error: ApiError = VideoMetadataError::Process(process_error).into();
            assert_eq!(error.code, expected);
            assert_eq!(error.details, None);
        }

        for metadata_error in [
            VideoMetadataError::Parse,
            VideoMetadataError::VideoIdMismatch,
        ] {
            let error: ApiError = metadata_error.into();
            assert_eq!(error.code, ErrorCode::EngineParseError);
            assert_eq!(error.details, None);
        }
    }

    #[test]
    fn playlist_metadata_errors_map_to_safe_api_errors() {
        let error: ApiError =
            PlaylistMetadataError::InvalidUrl(YouTubeUrlError::UnsupportedHost).into();
        assert_eq!(error.code, ErrorCode::InvalidUrl);
        assert_eq!(
            error.details.as_deref(),
            Some("url: URL host is not a supported YouTube domain")
        );

        let error: ApiError = PlaylistMetadataError::NotAPlaylist.into();
        assert_eq!(error.code, ErrorCode::InvalidUrl);
        assert_eq!(
            error.details.as_deref(),
            Some("url: URL does not reference a playlist")
        );

        for (classified, expected) in [
            (
                ErrorCode::PlaylistUnavailable,
                ErrorCode::PlaylistUnavailable,
            ),
            (ErrorCode::PlaylistEmpty, ErrorCode::PlaylistEmpty),
            (
                ErrorCode::YoutubeSignInRequired,
                ErrorCode::YoutubeSignInRequired,
            ),
            (ErrorCode::Network, ErrorCode::Network),
            (
                ErrorCode::EngineProcessFailed,
                ErrorCode::EngineProcessFailed,
            ),
        ] {
            let error: ApiError = PlaylistMetadataError::EngineFailed {
                code: classified,
                exit_code: Some(1),
            }
            .into();
            assert_eq!(error.code, expected);
            assert_eq!(error.details, None);
            assert_eq!(error.message_key, expected.message_key());
            assert_eq!(error.suggested_action_key, expected.suggested_action_key());
        }

        for metadata_error in [
            PlaylistMetadataError::Parse,
            PlaylistMetadataError::PlaylistIdMismatch,
        ] {
            let error: ApiError = metadata_error.into();
            assert_eq!(error.code, ErrorCode::EngineParseError);
            assert_eq!(error.details, None);
        }

        let error: ApiError = PlaylistMetadataError::EmptyPlaylist.into();
        assert_eq!(error.code, ErrorCode::PlaylistEmpty);
        assert_eq!(error.message_key, "playlist_empty");
        assert_eq!(error.details, None);

        let error: ApiError = PlaylistMetadataError::Process(ProcessError::Timeout).into();
        assert_eq!(error.code, ErrorCode::EngineTimeout);
        assert_eq!(error.details, None);
    }

    #[test]
    fn search_input_errors_map_to_invalid_input_with_static_details() {
        let error: ApiError = SearchError::EmptyQuery.into();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(error.message_key, "invalid_input");
        assert_eq!(error.suggested_action_key, "action_fix_input");
        assert_eq!(
            error.details.as_deref(),
            Some("query: search query must not be empty")
        );

        let error: ApiError = SearchError::QueryTooLong { max_chars: 200 }.into();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some("query: search query must be at most 200 characters")
        );

        let error: ApiError = SearchError::InvalidLimit { min: 1, max: 20 }.into();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some("limit: search result limit must be between 1 and 20")
        );
    }

    #[test]
    fn search_engine_errors_map_to_safe_api_errors() {
        for (classified, expected) in [
            (ErrorCode::Network, ErrorCode::Network),
            (
                ErrorCode::YoutubeSignInRequired,
                ErrorCode::YoutubeSignInRequired,
            ),
            (ErrorCode::InvalidUrl, ErrorCode::InvalidUrl),
            (
                ErrorCode::EngineProcessFailed,
                ErrorCode::EngineProcessFailed,
            ),
        ] {
            let error: ApiError = SearchError::EngineFailed {
                code: classified,
                exit_code: Some(1),
            }
            .into();
            assert_eq!(error.code, expected);
            assert_eq!(error.details, None);
            assert_eq!(error.message_key, expected.message_key());
            assert_eq!(error.suggested_action_key, expected.suggested_action_key());
        }

        let error: ApiError = SearchError::Parse.into();
        assert_eq!(error.code, ErrorCode::EngineParseError);
        assert_eq!(error.details, None);

        for (process_error, expected) in [
            (ProcessError::Timeout, ErrorCode::EngineTimeout),
            (ProcessError::Canceled, ErrorCode::Canceled),
            (ProcessError::NotInstalled, ErrorCode::EngineNotInstalled),
        ] {
            let error: ApiError = SearchError::Process(process_error).into();
            assert_eq!(error.code, expected);
            assert_eq!(error.details, None);
        }
    }

    #[test]
    fn download_engine_errors_map_to_safe_api_errors_without_paths_or_stderr() {
        use crate::adapters::download_engine::{DownloadEngineError, DownloadRequestError};

        let error: ApiError =
            DownloadEngineError::InvalidVideoId(YouTubeUrlError::InvalidVideoId).into();
        assert_eq!(error.code, ErrorCode::InvalidUrl);
        assert_eq!(
            error.details.as_deref(),
            Some("url: YouTube video ID must be 11 characters using A-Z, a-z, 0-9, _ or -")
        );

        let error: ApiError = DownloadEngineError::FfmpegRequired.into();
        assert_eq!(error.code, ErrorCode::FfmpegNotInstalled);
        assert_eq!(error.details, None);

        let error: ApiError =
            DownloadEngineError::InvalidRequest(DownloadRequestError::DestDirNotAbsolute).into();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some("dest_dir: destination directory must be an absolute path")
        );

        let error: ApiError = DownloadEngineError::InvalidRequest(
            DownloadRequestError::OutputTemplateInvalidPlaceholder,
        )
        .into();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some(
                "output_template: output template contains an unsupported placeholder or stray percent sign"
            )
        );

        for (classified, expected) in [
            (ErrorCode::Network, ErrorCode::Network),
            (ErrorCode::VideoUnavailable, ErrorCode::VideoUnavailable),
            (
                ErrorCode::EngineProcessFailed,
                ErrorCode::EngineProcessFailed,
            ),
            (
                ErrorCode::YoutubeSignInRequired,
                ErrorCode::YoutubeSignInRequired,
            ),
            (ErrorCode::Canceled, ErrorCode::Canceled),
            (ErrorCode::DiskFull, ErrorCode::DiskFull),
            (ErrorCode::PermissionDenied, ErrorCode::PermissionDenied),
            (ErrorCode::FfmpegNotInstalled, ErrorCode::FfmpegNotInstalled),
        ] {
            let error: ApiError = DownloadEngineError::EngineFailed {
                code: classified,
                exit_code: Some(1),
            }
            .into();
            assert_eq!(error.code, expected);
            assert_eq!(error.details, None);
            assert_eq!(error.message_key, expected.message_key());
        }

        for (process_error, expected) in [
            (ProcessError::Timeout, ErrorCode::EngineTimeout),
            (ProcessError::Canceled, ErrorCode::Canceled),
            (ProcessError::NotInstalled, ErrorCode::EngineNotInstalled),
        ] {
            let error: ApiError = DownloadEngineError::Process(process_error).into();
            assert_eq!(error.code, expected);
            assert_eq!(error.details, None);
        }

        let error: ApiError = DownloadEngineError::MissingFinalPath.into();
        assert_eq!(error.code, ErrorCode::EngineParseError);
        assert_eq!(error.details, None);

        let error: ApiError = DownloadEngineError::PathOutsideRoot.into();
        assert_eq!(error.code, ErrorCode::PathOutsideRoot);
        assert_eq!(error.details, None);

        let error: ApiError = DownloadEngineError::FinalFileInvalid.into();
        assert_eq!(error.code, ErrorCode::EngineProcessFailed);
        assert_eq!(error.details, None);
    }

    #[test]
    fn download_manager_errors_map_to_safe_api_errors_without_paths() {
        use crate::adapters::download_engine::DownloadRequestError;
        use crate::domain::download_state::DownloadAction;

        let error: ApiError = DownloadManagerError::NotFound.into();
        assert_eq!(error.code, ErrorCode::NotFound);
        assert_eq!(error.details, None);

        let error: ApiError =
            DownloadManagerError::InvalidVideoId(YouTubeUrlError::InvalidVideoId).into();
        assert_eq!(error.code, ErrorCode::InvalidUrl);
        assert_eq!(error.message_key, "invalid_url");

        let error: ApiError =
            DownloadManagerError::InvalidRequest(DownloadRequestError::DestDirNotAbsolute).into();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some("dest_dir: destination directory must be an absolute path")
        );

        let error: ApiError = DownloadManagerError::InvalidPlaylistInput {
            field: "playlist_index",
            reason: "playlist index must be at least 1",
        }
        .into();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some("playlist_index: playlist index must be at least 1")
        );

        let error: ApiError =
            DownloadManagerError::InvalidState(DownloadStateError::InvalidTransition {
                from: fetchly_shared::DownloadStatus::Completed,
                action: DownloadAction::Pause,
            })
            .into();
        assert_eq!(error.code, ErrorCode::InvalidStateTransition);
        assert_eq!(error.message_key, "invalid_state_transition");
        assert_eq!(
            error.details.as_deref(),
            Some("state: download action `pause` is not allowed from status `Completed`")
        );

        let error: ApiError =
            DownloadManagerError::InvalidState(DownloadStateError::RetryLimitReached {
                max_retries: 3,
            })
            .into();
        assert_eq!(error.code, ErrorCode::InvalidStateTransition);
        assert_eq!(
            error.details.as_deref(),
            Some("retry: retry limit reached (3)")
        );

        let error: ApiError = DownloadManagerError::ShuttingDown.into();
        assert_eq!(error.code, ErrorCode::Internal);
        assert_eq!(error.details, None);

        let error: ApiError =
            DownloadManagerError::Database(DatabaseError::NumberOutOfRange { column: "x" }).into();
        assert_eq!(error.code, ErrorCode::DatabaseError);
        assert_eq!(error.details, None);

        let error: ApiError =
            DownloadManagerError::DuplicateDownload(DuplicateReason::ActiveDownload).into();
        assert_eq!(error.code, ErrorCode::DuplicateDownload);
        assert_eq!(error.message_key, "download_duplicate");
        assert_eq!(error.suggested_action_key, "action_open_downloads");
        assert_eq!(
            error.details.as_deref(),
            Some("video: already has an active download")
        );
    }

    #[test]
    fn output_planner_errors_map_to_safe_api_errors_without_paths() {
        let cases = [
            (
                OutputPlannerError::InvalidVideoId,
                ErrorCode::InvalidUrl,
                "url: YouTube video ID must be 11 characters using A-Z, a-z, 0-9, _ or -",
            ),
            (
                OutputPlannerError::InvalidPlaylistId,
                ErrorCode::InvalidInput,
                "playlist_id: YouTube playlist ID is invalid",
            ),
            (
                OutputPlannerError::InvalidPlaylistIndex,
                ErrorCode::InvalidInput,
                "index: playlist index must be at least 1",
            ),
            (
                OutputPlannerError::InvalidInput {
                    field: "path",
                    reason: "path component must not start with a dash",
                },
                ErrorCode::InvalidInput,
                "path: path component must not start with a dash",
            ),
            (
                OutputPlannerError::PathOutsideRoot,
                ErrorCode::PathOutsideRoot,
                "path: generated path escapes the download root",
            ),
            (
                OutputPlannerError::TooManyConflicts,
                ErrorCode::FileExists,
                "file: too many conflicting files with the same name",
            ),
            (
                OutputPlannerError::DuplicateDownload(DuplicateReason::LibraryItem),
                ErrorCode::DuplicateDownload,
                "video: already in library",
            ),
        ];
        for (planner_error, expected_code, expected_details) in cases {
            let error: ApiError = planner_error.into();
            assert_eq!(error.code, expected_code);
            assert_eq!(error.details.as_deref(), Some(expected_details));
        }

        let error: ApiError = OutputPlannerError::Io {
            permission_denied: true,
        }
        .into();
        assert_eq!(error.code, ErrorCode::PermissionDenied);
        assert_eq!(error.details, None);
        let error: ApiError = OutputPlannerError::Io {
            permission_denied: false,
        }
        .into();
        assert_eq!(error.code, ErrorCode::Internal);
        assert_eq!(error.details, None);
    }

    #[test]
    fn playlist_plan_errors_map_to_safe_api_errors_without_paths_or_titles() {
        let error: ApiError = PlaylistPlanError::InvalidInput {
            field: "entry",
            reason: "playlist entry indexes must be unique",
        }
        .into();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(error.message_key, "invalid_input");
        assert_eq!(
            error.details.as_deref(),
            Some("entry: playlist entry indexes must be unique")
        );

        let error: ApiError = PlaylistPlanError::PathOutsideRoot.into();
        assert_eq!(error.code, ErrorCode::PathOutsideRoot);
        assert_eq!(
            error.details.as_deref(),
            Some("path: generated path escapes the download root")
        );

        let error: ApiError = PlaylistPlanError::InvalidOutputTemplate.into();
        assert_eq!(error.code, ErrorCode::Internal);
        assert_eq!(error.details, None);

        let error: ApiError =
            PlaylistPlanError::OutputPlanner(OutputPlannerError::InvalidPlaylistId).into();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some("playlist_id: YouTube playlist ID is invalid")
        );
    }

    #[test]
    fn playlist_download_errors_map_to_safe_api_errors_without_paths_or_input() {
        let error: ApiError = PlaylistDownloadError::NotAPlaylist.into();
        assert_eq!(error.code, ErrorCode::InvalidUrl);
        assert_eq!(
            error.details.as_deref(),
            Some("url: URL does not reference a playlist")
        );

        let error: ApiError = PlaylistDownloadError::InvalidInput {
            field: "selection",
            reason: "select at least one playlist entry",
        }
        .into();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some("selection: select at least one playlist entry")
        );

        let error: ApiError =
            PlaylistDownloadError::Metadata(PlaylistMetadataError::EngineFailed {
                code: ErrorCode::PlaylistUnavailable,
                exit_code: Some(1),
            })
            .into();
        assert_eq!(error.code, ErrorCode::PlaylistUnavailable);
        assert_eq!(error.details, None);

        let error: ApiError = PlaylistDownloadError::Plan(PlaylistPlanError::InvalidInput {
            field: "entry",
            reason: "playlist entry indexes must be unique",
        })
        .into();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some("entry: playlist entry indexes must be unique")
        );

        let error: ApiError =
            PlaylistDownloadError::Download(DownloadManagerError::NotFound).into();
        assert_eq!(error.code, ErrorCode::NotFound);
        assert_eq!(error.details, None);

        let error: ApiError = PlaylistDownloadError::NotFound.into();
        assert_eq!(error.code, ErrorCode::NotFound);
        assert_eq!(error.details, None);

        let error: ApiError = PlaylistDownloadError::SummaryUnavailable.into();
        assert_eq!(error.code, ErrorCode::Internal);
        assert_eq!(error.details, None);
    }

    #[test]
    fn engine_manager_errors_map_to_safe_api_errors_without_paths() {
        use crate::services::{EngineError, EngineKind, InvalidPathReason};

        let error: ApiError = EngineError::InvalidCustomPath {
            engine: EngineKind::YtDlp,
            reason: InvalidPathReason::NotAbsolute,
        }
        .into();
        assert_eq!(error.code, ErrorCode::SettingsInvalid);
        assert_eq!(error.message_key, "settings_invalid");
        assert_eq!(
            error.details.as_deref(),
            Some("yt_dlp_path: must be an absolute path")
        );

        let error: ApiError = EngineError::NotInstalled {
            engine: EngineKind::YtDlp,
        }
        .into();
        assert_eq!(error.code, ErrorCode::EngineNotInstalled);
        assert_eq!(error.suggested_action_key, "action_open_settings");
        assert_eq!(error.details, None);

        let error: ApiError = EngineError::NotInstalled {
            engine: EngineKind::Ffmpeg,
        }
        .into();
        assert_eq!(error.code, ErrorCode::FfmpegNotInstalled);
        assert_eq!(error.details, None);

        let error: ApiError = EngineError::NotExecutable {
            engine: EngineKind::YtDlp,
            path: Some("/secret/custom/yt-dlp".into()),
        }
        .into();
        assert_eq!(error.code, ErrorCode::EngineNotExecutable);
        assert_eq!(error.details, None);
        assert!(
            !serde_json::to_string(&error)
                .unwrap()
                .contains("/secret/custom/yt-dlp")
        );

        let error: ApiError = EngineError::ProbeFailed {
            engine: EngineKind::Ffmpeg,
            path: "/secret/custom/ffmpeg".into(),
            process: ProcessError::NotInstalled,
        }
        .into();
        assert_eq!(error.code, ErrorCode::FfmpegNotInstalled);
        assert_eq!(error.details, None);

        for (process, expected) in [
            (ProcessError::NotExecutable, ErrorCode::EngineNotExecutable),
            (ProcessError::Timeout, ErrorCode::EngineTimeout),
            (ProcessError::Canceled, ErrorCode::Canceled),
            (
                ProcessError::Io { stage: "spawn" },
                ErrorCode::EngineIoError,
            ),
            (
                ProcessError::OutputLimitExceeded {
                    stream: crate::adapters::process_runner::ProcessStream::Stdout,
                },
                ErrorCode::EngineParseError,
            ),
        ] {
            let error: ApiError = EngineError::ProbeFailed {
                engine: EngineKind::YtDlp,
                path: "/secret/custom/yt-dlp".into(),
                process,
            }
            .into();
            assert_eq!(error.code, expected);
            assert_eq!(error.details, None);
        }

        let error: ApiError = EngineError::ProbeExited {
            engine: EngineKind::YtDlp,
            path: "/secret/custom/yt-dlp".into(),
            exit_code: Some(2),
        }
        .into();
        assert_eq!(error.code, ErrorCode::EngineProcessFailed);
        assert_eq!(error.details, None);

        let error: ApiError = EngineError::ProbeUnrecognized {
            engine: EngineKind::Ffmpeg,
            path: "/secret/custom/ffmpeg".into(),
        }
        .into();
        assert_eq!(error.code, ErrorCode::EngineParseError);
        assert_eq!(error.details, None);
        assert!(
            !serde_json::to_string(&error)
                .unwrap()
                .contains("/secret/custom/ffmpeg")
        );
    }

    #[test]
    fn library_service_errors_map_to_safe_api_errors_without_paths_or_input() {
        let error: ApiError = LibraryServiceError::NotFound.into();
        assert_eq!(error.code, ErrorCode::NotFound);
        assert_eq!(error.message_key, "not_found");
        assert_eq!(error.details, None);

        let error: ApiError = LibraryServiceError::InvalidInput {
            field: "query",
            reason: "search query must be at most 200 characters",
        }
        .into();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(error.message_key, "invalid_input");
        assert_eq!(
            error.details.as_deref(),
            Some("query: search query must be at most 200 characters")
        );

        let error: ApiError = LibraryServiceError::JobNotCompleted.into();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some("job: download job is not completed")
        );

        let error: ApiError = LibraryServiceError::MissingFilePath.into();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some("file_path: download job has no final file path")
        );

        let error: ApiError = LibraryServiceError::Database(DatabaseError::InvalidStoredValue {
            column: "status",
            value: "/secret/path/value".into(),
        })
        .into();
        assert_eq!(error.code, ErrorCode::DatabaseError);
        assert_eq!(error.details, None);
        let serialized = serde_json::to_string(&error).unwrap();
        assert!(!serialized.contains("/secret/path/value"));
        assert!(!serialized.contains("sqlite"));
    }

    #[test]
    fn library_files_errors_map_to_safe_api_errors_without_paths() {
        let error: ApiError = LibraryFilesError::NotFound.into();
        assert_eq!(error.code, ErrorCode::NotFound);
        assert_eq!(error.message_key, "not_found");
        assert_eq!(error.details, None);

        let error: ApiError = LibraryFilesError::InvalidInput {
            field: "item_id",
            reason: "invalid library item ID",
        }
        .into();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some("item_id: invalid library item ID")
        );

        let error: ApiError = LibraryFilesError::PathOutsideRoot.into();
        assert_eq!(error.code, ErrorCode::PathOutsideRoot);
        assert_eq!(error.message_key, "path_outside_root");
        assert_eq!(error.details, None);

        let error: ApiError = LibraryFilesError::PermissionDenied.into();
        assert_eq!(error.code, ErrorCode::PermissionDenied);
        assert_eq!(error.message_key, "permission_denied");
        assert_eq!(error.details, None);

        let error: ApiError = LibraryFilesError::FileIo.into();
        assert_eq!(error.code, ErrorCode::Internal);
        assert_eq!(error.details, None);

        for (reveal_error, expected_code) in [
            (RevealError::PermissionDenied, ErrorCode::PermissionDenied),
            (RevealError::NotFound, ErrorCode::NotFound),
            (RevealError::Unsupported, ErrorCode::Internal),
            (RevealError::Failed, ErrorCode::Internal),
        ] {
            let error: ApiError = LibraryFilesError::RevealFailed(reveal_error).into();
            assert_eq!(error.code, expected_code);
            assert_eq!(error.details, None);
            let serialized = serde_json::to_string(&error).unwrap();
            assert!(!serialized.contains("/secret"));
            assert!(!serialized.contains("sqlite"));
        }

        for (open_error, expected_code) in [
            (OpenError::PermissionDenied, ErrorCode::PermissionDenied),
            (OpenError::NotFound, ErrorCode::NotFound),
            (OpenError::Unsupported, ErrorCode::Internal),
            (OpenError::Failed, ErrorCode::Internal),
        ] {
            let error: ApiError = LibraryFilesError::OpenFailed(open_error).into();
            assert_eq!(error.code, expected_code);
            assert_eq!(error.details, None);
            let serialized = serde_json::to_string(&error).unwrap();
            assert!(!serialized.contains("/secret"));
            assert!(!serialized.contains("sqlite"));
        }

        let error: ApiError = LibraryFilesError::Database(DatabaseError::InvalidStoredValue {
            column: "status",
            value: "/secret/library/file.mp4".into(),
        })
        .into();
        assert_eq!(error.code, ErrorCode::DatabaseError);
        assert_eq!(error.details, None);
        let serialized = serde_json::to_string(&error).unwrap();
        assert!(!serialized.contains("/secret/library/file.mp4"));
        assert!(!serialized.contains("sqlite"));
    }
}
