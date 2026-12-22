//! Watch page state machine and pure helpers (T-206).
//!
//! Everything in this module is free of DOM/async dependencies so the
//! loading/ready/error transitions, stale-response race handling, thumbnail
//! allow-listing, URL destination mapping, and user-facing error text can be
//! unit-tested on the host toolchain.

use fetchly_shared::media::{VideoInfo, VideoStatus, is_valid_video_id};
use fetchly_shared::{ApiError, ErrorCode, Language, ParsedYouTubeUrl};

use crate::app::router::is_valid_playlist_route_id;
use crate::i18n::{MessageKey, error_action, error_message, t};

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

/// Dictionary key shown when the URL bar is submitted with no input.
pub const EMPTY_URL_KEY: MessageKey = MessageKey::WatchEmptyInputError;

/// Trims an URL-bar input and rejects empty submissions.
pub fn normalize_url_input(raw: &str) -> Result<String, MessageKey> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        Err(EMPTY_URL_KEY)
    } else {
        Ok(trimmed.to_string())
    }
}

/// Formats a duration in seconds as `m:ss` or `h:mm:ss`, localized when
/// unknown.
pub fn format_duration_in(language: Language, seconds: Option<u32>) -> String {
    match seconds {
        None => t(language, MessageKey::WatchDurationNotAvailable).to_string(),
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

/// English duration formatting wrapper (dictionary-backed).
pub fn format_duration(seconds: Option<u32>) -> String {
    format_duration_in(Language::En, seconds)
}

/// Dictionary key for a video's lifecycle status label.
pub const fn status_label_key(status: VideoStatus) -> MessageKey {
    match status {
        VideoStatus::Available => MessageKey::WatchStatusAvailable,
        VideoStatus::Live => MessageKey::WatchStatusLiveNow,
        VideoStatus::Scheduled => MessageKey::WatchStatusScheduled,
        VideoStatus::Unavailable => MessageKey::WatchStatusUnavailable,
    }
}

/// Localized short label for a video's lifecycle status.
pub const fn status_label_in(language: Language, status: VideoStatus) -> &'static str {
    t(language, status_label_key(status))
}

/// English status label wrapper.
pub const fn status_label(status: VideoStatus) -> &'static str {
    status_label_in(Language::En, status)
}

/// Clear explanation for non-available video statuses.
pub const fn status_notice_in(language: Language, status: VideoStatus) -> Option<&'static str> {
    match status {
        VideoStatus::Available => None,
        VideoStatus::Live => Some(t(language, MessageKey::WatchNoticeLive)),
        VideoStatus::Scheduled => Some(t(language, MessageKey::WatchNoticeScheduled)),
        VideoStatus::Unavailable => Some(t(language, MessageKey::WatchNoticeUnavailable)),
    }
}

/// English status notice wrapper.
pub const fn status_notice(status: VideoStatus) -> Option<&'static str> {
    status_notice_in(Language::En, status)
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
    /// Dictionary key for the visible explanation shown next to the disabled
    /// Download button.
    pub const fn key(self) -> MessageKey {
        match self {
            Self::Live => MessageKey::QualityUnavailableLive,
            Self::Scheduled => MessageKey::QualityUnavailableScheduled,
            Self::Unavailable => MessageKey::QualityUnavailableVideo,
            Self::NoFormats => MessageKey::WatchDownloadDisabledNoFormats,
            Self::NotWired => MessageKey::WatchDownloadDisabledNotWired,
        }
    }

    /// Localized visible explanation shown next to the disabled Download
    /// button.
    pub const fn message_in(self, language: Language) -> &'static str {
        t(language, self.key())
    }

    /// English explanation wrapper.
    pub const fn message(self) -> &'static str {
        self.message_in(Language::En)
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
pub fn format_available_heights_in(language: Language, heights: &[u16]) -> String {
    if heights.is_empty() {
        t(language, MessageKey::WatchNoQualitiesReported).to_string()
    } else {
        heights
            .iter()
            .map(|height| format!("{height}p"))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// English height list wrapper.
pub fn format_available_heights(heights: &[u16]) -> String {
    format_available_heights_in(Language::En, heights)
}

/// Localized label for audio-only availability.
pub const fn audio_only_label_in(language: Language, info: &VideoInfo) -> &'static str {
    if info.audio_only_available {
        t(language, MessageKey::WatchAudioOnlyAvailable)
    } else {
        t(language, MessageKey::WatchAudioOnlyUnavailable)
    }
}

/// English audio-only label wrapper.
pub const fn audio_only_label(info: &VideoInfo) -> &'static str {
    audio_only_label_in(Language::En, info)
}

/// Localized note about muxing when at least one quality requires FFmpeg.
pub const fn muxing_note_in(language: Language, info: &VideoInfo) -> Option<&'static str> {
    if info.requires_muxing {
        Some(t(language, MessageKey::WatchMuxingNote))
    } else {
        None
    }
}

/// English muxing note wrapper.
pub const fn muxing_note(info: &VideoInfo) -> Option<&'static str> {
    muxing_note_in(Language::En, info)
}

/// Human-readable title with a localized fallback for empty metadata.
pub fn display_title_in(info: &VideoInfo, language: Language) -> &str {
    let trimmed = info.title.trim();
    if trimmed.is_empty() {
        t(language, MessageKey::UntitledVideo)
    } else {
        trimmed
    }
}

/// English title wrapper.
pub fn display_title(info: &VideoInfo) -> &str {
    display_title_in(info, Language::En)
}

/// Human-readable channel name with a localized fallback.
pub fn display_channel_in(info: &VideoInfo, language: Language) -> &str {
    info.channel
        .as_deref()
        .map(str::trim)
        .filter(|channel| !channel.is_empty())
        .unwrap_or(t(language, MessageKey::UnknownChannel))
}

/// English channel wrapper.
pub fn display_channel(info: &VideoInfo) -> &str {
    display_channel_in(info, Language::En)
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

/// Short English title for a metadata/IPC error (T-405 catalog, English view).
///
/// Localized rendering uses `crate::i18n::error_message(code, language)`.
pub const fn error_title(code: ErrorCode) -> &'static str {
    error_message(code, Language::En)
}

/// Suggested action for a metadata/IPC error (T-405 catalog, English view).
///
/// Localized rendering uses `crate::i18n::error_action(code, language)`.
pub const fn error_guidance(code: ErrorCode) -> &'static str {
    error_action(code, Language::En)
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
        assert_eq!(normalize_url_input("  \t "), Err(EMPTY_URL_KEY));
        assert_eq!(normalize_url_input(""), Err(EMPTY_URL_KEY));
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
        assert!(
            DownloadDisabledReason::NotWired
                .message()
                .contains("isn't available")
        );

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
