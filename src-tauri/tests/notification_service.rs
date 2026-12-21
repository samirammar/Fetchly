//! Offline integration tests for the T-604 notification decision command.
//!
//! Uses the real `AppState` + SQLite settings service with the no-op event
//! emitter (no Tauri runtime, no OS notification delivery, no engine process).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use fetchly_lib::app::commands::system::{COMMAND_NOTIFICATION_DECIDE, decide_notification};
use fetchly_lib::app::events::NoopEventEmitter;
use fetchly_lib::app::paths::AppPaths;
use fetchly_lib::app::state::AppState;
use fetchly_lib::services::{
    NotificationEvent, NotificationJobStatus, NotificationTarget, SystemNotificationKind, ToastKind,
};
use fetchly_shared::{AppInfo, SettingsPatch};

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(label: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "fetchly-t604-{label}-{}-{nanos}",
            std::process::id()
        ));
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

fn app_info() -> AppInfo {
    AppInfo {
        name: "Fetchly".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        identifier: "com.samirammar.fetchly".into(),
    }
}

fn completed(job_id: &str, title: &str) -> NotificationEvent {
    NotificationEvent::Download {
        job_id: job_id.into(),
        video_id: "dQw4w9WgXcQ".into(),
        playlist_id: None,
        title: title.into(),
        status: NotificationJobStatus::Completed,
        error_code: None,
    }
}

#[tokio::test]
async fn notification_decide_uses_persisted_settings_and_stays_safe() {
    assert_eq!(COMMAND_NOTIFICATION_DECIDE, "notification_decide");
    let dir = TestDir::new("toggle");
    let paths = dir.paths();
    let state = AppState::initialize_with(paths.clone(), Arc::new(NoopEventEmitter), app_info())
        .await
        .expect("initialize state");

    // Default notifications setting is enabled -> toast + system decision.
    let long_title = format!("  {}\u{202E}/home/user/secret  ", "A".repeat(200));
    let decision = decide_notification(&state, completed("job-1", &long_title))
        .await
        .expect("decide notification");
    assert_eq!(decision.toasts.len(), 1);
    assert_eq!(decision.toasts[0].kind, ToastKind::DownloadCompleted);
    assert_eq!(decision.toasts[0].target, NotificationTarget::Library);
    let system = decision.system.as_ref().expect("system notification");
    assert_eq!(system.kind, SystemNotificationKind::DownloadCompleted);
    assert_eq!(system.target, NotificationTarget::Library);
    let title = system.title.as_deref().expect("bounded title");
    assert!(title.chars().count() <= 80);
    assert!(!title.contains("/home/user"));
    assert!(!title.chars().any(char::is_control));

    let json = serde_json::to_string(&decision).expect("serialize decision");
    assert!(!json.contains("/home/user"));
    assert!(!json.contains("secret"));
    assert!(!json.contains("destDir"));
    assert!(!json.contains("filePath"));

    // Turning notifications off suppresses system notifications (toasts stay
    // in-app) and the preference persists across an AppState restart.
    state
        .settings()
        .update(&SettingsPatch {
            notifications_enabled: Some(false),
            ..SettingsPatch::default()
        })
        .await
        .expect("disable notifications");
    let disabled = decide_notification(&state, completed("job-2", "Second video"))
        .await
        .expect("decide disabled");
    assert_eq!(disabled.toasts.len(), 1);
    assert!(disabled.system.is_none());

    // Playlist group aggregation: one summary decision, not per-item events.
    let per_item = decide_notification(
        &state,
        NotificationEvent::Download {
            job_id: "job-playlist-item".into(),
            video_id: "dQw4w9WgXcQ".into(),
            playlist_id: Some("PLfetchlyTestSmall01".into()),
            title: "Entry".into(),
            status: NotificationJobStatus::Failed,
            error_code: None,
        },
    )
    .await
    .expect("playlist item decision");
    assert!(per_item.toasts.is_empty());
    assert!(per_item.system.is_none());

    state.pool().close().await;
    drop(state);

    let restarted = AppState::initialize_with(paths, Arc::new(NoopEventEmitter), app_info())
        .await
        .expect("reinitialize state");
    assert!(
        !restarted
            .settings()
            .load()
            .await
            .unwrap()
            .notifications_enabled
    );
    let still_disabled = decide_notification(&restarted, completed("job-3", "Third video"))
        .await
        .expect("decide after restart");
    assert!(still_disabled.system.is_none());
    assert_eq!(still_disabled.toasts.len(), 1);

    // Re-enable and finish a playlist group -> exactly one aggregated system decision.
    restarted
        .settings()
        .update(&SettingsPatch {
            notifications_enabled: Some(true),
            ..SettingsPatch::default()
        })
        .await
        .expect("enable notifications");
    let started = decide_notification(
        &restarted,
        NotificationEvent::PlaylistSummary {
            playlist_id: "PLfetchlyTestSmall01".into(),
            title: Some("Playlist".into()),
            total: 4,
            queued: 2,
            running: 0,
            paused: 0,
            completed: 0,
            failed: 0,
            canceled: 0,
            skipped: 2,
        },
    )
    .await
    .expect("playlist active");
    assert_eq!(started.toasts.len(), 1);
    assert!(started.system.is_none());
    let finished = decide_notification(
        &restarted,
        NotificationEvent::PlaylistSummary {
            playlist_id: "PLfetchlyTestSmall01".into(),
            title: Some("Playlist".into()),
            total: 4,
            queued: 0,
            running: 0,
            paused: 0,
            completed: 1,
            failed: 1,
            canceled: 0,
            skipped: 2,
        },
    )
    .await
    .expect("playlist finish");
    assert_eq!(finished.toasts.len(), 1);
    assert_eq!(finished.toasts[0].kind, ToastKind::PlaylistPartial);
    let system = finished.system.as_ref().expect("playlist summary system");
    assert_eq!(system.kind, SystemNotificationKind::PlaylistPartial);
    let counts = system.counts.expect("counts");
    assert_eq!(
        (
            counts.total,
            counts.completed,
            counts.failed,
            counts.skipped
        ),
        (4, 1, 1, 2)
    );
    let duplicate = decide_notification(
        &restarted,
        NotificationEvent::PlaylistSummary {
            playlist_id: "PLfetchlyTestSmall01".into(),
            title: Some("Playlist".into()),
            total: 4,
            queued: 0,
            running: 0,
            paused: 0,
            completed: 1,
            failed: 1,
            canceled: 0,
            skipped: 2,
        },
    )
    .await
    .expect("duplicate playlist finish");
    assert!(duplicate.toasts.is_empty());
    assert!(duplicate.system.is_none());

    // Only the app-data directory needed by SQLite exists; no download/log
    // folder was created by notification processing.
    let downloads = Path::new(&dir.path).join("Downloads");
    assert!(!downloads.exists());
    assert!(!dir.path.join("logs").exists());
    restarted.pool().close().await;
}
