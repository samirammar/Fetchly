//! Unified settings service (T-104).
//!
//! Owns the mapping between [`AppSettings`] fields and `settings` table keys,
//! merges partial updates, validates everything before writing, and falls back
//! to documented defaults for missing or corrupt stored values. The service
//! never creates the download directory or any other folder; path helpers live
//! in [`crate::app::paths`].

use std::collections::BTreeMap;
use std::path::Path;

use fetchly_shared::settings::{MAX_CONCURRENCY, MIN_CONCURRENCY};
use fetchly_shared::{AppSettings, FormatPreset, Language, SettingsPatch, Theme};

use crate::database::DatabaseError;
use crate::repositories::SettingsRepository;

/// Storage key for the optional custom download directory.
pub const KEY_DOWNLOAD_DIR: &str = "download_dir";
/// Storage key for the default quality preset.
pub const KEY_DEFAULT_QUALITY: &str = "default_quality";
/// Storage key for the concurrency limit.
pub const KEY_CONCURRENCY: &str = "concurrency";
/// Storage key for the UI language.
pub const KEY_LANGUAGE: &str = "language";
/// Storage key for the UI theme.
pub const KEY_THEME: &str = "theme";
/// Storage key for the notifications toggle.
pub const KEY_NOTIFICATIONS_ENABLED: &str = "notifications_enabled";
/// Storage key for the optional custom `yt-dlp` executable path.
pub const KEY_YT_DLP_PATH: &str = "yt_dlp_path";
/// Storage key for the optional custom `FFmpeg` executable path.
pub const KEY_FFMPEG_PATH: &str = "ffmpeg_path";

/// Errors returned by [`SettingsService`].
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    /// A setting value failed validation; nothing was written to storage.
    #[error("invalid setting `{field}`: {reason}")]
    InvalidSetting {
        /// Stable storage key / field name of the rejected setting.
        field: &'static str,
        /// Short human-readable reason (no sensitive values included).
        reason: &'static str,
    },
    /// Persistence failed.
    #[error(transparent)]
    Repository(#[from] DatabaseError),
}

impl SettingsError {
    fn invalid(field: &'static str, reason: &'static str) -> Self {
        Self::InvalidSetting { field, reason }
    }

    /// Returns the rejected field name when this is a validation error.
    pub fn field(&self) -> Option<&'static str> {
        match self {
            Self::InvalidSetting { field, .. } => Some(field),
            Self::Repository(_) => None,
        }
    }
}

/// Reads, validates, and persists application settings over a
/// [`SettingsRepository`].
///
/// Generic over the repository so tests can use an in-memory SQLite database
/// or a double; production uses `SettingsService<SqliteSettingsRepository>`.
#[derive(Debug, Clone)]
pub struct SettingsService<R: SettingsRepository> {
    repository: R,
}

impl<R: SettingsRepository> SettingsService<R> {
    /// Creates a service backed by `repository`.
    pub fn new(repository: R) -> Self {
        Self { repository }
    }

    /// Returns the underlying repository.
    pub fn repository(&self) -> &R {
        &self.repository
    }

    /// Loads the effective settings: documented defaults overlaid with valid
    /// stored values. Missing or corrupt stored entries fall back to defaults
    /// (their values are never logged and never fail startup).
    pub async fn load(&self) -> Result<AppSettings, SettingsError> {
        let stored = self.repository.get_all().await?;
        Ok(decode_settings(&stored))
    }

    /// Validates and persists a complete settings value.
    ///
    /// Optional paths set to `None` are removed from the table so the platform
    /// default applies. Invalid settings are rejected before any write.
    pub async fn save(&self, settings: &AppSettings) -> Result<(), SettingsError> {
        validate_settings(settings)?;
        let (upserts, deletes) = encode_settings(settings);
        self.repository.apply_changes(&upserts, &deletes).await?;
        Ok(())
    }

    /// Applies a partial update: merges the patch into the current effective
    /// settings, validates the merged result, persists it atomically, and
    /// returns the resulting settings.
    ///
    /// If any value in the merged result is invalid, nothing is written and a
    /// [`SettingsError::InvalidSetting`] is returned.
    pub async fn update(&self, patch: &SettingsPatch) -> Result<AppSettings, SettingsError> {
        let current = self.load().await?;
        let merged = merge_settings(&current, patch);
        self.save(&merged).await?;
        Ok(merged)
    }
}

/// Validates application settings before they can be saved.
///
/// Checks the concurrency range, absolute/non-root paths, and closed value
/// sets (closed enums are already enforced by their Rust/serde types).
pub fn validate_settings(settings: &AppSettings) -> Result<(), SettingsError> {
    if !(MIN_CONCURRENCY..=MAX_CONCURRENCY).contains(&settings.concurrency) {
        return Err(SettingsError::invalid(
            KEY_CONCURRENCY,
            "must be between 1 and 3",
        ));
    }
    validate_optional_path(KEY_DOWNLOAD_DIR, settings.download_dir.as_deref())?;
    validate_optional_path(KEY_YT_DLP_PATH, settings.yt_dlp_path.as_deref())?;
    validate_optional_path(KEY_FFMPEG_PATH, settings.ffmpeg_path.as_deref())?;
    Ok(())
}

fn validate_optional_path(field: &'static str, value: Option<&str>) -> Result<(), SettingsError> {
    let Some(raw) = value else {
        return Ok(());
    };
    if raw.is_empty() {
        return Err(SettingsError::invalid(field, "must not be empty"));
    }
    if raw.chars().any(char::is_control) {
        return Err(SettingsError::invalid(
            field,
            "must not contain control characters",
        ));
    }
    if raw.trim() != raw {
        return Err(SettingsError::invalid(
            field,
            "must not have leading or trailing whitespace",
        ));
    }
    let path = Path::new(raw);
    if !path.is_absolute() {
        return Err(SettingsError::invalid(field, "must be an absolute path"));
    }
    if path.parent().is_none() {
        return Err(SettingsError::invalid(
            field,
            "must not be the filesystem root",
        ));
    }
    Ok(())
}

fn merge_settings(base: &AppSettings, patch: &SettingsPatch) -> AppSettings {
    let mut merged = base.clone();
    if let Some(value) = &patch.download_dir {
        merged.download_dir = value.clone();
    }
    if let Some(value) = patch.default_quality {
        merged.default_quality = value;
    }
    if let Some(value) = patch.concurrency {
        merged.concurrency = value;
    }
    if let Some(value) = patch.language {
        merged.language = value;
    }
    if let Some(value) = patch.theme {
        merged.theme = value;
    }
    if let Some(value) = patch.notifications_enabled {
        merged.notifications_enabled = value;
    }
    if let Some(value) = &patch.yt_dlp_path {
        merged.yt_dlp_path = value.clone();
    }
    if let Some(value) = &patch.ffmpeg_path {
        merged.ffmpeg_path = value.clone();
    }
    merged
}

fn encode_settings(settings: &AppSettings) -> (BTreeMap<String, String>, Vec<String>) {
    let mut upserts = BTreeMap::new();
    let mut deletes = Vec::new();

    if let Some(path) = &settings.download_dir {
        upserts.insert(KEY_DOWNLOAD_DIR.to_owned(), path.clone());
    } else {
        deletes.push(KEY_DOWNLOAD_DIR.to_owned());
    }
    upserts.insert(
        KEY_DEFAULT_QUALITY.to_owned(),
        settings.default_quality.as_str().to_owned(),
    );
    upserts.insert(KEY_CONCURRENCY.to_owned(), settings.concurrency.to_string());
    upserts.insert(
        KEY_LANGUAGE.to_owned(),
        language_to_db(settings.language).to_owned(),
    );
    upserts.insert(KEY_THEME.to_owned(), theme_to_db(settings.theme).to_owned());
    upserts.insert(
        KEY_NOTIFICATIONS_ENABLED.to_owned(),
        bool_to_db(settings.notifications_enabled).to_owned(),
    );
    if let Some(path) = &settings.yt_dlp_path {
        upserts.insert(KEY_YT_DLP_PATH.to_owned(), path.clone());
    } else {
        deletes.push(KEY_YT_DLP_PATH.to_owned());
    }
    if let Some(path) = &settings.ffmpeg_path {
        upserts.insert(KEY_FFMPEG_PATH.to_owned(), path.clone());
    } else {
        deletes.push(KEY_FFMPEG_PATH.to_owned());
    }

    (upserts, deletes)
}

fn decode_settings(stored: &BTreeMap<String, String>) -> AppSettings {
    let mut settings = AppSettings::default();

    if let Some(raw) = stored.get(KEY_DOWNLOAD_DIR) {
        settings.download_dir = decode_path(KEY_DOWNLOAD_DIR, raw);
    }
    if let Some(raw) = stored.get(KEY_DEFAULT_QUALITY) {
        match FormatPreset::ALL
            .iter()
            .copied()
            .find(|preset| preset.as_str() == raw)
        {
            Some(preset) => settings.default_quality = preset,
            None => log_ignored_value(KEY_DEFAULT_QUALITY),
        }
    }
    if let Some(raw) = stored.get(KEY_CONCURRENCY) {
        match raw.parse::<u8>() {
            Ok(value) if (MIN_CONCURRENCY..=MAX_CONCURRENCY).contains(&value) => {
                settings.concurrency = value;
            }
            _ => log_ignored_value(KEY_CONCURRENCY),
        }
    }
    if let Some(raw) = stored.get(KEY_LANGUAGE) {
        match raw.as_str() {
            "ar" => settings.language = Language::Ar,
            "en" => settings.language = Language::En,
            _ => log_ignored_value(KEY_LANGUAGE),
        }
    }
    if let Some(raw) = stored.get(KEY_THEME) {
        match raw.as_str() {
            "system" => settings.theme = Theme::System,
            "light" => settings.theme = Theme::Light,
            "dark" => settings.theme = Theme::Dark,
            _ => log_ignored_value(KEY_THEME),
        }
    }
    if let Some(raw) = stored.get(KEY_NOTIFICATIONS_ENABLED) {
        match raw.as_str() {
            "true" => settings.notifications_enabled = true,
            "false" => settings.notifications_enabled = false,
            _ => log_ignored_value(KEY_NOTIFICATIONS_ENABLED),
        }
    }
    if let Some(raw) = stored.get(KEY_YT_DLP_PATH) {
        settings.yt_dlp_path = decode_path(KEY_YT_DLP_PATH, raw);
    }
    if let Some(raw) = stored.get(KEY_FFMPEG_PATH) {
        settings.ffmpeg_path = decode_path(KEY_FFMPEG_PATH, raw);
    }

    settings
}

fn decode_path(field: &'static str, raw: &str) -> Option<String> {
    match validate_optional_path(field, Some(raw)) {
        Ok(()) => Some(raw.to_owned()),
        Err(_) => {
            log_ignored_value(field);
            None
        }
    }
}

fn log_ignored_value(field: &'static str) {
    // Log only the key, never the stored value (paths are sensitive).
    tracing::warn!(setting = field, "ignoring invalid stored setting value");
}

const fn language_to_db(language: Language) -> &'static str {
    match language {
        Language::Ar => "ar",
        Language::En => "en",
    }
}

const fn theme_to_db(theme: Theme) -> &'static str {
    match theme {
        Theme::System => "system",
        Theme::Light => "light",
        Theme::Dark => "dark",
    }
}

const fn bool_to_db(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_applies_present_fields_and_preserves_omitted_ones() {
        let base = AppSettings {
            download_dir: Some("/home/user/Downloads/Custom".to_owned()),
            default_quality: FormatPreset::P720,
            concurrency: 3,
            language: Language::En,
            theme: Theme::Dark,
            notifications_enabled: false,
            yt_dlp_path: Some("/usr/local/bin/yt-dlp".to_owned()),
            ffmpeg_path: Some("/usr/bin/ffmpeg".to_owned()),
        };

        let merged = merge_settings(&base, &SettingsPatch::default());
        assert_eq!(merged, base);

        let merged = merge_settings(
            &base,
            &SettingsPatch {
                download_dir: Some(None),
                default_quality: Some(FormatPreset::Best),
                concurrency: Some(1),
                language: Some(Language::Ar),
                theme: Some(Theme::Light),
                notifications_enabled: Some(true),
                yt_dlp_path: Some(None),
                ffmpeg_path: None,
            },
        );
        assert_eq!(merged.download_dir, None);
        assert_eq!(merged.default_quality, FormatPreset::Best);
        assert_eq!(merged.concurrency, 1);
        assert_eq!(merged.language, Language::Ar);
        assert_eq!(merged.theme, Theme::Light);
        assert!(merged.notifications_enabled);
        assert_eq!(merged.yt_dlp_path, None);
        assert_eq!(
            merged.ffmpeg_path,
            Some("/usr/bin/ffmpeg".to_owned()),
            "omitted patch field must keep the existing value"
        );
    }

    #[test]
    fn validation_accepts_defaults_boundaries_and_valid_paths() {
        assert!(validate_settings(&AppSettings::default()).is_ok());

        for concurrency in MIN_CONCURRENCY..=MAX_CONCURRENCY {
            let settings = AppSettings {
                concurrency,
                ..AppSettings::default()
            };
            assert!(validate_settings(&settings).is_ok());
        }

        let root = std::env::temp_dir();
        let settings = AppSettings {
            download_dir: Some(root.join("FetchlyDownloads").to_string_lossy().into_owned()),
            yt_dlp_path: Some(root.join("yt-dlp").to_string_lossy().into_owned()),
            ffmpeg_path: Some(root.join("ffmpeg").to_string_lossy().into_owned()),
            ..AppSettings::default()
        };
        assert!(validate_settings(&settings).is_ok());
    }

    #[test]
    fn validation_rejects_invalid_concurrency_and_paths_with_clear_fields() {
        for concurrency in [0, 4, u8::MAX] {
            let settings = AppSettings {
                concurrency,
                ..AppSettings::default()
            };
            match validate_settings(&settings) {
                Err(SettingsError::InvalidSetting { field, reason }) => {
                    assert_eq!(field, KEY_CONCURRENCY);
                    assert!(reason.contains("between 1 and 3"));
                }
                other => panic!("expected concurrency error, got {other:?}"),
            }
        }

        let invalid_paths: [(&str, &str); 6] = [
            ("relative/path", "absolute"),
            ("", "empty"),
            ("/tmp/trailing ", "whitespace"),
            ("/tmp/with\0nul", "control"),
            ("/", "root"),
            ("   ", "whitespace"),
        ];
        for (value, expected_reason) in invalid_paths {
            let settings = AppSettings {
                download_dir: Some(value.to_owned()),
                ..AppSettings::default()
            };
            match validate_settings(&settings) {
                Err(SettingsError::InvalidSetting { field, reason }) => {
                    assert_eq!(field, KEY_DOWNLOAD_DIR);
                    assert!(
                        reason.contains(expected_reason),
                        "reason {reason:?} should mention {expected_reason:?}"
                    );
                }
                other => panic!("expected path error for {value:?}, got {other:?}"),
            }
        }

        for field in [KEY_YT_DLP_PATH, KEY_FFMPEG_PATH] {
            let mut settings = AppSettings::default();
            match field {
                KEY_YT_DLP_PATH => settings.yt_dlp_path = Some("yt-dlp".to_owned()),
                KEY_FFMPEG_PATH => settings.ffmpeg_path = Some("ffmpeg".to_owned()),
                _ => unreachable!(),
            }
            match validate_settings(&settings) {
                Err(SettingsError::InvalidSetting { field: got, .. }) => assert_eq!(got, field),
                other => panic!("expected path error for {field}, got {other:?}"),
            }
        }
    }

    #[test]
    fn encode_and_decode_use_documented_keys_and_tolerate_corrupt_values() {
        let settings = AppSettings {
            download_dir: Some("/home/user/Downloads/Fetchly".to_owned()),
            default_quality: FormatPreset::AudioM4a,
            concurrency: 3,
            language: Language::En,
            theme: Theme::Dark,
            notifications_enabled: false,
            yt_dlp_path: Some("/opt/yt-dlp".to_owned()),
            ffmpeg_path: None,
        };
        let (upserts, deletes) = encode_settings(&settings);
        assert_eq!(
            upserts.get(KEY_DOWNLOAD_DIR).map(String::as_str),
            Some("/home/user/Downloads/Fetchly")
        );
        assert_eq!(
            upserts.get(KEY_DEFAULT_QUALITY).map(String::as_str),
            Some("audioM4a")
        );
        assert_eq!(upserts.get(KEY_CONCURRENCY).map(String::as_str), Some("3"));
        assert_eq!(upserts.get(KEY_LANGUAGE).map(String::as_str), Some("en"));
        assert_eq!(upserts.get(KEY_THEME).map(String::as_str), Some("dark"));
        assert_eq!(
            upserts.get(KEY_NOTIFICATIONS_ENABLED).map(String::as_str),
            Some("false")
        );
        assert_eq!(
            upserts.get(KEY_YT_DLP_PATH).map(String::as_str),
            Some("/opt/yt-dlp")
        );
        assert_eq!(deletes, vec![KEY_FFMPEG_PATH.to_owned()]);
        assert_eq!(decode_settings(&upserts), settings);

        let mut corrupt = BTreeMap::new();
        corrupt.insert(KEY_DOWNLOAD_DIR.to_owned(), "relative".to_owned());
        corrupt.insert(KEY_DEFAULT_QUALITY.to_owned(), "8k".to_owned());
        corrupt.insert(KEY_CONCURRENCY.to_owned(), "9".to_owned());
        corrupt.insert(KEY_LANGUAGE.to_owned(), "fr".to_owned());
        corrupt.insert(KEY_THEME.to_owned(), "sepia".to_owned());
        corrupt.insert(KEY_NOTIFICATIONS_ENABLED.to_owned(), "maybe".to_owned());
        corrupt.insert(KEY_YT_DLP_PATH.to_owned(), "/".to_owned());
        corrupt.insert(KEY_FFMPEG_PATH.to_owned(), "  ".to_owned());
        corrupt.insert("unknown_future_key".to_owned(), "kept".to_owned());

        let decoded = decode_settings(&corrupt);
        assert_eq!(decoded, AppSettings::default());
    }
}
