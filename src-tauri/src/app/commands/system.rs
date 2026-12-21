//! Basic system IPC commands (T-105, engine status T-301): app metadata,
//! settings access, and external engine discovery/version status.
//!
//! Command handlers stay thin: they delegate to the testable helpers below,
//! which call services and map errors into UI-safe [`ApiError`] values. The
//! UI sends `settings_update` as `{ "patch": { ...camelCase fields... } }`.

use fetchly_shared::{ApiError, AppInfo, AppSettings, EngineStatus, SettingsPatch};
use tauri::State;

use crate::app::state::AppState;
use crate::services::{NotificationDecision, NotificationEvent};

/// Tauri command name: application metadata (`app_info`).
pub const COMMAND_APP_INFO: &str = "app_info";
/// Tauri command name: read effective settings (`settings_get`).
pub const COMMAND_SETTINGS_GET: &str = "settings_get";
/// Tauri command name: apply a partial settings update (`settings_update`).
pub const COMMAND_SETTINGS_UPDATE: &str = "settings_update";
/// Tauri command name: cached engine status (`engine_status`).
pub const COMMAND_ENGINE_STATUS: &str = "engine_status";
/// Tauri command name: force re-discovery/re-probe of engines (`engine_refresh`).
pub const COMMAND_ENGINE_REFRESH: &str = "engine_refresh";
/// Tauri command name: decide in-app toast / OS notification for one safe
/// download lifecycle event (`notification_decide`).
pub const COMMAND_NOTIFICATION_DECIDE: &str = "notification_decide";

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

/// Reads effective settings and returns cached engine discovery status.
///
/// Probing runs lazily on the first call (or after the configured custom paths
/// change) through the engine manager; subsequent calls use the cache.
pub async fn read_engine_status(state: &AppState) -> Result<EngineStatus, ApiError> {
    let settings = state.settings().load().await.map_err(ApiError::from)?;
    Ok(state.engines().status(&settings).await)
}

/// Reads effective settings and forces a fresh discovery/version probe of
/// both engines, updating the cache.
pub async fn refresh_engine_status(state: &AppState) -> Result<EngineStatus, ApiError> {
    let settings = state.settings().load().await.map_err(ApiError::from)?;
    Ok(state.engines().refresh(&settings).await)
}

/// Reads the authoritative notifications toggle, processes one safe download
/// lifecycle event through the pure notification service, and returns the
/// resulting toast/system decisions.
///
/// Only sanitized identifiers, counts, statuses, and bounded titles are ever
/// logged; raw titles, paths, and engine output are never logged.
pub async fn decide_notification(
    state: &AppState,
    event: NotificationEvent,
) -> Result<NotificationDecision, ApiError> {
    let event_kind = event.kind();
    let settings = state.settings().load().await.map_err(ApiError::from)?;
    let decision = state
        .notifications()
        .process(settings.notifications_enabled, event);
    if !decision.toasts.is_empty() || decision.system.is_some() {
        tracing::debug!(
            event_kind,
            toast_count = decision.toasts.len(),
            system_kind = decision.system.as_ref().map(|system| system.kind.as_str()),
            "notification decision produced"
        );
    }
    Ok(decision)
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

/// Returns cached discovery/version status for `yt-dlp` and `FFmpeg`, probing
/// lazily on the first call or when custom settings paths changed.
#[tauri::command]
pub async fn engine_status(state: State<'_, AppState>) -> Result<EngineStatus, ApiError> {
    read_engine_status(state.inner()).await
}

/// Forces a fresh discovery/version probe for both engines and returns the
/// updated status.
#[tauri::command]
pub async fn engine_refresh(state: State<'_, AppState>) -> Result<EngineStatus, ApiError> {
    refresh_engine_status(state.inner()).await
}

/// Processes one safe download lifecycle event into toast/system notification
/// decisions, respecting the persisted notifications setting.
#[tauri::command]
pub async fn notification_decide(
    state: State<'_, AppState>,
    event: NotificationEvent,
) -> Result<NotificationDecision, ApiError> {
    decide_notification(state.inner(), event).await
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::path::{Path, PathBuf};
    use std::pin::Pin;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

    use fetchly_shared::{EngineState, ErrorCode, FormatPreset, Language, Theme};

    use super::*;
    use crate::adapters::process_runner::{
        ProcessError, ProcessOutput, ProcessRequest, ProcessRunner, ProcessStatus,
    };
    use crate::app::events::NoopEventEmitter;
    use crate::app::paths::AppPaths;
    use crate::app::state::AppState;
    use crate::services::EngineManager;

    async fn test_state() -> AppState {
        AppState::in_memory_for_tests(Arc::new(NoopEventEmitter))
            .await
            .unwrap()
    }

    struct TestDir {
        path: PathBuf,
    }

    impl TestDir {
        fn new(label: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let unique = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "fetchly-t301-ipc-{label}-{}-{unique}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("create temporary test directory");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }

        fn write_executable(&self, name: &str) -> PathBuf {
            let path = self.path.join(name);
            std::fs::write(&path, b"#!/bin/sh\necho test\n").expect("write test binary");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mut permissions = std::fs::metadata(&path)
                    .expect("test binary metadata")
                    .permissions();
                permissions.set_mode(0o755);
                std::fs::set_permissions(&path, permissions).expect("chmod test binary");
            }
            path
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    #[derive(Default)]
    struct VersionRunner {
        calls: AtomicUsize,
    }

    impl VersionRunner {
        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    impl ProcessRunner for VersionRunner {
        fn run(
            &self,
            request: ProcessRequest,
        ) -> Pin<Box<dyn Future<Output = Result<ProcessOutput, ProcessError>> + Send + '_>>
        {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let ffmpeg = request
                .args
                .iter()
                .any(|arg| arg.to_str() == Some("-version"));
            let stdout = if ffmpeg {
                b"ffmpeg version 6.1.1-3ubuntu5 Copyright\n".as_slice()
            } else {
                b"2026.12.21\n".as_slice()
            };
            let output = ProcessOutput {
                status: ProcessStatus {
                    success: true,
                    code: Some(0),
                },
                stdout: stdout.to_vec(),
                stderr: Vec::new(),
                stderr_truncated: false,
            };
            Box::pin(async move { Ok(output) })
        }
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
        assert_eq!(COMMAND_ENGINE_REFRESH, "engine_refresh");
        assert_eq!(COMMAND_NOTIFICATION_DECIDE, "notification_decide");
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

        // Invalid custom engine paths are rejected with clear field-specific
        // details and no raw path echoed back.
        let error = apply_settings_patch(
            &state,
            &SettingsPatch {
                yt_dlp_path: Some(Some("relative/yt-dlp".into())),
                ..SettingsPatch::default()
            },
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::SettingsInvalid);
        assert_eq!(
            error.details.as_deref(),
            Some("yt_dlp_path: must be an absolute path")
        );
        assert!(
            !serde_json::to_string(&error)
                .unwrap()
                .contains("relative/yt-dlp")
        );

        assert_eq!(read_settings(&state).await.unwrap(), baseline);
    }

    #[tokio::test]
    async fn engine_status_uses_settings_paths_caches_and_refresh_reprobes() {
        let dir = TestDir::new("configured");
        let yt_dlp = dir.write_executable("yt-dlp");
        let ffmpeg = dir.write_executable("ffmpeg");
        let second_yt_dlp = dir.write_executable("yt-dlp-alt");
        let runner = Arc::new(VersionRunner::default());
        let manager = EngineManager::new(runner.clone()).with_path_env("");
        let state = AppState::in_memory_for_tests_with_engines(Arc::new(NoopEventEmitter), manager)
            .await
            .unwrap();

        apply_settings_patch(
            &state,
            &SettingsPatch {
                yt_dlp_path: Some(Some(yt_dlp.to_string_lossy().into_owned())),
                ffmpeg_path: Some(Some(ffmpeg.to_string_lossy().into_owned())),
                ..SettingsPatch::default()
            },
        )
        .await
        .unwrap();

        let first = read_engine_status(&state).await.unwrap();
        assert_eq!(first.yt_dlp.state, EngineState::Available);
        assert_eq!(first.yt_dlp.version.as_deref(), Some("2026.12.21"));
        assert_eq!(first.yt_dlp.path.as_deref(), Some(yt_dlp.to_str().unwrap()));
        assert_eq!(first.ffmpeg.state, EngineState::Available);
        assert_eq!(first.ffmpeg.version.as_deref(), Some("6.1.1-3ubuntu5"));
        assert_eq!(runner.calls(), 2);

        let cached = read_engine_status(&state).await.unwrap();
        assert_eq!(cached, first);
        assert_eq!(runner.calls(), 2, "status must return the cached result");

        let refreshed = refresh_engine_status(&state).await.unwrap();
        assert_eq!(refreshed, first);
        assert_eq!(runner.calls(), 4, "refresh must re-probe both engines");

        // Changing a configured path invalidates the cache key.
        apply_settings_patch(
            &state,
            &SettingsPatch {
                yt_dlp_path: Some(Some(second_yt_dlp.to_string_lossy().into_owned())),
                ..SettingsPatch::default()
            },
        )
        .await
        .unwrap();
        let updated = read_engine_status(&state).await.unwrap();
        assert_eq!(
            updated.yt_dlp.path.as_deref(),
            Some(second_yt_dlp.to_str().unwrap())
        );
        assert_eq!(runner.calls(), 6);

        let value = serde_json::to_value(&updated).unwrap();
        assert_eq!(value["ytDlp"]["state"], "available");
        assert_eq!(value["ffmpeg"]["version"], "6.1.1-3ubuntu5");
    }

    #[tokio::test]
    async fn engine_status_reports_missing_and_not_executable_per_engine() {
        let dir = TestDir::new("not-executable");
        let runner = Arc::new(VersionRunner::default());
        let manager = EngineManager::new(runner.clone()).with_path_env("");
        let state = AppState::in_memory_for_tests_with_engines(Arc::new(NoopEventEmitter), manager)
            .await
            .unwrap();

        let status = read_engine_status(&state).await.unwrap();
        assert_eq!(status.yt_dlp.state, EngineState::Missing);
        assert_eq!(status.yt_dlp.version, None);
        assert_eq!(status.yt_dlp.path, None);
        assert_eq!(status.ffmpeg.state, EngineState::Missing);
        assert_eq!(
            serde_json::to_value(&status).unwrap(),
            serde_json::json!({
                "ytDlp": {"state": "missing"},
                "ffmpeg": {"state": "missing"}
            })
        );
        let refreshed = refresh_engine_status(&state).await.unwrap();
        assert_eq!(refreshed, status);
        assert_eq!(runner.calls(), 0, "missing engines spawn no probes");

        // A configured directory is an existing but non-executable candidate;
        // discovery must not fall back to PATH and must not probe it.
        apply_settings_patch(
            &state,
            &SettingsPatch {
                yt_dlp_path: Some(Some(dir.path().to_string_lossy().into_owned())),
                ..SettingsPatch::default()
            },
        )
        .await
        .unwrap();
        let status = read_engine_status(&state).await.unwrap();
        assert_eq!(status.yt_dlp.state, EngineState::NotExecutable);
        assert_eq!(
            status.yt_dlp.path.as_deref(),
            Some(dir.path().to_str().unwrap())
        );
        assert_eq!(status.yt_dlp.version, None);
        assert_eq!(status.yt_dlp.warning, None);
        assert_eq!(status.ffmpeg.state, EngineState::Missing);
        assert_eq!(runner.calls(), 0);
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

    fn completed_event(job_id: &str) -> NotificationEvent {
        NotificationEvent::Download {
            job_id: job_id.into(),
            video_id: "dQw4w9WgXcQ".into(),
            playlist_id: None,
            title: "Example video".into(),
            status: crate::services::NotificationJobStatus::Completed,
            error_code: None,
        }
    }

    #[tokio::test]
    async fn notification_decide_honors_the_persisted_notifications_toggle() {
        let state = test_state().await;

        let decision = decide_notification(&state, completed_event("job-enabled"))
            .await
            .unwrap();
        assert_eq!(decision.toasts.len(), 1);
        let system = decision.system.expect("system notification when enabled");
        assert_eq!(system.target, crate::services::NotificationTarget::Library);
        assert_eq!(system.title.as_deref(), Some("Example video"));

        apply_settings_patch(
            &state,
            &SettingsPatch {
                notifications_enabled: Some(false),
                ..SettingsPatch::default()
            },
        )
        .await
        .unwrap();

        let decision = decide_notification(&state, completed_event("job-disabled"))
            .await
            .unwrap();
        assert_eq!(decision.toasts.len(), 1);
        assert!(
            decision.system.is_none(),
            "system notifications must be suppressed when the toggle is off"
        );

        // Duplicate terminal state for the same job stays suppressed.
        let duplicate = decide_notification(&state, completed_event("job-disabled"))
            .await
            .unwrap();
        assert!(duplicate.toasts.is_empty());
        assert!(duplicate.system.is_none());
    }
}
