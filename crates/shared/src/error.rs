//! Stable error codes and UI-safe error DTOs.
//!
//! `ErrorCode` values are part of the IPC/logging contract. Their message and
//! suggested-action keys are stable identifiers translated later (T-405/T-602).
//! Raw engine stderr must never be placed in `ApiError::details`.

use serde::{Deserialize, Serialize};

/// Stable error categories shared by the core, UI, and local logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    /// User-provided input (URL, query, preset, path, settings) is invalid.
    InvalidInput,
    /// The input is not a supported YouTube URL.
    InvalidUrl,
    /// A requested record/job/item does not exist.
    NotFound,
    /// The video is unavailable (removed, members-only, etc.); never bypassed.
    VideoUnavailable,
    /// The video is private; never bypassed.
    VideoPrivate,
    /// The video/channel was deleted.
    VideoDeleted,
    /// The video is geo-blocked; never bypassed.
    GeoBlocked,
    /// Live streams are not downloadable in v1.
    LiveUnsupported,
    /// The playlist contains no downloadable entries.
    PlaylistEmpty,
    /// The playlist is private, deleted, or cannot be read.
    PlaylistUnavailable,
    /// Network/DNS/HTTP failure contacting YouTube.
    Network,
    /// An engine operation exceeded its timeout.
    EngineTimeout,
    /// The operation was canceled by the user or app shutdown.
    Canceled,
    /// `yt-dlp` was not found.
    EngineNotInstalled,
    /// `FFmpeg` was not found (required for muxed video qualities).
    FfmpegNotInstalled,
    /// An engine binary exists but is not executable/valid.
    EngineNotExecutable,
    /// The engine exited unsuccessfully without a more specific classification.
    EngineProcessFailed,
    /// The engine returned output that could not be parsed.
    EngineParseError,
    /// An OS/process I/O failure occurred while running an engine.
    EngineIoError,
    /// YouTube requires sign-in or a bot check; prohibited to bypass.
    YoutubeSignInRequired,
    /// There is not enough disk space for the download.
    DiskFull,
    /// The filesystem denied read/write/delete access.
    PermissionDenied,
    /// A destination file already exists and must not be overwritten.
    FileExists,
    /// A path escaped the allowed download root or failed safety validation.
    PathOutsideRoot,
    /// The video is already downloading or completed in the library.
    DuplicateDownload,
    /// The requested action is not allowed in the job's current state.
    InvalidStateTransition,
    /// SQLite/database operation failed.
    DatabaseError,
    /// Settings values failed validation.
    SettingsInvalid,
    /// Unexpected internal failure without a more specific code.
    Internal,
}

/// Stable UI/metadata description for one [`ErrorCode`] (T-405).
///
/// The message and suggested-action keys are the stable identifiers translated
/// by the initial EN/AR catalog (T-405) and finalized in T-602. `retryable`
/// describes whether retrying the same operation may reasonably succeed
/// without first changing input, settings, or the selected media.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ErrorMetadata {
    /// Stable snake_case message key for localization.
    pub message_key: &'static str,
    /// Stable snake_case suggested-action key for localization.
    pub suggested_action_key: &'static str,
    /// Whether retrying the same operation may be useful.
    pub retryable: bool,
}

impl ErrorCode {
    /// Every error code in the stable shared contract (wire values are never
    /// removed or reordered).
    pub const ALL: [Self; 29] = [
        Self::InvalidInput,
        Self::InvalidUrl,
        Self::NotFound,
        Self::VideoUnavailable,
        Self::VideoPrivate,
        Self::VideoDeleted,
        Self::GeoBlocked,
        Self::LiveUnsupported,
        Self::PlaylistEmpty,
        Self::PlaylistUnavailable,
        Self::Network,
        Self::EngineTimeout,
        Self::Canceled,
        Self::EngineNotInstalled,
        Self::FfmpegNotInstalled,
        Self::EngineNotExecutable,
        Self::EngineProcessFailed,
        Self::EngineParseError,
        Self::EngineIoError,
        Self::YoutubeSignInRequired,
        Self::DiskFull,
        Self::PermissionDenied,
        Self::FileExists,
        Self::PathOutsideRoot,
        Self::DuplicateDownload,
        Self::InvalidStateTransition,
        Self::DatabaseError,
        Self::SettingsInvalid,
        Self::Internal,
    ];

    /// Stable snake_case message key for localization (T-405/T-602).
    pub const fn message_key(self) -> &'static str {
        match self {
            Self::InvalidInput => "invalid_input",
            Self::InvalidUrl => "invalid_url",
            Self::NotFound => "not_found",
            Self::VideoUnavailable => "video_unavailable",
            Self::VideoPrivate => "video_private",
            Self::VideoDeleted => "video_deleted",
            Self::GeoBlocked => "video_geo_blocked",
            Self::LiveUnsupported => "live_unsupported",
            Self::PlaylistEmpty => "playlist_empty",
            Self::PlaylistUnavailable => "playlist_unavailable",
            Self::Network => "network_error",
            Self::EngineTimeout => "engine_timeout",
            Self::Canceled => "canceled",
            Self::EngineNotInstalled => "engine_not_installed",
            Self::FfmpegNotInstalled => "ffmpeg_not_installed",
            Self::EngineNotExecutable => "engine_not_executable",
            Self::EngineProcessFailed => "engine_process_failed",
            Self::EngineParseError => "engine_parse_error",
            Self::EngineIoError => "engine_io_error",
            Self::YoutubeSignInRequired => "youtube_sign_in_required",
            Self::DiskFull => "disk_full",
            Self::PermissionDenied => "permission_denied",
            Self::FileExists => "file_exists",
            Self::PathOutsideRoot => "path_outside_root",
            Self::DuplicateDownload => "download_duplicate",
            Self::InvalidStateTransition => "invalid_state_transition",
            Self::DatabaseError => "database_error",
            Self::SettingsInvalid => "settings_invalid",
            Self::Internal => "internal_error",
        }
    }

    /// Stable snake_case key describing the suggested next action for users.
    pub const fn suggested_action_key(self) -> &'static str {
        match self {
            Self::InvalidInput
            | Self::InvalidUrl
            | Self::PathOutsideRoot
            | Self::SettingsInvalid => "action_fix_input",
            Self::NotFound => "action_refresh",
            Self::VideoUnavailable
            | Self::VideoPrivate
            | Self::VideoDeleted
            | Self::GeoBlocked
            | Self::PlaylistEmpty
            | Self::PlaylistUnavailable => "action_try_another_video",
            Self::LiveUnsupported => "action_wait_for_completion",
            Self::Network => "action_check_connection",
            Self::EngineTimeout | Self::EngineProcessFailed | Self::EngineIoError => "action_retry",
            Self::Canceled => "action_retry",
            Self::EngineNotInstalled | Self::FfmpegNotInstalled | Self::EngineNotExecutable => {
                "action_open_settings"
            }
            Self::EngineParseError | Self::DatabaseError | Self::Internal => "action_retry",
            Self::YoutubeSignInRequired => "action_try_later",
            Self::DiskFull => "action_free_space",
            Self::PermissionDenied => "action_check_permissions",
            Self::FileExists => "action_change_destination",
            Self::DuplicateDownload => "action_open_downloads",
            Self::InvalidStateTransition => "action_refresh",
        }
    }

    /// Whether retrying the same operation may reasonably succeed without
    /// first changing input, settings, or the selected media (T-405).
    ///
    /// This is user-facing metadata only; it does not permit unlimited
    /// automatic retries (the T-303/T-306 bounded retry policy stays
    /// authoritative).
    pub const fn is_retryable(self) -> bool {
        match self {
            Self::Network
            | Self::EngineTimeout
            | Self::Canceled
            | Self::EngineProcessFailed
            | Self::EngineParseError
            | Self::EngineIoError
            | Self::DatabaseError
            | Self::Internal => true,
            Self::InvalidInput
            | Self::InvalidUrl
            | Self::NotFound
            | Self::VideoUnavailable
            | Self::VideoPrivate
            | Self::VideoDeleted
            | Self::GeoBlocked
            | Self::LiveUnsupported
            | Self::PlaylistEmpty
            | Self::PlaylistUnavailable
            | Self::EngineNotInstalled
            | Self::FfmpegNotInstalled
            | Self::EngineNotExecutable
            | Self::YoutubeSignInRequired
            | Self::DiskFull
            | Self::PermissionDenied
            | Self::FileExists
            | Self::PathOutsideRoot
            | Self::DuplicateDownload
            | Self::InvalidStateTransition
            | Self::SettingsInvalid => false,
        }
    }

    /// Complete stable metadata for this code (keys + retryability).
    pub const fn metadata(self) -> ErrorMetadata {
        ErrorMetadata {
            message_key: self.message_key(),
            suggested_action_key: self.suggested_action_key(),
            retryable: self.is_retryable(),
        }
    }
}

/// Serializable error DTO returned to the UI.
///
/// Contains a stable `code`, a translatable `messageKey`, a
/// `suggestedActionKey`, and optional safe `details` that never include raw
/// engine stderr or secrets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiError {
    /// Stable machine-readable error category.
    pub code: ErrorCode,
    /// Stable localization key for the user-facing message.
    pub message_key: String,
    /// Stable localization key for the suggested next action.
    pub suggested_action_key: String,
    /// Optional UI-safe contextual details; never raw stderr or secrets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
}

impl ApiError {
    /// Builds an `ApiError` with message/action keys derived from `code`.
    pub fn new(code: ErrorCode) -> Self {
        Self {
            code,
            message_key: code.message_key().to_owned(),
            suggested_action_key: code.suggested_action_key().to_owned(),
            details: None,
        }
    }

    /// Attaches safe, non-raw contextual details.
    pub fn with_details(mut self, details: impl Into<String>) -> Self {
        self.details = Some(details.into());
        self
    }
}

impl From<ErrorCode> for ApiError {
    fn from(code: ErrorCode) -> Self {
        Self::new(code)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const ALL_CODES: [ErrorCode; 29] = ErrorCode::ALL;

    #[test]
    fn all_error_codes_have_stable_non_empty_keys_and_metadata() {
        let mut message_keys = std::collections::BTreeSet::new();
        let mut action_keys = std::collections::BTreeSet::new();
        for code in ALL_CODES {
            let metadata = code.metadata();
            assert_eq!(metadata.message_key, code.message_key());
            assert_eq!(metadata.suggested_action_key, code.suggested_action_key());
            assert_eq!(metadata.retryable, code.is_retryable());
            action_keys.insert(metadata.suggested_action_key);
            let message_key = code.message_key();
            let action_key = code.suggested_action_key();
            assert!(!message_key.is_empty());
            assert!(!action_key.is_empty());
            assert!(
                message_key
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b == b'_'),
                "message key {message_key} must be snake_case"
            );
            assert!(
                action_key
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b == b'_'),
                "action key {action_key} must be snake_case"
            );
            assert!(
                message_keys.insert(message_key),
                "duplicate message key {message_key}"
            );
        }
        assert_eq!(ALL_CODES.len(), 29);
        assert_eq!(message_keys.len(), 29);
        assert_eq!(action_keys.len(), 12);
    }

    #[test]
    fn retryable_metadata_matches_suggested_actions_and_restrictions() {
        for code in ErrorCode::ALL {
            let retryable = code.is_retryable();
            match code.suggested_action_key() {
                "action_retry" | "action_check_connection" => {
                    assert!(retryable, "{code:?} should be retryable");
                }
                "action_fix_input"
                | "action_refresh"
                | "action_try_another_video"
                | "action_wait_for_completion"
                | "action_open_settings"
                | "action_try_later"
                | "action_free_space"
                | "action_check_permissions"
                | "action_change_destination"
                | "action_open_downloads" => {
                    assert!(!retryable, "{code:?} should not be retryable");
                }
                other => panic!("unexpected suggested action key {other} for {code:?}"),
            }
        }
        let retryable_codes: Vec<ErrorCode> = ALL_CODES
            .into_iter()
            .filter(|code| code.is_retryable())
            .collect();
        assert_eq!(
            retryable_codes,
            vec![
                ErrorCode::Network,
                ErrorCode::EngineTimeout,
                ErrorCode::Canceled,
                ErrorCode::EngineProcessFailed,
                ErrorCode::EngineParseError,
                ErrorCode::EngineIoError,
                ErrorCode::DatabaseError,
                ErrorCode::Internal,
            ]
        );
    }

    #[test]
    fn error_codes_serialize_camel_case_examples() {
        let cases = [
            (ErrorCode::InvalidUrl, "invalidUrl"),
            (ErrorCode::LiveUnsupported, "liveUnsupported"),
            (ErrorCode::EngineNotInstalled, "engineNotInstalled"),
            (ErrorCode::YoutubeSignInRequired, "youtubeSignInRequired"),
            (ErrorCode::InvalidStateTransition, "invalidStateTransition"),
        ];
        for (code, wire) in cases {
            assert_eq!(
                serde_json::to_value(code).unwrap(),
                Value::String(wire.into())
            );
            let parsed: ErrorCode = serde_json::from_value(Value::String(wire.into())).unwrap();
            assert_eq!(parsed, code);
        }
    }

    #[test]
    fn api_error_wire_shape_is_ui_safe_and_omits_missing_details() {
        let error = ApiError::new(ErrorCode::VideoPrivate);
        let value = serde_json::to_value(&error).unwrap();
        assert_eq!(
            value,
            json!({
                "code": "videoPrivate",
                "messageKey": "video_private",
                "suggestedActionKey": "action_try_another_video"
            })
        );
        assert_eq!(serde_json::from_value::<ApiError>(value).unwrap(), error);

        let with_details =
            ApiError::from(ErrorCode::InvalidInput).with_details("preset must be valid");
        let value = serde_json::to_value(&with_details).unwrap();
        assert_eq!(value["details"], "preset must be valid");
        assert_eq!(
            serde_json::from_value::<ApiError>(value).unwrap(),
            with_details
        );
    }

    #[test]
    fn api_error_tolerates_missing_details_and_extra_fields() {
        let parsed: ApiError = serde_json::from_value(json!({
            "code": "network",
            "messageKey": "network_error",
            "suggestedActionKey": "action_check_connection",
            "extraField": "ignored"
        }))
        .unwrap();
        assert_eq!(parsed.code, ErrorCode::Network);
        assert_eq!(parsed.details, None);
        assert_eq!(parsed.message_key, "network_error");
    }
}
