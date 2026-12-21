//! Media metadata DTOs: videos, playlists, search results, and quality
//! presets.
//!
//! These types never contain raw `yt-dlp` format objects. Adapters derive the
//! small set of available quality indicators described here.

use serde::{Deserialize, Serialize};

/// Exact length of a YouTube video ID (ASCII letters, digits, `_`, `-`).
pub const VIDEO_ID_LENGTH: usize = 11;

/// Maximum accepted length of a YouTube playlist ID.
pub const MAX_PLAYLIST_ID_LENGTH: usize = 128;

/// Returns `true` when `value` has the shape of a YouTube video ID.
///
/// This is a structural check only; existence is verified by the metadata
/// adapter.
pub fn is_valid_video_id(value: &str) -> bool {
    value.len() == VIDEO_ID_LENGTH
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// Returns `true` when `value` has the shape of a YouTube playlist ID.
///
/// Structural check only; empty values, control characters, and overly long
/// values are rejected.
pub fn is_valid_playlist_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_PLAYLIST_ID_LENGTH
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// Download quality preset offered by the UI and understood by the core.
///
/// Serialized values are `best`, `1080p`, `720p`, `480p`, `360p`, and
/// `audioM4a`. Video presets mean "up to this height", never a guarantee of
/// the exact resolution (fallback to a lower available height may occur).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum FormatPreset {
    /// Best available muxed result (height is not constrained).
    #[default]
    Best,
    /// Up to 1080p video + audio in MP4.
    #[serde(rename = "1080p")]
    P1080,
    /// Up to 720p video + audio in MP4.
    #[serde(rename = "720p")]
    P720,
    /// Up to 480p video + audio in MP4.
    #[serde(rename = "480p")]
    P480,
    /// Up to 360p video + audio in MP4.
    #[serde(rename = "360p")]
    P360,
    /// Audio-only M4A (no video stream).
    AudioM4a,
}

/// T-304 names this type `QualityPreset`; both names refer to the same enum.
pub type QualityPreset = FormatPreset;

impl FormatPreset {
    /// All presets in UI display order (highest video quality first, audio
    /// only last).
    pub const ALL: [Self; 6] = [
        Self::Best,
        Self::P1080,
        Self::P720,
        Self::P480,
        Self::P360,
        Self::AudioM4a,
    ];

    /// Stable wire/database string for the preset.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Best => "best",
            Self::P1080 => "1080p",
            Self::P720 => "720p",
            Self::P480 => "480p",
            Self::P360 => "360p",
            Self::AudioM4a => "audioM4a",
        }
    }

    /// `true` when the preset selects an audio-only stream.
    pub const fn is_audio_only(self) -> bool {
        matches!(self, Self::AudioM4a)
    }

    /// Maximum video height in pixels for video presets; `None` for `best`
    /// (unconstrained) and audio-only.
    pub const fn max_height(self) -> Option<u16> {
        match self {
            Self::Best | Self::AudioM4a => None,
            Self::P1080 => Some(1080),
            Self::P720 => Some(720),
            Self::P480 => Some(480),
            Self::P360 => Some(360),
        }
    }
}

/// Availability state of a video for viewing/downloading.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum VideoStatus {
    /// A normal public video that may be watched and downloaded.
    #[default]
    Available,
    /// Currently live; v1 rejects live streams for download.
    Live,
    /// Scheduled premiere/live event not started yet.
    Scheduled,
    /// Unavailable/private/deleted/blocked; no bypass is attempted.
    Unavailable,
}

/// Metadata for a single YouTube video.
///
/// Contains only normalized fields and derived quality indicators; raw engine
/// format details stay inside `src-tauri/src/adapters/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoInfo {
    /// YouTube video ID (11 characters). Validated before use.
    pub id: String,
    /// Video title as returned by the engine.
    #[serde(default)]
    pub title: String,
    /// Channel/uploader display name; `None` when the engine did not provide
    /// one or the field is missing in older/partial payloads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// Duration in whole seconds; `None` for live/scheduled/unknown duration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_seconds: Option<u32>,
    /// Thumbnail URL built by the core from the video ID
    /// (`https://i.ytimg.com/vi/<id>/hqdefault.jpg`), never an arbitrary
    /// engine-provided URL. `None` when no thumbnail is available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail_url: Option<String>,
    /// Downloadability/lifecycle status. Defaults to available when omitted.
    #[serde(default)]
    pub status: VideoStatus,
    /// Video heights (pixels) actually offered for this video; `None` is never
    /// fabricated. Empty when no video stream is available.
    #[serde(default)]
    pub available_heights: Vec<u16>,
    /// `true` when an audio-only M4A stream can be downloaded.
    #[serde(default)]
    pub audio_only_available: bool,
    /// `true` when at least one offered video quality requires muxing separate
    /// video and audio streams with FFmpeg.
    #[serde(default)]
    pub requires_muxing: bool,
}

/// One entry in a playlist, preserving the original playlist order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistEntry {
    /// Video ID; `None` for deleted/unavailable entries where the source does
    /// not expose an ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_id: Option<String>,
    /// 1-based original position in the playlist (matches yt-dlp's
    /// `playlist_index` and the `001 - ...` numbering in download planning).
    pub index: u32,
    /// Entry title; empty string when the source provides none.
    #[serde(default)]
    pub title: String,
    /// Channel/uploader name for this entry; `None` when omitted by flat
    /// playlist metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// Duration in whole seconds; `None` when omitted or unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_seconds: Option<u32>,
    /// `false` for deleted/private/missing-ID entries that cannot be played or
    /// downloaded. Defaults to `true` when omitted.
    #[serde(default = "default_true")]
    pub available: bool,
    /// Short, UI-safe reason why the entry is unavailable (for example
    /// `deleted` or `private`). `None` when available or no reason was given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable_reason: Option<String>,
}

fn default_true() -> bool {
    true
}

/// Metadata and flat entry list for a YouTube playlist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistInfo {
    /// YouTube playlist ID.
    pub id: String,
    /// Playlist title; empty string when omitted.
    #[serde(default)]
    pub title: String,
    /// Playlist channel/uploader; `None` when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// Total item count reported by the source. May be greater than
    /// `entries.len()` when the adapter caps the returned entries.
    #[serde(default)]
    pub item_count: u32,
    /// Entries in original playlist order.
    #[serde(default)]
    pub entries: Vec<PlaylistEntry>,
}

/// One compact YouTube search result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    /// YouTube video ID (validated before use).
    pub video_id: String,
    /// Video title; empty string when omitted.
    #[serde(default)]
    pub title: String,
    /// Channel/uploader name; `None` when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// Duration in whole seconds; `None` when omitted/unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_seconds: Option<u32>,
    /// Thumbnail URL built by the core from the video ID; `None` when no
    /// thumbnail is available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail_url: Option<String>,
}

/// Classification of a parsed YouTube input URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum YouTubeUrlKind {
    /// A video URL without a playlist.
    Video,
    /// A playlist-only URL (`/playlist?list=<id>`).
    Playlist,
    /// A video URL that also references a playlist (`watch?v=<id>&list=<id>`).
    VideoWithPlaylist,
}

/// Normalized classification of a YouTube URL produced by the core parser
/// (T-201) and returned to the UI for input handling.
///
/// Canonical URLs are rebuilt from the validated IDs only, using
/// `https://www.youtube.com`; tracking parameters are never preserved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedYouTubeUrl {
    /// Classification derived from the parsed IDs.
    pub kind: YouTubeUrlKind,
    /// 11-character video ID, when the URL identifies a video.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_id: Option<String>,
    /// Playlist ID, when the URL references a playlist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playlist_id: Option<String>,
    /// `true` for `/live/<id>` URLs, which v1 treats as non-downloadable.
    #[serde(default)]
    pub is_live: bool,
    /// Canonical HTTPS watch/download URL
    /// (`https://www.youtube.com/watch?v=<id>`); `None` for playlist-only input.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical_video_url: Option<String>,
    /// Canonical HTTPS playlist URL
    /// (`https://www.youtube.com/playlist?list=<id>`); `None` when no
    /// playlist ID is present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical_playlist_url: Option<String>,
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn validates_video_and_playlist_ids() {
        assert!(is_valid_video_id("dQw4w9WgXcQ"));
        assert!(is_valid_video_id("_OBlgSz8sSM"));
        assert!(!is_valid_video_id("too-short"));
        assert!(!is_valid_video_id("dQw4w9WgXcQ!"));
        assert!(!is_valid_video_id("dQw4w9WgXcQx"));

        assert!(is_valid_playlist_id("PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz"));
        assert!(!is_valid_playlist_id(""));
        assert!(!is_valid_playlist_id("has space"));
        assert!(!is_valid_playlist_id(
            &"a".repeat(MAX_PLAYLIST_ID_LENGTH + 1)
        ));
    }

    #[test]
    fn preset_wire_values_and_helpers_are_stable() {
        let expected = [
            (FormatPreset::Best, "best", None, false),
            (FormatPreset::P1080, "1080p", Some(1080), false),
            (FormatPreset::P720, "720p", Some(720), false),
            (FormatPreset::P480, "480p", Some(480), false),
            (FormatPreset::P360, "360p", Some(360), false),
            (FormatPreset::AudioM4a, "audioM4a", None, true),
        ];
        for (preset, wire, height, audio_only) in expected {
            assert_eq!(
                serde_json::to_string(&preset).unwrap(),
                format!("\"{wire}\"")
            );
            assert_eq!(preset.as_str(), wire);
            assert_eq!(preset.max_height(), height);
            assert_eq!(preset.is_audio_only(), audio_only);
            let roundtrip: FormatPreset = serde_json::from_str(&format!("\"{wire}\"")).unwrap();
            assert_eq!(roundtrip, preset);
        }
        assert_eq!(FormatPreset::default(), FormatPreset::Best);
        assert_eq!(FormatPreset::ALL.len(), 6);
        assert_eq!(QualityPreset::P720, FormatPreset::P720);
    }

    #[test]
    fn video_info_roundtrips_with_camel_case_and_tolerates_extra_fields() {
        let info = VideoInfo {
            id: "dQw4w9WgXcQ".into(),
            title: "Example video".into(),
            channel: Some("Example channel".into()),
            duration_seconds: Some(213),
            thumbnail_url: Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg".into()),
            status: VideoStatus::Available,
            available_heights: vec![1080, 720, 480, 360],
            audio_only_available: true,
            requires_muxing: true,
        };
        let value = serde_json::to_value(&info).unwrap();
        assert_eq!(value["channel"], "Example channel");
        assert_eq!(value["durationSeconds"], 213);
        assert_eq!(
            value["thumbnailUrl"],
            info.thumbnail_url.as_deref().unwrap()
        );
        assert_eq!(value["availableHeights"], json!([1080, 720, 480, 360]));
        assert_eq!(value["audioOnlyAvailable"], true);
        assert_eq!(value["requiresMuxing"], true);
        let roundtrip: VideoInfo = serde_json::from_value(value).unwrap();
        assert_eq!(roundtrip, info);

        // Missing optional fields and unknown extra fields must be tolerated.
        let minimal: VideoInfo = serde_json::from_value(json!({
            "id": "dQw4w9WgXcQ",
            "title": "Minimal",
            "formats": [{"format_id": "raw"}],
            "extraField": true
        }))
        .unwrap();
        assert_eq!(minimal.channel, None);
        assert_eq!(minimal.duration_seconds, None);
        assert_eq!(minimal.thumbnail_url, None);
        assert_eq!(minimal.status, VideoStatus::Available);
        assert!(minimal.available_heights.is_empty());
        assert!(!minimal.audio_only_available);
    }

    #[test]
    fn video_status_serializes_camel_case() {
        for (status, wire) in [
            (VideoStatus::Available, "available"),
            (VideoStatus::Live, "live"),
            (VideoStatus::Scheduled, "scheduled"),
            (VideoStatus::Unavailable, "unavailable"),
        ] {
            assert_eq!(
                serde_json::to_value(status).unwrap(),
                Value::String(wire.into())
            );
            let parsed: VideoStatus = serde_json::from_value(Value::String(wire.into())).unwrap();
            assert_eq!(parsed, status);
        }
    }

    #[test]
    fn playlist_roundtrips_and_handles_unavailable_entries() {
        let playlist = PlaylistInfo {
            id: "PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz".into(),
            title: "Public Domain Short Films".into(),
            channel: Some("Example uploader".into()),
            item_count: 3,
            entries: vec![
                PlaylistEntry {
                    video_id: Some("dQw4w9WgXcQ".into()),
                    index: 1,
                    title: "First".into(),
                    channel: Some("Uploader".into()),
                    duration_seconds: Some(213),
                    available: true,
                    unavailable_reason: None,
                },
                PlaylistEntry {
                    video_id: None,
                    index: 2,
                    title: "[Deleted video]".into(),
                    channel: None,
                    duration_seconds: None,
                    available: false,
                    unavailable_reason: Some("deleted".into()),
                },
                PlaylistEntry {
                    video_id: Some("_OBlgSz8sSM".into()),
                    index: 3,
                    title: "Third".into(),
                    channel: None,
                    duration_seconds: None,
                    available: true,
                    unavailable_reason: None,
                },
            ],
        };
        let value = serde_json::to_value(&playlist).unwrap();
        assert_eq!(value["itemCount"], 3);
        assert_eq!(value["entries"][1]["videoId"], Value::Null);
        assert_eq!(value["entries"][1]["available"], false);
        assert_eq!(value["entries"][1]["unavailableReason"], "deleted");
        let roundtrip: PlaylistInfo = serde_json::from_value(value).unwrap();
        assert_eq!(roundtrip, playlist);

        // Tolerant of omitted optional fields; `available` defaults to true.
        let partial: PlaylistInfo = serde_json::from_value(json!({
            "id": "PL123",
            "items": [1, 2],
            "entries": [{"index": 4, "title": "Entry"}]
        }))
        .unwrap();
        assert_eq!(partial.title, "");
        assert!(partial.entries[0].available);
        assert_eq!(partial.entries[0].video_id, None);
    }

    #[test]
    fn search_result_roundtrips_and_tolerates_missing_optional_fields() {
        let result = SearchResult {
            video_id: "dQw4w9WgXcQ".into(),
            title: "Example".into(),
            channel: Some("Channel".into()),
            duration_seconds: Some(213),
            thumbnail_url: Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg".into()),
        };
        let value = serde_json::to_value(&result).unwrap();
        assert_eq!(value["videoId"], "dQw4w9WgXcQ");
        assert_eq!(value["durationSeconds"], 213);
        assert_eq!(
            value["thumbnailUrl"],
            result.thumbnail_url.as_deref().unwrap()
        );
        assert_eq!(
            serde_json::from_value::<SearchResult>(value).unwrap(),
            result
        );

        let sparse: SearchResult =
            serde_json::from_value(json!({"videoId": "dQw4w9WgXcQ", "unknown": 1})).unwrap();
        assert_eq!(sparse.title, "");
        assert_eq!(sparse.channel, None);
        assert_eq!(sparse.duration_seconds, None);
        assert_eq!(sparse.thumbnail_url, None);
    }

    #[test]
    fn parsed_youtube_url_roundtrips_with_camel_case_and_omits_absent_fields() {
        let parsed = ParsedYouTubeUrl {
            kind: YouTubeUrlKind::VideoWithPlaylist,
            video_id: Some("dQw4w9WgXcQ".into()),
            playlist_id: Some("PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz".into()),
            is_live: false,
            canonical_video_url: Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ".into()),
            canonical_playlist_url: Some(
                "https://www.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz".into(),
            ),
        };
        let value = serde_json::to_value(&parsed).unwrap();
        assert_eq!(value["kind"], "videoWithPlaylist");
        assert_eq!(value["videoId"], "dQw4w9WgXcQ");
        assert_eq!(value["playlistId"], "PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz");
        assert_eq!(value["isLive"], false);
        assert_eq!(
            value["canonicalVideoUrl"],
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        );
        assert_eq!(
            serde_json::from_value::<ParsedYouTubeUrl>(value).unwrap(),
            parsed
        );

        for (kind, wire) in [
            (YouTubeUrlKind::Video, "video"),
            (YouTubeUrlKind::Playlist, "playlist"),
            (YouTubeUrlKind::VideoWithPlaylist, "videoWithPlaylist"),
        ] {
            assert_eq!(
                serde_json::to_value(kind).unwrap(),
                Value::String(wire.into())
            );
        }

        let playlist_only = ParsedYouTubeUrl {
            kind: YouTubeUrlKind::Playlist,
            video_id: None,
            playlist_id: Some("PL1234567890".into()),
            is_live: false,
            canonical_video_url: None,
            canonical_playlist_url: Some(
                "https://www.youtube.com/playlist?list=PL1234567890".into(),
            ),
        };
        let value = serde_json::to_value(&playlist_only).unwrap();
        assert!(value.get("videoId").is_none());
        assert!(value.get("canonicalVideoUrl").is_none());
        assert_eq!(value["kind"], "playlist");
        assert_eq!(value["isLive"], false);
    }
}
