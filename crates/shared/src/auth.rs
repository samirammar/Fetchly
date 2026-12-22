//! YouTube authentication status DTOs (T-806, D-071).
//!
//! Only non-secret connection state and the signed-in display name shown in
//! the account card are shared with the UI. Passwords, cookies, tokens, email
//! addresses, and session credentials are never part of these DTOs and are
//! never stored in SQLite or logs.

use serde::{Deserialize, Serialize};

/// Maximum accepted length of the non-secret `connectedAt` timestamp.
pub const MAX_AUTH_TIMESTAMP_LEN: usize = 64;
/// Maximum accepted length of the signed-in account display name in Unicode
/// scalar values.
pub const MAX_AUTH_ACCOUNT_NAME_CHARS: usize = 80;

/// Returns `true` for Unicode bidirectional formatting controls that could
/// visually reorder surrounding interface text.
pub fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch as u32,
        0x061C | 0x200E | 0x200F | 0x202A..=0x202E | 0x2066..=0x2069
    )
}

/// Validates a sanitized YouTube account display name.
///
/// Valid names are non-empty, trimmed, bounded, and free of control
/// characters, bidirectional formatting controls, and line/paragraph
/// separators. Unicode letters, Arabic, emoji, and regular internal spaces
/// are preserved.
pub fn is_valid_auth_account_name(value: &str) -> bool {
    let count = value.chars().count();
    count > 0
        && count <= MAX_AUTH_ACCOUNT_NAME_CHARS
        && value.trim() == value
        && !value.chars().any(|ch| {
            ch.is_control() || is_bidi_control(ch) || matches!(ch, '\u{2028}' | '\u{2029}')
        })
}

/// Safe YouTube account connection status.
///
/// `connected` reflects that the user completed official YouTube sign-in in
/// the app's dedicated WebView window. The actual browser session remains in
/// the WebView's own browsing data store and is never extracted by the core.
/// `account_name` is the optional display name returned by YouTube for the
/// signed-in account (never the email address or credentials).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct YouTubeAuthStatus {
    /// Whether an official YouTube sign-in session is marked connected.
    pub connected: bool,
    /// UTC ISO-8601 timestamp of when the connection was completed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connected_at: Option<String>,
    /// Sanitized display name of the signed-in YouTube account, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_name: Option<String>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn status_roundtrips_camel_case_and_omits_absent_optional_fields() {
        let connected = YouTubeAuthStatus {
            connected: true,
            connected_at: Some("2026-12-22T14:00:00.000Z".into()),
            account_name: Some("Sami Creator".into()),
        };
        assert_eq!(
            serde_json::to_value(&connected).unwrap(),
            json!({
                "connected": true,
                "connectedAt": "2026-12-22T14:00:00.000Z",
                "accountName": "Sami Creator"
            })
        );
        assert_eq!(
            serde_json::from_value::<YouTubeAuthStatus>(json!({
                "connected": true,
                "connectedAt": "2026-12-22T14:00:00.000Z",
                "accountName": "Sami Creator"
            }))
            .unwrap(),
            connected
        );

        let connected_without_name = YouTubeAuthStatus {
            connected: true,
            connected_at: Some("2026-12-22T14:00:00.000Z".into()),
            account_name: None,
        };
        assert_eq!(
            serde_json::to_value(&connected_without_name).unwrap(),
            json!({
                "connected": true,
                "connectedAt": "2026-12-22T14:00:00.000Z"
            })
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

    #[test]
    fn account_name_validation_allows_unicode_and_rejects_unsafe_names() {
        for valid in [
            "Sami Creator",
            "قناة سامي التعليمية",
            "Sami 🎬 Creator",
            "A",
        ] {
            assert!(
                is_valid_auth_account_name(valid),
                "expected valid account name: {valid}"
            );
        }
        let max = "a".repeat(MAX_AUTH_ACCOUNT_NAME_CHARS);
        assert!(is_valid_auth_account_name(&max));

        for invalid in [
            String::new(),
            " ".into(),
            " leading".into(),
            "trailing ".into(),
            "line\nbreak".into(),
            "tab\tname".into(),
            "bidi\u{202E}override".into(),
            "zero\u{200F}width".into(),
            "next\u{2028}line".into(),
            "a".repeat(MAX_AUTH_ACCOUNT_NAME_CHARS + 1),
        ] {
            assert!(
                !is_valid_auth_account_name(&invalid),
                "expected invalid account name: {invalid:?}"
            );
        }
    }
}
