//! Basic system IPC commands (T-105): app metadata, settings access, and the
//! placeholder engine status shape (completed by T-301).
//!
//! Command handlers stay thin: they delegate to the testable helpers below,
//! which call services and map errors into UI-safe [`ApiError`] values. The
//! UI sends `settings_update` as `{ "patch": { ...camelCase fields... } }`.

use fetchly_shared::{ApiError, AppInfo, AppSettings, EngineStatus, SettingsPatch};
use tauri::State;

use crate::app::state::AppState;

/// Tauri command name: application metadata (`app_info`).
pub const COMMAND_APP_INFO: &str = "app_info";
/// Tauri command name: read effective settings (`settings_get`).
pub const COMMAND_SETTINGS_GET: &str = "settings_get";
/// Tauri command name: apply a partial settings update (`settings_update`).
pub const COMMAND_SETTINGS_UPDATE: &str = "settings_update";
/// Tauri command name: placeholder engine status (`engine_status`).
pub const COMMAND_ENGINE_STATUS: &str = "engine_status";

/// Returns the managed app metadata.
pub fn current_app_info(state: &AppState) -> AppInfo {
    state.app_info().clone()
}

/// Loads effective settings through the settings service.
pub async fn read_settings(state: &AppState) -> Result<AppSettings, ApiError> {
    state.settings().load().await.map_err(ApiError::from)
}

/// Applies a partial settings update through the settings service.
///
/// Validation happens inside the service before any database write; errors
/// are mapped to `settingsInvalid` with safe static details.
pub async fn apply_settings_patch(
    state: &AppState,
    patch: &SettingsPatch,
) -> Result<AppSettings, ApiError> {
    state.settings().update(patch).await.map_err(ApiError::from)
}

/// Placeholder engine status until T-301 adds real discovery/probing.
///
/// Both engines report `missing` with no version/path/warning fields.
pub fn placeholder_engine_status() -> EngineStatus {
    EngineStatus::default()
}

/// Returns application name, version, and identifier.
#[tauri::command]
pub fn app_info(state: State<'_, AppState>) -> AppInfo {
    current_app_info(state.inner())
}

/// Reads effective application settings.
#[tauri::command]
pub async fn settings_get(state: State<'_, AppState>) -> Result<AppSettings, ApiError> {
    read_settings(state.inner()).await
}

/// Validates, merges, and persists a partial settings update, returning the
/// resulting settings.
#[tauri::command]
pub async fn settings_update(
    state: State<'_, AppState>,
    patch: SettingsPatch,
) -> Result<AppSettings, ApiError> {
    apply_settings_patch(state.inner(), &patch).await
}

/// Returns the placeholder engine status shape (T-301 replaces this).
#[tauri::command]
pub fn engine_status() -> EngineStatus {
    placeholder_engine_status()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use fetchly_shared::{EngineState, ErrorCode, FormatPreset, Language, Theme};

    use super::*;
    use crate::app::events::NoopEventEmitter;
    use crate::app::paths::AppPaths;
    use crate::app::state::AppState;

    async fn test_state() -> AppState {
        AppState::in_memory_for_tests(Arc::new(NoopEventEmitter))
            .await
            .unwrap()
    }

    fn absolute_temp_path(name: &str) -> String {
        std::env::temp_dir()
            .join(name)
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn command_names_match_the_ui_ipc_contract() {
        assert_eq!(COMMAND_APP_INFO, "app_info");
        assert_eq!(COMMAND_SETTINGS_GET, "settings_get");
        assert_eq!(COMMAND_SETTINGS_UPDATE, "settings_update");
        assert_eq!(COMMAND_ENGINE_STATUS, "engine_status");
    }

    #[tokio::test]
    async fn app_info_returns_state_metadata() {
        let state = test_state().await;
        let info = current_app_info(&state);
        assert_eq!(info.name, "Fetchly");
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(info.identifier, "com.samirammar.fetchly");
        assert_eq!(info, *state.app_info());
    }

    #[tokio::test]
    async fn settings_get_returns_defaults_and_settings_update_persists() {
        let state = test_state().await;
        assert_eq!(read_settings(&state).await.unwrap(), AppSettings::default());

        let download_dir = absolute_temp_path("fetchly-t105-ipc-downloads");
        let patch = SettingsPatch {
            download_dir: Some(Some(download_dir.clone())),
            default_quality: Some(FormatPreset::P720),
            concurrency: Some(3),
            language: Some(Language::En),
            theme: Some(Theme::Dark),
            notifications_enabled: Some(false),
            yt_dlp_path: Some(Some(absolute_temp_path("fetchly-t105-yt-dlp"))),
            ffmpeg_path: Some(Some(absolute_temp_path("fetchly-t105-ffmpeg"))),
        };
        let updated = apply_settings_patch(&state, &patch).await.unwrap();
        assert_eq!(updated.download_dir.as_deref(), Some(download_dir.as_str()));
        assert_eq!(updated.default_quality, FormatPreset::P720);
        assert_eq!(updated.concurrency, 3);
        assert_eq!(updated.language, Language::En);
        assert_eq!(updated.theme, Theme::Dark);
        assert!(!updated.notifications_enabled);
        assert_eq!(read_settings(&state).await.unwrap(), updated);

        // Explicit null resets only the nullable paths via JSON-shaped patch.
        let patch: SettingsPatch = serde_json::from_value(serde_json::json!({
            "downloadDir": null,
            "theme": "light"
        }))
        .unwrap();
        let updated = apply_settings_patch(&state, &patch).await.unwrap();
        assert_eq!(updated.download_dir, None);
        assert_eq!(updated.theme, Theme::Light);
        assert_eq!(updated.language, Language::En);
        assert_eq!(read_settings(&state).await.unwrap(), updated);
    }

    #[tokio::test]
    async fn invalid_settings_patch_returns_api_error_and_saves_nothing() {
        let state = test_state().await;
        let baseline = apply_settings_patch(
            &state,
            &SettingsPatch {
                theme: Some(Theme::Dark),
                concurrency: Some(2),
                ..SettingsPatch::default()
            },
        )
        .await
        .unwrap();

        // Out-of-range concurrency is rejected along with any valid companion.
        let error = apply_settings_patch(
            &state,
            &SettingsPatch {
                concurrency: Some(4),
                theme: Some(Theme::Light),
                ..SettingsPatch::default()
            },
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::SettingsInvalid);
        assert_eq!(error.message_key, "settings_invalid");
        assert_eq!(error.suggested_action_key, "action_fix_input");
        assert_eq!(
            error.details.as_deref(),
            Some("concurrency: must be between 1 and 3")
        );

        let error = apply_settings_patch(
            &state,
            &SettingsPatch {
                download_dir: Some(Some("relative/path".into())),
                ..SettingsPatch::default()
            },
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::SettingsInvalid);
        let details = error.details.expect("safe validation details");
        assert!(details.starts_with("download_dir: "));
        assert!(details.contains("absolute path"));
        assert!(!details.contains("relative/path"));

        assert_eq!(read_settings(&state).await.unwrap(), baseline);
    }

    #[test]
    fn engine_status_placeholder_matches_the_shared_shape() {
        let status = placeholder_engine_status();
        assert_eq!(status.yt_dlp.state, EngineState::Missing);
        assert_eq!(status.ffmpeg.state, EngineState::Missing);
        assert_eq!(status.yt_dlp.version, None);
        assert_eq!(status.yt_dlp.path, None);
        assert_eq!(status.ffmpeg.warning, None);
        assert_eq!(
            serde_json::to_value(engine_status()).unwrap(),
            serde_json::json!({
                "ytDlp": {"state": "missing"},
                "ffmpeg": {"state": "missing"}
            })
        );
    }

    #[test]
    fn app_state_exposes_paths_for_later_services() {
        let paths = AppPaths::from_base_dirs("/tmp/fetchly-a", "/tmp/fetchly-l", "/tmp/fetchly-d");
        assert_eq!(paths.app_data_dir().to_string_lossy(), "/tmp/fetchly-a");
        assert_eq!(paths.logs_dir().to_string_lossy(), "/tmp/fetchly-l");
        assert_eq!(
            paths.default_download_dir().to_string_lossy(),
            "/tmp/fetchly-d/Fetchly"
        );
    }
}
