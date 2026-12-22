//! Safe application update DTOs shared between the core and the UI (T-801).
//!
//! The core validates and sanitizes every field before returning it. Download
//! URLs, signatures, raw update-manifest JSON, and plugin/network error text are
//! intentionally absent from these DTOs.

use serde::{Deserialize, Serialize};

/// Maximum number of Unicode scalar values kept in sanitized release notes.
pub const MAX_UPDATE_NOTES_CHARS: usize = 4000;

/// Safe summary of an available Fetchly update returned by `update_check`.
///
/// Only returned when the remote version is newer than the running app version.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateInfo {
    /// Version of the running application.
    pub current_version: String,
    /// Validated available version announced by the update endpoint.
    pub version: String,
    /// Sanitized, bounded release notes (plain text), when provided.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// Sanitized publication date string from the manifest, when valid.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published_at: Option<String>,
}

/// Result of an explicitly approved and completed update installation.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateInstallResult {
    /// Version that was downloaded, verified, and installed.
    pub version: String,
    /// Whether installation completed successfully.
    pub installed: bool,
    /// Whether the application must be restarted to run the new version.
    pub restart_required: bool,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn update_info_roundtrips_with_camel_case_and_omits_absent_optionals() {
        let info = UpdateInfo {
            current_version: "1.0.0".into(),
            version: "1.1.0".into(),
            notes: Some("Fixes and improvements.".into()),
            published_at: Some("2026-12-22T00:00:00Z".into()),
        };
        let value = serde_json::to_value(&info).unwrap();
        assert_eq!(
            value,
            json!({
                "currentVersion": "1.0.0",
                "version": "1.1.0",
                "notes": "Fixes and improvements.",
                "publishedAt": "2026-12-22T00:00:00Z"
            })
        );
        let parsed: UpdateInfo = serde_json::from_value(value).unwrap();
        assert_eq!(parsed, info);

        let minimal = UpdateInfo {
            current_version: "1.0.0".into(),
            version: "1.1.0".into(),
            notes: None,
            published_at: None,
        };
        let value = serde_json::to_value(&minimal).unwrap();
        assert_eq!(
            value,
            json!({ "currentVersion": "1.0.0", "version": "1.1.0" })
        );
        assert!(value.get("notes").is_none());
        assert!(value.get("publishedAt").is_none());
    }

    #[test]
    fn update_dtos_tolerate_missing_and_extra_fields() {
        let parsed: UpdateInfo = serde_json::from_value(json!({
            "version": "1.2.0",
            "extraField": "/etc/secret"
        }))
        .unwrap();
        assert_eq!(parsed.current_version, "");
        assert_eq!(parsed.version, "1.2.0");
        assert_eq!(parsed.notes, None);
        assert_eq!(parsed.published_at, None);

        let result = UpdateInstallResult {
            version: "1.2.0".into(),
            installed: true,
            restart_required: true,
        };
        let value = serde_json::to_value(&result).unwrap();
        assert_eq!(
            value,
            json!({
                "version": "1.2.0",
                "installed": true,
                "restartRequired": true
            })
        );
        let parsed: UpdateInstallResult = serde_json::from_value(json!({
            "version": "1.2.0",
            "installed": true,
            "restartRequired": true,
            "downloadUrl": "https://evil.example/file"
        }))
        .unwrap();
        assert_eq!(parsed, result);
    }

    #[test]
    fn default_dtos_are_empty_and_safe() {
        let info = UpdateInfo::default();
        assert!(info.current_version.is_empty());
        assert!(info.version.is_empty());
        assert!(info.notes.is_none());
        assert!(info.published_at.is_none());
        let result = UpdateInstallResult::default();
        assert!(!result.installed);
        assert!(!result.restart_required);
        assert!(result.version.is_empty());
        assert_eq!(MAX_UPDATE_NOTES_CHARS, 4000);
    }
}
