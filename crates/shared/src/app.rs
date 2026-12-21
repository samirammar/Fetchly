//! Application identity DTOs shared between the core and the UI (T-105).

use serde::{Deserialize, Serialize};

/// Basic application metadata returned by the `app_info` IPC command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    /// Human-readable application name.
    pub name: String,
    /// Application version reported by the core/Tauri bundle.
    pub version: String,
    /// Stable Tauri application identifier.
    pub identifier: String,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn app_info_roundtrips_with_camel_case_fields() {
        let info = AppInfo {
            name: "Fetchly".into(),
            version: "0.1.0".into(),
            identifier: "com.samirammar.fetchly".into(),
        };
        let value = serde_json::to_value(&info).unwrap();
        assert_eq!(
            value,
            json!({
                "name": "Fetchly",
                "version": "0.1.0",
                "identifier": "com.samirammar.fetchly"
            })
        );

        let parsed: AppInfo = serde_json::from_value(json!({
            "name": "Fetchly",
            "version": "0.1.0",
            "identifier": "com.samirammar.fetchly",
            "extra": true
        }))
        .unwrap();
        assert_eq!(parsed, info);
        assert!(serde_json::from_value::<AppInfo>(json!({"name": "Fetchly"})).is_err());
    }
}
