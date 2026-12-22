//! Managed application state and startup initialization (T-105).

use std::sync::Arc;

use fetchly_shared::AppInfo;
use sqlx::SqlitePool;
use tauri::{AppHandle, Manager, Runtime};

use crate::app::events::{EventEmitter, TauriEventEmitter};
use crate::app::paths::{AppPaths, PathError};
use crate::app::youtube_account::TauriYouTubeAccountNameProvider;
use crate::app::youtube_session::TauriYouTubeCookieProvider;
use crate::database::{DatabaseError, initialize_app_database};
use crate::repositories::SqliteSettingsRepository;
use crate::services::{
    DEFAULT_SUMMARY_INTERVAL, DownloadManager, EngineManager, JobEventObserver, LibraryService,
    NotificationService, PlaylistDownloadService, PlaylistSummaryTracker, SettingsError,
    SettingsService, YouTubeAuthService, YouTubeSessionService,
};

/// Display name reported by the `app_info` command.
pub const APP_DISPLAY_NAME: &str = "Fetchly";

/// Errors that prevent the core state from being initialized at startup.
#[derive(Debug, thiserror::Error)]
pub enum AppInitError {
    /// Application directories could not be resolved.
    #[error(transparent)]
    Path(#[from] PathError),
    /// SQLite initialization or migrations failed.
    #[error(transparent)]
    Database(#[from] DatabaseError),
    /// Stored settings could not be loaded.
    #[error(transparent)]
    Settings(#[from] SettingsError),
}

impl AppInitError {
    /// Stable, non-sensitive category for startup logs (never includes paths).
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Path(_) => "path",
            Self::Database(_) => "database",
            Self::Settings(_) => "settings",
        }
    }
}

/// Core state managed by Tauri and shared by all command handlers.
///
/// Holds the SQLite pool, the unified settings service, the structured event
/// emitter, resolved application directories, the external engine manager, the
/// download queue manager, and app metadata.
pub struct AppState {
    pool: SqlitePool,
    settings: SettingsService<SqliteSettingsRepository>,
    engines: EngineManager,
    downloads: DownloadManager,
    playlist_tracker: Arc<PlaylistSummaryTracker>,
    notifications: NotificationService,
    youtube_auth: YouTubeAuthService,
    youtube_session: Arc<YouTubeSessionService>,
    events: Arc<dyn EventEmitter>,
    paths: AppPaths,
    app_info: AppInfo,
}

impl AppState {
    /// Initializes application state for a running Tauri app: resolves paths,
    /// opens and migrates `<app_data_dir>/fetchly.db`, loads settings, and
    /// wires the Tauri event emitter.
    ///
    /// Nothing creates the default download or logs folders here: the SQLite
    /// layer only creates the app data directory it needs.
    pub async fn initialize<R: Runtime>(app: &AppHandle<R>) -> Result<Self, AppInitError> {
        let paths = AppPaths::from_resolver(app.path())?;
        let events: Arc<dyn EventEmitter> = Arc::new(TauriEventEmitter::new(app.clone()));
        let app_info = AppInfo {
            name: APP_DISPLAY_NAME.to_owned(),
            version: app.package_info().version.to_string(),
            identifier: app.config().identifier.clone(),
        };
        let state = Self::initialize_with(paths, events, app_info).await?;
        state
            .youtube_session()
            .install_cookie_provider(Arc::new(TauriYouTubeCookieProvider::new(app.clone())));
        state.youtube_auth().install_account_name_provider(Arc::new(
            TauriYouTubeAccountNameProvider::new(app.clone()),
        ));
        Ok(state)
    }

    /// Initializes state from explicit paths, emitter, and app metadata.
    ///
    /// Used by [`Self::initialize`] and by tests/headless callers that provide
    /// their own paths and emitter.
    pub async fn initialize_with(
        paths: AppPaths,
        events: Arc<dyn EventEmitter>,
        app_info: AppInfo,
    ) -> Result<Self, AppInitError> {
        let pool = initialize_app_database(paths.app_data_dir()).await?;
        let settings = SettingsService::new(SqliteSettingsRepository::new(pool.clone()));
        // Load once at startup so storage errors fail early and corrupt stored
        // values are normalized to documented defaults before serving IPC.
        let _ = settings.load().await?;
        let playlist_tracker = Arc::new(PlaylistSummaryTracker::new(
            pool.clone(),
            Arc::clone(&events),
            DEFAULT_SUMMARY_INTERVAL,
        ));
        // Constructing the download manager does not start the scheduler or scan
        // persisted jobs; nothing is auto-started. T-404 startup reconciliation
        // runs here before any command/scheduler can observe state: stale
        // `running` rows become `paused` (interrupted by app shutdown) with no
        // events, while queued/paused/completed/failed/canceled jobs stay
        // untouched. Playlist summary events observe manager updates through
        // the tracker hook.
        let observer: Arc<dyn JobEventObserver> = playlist_tracker.clone();
        let youtube_session = Arc::new(YouTubeSessionService::new(pool.clone()));
        let downloads = DownloadManager::new(
            pool.clone(),
            settings.clone(),
            paths.clone(),
            Arc::clone(&events),
        )
        .with_job_observer(observer)
        .with_youtube_session(Arc::clone(&youtube_session));
        downloads.reconcile_startup_state().await?;
        let youtube_auth = YouTubeAuthService::new(pool.clone(), Arc::clone(&events));
        Ok(Self {
            pool,
            settings,
            engines: EngineManager::production(),
            downloads,
            playlist_tracker,
            notifications: NotificationService::new(),
            youtube_auth,
            youtube_session,
            events,
            paths,
            app_info,
        })
    }

    /// In-memory state for unit tests: temporary paths are computed but never
    /// created, and SQLite runs in memory with migrations applied.
    #[cfg(test)]
    pub(crate) async fn in_memory_for_tests(
        events: Arc<dyn EventEmitter>,
    ) -> Result<Self, AppInitError> {
        Self::in_memory_for_tests_with_engines(events, EngineManager::production()).await
    }

    /// In-memory test state with an injected engine manager.
    #[cfg(test)]
    pub(crate) async fn in_memory_for_tests_with_engines(
        events: Arc<dyn EventEmitter>,
        engines: EngineManager,
    ) -> Result<Self, AppInitError> {
        let pool = crate::database::initialize_in_memory().await?;
        let settings = SettingsService::new(SqliteSettingsRepository::new(pool.clone()));
        let _ = settings.load().await?;
        let root = std::env::temp_dir().join("fetchly-t105-test");
        let paths = AppPaths::from_base_dirs(
            root.join("app-data"),
            root.join("logs"),
            root.join("Downloads"),
        );
        let app_info = AppInfo {
            name: APP_DISPLAY_NAME.to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            identifier: "com.samirammar.fetchly".to_owned(),
        };
        let playlist_tracker = Arc::new(PlaylistSummaryTracker::new(
            pool.clone(),
            Arc::clone(&events),
            DEFAULT_SUMMARY_INTERVAL,
        ));
        let observer: Arc<dyn JobEventObserver> = playlist_tracker.clone();
        let youtube_session = Arc::new(YouTubeSessionService::new(pool.clone()));
        let downloads = DownloadManager::new(
            pool.clone(),
            settings.clone(),
            paths.clone(),
            Arc::clone(&events),
        )
        .with_job_observer(observer)
        .with_youtube_session(Arc::clone(&youtube_session));
        downloads.reconcile_startup_state().await?;
        let youtube_auth = YouTubeAuthService::new(pool.clone(), Arc::clone(&events));
        Ok(Self {
            pool,
            settings,
            engines,
            downloads,
            playlist_tracker,
            notifications: NotificationService::new(),
            youtube_auth,
            youtube_session,
            events,
            paths,
            app_info,
        })
    }

    /// Shared SQLite pool.
    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    /// Unified settings service.
    pub fn settings(&self) -> &SettingsService<SqliteSettingsRepository> {
        &self.settings
    }

    /// External engine discovery/version service.
    pub fn engines(&self) -> &EngineManager {
        &self.engines
    }

    /// Managed download queue service (T-303).
    pub fn downloads(&self) -> &DownloadManager {
        &self.downloads
    }

    /// Local library service (T-501) backed by the shared SQLite pool.
    ///
    /// Constructing the service does not scan the filesystem or mutate state;
    /// file verification only runs on explicit list/verify calls.
    pub fn library(&self) -> LibraryService {
        LibraryService::new(self.pool.clone())
    }

    /// Playlist download service (T-402) wired with the shared summary
    /// tracker attached to the download manager.
    pub fn playlist_downloads(&self) -> PlaylistDownloadService {
        PlaylistDownloadService::new(
            self.pool.clone(),
            self.settings.clone(),
            self.paths.clone(),
            Arc::clone(&self.playlist_tracker),
        )
        .with_youtube_session(Arc::clone(&self.youtube_session))
    }

    /// Shared playlist summary event tracker (T-402).
    pub fn playlist_tracker(&self) -> Arc<PlaylistSummaryTracker> {
        Arc::clone(&self.playlist_tracker)
    }

    /// Download notification decision service (T-604).
    pub fn notifications(&self) -> &NotificationService {
        &self.notifications
    }

    /// Local YouTube authentication status service (T-806).
    pub fn youtube_auth(&self) -> &YouTubeAuthService {
        &self.youtube_auth
    }

    /// Local YouTube session cookie handoff service (T-807).
    pub fn youtube_session(&self) -> &Arc<YouTubeSessionService> {
        &self.youtube_session
    }

    /// Structured event emitter.
    pub fn events(&self) -> &dyn EventEmitter {
        self.events.as_ref()
    }

    /// Cloneable event emitter handle for services.
    pub fn events_handle(&self) -> Arc<dyn EventEmitter> {
        Arc::clone(&self.events)
    }

    /// Resolved application directories.
    pub fn paths(&self) -> &AppPaths {
        &self.paths
    }

    /// Application identity returned by `app_info`.
    pub fn app_info(&self) -> &AppInfo {
        &self.app_info
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use fetchly_shared::{FormatPreset, SettingsPatch, Theme};

    use super::*;
    use crate::app::events::NoopEventEmitter;

    struct TestDir {
        path: PathBuf,
    }

    impl TestDir {
        fn new(name: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "fetchly-t105-{name}-{}-{nanos}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).expect("create temp test root");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn test_paths(dir: &TestDir) -> AppPaths {
        AppPaths::from_base_dirs(
            dir.path().join("app-data"),
            dir.path().join("logs"),
            dir.path().join("Downloads"),
        )
    }

    fn test_app_info() -> AppInfo {
        AppInfo {
            name: APP_DISPLAY_NAME.to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            identifier: "com.samirammar.fetchly".to_owned(),
        }
    }

    #[tokio::test]
    async fn initialize_with_creates_database_loads_settings_and_survives_restart() {
        let dir = TestDir::new("state");
        let paths = test_paths(&dir);
        assert!(!paths.app_data_dir().exists());
        assert!(!paths.logs_dir().exists());
        assert!(!paths.default_download_dir().exists());

        let state =
            AppState::initialize_with(paths.clone(), Arc::new(NoopEventEmitter), test_app_info())
                .await
                .unwrap();

        assert!(paths.app_data_dir().exists());
        assert!(!paths.logs_dir().exists());
        assert!(!paths.default_download_dir().exists());
        assert_eq!(state.app_info(), &test_app_info());
        assert_eq!(state.paths(), &paths);
        assert_eq!(state.settings().load().await.unwrap().theme, Theme::System);

        let updated = state
            .settings()
            .update(&SettingsPatch {
                default_quality: Some(FormatPreset::P720),
                theme: Some(Theme::Dark),
                concurrency: Some(3),
                ..SettingsPatch::default()
            })
            .await
            .unwrap();
        assert_eq!(updated.theme, Theme::Dark);
        state.pool().close().await;
        drop(state);

        let restarted =
            AppState::initialize_with(paths.clone(), Arc::new(NoopEventEmitter), test_app_info())
                .await
                .unwrap();
        assert_eq!(restarted.settings().load().await.unwrap(), updated);
        assert!(!paths.logs_dir().exists());
        assert!(!paths.default_download_dir().exists());
        restarted.pool().close().await;
    }

    #[tokio::test]
    async fn in_memory_for_tests_starts_with_defaults_and_noop_emitter() {
        let state = AppState::in_memory_for_tests(Arc::new(NoopEventEmitter))
            .await
            .unwrap();
        assert_eq!(
            state.settings().load().await.unwrap(),
            fetchly_shared::AppSettings::default()
        );
        assert_eq!(state.app_info().name, "Fetchly");
        assert_eq!(state.app_info().identifier, "com.samirammar.fetchly");
        assert!(
            state
                .events_handle()
                .emit(&crate::app::events::AppEvent::PlaylistSummary(
                    fetchly_shared::PlaylistSummaryEvent {
                        summary: fetchly_shared::PlaylistSummary {
                            playlist_id: "PL1".into(),
                            title: None,
                            total: 0,
                            queued: 0,
                            running: 0,
                            paused: 0,
                            completed: 0,
                            failed: 0,
                            canceled: 0,
                            skipped: 0,
                            overall_progress: None,
                            updated_at: "2026-12-21T00:00:00Z".into(),
                        },
                    }
                ))
                .is_ok()
        );
        state.pool().close().await;
    }
}
