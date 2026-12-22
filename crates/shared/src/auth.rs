//! YouTube authentication status DTOs (T-806).
//!
//! Only non-secret connection state is shared with the UI. Passwords,
//! cookies, tokens, and session credentials are never part of these DTOs and
//! are never stored in SQLite or logs.

use serde::{Deserialize, Serialize};

/// Maximum accepted length of the non-secret `connectedAt` timestamp.
pub const MAX_AUTH_TIMESTAMP_LEN: usize = 64;

/// Safe YouTube account connection status.
///
/// `connected` reflects that the user completed official YouTube sign-in in
/// the app's dedicated WebView window. The actual browser session remains in
/// the WebView's own browsing data store and is never extracted by the core.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct YouTubeAuthStatus {
    /// Whether an official YouTube sign-in session is marked connected.
    pub connected: bool,
    /// UTC ISO-8601 timestamp of when the connection was completed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connected_at: Option<String>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn status_roundtrips_camel_case_and_omits_absent_timestamp() {
        let connected = YouTubeAuthStatus {
            connected: true,
            connected_at: Some("2026-12-22T14:00:00.000Z".into()),
        };
        assert_eq!(
            serde_json::to_value(&connected).unwrap(),
            json!({
                "connected": true,
                "connectedAt": "2026-12-22T14:00:00.000Z"
            })
        );
        assert_eq!(
            serde_json::from_value::<YouTubeAuthStatus>(json!({
                "connected": true,
                "connectedAt": "2026-12-22T14:00:00.000Z"
            }))
            .unwrap(),
            connected
        );

        let disconnected = YouTubeAuthStatus::default();
        assert_eq!(
            serde_json::to_value(&disconnected).unwrap(),
            json!({ "connected": false })
        );
        let parsed: YouTubeAuthStatus =
            serde_json::from_value(json!({ "unexpected": "ignored" })).unwrap();
        assert_eq!(parsed, disconnected);
    }
}
