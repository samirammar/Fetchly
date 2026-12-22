//! Thin YouTube authentication IPC commands (T-806).
//!
//! `youtube_auth_status` returns the persisted non-secret connection flag.
//! `youtube_auth_connect` opens (or focuses) the official Google/YouTube
//! sign-in window; completion is reported through the `youtube://auth` event.
//! `youtube_auth_disconnect` clears local WebView browsing data and resets the
//! persisted flag. No credentials, cookies, passwords, or tokens cross this
//! IPC boundary.

use fetchly_shared::{ApiError, ErrorCode, YouTubeAuthStatus};
use tauri::{AppHandle, State};

use crate::app::auth_window::{
    AuthSessionCleaner, AuthWindowError, TauriAuthSessionCleaner, open_login_window,
};
use crate::app::state::AppState;
use crate::services::YouTubeAuthService;

/// Tauri command name: read the non-secret YouTube auth status.
pub const COMMAND_YOUTUBE_AUTH_STATUS: &str = "youtube_auth_status";
/// Tauri command name: open the official YouTube sign-in window.
pub const COMMAND_YOUTUBE_AUTH_CONNECT: &str = "youtube_auth_connect";
/// Tauri command name: clear local auth session and disconnect.
pub const COMMAND_YOUTUBE_AUTH_DISCONNECT: &str = "youtube_auth_disconnect";
/// Tauri command name: fetch/persist the signed-in account display name.
pub const COMMAND_YOUTUBE_AUTH_REFRESH_ACCOUNT: &str = "youtube_auth_refresh_account";

/// Maps auth-window errors to safe UI errors without paths or raw messages.
pub fn map_auth_window_error(error: AuthWindowError) -> ApiError {
    tracing::warn!(
        category = error.category(),
        "YouTube authentication window/session operation failed"
    );
    ApiError::new(ErrorCode::Internal).with_details(format!("auth: {}", error.category()))
}

/// Reads the persisted YouTube authentication status.
pub async fn youtube_auth_status_for(state: &AppState) -> Result<YouTubeAuthStatus, ApiError> {
    state.youtube_auth().status().await.map_err(ApiError::from)
}

/// Fetches the signed-in account display name using the app's own session.
///
/// Only safe status DTOs cross IPC; failures keep the generic account title.
pub async fn youtube_auth_refresh_account_for(
    state: &AppState,
) -> Result<YouTubeAuthStatus, ApiError> {
    state
        .youtube_auth()
        .refresh_account_name()
        .await
        .map_err(ApiError::from)
}

/// Opens the official YouTube sign-in window unless already connected.
pub async fn connect_youtube_auth(
    app: &AppHandle,
    state: &AppState,
) -> Result<YouTubeAuthStatus, ApiError> {
    let status = youtube_auth_status_for(state).await?;
    if status.connected {
        return Ok(status);
    }
    open_login_window(app, state.youtube_auth().clone()).map_err(map_auth_window_error)?;
    youtube_auth_status_for(state).await
}

/// Marks the account disconnected first, then clears local WebView session
/// data. A session-clearing failure is still reported to the user, but the
/// non-secret flag stays disconnected so the app does not claim an active
/// connection and the user can sign in again.
pub async fn disconnect_youtube_auth_with<C: AuthSessionCleaner + ?Sized>(
    auth: &YouTubeAuthService,
    cleaner: &C,
) -> Result<YouTubeAuthStatus, ApiError> {
    let status = auth.disconnect().await.map_err(ApiError::from)?;
    cleaner
        .clear_local_session()
        .map_err(map_auth_window_error)?;
    Ok(status)
}

/// Clears the app WebView's local browsing data and disconnects the account.
pub async fn disconnect_youtube_auth(
    app: &AppHandle,
    state: &AppState,
) -> Result<YouTubeAuthStatus, ApiError> {
    let cleaner = TauriAuthSessionCleaner::new(app);
    disconnect_youtube_auth_with(state.youtube_auth(), &cleaner).await
}

/// Returns the persisted YouTube account connection status.
#[tauri::command]
pub async fn youtube_auth_status(
    state: State<'_, AppState>,
) -> Result<YouTubeAuthStatus, ApiError> {
    youtube_auth_status_for(state.inner()).await
}

/// Opens the official Google/YouTube sign-in window if not already connected.
#[tauri::command]
pub async fn youtube_auth_connect(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<YouTubeAuthStatus, ApiError> {
    connect_youtube_auth(&app, state.inner()).await
}

/// Clears local YouTube session data and marks the account disconnected.
#[tauri::command]
pub async fn youtube_auth_disconnect(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<YouTubeAuthStatus, ApiError> {
    disconnect_youtube_auth(&app, state.inner()).await
}

/// Fetches and stores the signed-in account's YouTube display name.
#[tauri::command]
pub async fn youtube_auth_refresh_account(
    state: State<'_, AppState>,
) -> Result<YouTubeAuthStatus, ApiError> {
    youtube_auth_refresh_account_for(state.inner()).await
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::app::events::NoopEventEmitter;
    use crate::services::{AccountNameFuture, YouTubeAccountNameProvider};

    struct FakeNameProvider;

    impl YouTubeAccountNameProvider for FakeNameProvider {
        fn fetch_account_name(&self) -> AccountNameFuture<'_> {
            Box::pin(async { Ok(Some("  Sami Creator  ".into())) })
        }
    }

    struct FakeCleaner {
        fail: bool,
        calls: AtomicUsize,
    }

    impl FakeCleaner {
        fn new(fail: bool) -> Self {
            Self {
                fail,
                calls: AtomicUsize::new(0),
            }
        }
    }

    impl AuthSessionCleaner for FakeCleaner {
        fn clear_local_session(&self) -> Result<(), AuthWindowError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if self.fail {
                Err(AuthWindowError::SessionClear)
            } else {
                Ok(())
            }
        }
    }

    async fn test_state() -> AppState {
        AppState::in_memory_for_tests(Arc::new(NoopEventEmitter))
            .await
            .unwrap()
    }

    #[test]
    fn command_names_match_the_ui_ipc_contract() {
        assert_eq!(COMMAND_YOUTUBE_AUTH_STATUS, "youtube_auth_status");
        assert_eq!(COMMAND_YOUTUBE_AUTH_CONNECT, "youtube_auth_connect");
        assert_eq!(COMMAND_YOUTUBE_AUTH_DISCONNECT, "youtube_auth_disconnect");
        assert_eq!(
            COMMAND_YOUTUBE_AUTH_REFRESH_ACCOUNT,
            "youtube_auth_refresh_account"
        );
    }

    #[tokio::test]
    async fn refresh_account_command_returns_sanitized_display_name_only_when_connected() {
        let state = test_state().await;
        state
            .youtube_auth()
            .install_account_name_provider(Arc::new(FakeNameProvider));
        assert_eq!(
            youtube_auth_refresh_account_for(&state).await.unwrap(),
            YouTubeAuthStatus::default()
        );
        state.youtube_auth().mark_connected().await.unwrap();
        let refreshed = youtube_auth_refresh_account_for(&state).await.unwrap();
        assert!(refreshed.connected);
        assert_eq!(refreshed.account_name.as_deref(), Some("Sami Creator"));
        let serialized = serde_json::to_string(&refreshed).unwrap();
        assert!(!serialized.to_ascii_lowercase().contains("email"));
    }

    #[tokio::test]
    async fn status_starts_disconnected_and_disconnect_clears_session() {
        let state = test_state().await;
        assert_eq!(
            youtube_auth_status_for(&state).await.unwrap(),
            YouTubeAuthStatus::default()
        );

        state.youtube_auth().mark_connected().await.unwrap();
        let before = youtube_auth_status_for(&state).await.unwrap();
        assert!(before.connected);

        let cleaner = FakeCleaner::new(false);
        let after = disconnect_youtube_auth_with(state.youtube_auth(), &cleaner)
            .await
            .unwrap();
        assert_eq!(after, YouTubeAuthStatus::default());
        assert_eq!(cleaner.calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            youtube_auth_status_for(&state).await.unwrap(),
            YouTubeAuthStatus::default()
        );
    }

    #[tokio::test]
    async fn failed_session_clear_reports_safe_error_and_marks_disconnected() {
        let state = test_state().await;
        state.youtube_auth().mark_connected().await.unwrap();
        let cleaner = FakeCleaner::new(true);
        let error = disconnect_youtube_auth_with(state.youtube_auth(), &cleaner)
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::Internal);
        assert_eq!(error.details.as_deref(), Some("auth: session_clear"));
        assert_eq!(cleaner.calls.load(Ordering::SeqCst), 1);
        assert!(!youtube_auth_status_for(&state).await.unwrap().connected);
    }

    #[test]
    fn window_errors_map_to_safe_internal_details_without_paths() {
        for error in [
            AuthWindowError::DataDirectory,
            AuthWindowError::Window,
            AuthWindowError::SessionClear,
            AuthWindowError::LoginUrl,
        ] {
            let api = map_auth_window_error(error);
            assert_eq!(api.code, ErrorCode::Internal);
            let details = api.details.unwrap_or_default();
            assert_eq!(details, format!("auth: {}", error.category()));
            assert!(!details.contains('/'));
            assert!(!details.contains('\\'));
            assert!(!details.contains("stderr"));
        }
    }
}
