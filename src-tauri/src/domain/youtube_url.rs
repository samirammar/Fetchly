//! Authoritative YouTube URL parser and normalizer (T-201).
//!
//! Classification is purely textual: no network requests, redirects, or
//! metadata lookups happen here. Only exact YouTube hosts over `http`/`https`
//! are accepted, and canonical engine URLs are rebuilt from validated IDs so
//! tracking parameters (`si`, `feature`, `utm_*`, `t`, ...) never survive
//! normalization.

use fetchly_shared::media::{is_valid_playlist_id, is_valid_video_id};
use fetchly_shared::{ParsedYouTubeUrl, YouTubeUrlKind};
use url::Url;

/// Maximum accepted input length in bytes.
pub const MAX_URL_LENGTH: usize = 2048;
/// Minimum accepted playlist ID length (`[A-Za-z0-9_-]{10,64}`).
pub const MIN_PLAYLIST_ID_LENGTH: usize = 10;
/// Maximum accepted playlist ID length (`[A-Za-z0-9_-]{10,64}`).
///
/// This is stricter than the shared structural validator's upper bound (128)
/// to match the T-201 contract.
pub const MAX_PLAYLIST_ID_LENGTH: usize = 64;
/// Canonical HTTPS origin used for generated engine URLs.
pub const CANONICAL_ORIGIN: &str = "https://www.youtube.com";

/// Exact hosts accepted for full YouTube URLs (besides the `youtu.be` short
/// host).
const YOUTUBE_HOSTS: [&str; 4] = [
    "youtube.com",
    "www.youtube.com",
    "m.youtube.com",
    "music.youtube.com",
];
/// Exact short-link host.
const SHORT_HOST: &str = "youtu.be";

/// Reasons a textual input is rejected by [`parse_youtube_url`].
///
/// Error messages are static and never echo the rejected input, so they are
/// safe to expose in UI details and logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum YouTubeUrlError {
    /// The input was empty.
    #[error("URL is empty")]
    Empty,
    /// The input exceeded [`MAX_URL_LENGTH`] bytes.
    #[error("URL exceeds the maximum length of 2048 characters")]
    TooLong,
    /// The input contained whitespace or control characters.
    #[error("URL must not contain whitespace or control characters")]
    InvalidCharacters,
    /// The input could not be parsed as an absolute URL.
    #[error("URL is not a valid absolute URL")]
    Malformed,
    /// The URL scheme was not `http` or `https`.
    #[error("URL scheme must be http or https")]
    UnsupportedScheme,
    /// The URL included credentials or a non-default port.
    #[error("URL must not include credentials or a custom port")]
    UnsupportedAuthority,
    /// The host was not one of the exact supported YouTube hosts.
    #[error("URL host is not a supported YouTube domain")]
    UnsupportedHost,
    /// The host was a YouTube host but the path/query form is unsupported.
    #[error("URL does not match a supported YouTube path or query")]
    UnsupportedPath,
    /// A video URL did not include a `v` value or path ID.
    #[error("YouTube video ID is missing")]
    MissingVideoId,
    /// The video ID did not match `[A-Za-z0-9_-]{11}`.
    #[error("YouTube video ID must be 11 characters using A-Z, a-z, 0-9, _ or -")]
    InvalidVideoId,
    /// A playlist URL did not include a `list` value.
    #[error("YouTube playlist ID is missing")]
    MissingPlaylistId,
    /// The playlist ID did not match `[A-Za-z0-9_-]{10,64}`.
    #[error("YouTube playlist ID must be 10 to 64 characters using A-Z, a-z, 0-9, _ or -")]
    InvalidPlaylistId,
}

impl YouTubeUrlError {
    /// Stable non-sensitive reason identifier for logs and diagnostics.
    pub const fn reason(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::TooLong => "too_long",
            Self::InvalidCharacters => "invalid_characters",
            Self::Malformed => "malformed",
            Self::UnsupportedScheme => "unsupported_scheme",
            Self::UnsupportedAuthority => "unsupported_authority",
            Self::UnsupportedHost => "unsupported_host",
            Self::UnsupportedPath => "unsupported_path",
            Self::MissingVideoId => "missing_video_id",
            Self::InvalidVideoId => "invalid_video_id",
            Self::MissingPlaylistId => "missing_playlist_id",
            Self::InvalidPlaylistId => "invalid_playlist_id",
        }
    }
}

/// Parses and classifies a YouTube URL into a normalized [`ParsedYouTubeUrl`].
///
/// Accepted hosts are exactly `youtube.com`, `www.youtube.com`,
/// `m.youtube.com`, `music.youtube.com`, and `youtu.be` over `http`/`https`
/// with no credentials or custom port. Supported shapes:
///
/// - `watch?v=<video>[&list=<playlist>]`
/// - `youtu.be/<video>` (optional `list` query)
/// - `/shorts/<video>`, `/embed/<video>`, `/live/<video>`
/// - `/playlist?list=<playlist>`
///
/// `/live/<video>` is flagged with `is_live = true` so later steps can treat
/// it as non-downloadable. All other query parameters (tracking parameters
/// such as `si`, `feature`, `utm_*`, and `t` included) and fragments are
/// discarded because canonical URLs are rebuilt from validated IDs only.
pub fn parse_youtube_url(raw: &str) -> Result<ParsedYouTubeUrl, YouTubeUrlError> {
    if raw.is_empty() {
        return Err(YouTubeUrlError::Empty);
    }
    if raw.len() > MAX_URL_LENGTH {
        return Err(YouTubeUrlError::TooLong);
    }
    if raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(YouTubeUrlError::InvalidCharacters);
    }

    let parsed = Url::parse(raw).map_err(|_| YouTubeUrlError::Malformed)?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(YouTubeUrlError::UnsupportedScheme);
    }
    if !parsed.username().is_empty() || parsed.password().is_some() || parsed.port().is_some() {
        return Err(YouTubeUrlError::UnsupportedAuthority);
    }

    let host = parsed
        .host_str()
        .ok_or(YouTubeUrlError::Malformed)?
        .to_ascii_lowercase();

    if host == SHORT_HOST {
        return parse_short_link(&parsed);
    }
    if !YOUTUBE_HOSTS.contains(&host.as_str()) {
        return Err(YouTubeUrlError::UnsupportedHost);
    }
    parse_youtube_host_url(&parsed)
}

/// Builds the canonical HTTPS watch/download URL for a validated video ID.
pub fn canonical_video_watch_url(video_id: &str) -> Result<String, YouTubeUrlError> {
    validate_video_id(video_id)?;
    Ok(format!("{CANONICAL_ORIGIN}/watch?v={video_id}"))
}

/// Builds the canonical HTTPS playlist URL for a validated playlist ID.
pub fn canonical_playlist_url(playlist_id: &str) -> Result<String, YouTubeUrlError> {
    validate_playlist_id(playlist_id)?;
    Ok(format!("{CANONICAL_ORIGIN}/playlist?list={playlist_id}"))
}

/// Parses `youtu.be/<video>` short links.
fn parse_short_link(parsed: &Url) -> Result<ParsedYouTubeUrl, YouTubeUrlError> {
    let path = parsed.path().trim_end_matches('/');
    let id = path.strip_prefix('/').unwrap_or(path);
    if id.is_empty() {
        return Err(YouTubeUrlError::MissingVideoId);
    }
    if id.contains('/') {
        return Err(YouTubeUrlError::UnsupportedPath);
    }
    let playlist_id = list_query_value(parsed);
    build_video_result(id, playlist_id, false)
}

/// Parses URLs on the full YouTube hosts.
fn parse_youtube_host_url(parsed: &Url) -> Result<ParsedYouTubeUrl, YouTubeUrlError> {
    let path = parsed.path().trim_end_matches('/');

    if path == "/watch" {
        let video_id = parsed
            .query_pairs()
            .find(|(key, _)| key == "v")
            .map(|(_, value)| value.into_owned())
            .filter(|value| !value.is_empty())
            .ok_or(YouTubeUrlError::MissingVideoId)?;
        let playlist_id = list_query_value(parsed);
        return build_video_result(&video_id, playlist_id, false);
    }

    if path == "/playlist" {
        let playlist_id = list_query_value(parsed)
            .filter(|value| !value.is_empty())
            .ok_or(YouTubeUrlError::MissingPlaylistId)?;
        validate_playlist_id(&playlist_id)?;
        return Ok(ParsedYouTubeUrl {
            kind: YouTubeUrlKind::Playlist,
            video_id: None,
            playlist_id: Some(playlist_id.clone()),
            is_live: false,
            canonical_video_url: None,
            canonical_playlist_url: Some(canonical_playlist_url(&playlist_id)?),
        });
    }

    for (prefix, is_live) in [("/shorts/", false), ("/embed/", false), ("/live/", true)] {
        if let Some(id) = path.strip_prefix(prefix) {
            if id.is_empty() {
                return Err(YouTubeUrlError::MissingVideoId);
            }
            if id.contains('/') {
                return Err(YouTubeUrlError::UnsupportedPath);
            }
            let playlist_id = list_query_value(parsed);
            return build_video_result(id, playlist_id, is_live);
        }
    }

    if matches!(path, "/shorts" | "/embed" | "/live") {
        return Err(YouTubeUrlError::MissingVideoId);
    }

    Err(YouTubeUrlError::UnsupportedPath)
}

/// Returns the first `list` query parameter value, if present.
///
/// Validation happens in [`build_video_result`] or the playlist branch so an
/// empty/invalid value is rejected rather than silently dropped.
fn list_query_value(parsed: &Url) -> Option<String> {
    parsed
        .query_pairs()
        .find(|(key, _)| key == "list")
        .map(|(_, value)| value.into_owned())
}

fn build_video_result(
    video_id: &str,
    playlist_id: Option<String>,
    is_live: bool,
) -> Result<ParsedYouTubeUrl, YouTubeUrlError> {
    validate_video_id(video_id)?;
    let canonical_video_url = canonical_video_watch_url(video_id)?;
    let (kind, canonical_playlist_url) = match &playlist_id {
        Some(playlist_id) => {
            validate_playlist_id(playlist_id)?;
            (
                YouTubeUrlKind::VideoWithPlaylist,
                Some(canonical_playlist_url(playlist_id)?),
            )
        }
        None => (YouTubeUrlKind::Video, None),
    };

    Ok(ParsedYouTubeUrl {
        kind,
        video_id: Some(video_id.to_owned()),
        playlist_id,
        is_live,
        canonical_video_url: Some(canonical_video_url),
        canonical_playlist_url,
    })
}

fn validate_video_id(video_id: &str) -> Result<(), YouTubeUrlError> {
    if is_valid_video_id(video_id) {
        Ok(())
    } else {
        Err(YouTubeUrlError::InvalidVideoId)
    }
}

fn validate_playlist_id(playlist_id: &str) -> Result<(), YouTubeUrlError> {
    if (MIN_PLAYLIST_ID_LENGTH..=MAX_PLAYLIST_ID_LENGTH).contains(&playlist_id.len())
        && is_valid_playlist_id(playlist_id)
    {
        Ok(())
    } else {
        Err(YouTubeUrlError::InvalidPlaylistId)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIDEO_ID: &str = "dQw4w9WgXcQ";
    const PLAYLIST_ID: &str = "PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz";

    fn video_url(id: &str) -> String {
        format!("https://www.youtube.com/watch?v={id}")
    }

    fn playlist_url(id: &str) -> String {
        format!("https://www.youtube.com/playlist?list={id}")
    }

    fn assert_video(
        parsed: &ParsedYouTubeUrl,
        video_id: &str,
        playlist_id: Option<&str>,
        is_live: bool,
    ) {
        let expected_kind = if playlist_id.is_some() {
            YouTubeUrlKind::VideoWithPlaylist
        } else {
            YouTubeUrlKind::Video
        };
        assert_eq!(parsed.kind, expected_kind);
        assert_eq!(parsed.video_id.as_deref(), Some(video_id));
        assert_eq!(parsed.playlist_id.as_deref(), playlist_id);
        assert_eq!(parsed.is_live, is_live);
        assert_eq!(parsed.canonical_video_url, Some(video_url(video_id)));
        assert_eq!(parsed.canonical_playlist_url, playlist_id.map(playlist_url));
    }

    #[test]
    fn parses_all_supported_video_patterns_across_allowed_hosts() {
        let urls = [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "http://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtube.com/watch?v=dQw4w9WgXcQ",
            "https://m.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://WWW.YOUTUBE.COM/watch?v=dQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXcQ/",
            "http://youtu.be/dQw4w9WgXcQ",
            "https://www.youtube.com/shorts/dQw4w9WgXcQ",
            "https://m.youtube.com/shorts/dQw4w9WgXcQ/",
            "https://www.youtube.com/embed/dQw4w9WgXcQ",
            "https://music.youtube.com/embed/dQw4w9WgXcQ/",
        ];

        for url in urls {
            let parsed = parse_youtube_url(url).unwrap_or_else(|error| panic!("{url}: {error}"));
            assert_video(&parsed, VIDEO_ID, None, false);
        }

        let parsed = parse_youtube_url("https://youtu.be/_OBlgSz8sSM").unwrap();
        assert_video(&parsed, "_OBlgSz8sSM", None, false);
    }

    #[test]
    fn live_urls_are_flagged_as_non_downloadable() {
        for url in [
            "https://www.youtube.com/live/dQw4w9WgXcQ",
            "https://www.youtube.com/live/dQw4w9WgXcQ/",
            "https://m.youtube.com/live/dQw4w9WgXcQ?si=tracking&t=10s&feature=share",
            "http://youtube.com/live/dQw4w9WgXcQ#fragment",
        ] {
            let parsed = parse_youtube_url(url).unwrap_or_else(|error| panic!("{url}: {error}"));
            assert_video(&parsed, VIDEO_ID, None, true);
        }

        let parsed = parse_youtube_url(&format!(
            "https://www.youtube.com/live/{VIDEO_ID}?list={PLAYLIST_ID}"
        ))
        .unwrap();
        assert_video(&parsed, VIDEO_ID, Some(PLAYLIST_ID), true);
    }

    #[test]
    fn parses_playlist_only_urls_and_strips_tracking_parameters() {
        let urls = [
            format!("https://www.youtube.com/playlist?list={PLAYLIST_ID}"),
            format!("https://youtube.com/playlist/?list={PLAYLIST_ID}"),
            format!("http://m.youtube.com/playlist?list={PLAYLIST_ID}"),
            format!(
                "https://music.youtube.com/playlist?list={PLAYLIST_ID}&si=abc&feature=share&utm_source=news&utm_medium=email&utm_campaign=launch&t=12"
            ),
            format!("https://www.youtube.com/playlist?si=abc&list={PLAYLIST_ID}#top"),
        ];

        for url in urls {
            let parsed = parse_youtube_url(&url).unwrap_or_else(|error| panic!("{url}: {error}"));
            assert_eq!(parsed.kind, YouTubeUrlKind::Playlist);
            assert_eq!(parsed.video_id, None);
            assert_eq!(parsed.playlist_id.as_deref(), Some(PLAYLIST_ID));
            assert!(!parsed.is_live);
            assert_eq!(parsed.canonical_video_url, None);
            assert_eq!(
                parsed.canonical_playlist_url,
                Some(playlist_url(PLAYLIST_ID))
            );
        }
    }

    #[test]
    fn watch_url_with_playlist_canonicalizes_video_and_playlist_separately() {
        let url = format!(
            "https://www.youtube.com/watch?v={VIDEO_ID}&list={PLAYLIST_ID}&index=4&t=42s&si=abc&feature=youtu.be&utm_source=newsletter&utm_medium=email&utm_campaign=launch"
        );
        let parsed = parse_youtube_url(&url).unwrap();
        assert_video(&parsed, VIDEO_ID, Some(PLAYLIST_ID), false);
        assert_eq!(
            parsed.canonical_video_url.as_deref(),
            Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ")
        );
        assert_eq!(
            parsed.canonical_playlist_url.as_deref(),
            Some("https://www.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz")
        );

        let reordered =
            format!("https://m.youtube.com/watch?list={PLAYLIST_ID}&si=xyz&v={VIDEO_ID}");
        let parsed = parse_youtube_url(&reordered).unwrap();
        assert_video(&parsed, VIDEO_ID, Some(PLAYLIST_ID), false);

        let short_link = format!("https://youtu.be/{VIDEO_ID}?list={PLAYLIST_ID}&si=abc");
        let parsed = parse_youtube_url(&short_link).unwrap();
        assert_video(&parsed, VIDEO_ID, Some(PLAYLIST_ID), false);
    }

    #[test]
    fn strips_tracking_and_extra_parameters_from_video_urls() {
        for url in [
            format!("https://youtu.be/{VIDEO_ID}?si=abc&feature=share&utm_source=x&t=5s"),
            format!("https://youtu.be/{VIDEO_ID}?ab_channel=someone&t=42"),
            format!("https://www.youtube.com/watch?v={VIDEO_ID}&si=abc&feature=share"),
            format!("https://www.youtube.com/shorts/{VIDEO_ID}?si=abc&feature=share"),
            format!("https://www.youtube.com/embed/{VIDEO_ID}?utm_medium=social&t=1"),
        ] {
            let parsed = parse_youtube_url(&url).unwrap_or_else(|error| panic!("{url}: {error}"));
            assert_video(&parsed, VIDEO_ID, None, false);
            let canonical = parsed.canonical_video_url.unwrap();
            assert_eq!(canonical, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
            for forbidden in ["si=", "feature=", "utm_", "t=", "ab_channel", "&"] {
                assert!(
                    !canonical.contains(forbidden),
                    "canonical URL leaked {forbidden}: {canonical}"
                );
            }
        }
    }

    #[test]
    fn enforces_playlist_id_length_and_charset_boundaries() {
        let min_id = "a".repeat(MIN_PLAYLIST_ID_LENGTH);
        let max_id = "b".repeat(MAX_PLAYLIST_ID_LENGTH);
        let id_with_symbols = "PL_abc-DEF_0123456789".to_owned();
        let longer_than_task_max = "c".repeat(MAX_PLAYLIST_ID_LENGTH + 1);
        let short_id = "d".repeat(MIN_PLAYLIST_ID_LENGTH - 1);

        for id in [&min_id, &max_id, &id_with_symbols] {
            let parsed =
                parse_youtube_url(&format!("https://www.youtube.com/playlist?list={id}")).unwrap();
            assert_eq!(parsed.playlist_id.as_deref(), Some(id.as_str()));
        }

        for id in [&short_id, &longer_than_task_max, &"x".repeat(128)] {
            assert_eq!(
                parse_youtube_url(&format!("https://www.youtube.com/playlist?list={id}")),
                Err(YouTubeUrlError::InvalidPlaylistId),
                "id length {}",
                id.len()
            );
        }

        assert_eq!(
            parse_youtube_url("https://www.youtube.com/playlist?list=PL12345678!"),
            Err(YouTubeUrlError::InvalidPlaylistId)
        );
        assert_eq!(
            parse_youtube_url("https://www.youtube.com/playlist?list=PL1234%205678"),
            Err(YouTubeUrlError::InvalidPlaylistId)
        );
        assert_eq!(
            parse_youtube_url(&format!(
                "https://www.youtube.com/watch?v={VIDEO_ID}&list=short"
            )),
            Err(YouTubeUrlError::InvalidPlaylistId)
        );
        assert_eq!(
            parse_youtube_url(&format!("https://www.youtube.com/watch?v={VIDEO_ID}&list=")),
            Err(YouTubeUrlError::InvalidPlaylistId)
        );
    }

    #[test]
    fn canonical_builders_validate_ids() {
        assert_eq!(
            canonical_video_watch_url(VIDEO_ID).unwrap(),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        );
        assert_eq!(
            canonical_video_watch_url("short"),
            Err(YouTubeUrlError::InvalidVideoId)
        );
        assert_eq!(
            canonical_video_watch_url("dQw4w9WgXcQ!"),
            Err(YouTubeUrlError::InvalidVideoId)
        );

        let min_id = "a".repeat(MIN_PLAYLIST_ID_LENGTH);
        let max_id = "b".repeat(MAX_PLAYLIST_ID_LENGTH);
        assert_eq!(
            canonical_playlist_url(&min_id).unwrap(),
            format!("https://www.youtube.com/playlist?list={min_id}")
        );
        assert_eq!(
            canonical_playlist_url(&max_id).unwrap(),
            format!("https://www.youtube.com/playlist?list={max_id}")
        );
        assert_eq!(
            canonical_playlist_url(&"a".repeat(MIN_PLAYLIST_ID_LENGTH - 1)),
            Err(YouTubeUrlError::InvalidPlaylistId)
        );
        assert_eq!(
            canonical_playlist_url(&"a".repeat(MAX_PLAYLIST_ID_LENGTH + 1)),
            Err(YouTubeUrlError::InvalidPlaylistId)
        );
        assert_eq!(
            canonical_playlist_url("PL12345678!"),
            Err(YouTubeUrlError::InvalidPlaylistId)
        );
    }

    #[test]
    fn rejects_non_http_schemes() {
        let cases = [
            ("javascript:alert(1)", YouTubeUrlError::UnsupportedScheme),
            ("file:///etc/passwd", YouTubeUrlError::UnsupportedScheme),
            (
                "ftp://www.youtube.com/watch?v=dQw4w9WgXcQ",
                YouTubeUrlError::UnsupportedScheme,
            ),
            (
                "data:text/html,<script>alert(1)</script>",
                YouTubeUrlError::UnsupportedScheme,
            ),
            (
                "mailto:someone@example.com",
                YouTubeUrlError::UnsupportedScheme,
            ),
            (
                "tauri://localhost/watch?v=dQw4w9WgXcQ",
                YouTubeUrlError::UnsupportedScheme,
            ),
        ];

        for (url, expected) in cases {
            assert_eq!(parse_youtube_url(url), Err(expected), "input: {url}");
        }
    }

    #[test]
    fn rejects_spoofed_and_unexpected_hosts() {
        let spoofed = [
            "https://youtube.com.evil.com/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com.evil.com/watch?v=dQw4w9WgXcQ",
            "https://m.youtube.com.evil.com/watch?v=dQw4w9WgXcQ",
            "https://music.youtube.com.evil.com/watch?v=dQw4w9WgXcQ",
            "https://evil-youtube.com/watch?v=dQw4w9WgXcQ",
            "https://notyoutube.com/watch?v=dQw4w9WgXcQ",
            "https://youtube.co/watch?v=dQw4w9WgXcQ",
            "https://youtube.com./watch?v=dQw4w9WgXcQ",
            "https://youtu.be.evil.com/dQw4w9WgXcQ",
            "https://www.youtu.be/dQw4w9WgXcQ",
            "https://evil.com/youtube.com/watch?v=dQw4w9WgXcQ",
            "https://evil.com/?next=https://youtube.com/watch?v=dQw4w9WgXcQ",
            "https://example.com/watch?v=dQw4w9WgXcQ",
            "https://127.0.0.1/watch?v=dQw4w9WgXcQ",
            "https://[::1]/watch?v=dQw4w9WgXcQ",
        ];

        for url in spoofed {
            assert_eq!(
                parse_youtube_url(url),
                Err(YouTubeUrlError::UnsupportedHost),
                "input: {url}"
            );
        }
    }

    #[test]
    fn rejects_credentials_custom_ports_and_malformed_input() {
        let authority_cases = [
            "https://user:pass@youtube.com/watch?v=dQw4w9WgXcQ",
            "https://user@youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtube.com@evil.com/watch?v=dQw4w9WgXcQ",
            "https://youtube.com:8443/watch?v=dQw4w9WgXcQ",
            "https://youtu.be:8443/dQw4w9WgXcQ",
        ];
        for url in authority_cases {
            assert_eq!(
                parse_youtube_url(url),
                Err(YouTubeUrlError::UnsupportedAuthority),
                "input: {url}"
            );
        }

        assert_eq!(parse_youtube_url(""), Err(YouTubeUrlError::Empty));
        assert_eq!(
            parse_youtube_url("   "),
            Err(YouTubeUrlError::InvalidCharacters)
        );
        assert_eq!(
            parse_youtube_url(" https://youtube.com/watch?v=dQw4w9WgXcQ"),
            Err(YouTubeUrlError::InvalidCharacters)
        );
        assert_eq!(
            parse_youtube_url("https://youtube.com/watch?v=dQw4w9WgXcQ\n"),
            Err(YouTubeUrlError::InvalidCharacters)
        );
        assert_eq!(
            parse_youtube_url("https://youtube.com/watch?v=dQw4w9WgXcQ\u{0}"),
            Err(YouTubeUrlError::InvalidCharacters)
        );

        for malformed in [
            "not-a-url",
            "www.youtube.com/watch?v=dQw4w9WgXcQ",
            "//www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://",
        ] {
            assert_eq!(
                parse_youtube_url(malformed),
                Err(YouTubeUrlError::Malformed),
                "input: {malformed}"
            );
        }

        let too_long = format!(
            "https://www.youtube.com/watch?v={VIDEO_ID}&x={}",
            "a".repeat(MAX_URL_LENGTH)
        );
        assert_eq!(parse_youtube_url(&too_long), Err(YouTubeUrlError::TooLong));
    }

    #[test]
    fn rejects_unsupported_paths_and_missing_or_invalid_ids() {
        let path_cases = [
            "https://www.youtube.com/",
            "https://youtube.com/feed/trending",
            "https://www.youtube.com/channel/UC1234567890",
            "https://www.youtube.com/watch/extra?v=dQw4w9WgXcQ",
            "https://www.youtube.com/shorts/dQw4w9WgXcQ/extra",
            "https://www.youtube.com/embed/dQw4w9WgXcQ/extra",
            "https://www.youtube.com/live/dQw4w9WgXcQ/extra",
            "https://youtu.be/dQw4w9WgXcQ/extra",
        ];
        for url in path_cases {
            assert_eq!(
                parse_youtube_url(url),
                Err(YouTubeUrlError::UnsupportedPath),
                "input: {url}"
            );
        }

        let missing_video_cases = [
            "https://www.youtube.com/watch",
            "https://www.youtube.com/watch?si=abc",
            "https://www.youtube.com/watch?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz",
            "https://www.youtube.com/watch?v=",
            "https://www.youtube.com/watch?v=&si=abc",
            "https://www.youtube.com/shorts",
            "https://www.youtube.com/shorts/",
            "https://www.youtube.com/embed",
            "https://www.youtube.com/embed/",
            "https://www.youtube.com/live",
            "https://www.youtube.com/live/",
            "https://youtu.be/",
            "https://youtu.be///",
        ];
        for url in missing_video_cases {
            assert_eq!(
                parse_youtube_url(url),
                Err(YouTubeUrlError::MissingVideoId),
                "input: {url}"
            );
        }

        let missing_playlist_cases = [
            "https://www.youtube.com/playlist",
            "https://www.youtube.com/playlist?si=abc",
            "https://www.youtube.com/playlist?list=",
            "https://m.youtube.com/playlist/",
        ];
        for url in missing_playlist_cases {
            assert_eq!(
                parse_youtube_url(url),
                Err(YouTubeUrlError::MissingPlaylistId),
                "input: {url}"
            );
        }

        let invalid_video_cases = [
            "https://www.youtube.com/watch?v=short",
            "https://www.youtube.com/watch?v=dQw4w9WgXc",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQx",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ!",
            "https://www.youtube.com/shorts/short",
            "https://www.youtube.com/embed/short",
            "https://www.youtube.com/live/short",
            "https://youtu.be/short",
            "https://youtu.be/watch?v=dQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXcQ!",
            "https://youtu.be/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz",
        ];
        for url in invalid_video_cases {
            assert_eq!(
                parse_youtube_url(url),
                Err(YouTubeUrlError::InvalidVideoId),
                "input: {url}"
            );
        }
    }

    #[test]
    fn error_messages_and_reasons_are_static_and_clear() {
        let errors = [
            YouTubeUrlError::Empty,
            YouTubeUrlError::TooLong,
            YouTubeUrlError::InvalidCharacters,
            YouTubeUrlError::Malformed,
            YouTubeUrlError::UnsupportedScheme,
            YouTubeUrlError::UnsupportedAuthority,
            YouTubeUrlError::UnsupportedHost,
            YouTubeUrlError::UnsupportedPath,
            YouTubeUrlError::MissingVideoId,
            YouTubeUrlError::InvalidVideoId,
            YouTubeUrlError::MissingPlaylistId,
            YouTubeUrlError::InvalidPlaylistId,
        ];
        let mut reasons = std::collections::BTreeSet::new();
        for error in errors {
            assert!(!error.to_string().is_empty());
            let reason = error.reason();
            assert!(!reason.is_empty());
            assert!(
                reason
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte == b'_'),
                "reason must be snake_case: {reason}"
            );
            assert!(reasons.insert(reason), "duplicate reason: {reason}");
        }
    }
}
