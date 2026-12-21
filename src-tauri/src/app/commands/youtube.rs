//! Thin YouTube URL classification IPC command (T-201).
//!
//! All parsing, validation, and normalization live in
//! [`crate::domain::youtube_url`]; this handler only delegates and maps errors
//! into UI-safe [`ApiError`] values.

use fetchly_shared::{ApiError, ParsedYouTubeUrl};

use crate::domain::youtube_url::parse_youtube_url as parse_url;

/// Tauri command name: classify and normalize a YouTube URL
/// (`parse_youtube_url`). The UI invokes it with `{ "url": "..." }`.
pub const COMMAND_PARSE_YOUTUBE_URL: &str = "parse_youtube_url";

/// Classifies and normalizes a YouTube URL through the domain parser.
pub fn classify_youtube_url(url: &str) -> Result<ParsedYouTubeUrl, ApiError> {
    parse_url(url).map_err(ApiError::from)
}

/// Parses a pasted YouTube URL into a normalized classification for the UI.
#[tauri::command]
pub fn parse_youtube_url(url: String) -> Result<ParsedYouTubeUrl, ApiError> {
    classify_youtube_url(&url)
}

#[cfg(test)]
mod tests {
    use fetchly_shared::{ErrorCode, YouTubeUrlKind};

    use super::*;

    #[test]
    fn command_name_matches_the_ui_ipc_contract() {
        assert_eq!(COMMAND_PARSE_YOUTUBE_URL, "parse_youtube_url");
    }

    #[test]
    fn command_returns_the_shared_camel_case_classification() {
        let parsed = parse_youtube_url(
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz&si=tracking&t=42s"
                .into(),
        )
        .unwrap();

        assert_eq!(parsed.kind, YouTubeUrlKind::VideoWithPlaylist);
        assert_eq!(
            serde_json::to_value(&parsed).unwrap(),
            serde_json::json!({
                "kind": "videoWithPlaylist",
                "videoId": "dQw4w9WgXcQ",
                "playlistId": "PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz",
                "isLive": false,
                "canonicalVideoUrl": "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
                "canonicalPlaylistUrl": "https://www.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz"
            })
        );
    }

    #[test]
    fn command_rejects_invalid_urls_with_safe_api_errors() {
        let raw = "https://youtube.com.evil.com/watch?v=dQw4w9WgXcQ&secret=raw-value";
        let error = parse_youtube_url(raw.into()).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidUrl);
        assert_eq!(error.message_key, "invalid_url");
        assert_eq!(error.suggested_action_key, "action_fix_input");
        assert_eq!(
            error.details.as_deref(),
            Some("url: URL host is not a supported YouTube domain")
        );
        let serialized = serde_json::to_string(&error).unwrap();
        assert!(!serialized.contains("evil.com"));
        assert!(!serialized.contains("secret"));
        assert!(!serialized.contains("raw-value"));

        let error = parse_youtube_url("javascript:alert(1)".into()).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidUrl);
        assert_eq!(
            error.details.as_deref(),
            Some("url: URL scheme must be http or https")
        );
    }

    #[test]
    fn classify_helper_returns_playlist_only_and_live_classifications() {
        let playlist = classify_youtube_url(
            "https://music.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz&si=x",
        )
        .unwrap();
        assert_eq!(playlist.kind, YouTubeUrlKind::Playlist);
        assert_eq!(playlist.video_id, None);
        assert_eq!(
            playlist.canonical_playlist_url.as_deref(),
            Some("https://www.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz")
        );

        let live = classify_youtube_url("https://youtu.be/dQw4w9WgXcQ").unwrap();
        assert_eq!(live.kind, YouTubeUrlKind::Video);
        assert!(!live.is_live);

        let live_path = classify_youtube_url("https://www.youtube.com/live/dQw4w9WgXcQ").unwrap();
        assert!(live_path.is_live);
    }
}
