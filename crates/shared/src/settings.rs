//! Application settings and engine status DTOs.

use serde::{Deserialize, Deserializer, Serialize};

use crate::media::FormatPreset;

/// Minimum allowed concurrent download jobs.
pub const MIN_CONCURRENCY: u8 = 1;
/// Maximum allowed concurrent download jobs.
pub const MAX_CONCURRENCY: u8 = 3;
/// Default concurrent download jobs.
pub const DEFAULT_CONCURRENCY: u8 = 2;

/// UI language; serialized as `ar` or `en`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Language {
    /// Arabic (default UI language, RTL).
    #[default]
    Ar,
    /// English (LTR).
    En,
}

/// UI theme; serialized as `system`, `light`, or `dark`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    /// Follow the operating system preference (default).
    #[default]
    System,
    /// Light theme.
    Light,
    /// Dark theme.
    Dark,
}

/// User-configurable application settings.
///
/// Unknown fields are ignored and missing fields fall back to
/// [`AppSettings::default`]. Validation (absolute download directory,
/// concurrency range, closed enums, engine path checks) is enforced by the
/// core in T-104, not in this serde-only crate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    /// Absolute download directory. `None` means "use the platform default",
    /// which the core resolves to `<user Downloads>/Fetchly` without creating
    /// the folder eagerly. The UI never receives a path to send back without
    /// validation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub download_dir: Option<String>,
    /// Default quality preselected in the quality dialog.
    pub default_quality: FormatPreset,
    /// Maximum number of concurrent downloads (`1..=3`).
    pub concurrency: u8,
    /// UI language (`ar` default, `en`).
    pub language: Language,
    /// UI theme (`system` default, `light`, `dark`).
    pub theme: Theme,
    /// Whether optional completion/failure notifications are enabled.
    pub notifications_enabled: bool,
    /// Optional custom `yt-dlp` path; `None` means discover on `PATH`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub yt_dlp_path: Option<String>,
    /// Optional custom `FFmpeg` path; `None` means discover on `PATH`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ffmpeg_path: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            download_dir: None,
            default_quality: FormatPreset::Best,
            concurrency: DEFAULT_CONCURRENCY,
            language: Language::Ar,
            theme: Theme::System,
            notifications_enabled: true,
            yt_dlp_path: None,
            ffmpeg_path: None,
        }
    }
}

/// Partial settings update used by the core's settings service and IPC.
///
/// Every field is optional: omitted fields stay unchanged. Nullable settings
/// (`downloadDir`, `ytDlpPath`, `ffmpegPath`) use a double option so a JSON
/// `null` explicitly resets the value to its default (platform download folder
/// or `PATH` discovery), while an omitted field leaves it unchanged. Values
/// are validated by the core (T-104) before anything is persisted.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SettingsPatch {
    /// New absolute download directory; `null` resets to platform default.
    #[serde(
        default,
        deserialize_with = "deserialize_nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub download_dir: Option<Option<String>>,
    /// New default quality preset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_quality: Option<FormatPreset>,
    /// New concurrency value (`1..=3`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub concurrency: Option<u8>,
    /// New UI language.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
    /// New UI theme.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<Theme>,
    /// New notifications toggle.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notifications_enabled: Option<bool>,
    /// New absolute `yt-dlp` path; `null` resets to `PATH` discovery.
    #[serde(
        default,
        deserialize_with = "deserialize_nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub yt_dlp_path: Option<Option<String>>,
    /// New absolute `FFmpeg` path; `null` resets to `PATH` discovery.
    #[serde(
        default,
        deserialize_with = "deserialize_nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub ffmpeg_path: Option<Option<String>>,
}

/// Distinguishes an omitted field (`None` before deserializing) from a field
/// explicitly set to JSON `null` (`Some(None)`).
fn deserialize_nullable<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// Availability state of an external engine binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum EngineState {
    /// Binary was found, is executable, and answered a version probe.
    Available,
    /// Binary was not found in the configured path or on `PATH`.
    #[default]
    Missing,
    /// A path exists but the binary is not executable or is invalid.
    NotExecutable,
}

/// Status details for a single external engine (`yt-dlp` or `FFmpeg`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct EngineInfo {
    /// Discovery result; defaults to `missing` when omitted.
    pub state: EngineState,
    /// Version string reported by the binary; `None` when missing/unknown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Resolved executable path (core-managed); `None` when missing/unknown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Optional UI-safe warning (for example a missing optional runtime);
    /// `None` when there is nothing to report.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

impl EngineInfo {
    /// Convenience constructor for a missing engine.
    pub fn missing() -> Self {
        Self::default()
    }
}

/// Combined status of both external engines shown in Settings/About.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct EngineStatus {
    /// `yt-dlp` discovery/version status.
    pub yt_dlp: EngineInfo,
    /// `FFmpeg` discovery/version status.
    pub ffmpeg: EngineInfo,
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn default_settings_match_documented_defaults() {
        let settings = AppSettings::default();
        assert_eq!(settings.download_dir, None);
        assert_eq!(settings.default_quality, FormatPreset::Best);
        assert_eq!(settings.concurrency, DEFAULT_CONCURRENCY);
        assert_eq!(settings.language, Language::Ar);
        assert_eq!(settings.theme, Theme::System);
        assert!(settings.notifications_enabled);
        assert_eq!(settings.yt_dlp_path, None);
        assert_eq!(settings.ffmpeg_path, None);
        assert_eq!((MIN_CONCURRENCY, MAX_CONCURRENCY), (1, 3));
    }

    #[test]
    fn settings_roundtrip_with_camel_case_and_omitted_defaults() {
        let settings = AppSettings {
            download_dir: Some("/home/user/Downloads/Fetchly".into()),
            default_quality: FormatPreset::P1080,
            concurrency: 3,
            language: Language::En,
            theme: Theme::Dark,
            notifications_enabled: false,
            yt_dlp_path: Some("/usr/local/bin/yt-dlp".into()),
            ffmpeg_path: Some("/usr/bin/ffmpeg".into()),
        };
        let value = serde_json::to_value(&settings).unwrap();
        assert_eq!(value["downloadDir"], "/home/user/Downloads/Fetchly");
        assert_eq!(value["defaultQuality"], "1080p");
        assert_eq!(value["concurrency"], 3);
        assert_eq!(value["language"], "en");
        assert_eq!(value["theme"], "dark");
        assert_eq!(value["notificationsEnabled"], false);
        assert_eq!(value["ytDlpPath"], "/usr/local/bin/yt-dlp");
        assert_eq!(value["ffmpegPath"], "/usr/bin/ffmpeg");
        assert_eq!(
            serde_json::from_value::<AppSettings>(value).unwrap(),
            settings
        );

        let defaults_value = serde_json::to_value(AppSettings::default()).unwrap();
        assert!(defaults_value.get("downloadDir").is_none());
        assert!(defaults_value.get("ytDlpPath").is_none());
    }

    #[test]
    fn settings_tolerate_missing_and_extra_fields() {
        let parsed: AppSettings = serde_json::from_value(json!({
            "concurrency": 1,
            "language": "en",
            "legacyFlag": true
        }))
        .unwrap();
        assert_eq!(parsed.concurrency, 1);
        assert_eq!(parsed.language, Language::En);
        assert_eq!(parsed.theme, Theme::System);
        assert_eq!(parsed.default_quality, FormatPreset::Best);
        assert_eq!(parsed.download_dir, None);
        assert!(parsed.notifications_enabled);
    }

    #[test]
    fn language_and_theme_values_are_closed_lowercase_sets() {
        for (language, wire) in [(Language::Ar, "ar"), (Language::En, "en")] {
            assert_eq!(
                serde_json::to_value(language).unwrap(),
                Value::String(wire.into())
            );
        }
        for (theme, wire) in [
            (Theme::System, "system"),
            (Theme::Light, "light"),
            (Theme::Dark, "dark"),
        ] {
            assert_eq!(
                serde_json::to_value(theme).unwrap(),
                Value::String(wire.into())
            );
        }
        assert!(serde_json::from_value::<Language>(json!("fr")).is_err());
        assert!(serde_json::from_value::<Theme>(json!("sepia")).is_err());
    }

    #[test]
    fn settings_patch_distinguishes_omitted_fields_from_explicit_null() {
        let omitted: SettingsPatch = serde_json::from_value(json!({})).unwrap();
        assert_eq!(omitted, SettingsPatch::default());
        assert_eq!(omitted.concurrency, None);
        assert_eq!(omitted.download_dir, None);

        let cleared: SettingsPatch = serde_json::from_value(json!({
            "downloadDir": null,
            "ytDlpPath": null,
            "ffmpegPath": null
        }))
        .unwrap();
        assert_eq!(cleared.download_dir, Some(None));
        assert_eq!(cleared.yt_dlp_path, Some(None));
        assert_eq!(cleared.ffmpeg_path, Some(None));
        assert_eq!(cleared.concurrency, None);

        let partial: SettingsPatch = serde_json::from_value(json!({
            "downloadDir": "/home/user/Downloads/Fetchly",
            "defaultQuality": "720p",
            "concurrency": 3,
            "language": "en",
            "theme": "dark",
            "notificationsEnabled": false,
            "ytDlpPath": "/usr/local/bin/yt-dlp",
            "ignoredField": true
        }))
        .unwrap();
        assert_eq!(
            partial.download_dir,
            Some(Some("/home/user/Downloads/Fetchly".into()))
        );
        assert_eq!(partial.default_quality, Some(FormatPreset::P720));
        assert_eq!(partial.concurrency, Some(3));
        assert_eq!(partial.language, Some(Language::En));
        assert_eq!(partial.theme, Some(Theme::Dark));
        assert_eq!(partial.notifications_enabled, Some(false));
        assert_eq!(
            partial.yt_dlp_path,
            Some(Some("/usr/local/bin/yt-dlp".into()))
        );
        assert_eq!(partial.ffmpeg_path, None);

        let serialized = serde_json::to_value(SettingsPatch {
            download_dir: Some(None),
            theme: Some(Theme::Dark),
            ..SettingsPatch::default()
        })
        .unwrap();
        assert_eq!(serialized, json!({"downloadDir": null, "theme": "dark"}));
        let empty = serde_json::to_value(SettingsPatch::default()).unwrap();
        assert_eq!(empty, json!({}));
    }

    #[test]
    fn settings_patch_rejects_unknown_closed_values() {
        assert!(serde_json::from_value::<SettingsPatch>(json!({"language": "fr"})).is_err());
        assert!(serde_json::from_value::<SettingsPatch>(json!({"theme": "sepia"})).is_err());
        assert!(serde_json::from_value::<SettingsPatch>(json!({"defaultQuality": "4k"})).is_err());
        assert!(serde_json::from_value::<SettingsPatch>(json!({"concurrency": -1})).is_err());
        assert!(serde_json::from_value::<SettingsPatch>(json!({"concurrency": 300})).is_err());
    }

    #[test]
    fn engine_status_roundtrips_and_tolerates_partial_payloads() {
        let status = EngineStatus {
            yt_dlp: EngineInfo {
                state: EngineState::Available,
                version: Some("2026.12.12".into()),
                path: Some("/usr/bin/yt-dlp".into()),
                warning: Some("javascript_runtime_missing".into()),
            },
            ffmpeg: EngineInfo {
                state: EngineState::Available,
                version: Some("8.1.3".into()),
                path: Some("/usr/bin/ffmpeg".into()),
                warning: None,
            },
        };
        let value = serde_json::to_value(&status).unwrap();
        assert_eq!(value["ytDlp"]["state"], "available");
        assert_eq!(value["ytDlp"]["version"], "2026.12.12");
        assert_eq!(value["ffmpeg"]["warning"], Value::Null);
        assert_eq!(
            serde_json::from_value::<EngineStatus>(value).unwrap(),
            status
        );

        let partial: EngineStatus = serde_json::from_value(json!({
            "ytDlp": {"state": "notExecutable", "path": "/tmp/yt-dlp"},
            "extra": 1
        }))
        .unwrap();
        assert_eq!(partial.yt_dlp.state, EngineState::NotExecutable);
        assert_eq!(partial.yt_dlp.version, None);
        assert_eq!(partial.ffmpeg.state, EngineState::Missing);
        assert_eq!(partial.ffmpeg, EngineInfo::missing());
    }
}
