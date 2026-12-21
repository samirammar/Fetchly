//! Conversion from internal core errors to UI-safe [`ApiError`] values
//! (T-105).
//!
//! Every conversion logs a sanitized diagnostic through `tracing` and returns
//! only a stable code, message key, suggested action key, and safe static
//! details. Raw SQLite messages, stored values, filesystem paths, and engine
//! output never reach the UI or logs through this module.

use fetchly_shared::{ApiError, ErrorCode};

use crate::app::events::EventError;
use crate::app::paths::PathError;
use crate::app::state::AppInitError;
use crate::database::DatabaseError;
use crate::domain::youtube_url::YouTubeUrlError;
use crate::services::SettingsError;

impl From<YouTubeUrlError> for ApiError {
    fn from(error: YouTubeUrlError) -> Self {
        tracing::warn!(reason = error.reason(), "YouTube URL rejected");
        ApiError::new(ErrorCode::InvalidUrl).with_details(format!("url: {error}"))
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
}
