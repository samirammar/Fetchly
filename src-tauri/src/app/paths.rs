//! Application directory helpers (T-104).
//!
//! Every function here only computes paths; nothing in this module creates
//! directories or probes the filesystem. Directories are created lazily by
//! the component that actually writes there (the SQLite layer creates the app
//! data folder when opening the database; logging creates the logs folder in
//! T-606; the download engine creates the download folder on first use).
//! Startup therefore never creates the default download folder.

use std::path::{Path, PathBuf};

use fetchly_shared::AppSettings;
use tauri::Runtime;
use tauri::path::PathResolver;

/// Folder name under the user's platform Downloads directory used for Fetchly
/// downloads when no custom directory is configured.
pub const DEFAULT_DOWNLOAD_FOLDER_NAME: &str = "Fetchly";

/// Error returned when a platform base directory cannot be resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PathError {
    /// Tauri/the operating system did not expose the requested directory.
    #[error("platform directory unavailable: {0}")]
    Unavailable(&'static str),
}

/// Resolves the Tauri app data directory without creating it.
pub fn app_data_dir<R: Runtime>(resolver: &PathResolver<R>) -> Result<PathBuf, PathError> {
    resolver
        .app_data_dir()
        .map_err(|_| PathError::Unavailable("app data"))
}

/// Resolves the Tauri app log directory without creating it.
pub fn logs_dir<R: Runtime>(resolver: &PathResolver<R>) -> Result<PathBuf, PathError> {
    resolver
        .app_log_dir()
        .map_err(|_| PathError::Unavailable("logs"))
}

/// Resolves `<user Downloads>/Fetchly` without creating the folder.
///
/// Falls back to `<home>/Downloads` when the platform does not expose a
/// dedicated Downloads directory.
pub fn default_download_dir<R: Runtime>(resolver: &PathResolver<R>) -> Result<PathBuf, PathError> {
    let downloads = resolver.download_dir().or_else(|_| {
        resolver
            .home_dir()
            .map(|home| home.join("Downloads"))
            .map_err(|_| tauri::Error::UnknownPath)
    });
    let downloads = downloads.map_err(|_| PathError::Unavailable("downloads"))?;
    Ok(default_download_dir_in(&downloads))
}

/// Pure helper for [`default_download_dir`]: appends [`DEFAULT_DOWNLOAD_FOLDER_NAME`].
pub fn default_download_dir_in(user_download_dir: &Path) -> PathBuf {
    user_download_dir.join(DEFAULT_DOWNLOAD_FOLDER_NAME)
}

/// Fetchly application directories resolved at startup.
///
/// Constructing this value never touches the filesystem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    app_data_dir: PathBuf,
    logs_dir: PathBuf,
    default_download_dir: PathBuf,
}

impl AppPaths {
    /// Builds application paths from Tauri's path resolver without creating
    /// any directory.
    pub fn from_resolver<R: Runtime>(resolver: &PathResolver<R>) -> Result<Self, PathError> {
        let app_data = app_data_dir(resolver)?;
        let logs = logs_dir(resolver)?;
        let downloads = default_download_dir(resolver)?;
        Ok(Self {
            app_data_dir: app_data,
            logs_dir: logs,
            default_download_dir: downloads,
        })
    }

    /// Builds application paths from explicit base directories without
    /// creating them. `default_download_dir` becomes
    /// `<user_download_dir>/Fetchly`.
    pub fn from_base_dirs(
        app_data_dir: impl Into<PathBuf>,
        logs_dir: impl Into<PathBuf>,
        user_download_dir: impl Into<PathBuf>,
    ) -> Self {
        let user_download_dir = user_download_dir.into();
        Self {
            app_data_dir: app_data_dir.into(),
            logs_dir: logs_dir.into(),
            default_download_dir: default_download_dir_in(&user_download_dir),
        }
    }

    /// Directory holding `fetchly.db`.
    pub fn app_data_dir(&self) -> &Path {
        &self.app_data_dir
    }

    /// Directory holding rotating local logs.
    pub fn logs_dir(&self) -> &Path {
        &self.logs_dir
    }

    /// Local WebView browsing-data directory (shared by the main webview and
    /// the official YouTube sign-in window so the authorized session persists
    /// across windows/restarts). Callers create it lazily; constructing paths
    /// never touches the filesystem.
    pub fn webview_data_dir(&self) -> PathBuf {
        self.app_data_dir.join("webview")
    }

    /// Default download root (`<user Downloads>/Fetchly`) used when
    /// `settings.download_dir` is `None`.
    pub fn default_download_dir(&self) -> &Path {
        &self.default_download_dir
    }

    /// Returns the effective download directory for validated settings: the
    /// configured custom directory when present, otherwise the platform
    /// default. Never creates the directory.
    pub fn resolve_download_dir(&self, settings: &AppSettings) -> PathBuf {
        match settings.download_dir.as_deref() {
            Some(custom) => PathBuf::from(custom),
            None => self.default_download_dir.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use fetchly_shared::FormatPreset;

    use super::*;

    fn unique_temp_root(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "fetchly-t104-paths-{name}-{}-{nanos}",
            std::process::id()
        ))
    }

    #[test]
    fn path_helpers_compute_paths_without_creating_directories() {
        let root = unique_temp_root("pure");
        let app_data = root.join("data");
        let logs = root.join("logs");
        let downloads = root.join("Downloads");

        let paths = AppPaths::from_base_dirs(&app_data, &logs, &downloads);
        assert_eq!(paths.app_data_dir(), app_data);
        assert_eq!(paths.logs_dir(), logs);
        assert_eq!(
            paths.default_download_dir(),
            downloads.join(DEFAULT_DOWNLOAD_FOLDER_NAME)
        );
        assert_eq!(
            default_download_dir_in(&downloads),
            downloads.join("Fetchly")
        );
        assert!(
            !root.exists(),
            "computing paths must not create directories"
        );
    }

    #[test]
    fn resolve_download_dir_prefers_validated_custom_directory() {
        let root = unique_temp_root("resolve");
        let paths =
            AppPaths::from_base_dirs(root.join("data"), root.join("logs"), root.join("Downloads"));
        let default_settings = AppSettings::default();
        assert_eq!(
            paths.resolve_download_dir(&default_settings),
            root.join("Downloads").join("Fetchly")
        );

        let custom_dir = root.join("custom-output");
        let custom_settings = AppSettings {
            download_dir: Some(custom_dir.to_string_lossy().into_owned()),
            default_quality: FormatPreset::P720,
            ..AppSettings::default()
        };
        assert_eq!(paths.resolve_download_dir(&custom_settings), custom_dir);
        assert!(!root.exists(), "resolving must not create directories");
    }
}
