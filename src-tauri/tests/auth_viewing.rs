//! Offline integration coverage for T-806 authenticated viewing state:
//! non-secret SQLite flag persistence across restart, sanitized auth events,
//! disconnect flow with an injected session cleaner, and the restricted local
//! WebView data directory. No network or real Google login is used here.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use fetchly_shared::{AppInfo, YouTubeAuthStatus};
use sqlx::Row;

use fetchly_lib::app::auth_window::{
    AuthSessionCleaner, AuthWindowError, prepare_webview_data_dir,
};
use fetchly_lib::app::commands::youtube_auth::{
    disconnect_youtube_auth_with, youtube_auth_refresh_account_for,
};
use fetchly_lib::app::events::{AppEvent, EventEmitter, EventError};
use fetchly_lib::app::paths::AppPaths;
use fetchly_lib::app::state::AppState;
use fetchly_lib::services::{AccountNameFuture, YouTubeAccountNameProvider};

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "fetchly-t806-{label}-{}-{unique}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create test root");
        Self { path }
    }

    fn paths(&self) -> AppPaths {
        AppPaths::from_base_dirs(
            self.path.join("app-data"),
            self.path.join("logs"),
            self.path.join("Downloads"),
        )
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[derive(Default)]
struct RecordingEmitter {
    events: Mutex<Vec<AppEvent>>,
}

impl RecordingEmitter {
    fn take(&self) -> Vec<AppEvent> {
        std::mem::take(&mut *self.events.lock().expect("events lock"))
    }
}

impl EventEmitter for RecordingEmitter {
    fn emit(&self, event: &AppEvent) -> Result<(), EventError> {
        self.events.lock().expect("events lock").push(event.clone());
        Ok(())
    }
}

struct FakeCleaner {
    fail: bool,
}

struct FakeNameProvider;

impl YouTubeAccountNameProvider for FakeNameProvider {
    fn fetch_account_name(&self) -> AccountNameFuture<'_> {
        Box::pin(async { Ok(Some("  Sami \nCreator  ".into())) })
    }
}

impl AuthSessionCleaner for FakeCleaner {
    fn clear_local_session(&self) -> Result<(), AuthWindowError> {
        if self.fail {
            Err(AuthWindowError::SessionClear)
        } else {
            Ok(())
        }
    }
}

fn info() -> AppInfo {
    AppInfo {
        name: "Fetchly".into(),
        version: "1.0.1".into(),
        identifier: "com.samirammar.fetchly".into(),
    }
}

fn assert_safe_event(event: &AppEvent) -> &YouTubeAuthStatus {
    let AppEvent::YouTubeAuth(event) = event else {
        panic!("expected auth event");
    };
    let value = serde_json::to_value(event).expect("serialize event");
    assert_eq!(value["status"]["connected"], event.status.connected);
    let serialized = serde_json::to_string(&value).unwrap();
    for forbidden in [
        "cookie",
        "token",
        "password",
        "session",
        "authorization",
        "accounts.google.com",
        "youtube.com/",
        "email",
    ] {
        assert!(
            !serialized.to_ascii_lowercase().contains(forbidden),
            "auth event leaked {forbidden}: {serialized}"
        );
    }
    &event.status
}

async fn auth_table_columns(state: &AppState) -> Vec<String> {
    let rows = sqlx::query("PRAGMA table_info(youtube_auth_state)")
        .fetch_all(state.pool())
        .await
        .unwrap();
    rows.into_iter()
        .map(|row| row.get::<String, _>("name"))
        .collect()
}

async fn auth_row(state: &AppState) -> (i64, Option<String>, Option<String>) {
    let row = sqlx::query(
        "SELECT connected, connected_at, account_name FROM youtube_auth_state WHERE id = 1",
    )
    .fetch_one(state.pool())
    .await
    .unwrap();
    (
        row.get("connected"),
        row.get("connected_at"),
        row.get("account_name"),
    )
}

#[tokio::test]
async fn auth_flag_persists_across_restart_emits_safe_events_and_disconnects() {
    let dir = TestDir::new("persist");
    let paths = dir.paths();
    assert!(
        !paths.webview_data_dir().exists(),
        "path helper must not create the webview data directory"
    );

    let emitter = Arc::new(RecordingEmitter::default());
    let state = AppState::initialize_with(paths.clone(), emitter.clone(), info())
        .await
        .unwrap();
    assert_eq!(
        state.youtube_auth().status().await.unwrap(),
        YouTubeAuthStatus::default()
    );
    assert!(emitter.take().is_empty());
    assert_eq!(
        auth_table_columns(&state).await,
        vec![
            "id",
            "connected",
            "connected_at",
            "updated_at",
            "account_name"
        ]
    );
    assert_eq!(auth_row(&state).await, (0, None, None));

    let connected = state.youtube_auth().mark_connected().await.unwrap();
    assert!(connected.connected);
    assert_eq!(connected.account_name, None);
    assert!(
        connected
            .connected_at
            .as_deref()
            .is_some_and(|ts| ts.ends_with('Z'))
    );
    assert_eq!(auth_row(&state).await.0, 1);
    let events = emitter.take();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].name(), "youtube://auth");
    assert_eq!(*assert_safe_event(&events[0]), connected);

    // D-071: fetch the display name through the injected provider; only the
    // sanitized name is persisted/emitted.
    state
        .youtube_auth()
        .install_account_name_provider(Arc::new(FakeNameProvider));
    let with_name = youtube_auth_refresh_account_for(&state).await.unwrap();
    assert_eq!(with_name.account_name.as_deref(), Some("Sami Creator"));
    let events = emitter.take();
    assert_eq!(events.len(), 1);
    assert_eq!(*assert_safe_event(&events[0]), with_name);
    assert_eq!(auth_row(&state).await.2.as_deref(), Some("Sami Creator"));

    // Re-running startup migrations/reconciliation keeps the flag and name
    // and emits no events or automatic sign-in behavior.
    let emitter2 = Arc::new(RecordingEmitter::default());
    let restarted = AppState::initialize_with(paths.clone(), emitter2.clone(), info())
        .await
        .unwrap();
    assert_eq!(restarted.youtube_auth().status().await.unwrap(), with_name);
    assert!(emitter2.take().is_empty());
    assert_eq!(
        auth_row(&restarted).await,
        (
            1,
            with_name.connected_at.clone(),
            Some("Sami Creator".into())
        )
    );

    let disconnected =
        disconnect_youtube_auth_with(restarted.youtube_auth(), &FakeCleaner { fail: false })
            .await
            .unwrap();
    assert_eq!(disconnected, YouTubeAuthStatus::default());
    assert_eq!(auth_row(&restarted).await, (0, None, None));
    let events = emitter2.take();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].name(), "youtube://auth");
    assert!(!assert_safe_event(&events[0]).connected);

    // A failed session clear still reports a safe error; the persisted flag is
    // already disconnected so the app never claims an active connection.
    restarted.youtube_auth().mark_connected().await.unwrap();
    let _ = emitter2.take();
    let error = disconnect_youtube_auth_with(restarted.youtube_auth(), &FakeCleaner { fail: true })
        .await
        .unwrap_err();
    assert_eq!(error.code, fetchly_shared::ErrorCode::Internal);
    assert_eq!(error.details.as_deref(), Some("auth: session_clear"));
    assert!(!restarted.youtube_auth().status().await.unwrap().connected);
}

#[tokio::test]
async fn webview_data_directory_is_created_private_and_shareable() {
    let dir = TestDir::new("datadir");
    let paths = dir.paths();
    let created = prepare_webview_data_dir(&paths).unwrap();
    assert_eq!(created, paths.webview_data_dir());
    assert_eq!(created, paths.app_data_dir().join("webview"));
    assert!(created.is_dir());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&created).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700, "webview session directory must be user-only");
    }
    // Calling repeatedly is idempotent.
    assert_eq!(prepare_webview_data_dir(&paths).unwrap(), created);
}
