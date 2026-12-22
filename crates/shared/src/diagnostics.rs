//! Privacy-safe diagnostics DTO shared between the core and the About page
//! (T-605).
//!
//! The DTO intentionally has no fields for file paths, usernames, titles,
//! queries, cookies, tokens, or log contents. Engine entries carry only the
//! availability state, sanitized version, and stable warning key.

use serde::{Deserialize, Serialize};

use crate::app::AppInfo;
use crate::settings::{EngineInfo, EngineState};

/// Safe status/version summary for one external engine.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DiagnosticsEngine {
    /// Discovery/version state (`available`, `missing`, or `notExecutable`).
    pub state: EngineState,
    /// Sanitized version token reported by the binary, when available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Stable UI-safe warning key (the same keys shown in Settings).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

impl From<&EngineInfo> for DiagnosticsEngine {
    fn from(info: &EngineInfo) -> Self {
        Self {
            state: info.state,
            version: info.version.clone(),
            warning: info.warning.clone(),
        }
    }
}

/// Result of the `diagnostics_info` IPC command.
///
/// The core sanitizes every string field and bounds the report before it is
/// returned; the `report` field is already safe to copy and share.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DiagnosticsInfo {
    /// Application name, version, and identifier.
    pub app: AppInfo,
    /// `yt-dlp` availability/version summary (no executable path).
    pub yt_dlp: DiagnosticsEngine,
    /// `FFmpeg` availability/version summary (no executable path).
    pub ffmpeg: DiagnosticsEngine,
    /// Operating system family (`linux`, `windows`, …).
    pub os: String,
    /// CPU architecture (`x86_64`, `aarch64`, …).
    pub arch: String,
    /// Operating system version when available; never a machine/user path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub os_version: Option<String>,
    /// Safe WebView runtime version when available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub webview: Option<String>,
    /// Sanitized, bounded, copy-ready plain-text diagnostics report.
    pub report: String,
}

impl Default for DiagnosticsInfo {
    fn default() -> Self {
        Self {
            app: AppInfo {
                name: String::new(),
                version: String::new(),
                identifier: String::new(),
            },
            yt_dlp: DiagnosticsEngine::default(),
            ffmpeg: DiagnosticsEngine::default(),
            os: String::new(),
            arch: String::new(),
            os_version: None,
            webview: None,
            report: String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn sample_engine(path: &str) -> EngineInfo {
        EngineInfo {
            state: EngineState::Available,
            version: Some("2026.12.12".into()),
            path: Some(path.into()),
            warning: Some("yt_dlp_version_old".into()),
        }
    }

    #[test]
    fn diagnostics_engine_conversion_drops_paths_and_preserves_status() {
        let info = sample_engine("/home/alice/bin/yt-dlp");
        let engine = DiagnosticsEngine::from(&info);
        assert_eq!(engine.state, EngineState::Available);
        assert_eq!(engine.version, info.version);
        assert_eq!(engine.warning.as_deref(), Some("yt_dlp_version_old"));
        let value = serde_json::to_value(&engine).unwrap();
        assert_eq!(value["state"], "available");
        assert!(value.get("path").is_none());
        assert!(!serde_json::to_string(&value).unwrap().contains("alice"));
    }

    #[test]
    fn diagnostics_info_roundtrips_with_camel_case_and_omits_absent_optionals() {
        let info = DiagnosticsInfo {
            app: AppInfo {
                name: "Fetchly".into(),
                version: "1.0.0".into(),
                identifier: "com.samirammar.fetchly".into(),
            },
            yt_dlp: DiagnosticsEngine {
                state: EngineState::Available,
                version: Some("2026.12.12".into()),
                warning: None,
            },
            ffmpeg: DiagnosticsEngine {
                state: EngineState::Missing,
                version: None,
                warning: None,
            },
            os: "linux".into(),
            arch: "x86_64".into(),
            os_version: Some("6.8.0".into()),
            webview: None,
            report: "Fetchly diagnostics\nApp: Fetchly 1.0.0".into(),
        };
        let value = serde_json::to_value(&info).unwrap();
        assert_eq!(value["app"]["name"], "Fetchly");
        assert_eq!(value["ytDlp"]["state"], "available");
        assert_eq!(value["ytDlp"]["version"], "2026.12.12");
        assert_eq!(value["ffmpeg"]["state"], "missing");
        assert_eq!(value["osVersion"], "6.8.0");
        assert!(value["ffmpeg"].get("version").is_none());
        assert!(value.get("webview").is_none());
        assert_eq!(value["report"], info.report);

        let parsed: DiagnosticsInfo = serde_json::from_value(value).unwrap();
        assert_eq!(parsed, info);
    }

    #[test]
    fn diagnostics_info_tolerates_partial_and_extra_fields() {
        let parsed: DiagnosticsInfo = serde_json::from_value(json!({
            "app": {
                "name": "Fetchly",
                "version": "1.0.0",
                "identifier": "com.samirammar.fetchly"
            },
            "os": "windows",
            "extraField": true
        }))
        .unwrap();
        assert_eq!(parsed.app.name, "Fetchly");
        assert_eq!(parsed.os, "windows");
        assert_eq!(parsed.arch, "");
        assert_eq!(parsed.yt_dlp, DiagnosticsEngine::default());
        assert_eq!(parsed.ffmpeg.state, EngineState::Missing);
        assert_eq!(parsed.os_version, None);
        assert_eq!(parsed.webview, None);
        assert_eq!(parsed.report, "");
    }
}
