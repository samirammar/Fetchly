//! Watch page state machine and pure helpers (T-206).
//!
//! Everything in this module is free of DOM/async dependencies so the
//! loading/ready/error transitions, stale-response race handling, thumbnail
//! allow-listing, URL destination mapping, and user-facing error text can be
//! unit-tested on the host toolchain.

use fetchly_shared::media::{VideoInfo, VideoStatus, is_valid_video_id};
use fetchly_shared::{ApiError, ErrorCode, ParsedYouTubeUrl};

use crate::app::router::is_valid_playlist_route_id;

/// Returns `true` when a playlist ID from route/query state matches the T-201
/// playlist ID contract (10–64 `[A-Za-z0-9_-]`).
pub fn is_valid_watch_playlist_id(value: &str) -> bool {
    is_valid_playlist_route_id(value)
}

/// A metadata fetch request with its monotonic race-tracking ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchRequest {
    /// Validated 11-character video ID to fetch.
    pub video_id: String,
    /// Monotonic generation ID used to discard stale responses.
    pub request_id: u64,
}

/// State of the watch page's metadata fetch for the active route target.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum WatchLoadState {
    /// No video ID in the route (bare `#/watch`).
    #[default]
    NoVideo,
    /// Metadata request in flight for `video_id`.
    Loading {
        /// Requested validated video ID.
        video_id: String,
        /// Generation ID of the in-flight request.
        request_id: u64,
    },
    /// Metadata loaded successfully.
    Ready {
        /// Requested validated video ID.
        video_id: String,
        /// Generation ID that produced this data.
        request_id: u64,
        /// Normalized metadata from the core.
        info: VideoInfo,
    },
    /// Metadata loading failed with a safe API error.
    Error {
        /// Requested validated video ID.
        video_id: String,
        /// Generation ID that produced this error.
        request_id: u64,
        /// UI-safe error from the core or IPC wrapper.
        error: ApiError,
    },
}

impl WatchLoadState {
    /// Video ID this state belongs to, if any.
    pub fn video_id(&self) -> Option<&str> {
        match self {
            Self::NoVideo => None,
            Self::Loading { video_id, .. }
            | Self::Ready { video_id, .. }
            | Self::Error { video_id, .. } => Some(video_id),
        }
    }

    /// Whether a metadata request is currently in flight.
    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading { .. })
    }
}

/// Pure state machine for watch metadata loading, rapid video switching, and
/// retries.
///
/// Every new target or retry increments a monotonic request ID. Completions
/// carrying an older ID (or arriving while the route has moved to another
/// video/no video) are ignored so stale metadata can never overwrite or race
/// the active video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchStateMachine {
    next_request_id: u64,
    state: WatchLoadState,
}

impl Default for WatchStateMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl WatchStateMachine {
    /// Creates an idle state machine (bare watch route).
    pub fn new() -> Self {
        Self {
            next_request_id: 0,
            state: WatchLoadState::NoVideo,
        }
    }

    /// Current load state.
    pub fn state(&self) -> &WatchLoadState {
        &self.state
    }

    /// Applies a route video target.
    ///
    /// Returns a new request when the target differs from the current state's
    /// video. Re-selecting the same target keeps the current state (and any
    /// in-flight request). Selecting `None` (or an invalid ID defensively)
    /// resets to [`WatchLoadState::NoVideo`] and invalidates in-flight work.
    pub fn select_video(&mut self, target: Option<&str>) -> Option<WatchRequest> {
        let target = target.filter(|video_id| is_valid_video_id(video_id));
        if self.state.video_id() == target {
            return None;
        }
        self.next_request_id = self.next_request_id.saturating_add(1);
        match target {
            Some(video_id) => {
                let request_id = self.next_request_id;
                let video_id = video_id.to_string();
                self.state = WatchLoadState::Loading {
                    video_id: video_id.clone(),
                    request_id,
                };
                Some(WatchRequest {
                    video_id,
                    request_id,
                })
            }
            None => {
                self.state = WatchLoadState::NoVideo;
                None
            }
        }
    }

    /// Starts a fresh request for the currently selected video (Retry).
    pub fn retry(&mut self) -> Option<WatchRequest> {
        let video_id = self.state.video_id()?.to_string();
        self.next_request_id = self.next_request_id.saturating_add(1);
        let request_id = self.next_request_id;
        self.state = WatchLoadState::Loading {
            video_id: video_id.clone(),
            request_id,
        };
        Some(WatchRequest {
            video_id,
            request_id,
        })
    }

    /// Applies a fetch completion. Returns `true` only when the completion
    /// belongs to the active in-flight request; stale completions leave the
    /// state untouched and return `false`.
    pub fn complete(&mut self, request_id: u64, result: Result<VideoInfo, ApiError>) -> bool {
        let video_id = match &self.state {
            WatchLoadState::Loading {
                video_id,
                request_id: active,
            } if *active == request_id => video_id.clone(),
            _ => return false,
        };

        match result {
            Ok(info) if info.id == video_id => {
                self.state = WatchLoadState::Ready {
                    video_id,
                    request_id,
                    info,
                };
            }
            Ok(_) => {
                // Defensive: the core adapter verifies the requested ID, but a
                // mismatched payload must never be shown as this video's info.
                self.state = WatchLoadState::Error {
                    video_id,
                    request_id,
                    error: ApiError::new(ErrorCode::EngineParseError),
                };
            }
            Err(error) => {
                self.state = WatchLoadState::Error {
                    video_id,
                    request_id,
                    error,
                };
            }
        }
        true
    }
}

/// A normalized URL-bar destination derived from a parsed YouTube URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UrlDestination {
    /// Open the watch page for a video, preserving an optional playlist ID.
    Watch {
        /// Validated video ID.
        video_id: String,
        /// Validated optional playlist ID from the input URL.
        playlist_id: Option<String>,
    },
    /// Open the playlist route for a playlist-only URL.
    Playlist {
        /// Validated playlist ID.
        playlist_id: String,
    },
}

/// Converts a parsed YouTube URL into a navigation destination.
pub fn destination_from_parsed(parsed: &ParsedYouTubeUrl) -> Result<UrlDestination, ErrorCode> {
    if let Some(video_id) = parsed
        .video_id
        .as_deref()
        .filter(|video_id| is_valid_video_id(video_id))
    {
        let playlist_id = parsed
            .playlist_id
            .as_deref()
            .filter(|playlist_id| is_valid_watch_playlist_id(playlist_id))
            .map(str::to_string);
        return Ok(UrlDestination::Watch {
            video_id: video_id.to_string(),
            playlist_id,
        });
    }
    if let Some(playlist_id) = parsed
        .playlist_id
        .as_deref()
        .filter(|playlist_id| is_valid_watch_playlist_id(playlist_id))
    {
        return Ok(UrlDestination::Playlist {
            playlist_id: playlist_id.to_string(),
        });
    }
    Err(ErrorCode::InvalidUrl)
}

/// Message shown when the URL bar is submitted with no input.
pub const EMPTY_URL_MESSAGE: &str = "Enter a YouTube video or playlist link first.";

/// Trims an URL-bar input and rejects empty submissions.
pub fn normalize_url_input(raw: &str) -> Result<String, &'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        Err(EMPTY_URL_MESSAGE)
    } else {
        Ok(trimmed.to_string())
    }
}

/// Formats a duration in seconds as `m:ss` or `h:mm:ss`.
pub fn format_duration(seconds: Option<u32>) -> String {
    match seconds {
        None => "Not available".to_string(),
        Some(total) => {
            let hours = total / 3600;
            let minutes = (total % 3600) / 60;
            let secs = total % 60;
            if hours > 0 {
                format!("{hours}:{minutes:02}:{secs:02}")
            } else {
                format!("{minutes}:{secs:02}")
            }
        }
    }
}

/// Short label for a video's lifecycle status.
pub const fn status_label(status: VideoStatus) -> &'static str {
    match status {
        VideoStatus::Available => "Available",
        VideoStatus::Live => "Live now",
        VideoStatus::Scheduled => "Scheduled",
        VideoStatus::Unavailable => "Unavailable",
    }
}

/// Clear explanation for non-available video statuses.
pub const fn status_notice(status: VideoStatus) -> Option<&'static str> {
    match status {
        VideoStatus::Available => None,
        VideoStatus::Live => Some(
            "This stream is live. You can watch it here, but live streams can't be downloaded in v1.",
        ),
        VideoStatus::Scheduled => {
            Some("This premiere or live event hasn't started yet. Check back when it's available.")
        }
        VideoStatus::Unavailable => Some(
            "This video is private, deleted, or otherwise unavailable. Fetchly doesn't bypass restrictions.",
        ),
    }
}

/// CSS modifier class for the status badge.
pub const fn status_css_class(status: VideoStatus) -> &'static str {
    match status {
        VideoStatus::Available => "watch-status-available",
        VideoStatus::Live => "watch-status-live",
        VideoStatus::Scheduled => "watch-status-scheduled",
        VideoStatus::Unavailable => "watch-status-unavailable",
    }
}

/// Why the watch page's Download button is disabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadDisabledReason {
    /// Live streams are not downloadable in v1.
    Live,
    /// Scheduled premieres/events are not downloadable before they start.
    Scheduled,
    /// The video is unavailable and restrictions are never bypassed.
    Unavailable,
    /// The core reported no downloadable video or audio-only format.
    NoFormats,
    /// The T-307 quality dialog is not wired yet.
    NotWired,
}

impl DownloadDisabledReason {
    /// Visible explanation shown next to the disabled Download button.
    pub const fn message(self) -> &'static str {
        match self {
            Self::Live => "Live streams can't be downloaded in v1.",
            Self::Scheduled => {
                "Scheduled premieres can't be downloaded until they become available."
            }
            Self::Unavailable => "This video is unavailable and can't be downloaded.",
            Self::NoFormats => "No downloadable formats were reported for this video.",
            Self::NotWired => {
                "Quality selection and downloads are connected in T-307, so downloading is disabled for now."
            }
        }
    }
}

/// Determines why the Download button is disabled, or `None` when it can open
/// the quality dialog. Even when a handler exists, live/scheduled/unavailable
/// videos and videos with no reported formats remain disabled.
pub fn download_disabled_reason(
    info: &VideoInfo,
    has_handler: bool,
) -> Option<DownloadDisabledReason> {
    match info.status {
        VideoStatus::Live => Some(DownloadDisabledReason::Live),
        VideoStatus::Scheduled => Some(DownloadDisabledReason::Scheduled),
        VideoStatus::Unavailable => Some(DownloadDisabledReason::Unavailable),
        VideoStatus::Available => {
            // Mirror the T-304 availability rule: at least one positive video
            // height or an audio-only M4A stream is required.
            let has_positive_height = info.available_heights.iter().any(|height| *height > 0);
            if !has_positive_height && !info.audio_only_available {
                Some(DownloadDisabledReason::NoFormats)
            } else if !has_handler {
                Some(DownloadDisabledReason::NotWired)
            } else {
                None
            }
        }
    }
}

/// Whether the Download button can be enabled for this video.
pub fn download_enabled(info: &VideoInfo, has_handler: bool) -> bool {
    download_disabled_reason(info, has_handler).is_none()
}

/// Formats the available video heights for the information panel.
pub fn format_available_heights(heights: &[u16]) -> String {
    if heights.is_empty() {
        "No video qualities reported".to_string()
    } else {
        heights
            .iter()
            .map(|height| format!("{height}p"))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Label for audio-only availability.
pub const fn audio_only_label(info: &VideoInfo) -> &'static str {
    if info.audio_only_available {
        "Audio-only M4A available"
    } else {
        "Audio-only M4A unavailable"
    }
}

/// Note about muxing when at least one quality requires FFmpeg.
pub const fn muxing_note(info: &VideoInfo) -> Option<&'static str> {
    if info.requires_muxing {
        Some("Some video qualities mux separate video and audio streams with FFmpeg.")
    } else {
        None
    }
}

/// Human-readable title with a fallback for empty metadata.
pub fn display_title(info: &VideoInfo) -> &str {
    let trimmed = info.title.trim();
    if trimmed.is_empty() {
        "Untitled video"
    } else {
        trimmed
    }
}

/// Human-readable channel name with a fallback.
pub fn display_channel(info: &VideoInfo) -> &str {
    info.channel
        .as_deref()
        .map(str::trim)
        .filter(|channel| !channel.is_empty())
        .unwrap_or("Unknown channel")
}

/// Accepts only `https://i.ytimg.com/vi/<videoId>/<safe filename>` thumbnails
/// belonging to the requested video ID. All other URLs are rejected before
/// ever reaching `img src`.
pub fn sanitized_thumbnail_url(video_id: &str, candidate: Option<&str>) -> Option<String> {
    if !is_valid_video_id(video_id) {
        return None;
    }
    let url = candidate?.trim();
    let rest = url.strip_prefix("https://i.ytimg.com/vi/")?;
    let (path_id, filename) = rest.split_once('/')?;
    if path_id != video_id {
        return None;
    }
    if filename.is_empty()
        || filename.contains('/')
        || filename.contains('?')
        || filename.contains('#')
        || filename.contains("..")
    {
        return None;
    }
    if !filename
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return None;
    }
    Some(url.to_string())
}

/// Short English title for a metadata/IPC error (placeholder until T-602).
pub const fn error_title(code: ErrorCode) -> &'static str {
    match code {
        ErrorCode::InvalidInput | ErrorCode::InvalidUrl => {
            "That link isn't a supported YouTube URL."
        }
        ErrorCode::NotFound => "This item wasn't found.",
        ErrorCode::VideoUnavailable => "This video is unavailable.",
        ErrorCode::VideoPrivate => "This video is private.",
        ErrorCode::VideoDeleted => "This video was deleted.",
        ErrorCode::GeoBlocked => "This video isn't available in your region.",
        ErrorCode::LiveUnsupported => "Live downloads aren't supported in v1.",
        ErrorCode::PlaylistEmpty => "This playlist has no entries.",
        ErrorCode::PlaylistUnavailable => "This playlist isn't available.",
        ErrorCode::Network => "Couldn't reach YouTube.",
        ErrorCode::EngineTimeout => "YouTube took too long to respond.",
        ErrorCode::Canceled => "The request was canceled.",
        ErrorCode::EngineNotInstalled => "yt-dlp isn't installed or configured.",
        ErrorCode::FfmpegNotInstalled => "FFmpeg isn't installed or configured.",
        ErrorCode::EngineNotExecutable => "The engine program couldn't be run.",
        ErrorCode::EngineProcessFailed => "The metadata engine stopped unexpectedly.",
        ErrorCode::EngineParseError => "The video information couldn't be read.",
        ErrorCode::EngineIoError => "The engine couldn't be started.",
        ErrorCode::YoutubeSignInRequired => "YouTube requires sign-in for this video.",
        ErrorCode::DiskFull => "There isn't enough disk space.",
        ErrorCode::PermissionDenied => "Access was denied.",
        ErrorCode::FileExists => "A file with that name already exists.",
        ErrorCode::PathOutsideRoot => "The destination path isn't allowed.",
        ErrorCode::DuplicateDownload => "This video is already downloading or saved.",
        ErrorCode::InvalidStateTransition => "That action isn't allowed right now.",
        ErrorCode::DatabaseError | ErrorCode::SettingsInvalid | ErrorCode::Internal => {
            "Something went wrong."
        }
    }
}

/// Guidance line for a metadata/IPC error (placeholder until T-405/T-602).
pub const fn error_guidance(code: ErrorCode) -> &'static str {
    match code {
        ErrorCode::InvalidInput | ErrorCode::InvalidUrl => {
            "Paste a link from youtube.com or youtu.be."
        }
        ErrorCode::NotFound => "It may have been removed. Try another video.",
        ErrorCode::VideoUnavailable
        | ErrorCode::VideoPrivate
        | ErrorCode::VideoDeleted
        | ErrorCode::GeoBlocked => "Try another video. Fetchly doesn't bypass restrictions.",
        ErrorCode::LiveUnsupported => "You can still watch live streams in the player.",
        ErrorCode::PlaylistEmpty => "Try another playlist.",
        ErrorCode::PlaylistUnavailable => "It may be private or deleted. Try another playlist.",
        ErrorCode::Network => "Check your internet connection and try again.",
        ErrorCode::EngineTimeout
        | ErrorCode::Canceled
        | ErrorCode::EngineProcessFailed
        | ErrorCode::EngineParseError
        | ErrorCode::EngineIoError => "Try again.",
        ErrorCode::EngineNotInstalled => "Install yt-dlp or set its path in Settings.",
        ErrorCode::FfmpegNotInstalled => "Install FFmpeg or set its path in Settings.",
        ErrorCode::EngineNotExecutable => "Check the engine path in Settings.",
        ErrorCode::YoutubeSignInRequired => "Signing in or bypassing restrictions isn't supported.",
        ErrorCode::DiskFull => "Free up disk space and try again.",
        ErrorCode::PermissionDenied => "Check folder permissions and try again.",
        ErrorCode::FileExists => "Choose a different destination.",
        ErrorCode::PathOutsideRoot => "Choose a destination inside the download folder.",
        ErrorCode::DuplicateDownload => "Open Downloads to see its progress.",
        ErrorCode::InvalidStateTransition => "Refresh and try again.",
        ErrorCode::DatabaseError | ErrorCode::SettingsInvalid | ErrorCode::Internal => "Try again.",
    }
}

#[cfg(test)]
mod tests {
    use fetchly_shared::YouTubeUrlKind;

    use super::*;

    fn sample_info(id: &str) -> VideoInfo {
        VideoInfo {
            id: id.to_string(),
            title: "Example video".to_string(),
            channel: Some("Example channel".to_string()),
            duration_seconds: Some(213),
            thumbnail_url: Some(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg")),
            status: VideoStatus::Available,
            available_heights: vec![1080, 720, 480, 360],
            audio_only_available: true,
            requires_muxing: true,
        }
    }

    fn parsed(kind: YouTubeUrlKind) -> ParsedYouTubeUrl {
        ParsedYouTubeUrl {
            kind,
            video_id: Some("dQw4w9WgXcQ".to_string()),
            playlist_id: Some("PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz".to_string()),
            is_live: false,
            canonical_video_url: Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string()),
            canonical_playlist_url: Some(
                "https://www.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz"
                    .to_string(),
            ),
        }
    }

    #[test]
    fn state_machine_loads_video_and_ignores_stale_completions() {
        let mut machine = WatchStateMachine::new();
        assert_eq!(machine.state(), &WatchLoadState::NoVideo);
        assert_eq!(machine.retry(), None);

        let first = machine.select_video(Some("dQw4w9WgXcQ")).unwrap();
        assert_eq!(first.request_id, 1);
        assert!(matches!(
            machine.state(),
            WatchLoadState::Loading { video_id, request_id: 1 } if video_id == "dQw4w9WgXcQ"
        ));

        // Same target does not start a duplicate request.
        assert_eq!(machine.select_video(Some("dQw4w9WgXcQ")), None);

        // Rapid switch to another video: old ID's completion must be ignored.
        let second = machine.select_video(Some("jNQXAC9IVRw")).unwrap();
        assert_eq!(second.request_id, 2);
        assert!(!machine.complete(1, Ok(sample_info("dQw4w9WgXcQ"))));
        assert!(matches!(
            machine.state(),
            WatchLoadState::Loading { video_id, request_id: 2 } if video_id == "jNQXAC9IVRw"
        ));

        // The active request applies.
        assert!(machine.complete(2, Ok(sample_info("jNQXAC9IVRw"))));
        assert_eq!(
            machine.state(),
            &WatchLoadState::Ready {
                video_id: "jNQXAC9IVRw".to_string(),
                request_id: 2,
                info: sample_info("jNQXAC9IVRw"),
            }
        );

        // A late completion for an already-applied request is also ignored.
        assert!(!machine.complete(1, Err(ApiError::new(ErrorCode::Network))));
    }

    #[test]
    fn switching_to_bare_watch_invalidates_inflight_requests() {
        let mut machine = WatchStateMachine::new();
        let request = machine.select_video(Some("dQw4w9WgXcQ")).unwrap();
        assert_eq!(machine.select_video(None), None);
        assert_eq!(machine.state(), &WatchLoadState::NoVideo);
        assert!(!machine.complete(request.request_id, Ok(sample_info("dQw4w9WgXcQ"))));
        assert_eq!(machine.state(), &WatchLoadState::NoVideo);

        // Invalid IDs defensively resolve to no video.
        assert_eq!(machine.select_video(Some("short")), None);
        assert_eq!(machine.state(), &WatchLoadState::NoVideo);
    }

    #[test]
    fn error_state_supports_retry_with_a_new_generation() {
        let mut machine = WatchStateMachine::new();
        let first = machine.select_video(Some("dQw4w9WgXcQ")).unwrap();
        let error = ApiError::new(ErrorCode::VideoPrivate);
        assert!(machine.complete(first.request_id, Err(error.clone())));
        assert_eq!(
            machine.state(),
            &WatchLoadState::Error {
                video_id: "dQw4w9WgXcQ".to_string(),
                request_id: first.request_id,
                error,
            }
        );

        let retry = machine.retry().unwrap();
        assert_eq!(retry.video_id, "dQw4w9WgXcQ");
        assert_eq!(retry.request_id, first.request_id + 1);
        assert!(machine.state().is_loading());
        assert!(!machine.complete(first.request_id, Ok(sample_info("dQw4w9WgXcQ"))));
        assert!(machine.complete(retry.request_id, Ok(sample_info("dQw4w9WgXcQ"))));
        assert!(matches!(machine.state(), WatchLoadState::Ready { .. }));
    }

    #[test]
    fn mismatched_video_id_completion_becomes_parse_error() {
        let mut machine = WatchStateMachine::new();
        let request = machine.select_video(Some("dQw4w9WgXcQ")).unwrap();
        assert!(machine.complete(request.request_id, Ok(sample_info("jNQXAC9IVRw"))));
        assert!(matches!(
            machine.state(),
            WatchLoadState::Error { error, .. } if error.code == ErrorCode::EngineParseError
        ));
    }

    #[test]
    fn destinations_cover_video_with_playlist_and_playlist_only() {
        assert_eq!(
            destination_from_parsed(&parsed(YouTubeUrlKind::VideoWithPlaylist)),
            Ok(UrlDestination::Watch {
                video_id: "dQw4w9WgXcQ".to_string(),
                playlist_id: Some("PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz".to_string()),
            })
        );

        let mut video_only = parsed(YouTubeUrlKind::Video);
        video_only.playlist_id = None;
        video_only.canonical_playlist_url = None;
        assert_eq!(
            destination_from_parsed(&video_only),
            Ok(UrlDestination::Watch {
                video_id: "dQw4w9WgXcQ".to_string(),
                playlist_id: None,
            })
        );

        let playlist_only = ParsedYouTubeUrl {
            kind: YouTubeUrlKind::Playlist,
            video_id: None,
            playlist_id: Some("PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz".to_string()),
            is_live: false,
            canonical_video_url: None,
            canonical_playlist_url: Some(
                "https://www.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz"
                    .to_string(),
            ),
        };
        assert_eq!(
            destination_from_parsed(&playlist_only),
            Ok(UrlDestination::Playlist {
                playlist_id: "PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz".to_string(),
            })
        );

        let invalid = ParsedYouTubeUrl {
            kind: YouTubeUrlKind::Video,
            video_id: Some("short".to_string()),
            playlist_id: None,
            is_live: false,
            canonical_video_url: None,
            canonical_playlist_url: None,
        };
        assert_eq!(
            destination_from_parsed(&invalid),
            Err(ErrorCode::InvalidUrl)
        );
    }

    #[test]
    fn url_input_is_trimmed_and_empty_input_is_rejected() {
        assert_eq!(
            normalize_url_input("  https://youtu.be/dQw4w9WgXcQ \n"),
            Ok("https://youtu.be/dQw4w9WgXcQ".to_string())
        );
        assert_eq!(normalize_url_input("  \t "), Err(EMPTY_URL_MESSAGE));
        assert_eq!(normalize_url_input(""), Err(EMPTY_URL_MESSAGE));
    }

    #[test]
    fn formatting_helpers_present_clear_metadata() {
        assert_eq!(format_duration(Some(19)), "0:19");
        assert_eq!(format_duration(Some(213)), "3:33");
        assert_eq!(format_duration(Some(3661)), "1:01:01");
        assert_eq!(format_duration(None), "Not available");

        assert_eq!(format_available_heights(&[720, 480]), "720p, 480p");
        assert_eq!(format_available_heights(&[]), "No video qualities reported");

        let mut info = sample_info("dQw4w9WgXcQ");
        assert_eq!(status_label(info.status), "Available");
        assert_eq!(status_notice(info.status), None);
        assert_eq!(display_title(&info), "Example video");
        assert_eq!(display_channel(&info), "Example channel");
        assert!(audio_only_label(&info).contains("available"));
        assert!(muxing_note(&info).is_some());

        info.title = "   ".to_string();
        info.channel = None;
        info.duration_seconds = None;
        info.audio_only_available = false;
        info.requires_muxing = false;
        info.status = VideoStatus::Live;
        assert_eq!(display_title(&info), "Untitled video");
        assert_eq!(display_channel(&info), "Unknown channel");
        assert_eq!(format_duration(info.duration_seconds), "Not available");
        assert_eq!(status_label(info.status), "Live now");
        assert!(status_notice(info.status).is_some());
        assert!(audio_only_label(&info).contains("unavailable"));
        assert_eq!(muxing_note(&info), None);

        for status in [
            VideoStatus::Available,
            VideoStatus::Live,
            VideoStatus::Scheduled,
            VideoStatus::Unavailable,
        ] {
            assert!(!status_label(status).is_empty());
            assert!(status_css_class(status).starts_with("watch-status-"));
        }
        assert!(status_notice(VideoStatus::Scheduled).is_some());
        assert!(status_notice(VideoStatus::Unavailable).is_some());
    }

    #[test]
    fn download_button_explains_every_disabled_state() {
        let mut info = sample_info("dQw4w9WgXcQ");
        assert_eq!(
            download_disabled_reason(&info, false),
            Some(DownloadDisabledReason::NotWired)
        );
        assert!(!download_enabled(&info, false));
        assert_eq!(download_disabled_reason(&info, true), None);
        assert!(download_enabled(&info, true));
        assert!(DownloadDisabledReason::NotWired.message().contains("T-307"));

        for (status, reason) in [
            (VideoStatus::Live, DownloadDisabledReason::Live),
            (VideoStatus::Scheduled, DownloadDisabledReason::Scheduled),
            (
                VideoStatus::Unavailable,
                DownloadDisabledReason::Unavailable,
            ),
        ] {
            info.status = status;
            assert_eq!(
                download_disabled_reason(&info, true),
                Some(reason),
                "status: {status:?}"
            );
            assert!(!reason.message().is_empty());
            assert!(!download_enabled(&info, true));
        }

        info.status = VideoStatus::Available;
        info.available_heights.clear();
        info.audio_only_available = false;
        assert_eq!(
            download_disabled_reason(&info, true),
            Some(DownloadDisabledReason::NoFormats)
        );
        // Zero heights never fabricate a downloadable video quality.
        info.available_heights = vec![0];
        assert_eq!(
            download_disabled_reason(&info, true),
            Some(DownloadDisabledReason::NoFormats)
        );
        info.available_heights.clear();
        info.audio_only_available = true;
        assert_eq!(download_disabled_reason(&info, true), None);
    }

    #[test]
    fn thumbnails_are_restricted_to_ytimg_for_the_requested_video() {
        let id = "dQw4w9WgXcQ";
        let valid = format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg");
        assert_eq!(
            sanitized_thumbnail_url(id, Some(&valid)).as_deref(),
            Some(valid.as_str())
        );
        assert!(
            sanitized_thumbnail_url(
                id,
                Some(&format!("https://i.ytimg.com/vi/{id}/maxresdefault.webp"))
            )
            .is_some()
        );

        for bad in [
            format!("http://i.ytimg.com/vi/{id}/hqdefault.jpg"),
            format!("https://i.ytimg.com.evil.com/vi/{id}/hqdefault.jpg"),
            format!("https://evil.com/vi/{id}/hqdefault.jpg"),
            "https://i.ytimg.com/vi/jNQXAC9IVRw/hqdefault.jpg".to_string(),
            format!("https://i.ytimg.com/vi/{id}/../secret.jpg"),
            format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg?x=1"),
            format!("https://i.ytimg.com/vi/{id}/sub/dir.jpg"),
            format!("https://i.ytimg.com/vi/{id}/"),
        ] {
            assert_eq!(
                sanitized_thumbnail_url(id, Some(&bad)),
                None,
                "candidate: {bad}"
            );
        }
        assert_eq!(sanitized_thumbnail_url(id, None), None);
        assert_eq!(sanitized_thumbnail_url("short", Some(&valid)), None);
    }

    #[test]
    fn error_helpers_have_clear_static_text_for_metadata_failures() {
        let codes = [
            ErrorCode::InvalidUrl,
            ErrorCode::VideoPrivate,
            ErrorCode::VideoUnavailable,
            ErrorCode::VideoDeleted,
            ErrorCode::GeoBlocked,
            ErrorCode::Network,
            ErrorCode::EngineTimeout,
            ErrorCode::EngineNotInstalled,
            ErrorCode::EngineNotExecutable,
            ErrorCode::YoutubeSignInRequired,
            ErrorCode::EngineParseError,
            ErrorCode::Internal,
        ];
        for code in codes {
            assert!(!error_title(code).is_empty(), "code: {code:?}");
            assert!(!error_guidance(code).is_empty(), "code: {code:?}");
        }
        assert!(
            error_guidance(ErrorCode::EngineNotInstalled).contains("Settings"),
            "engine errors should point users to Settings"
        );
        assert!(error_title(ErrorCode::InvalidUrl).contains("YouTube"));
    }
}
