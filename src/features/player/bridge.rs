//! Pure bridge protocol, URL construction, message decoding, and player
//! session state for the official YouTube IFrame embed (T-205).
//!
//! This module contains no DOM, WebView, or network access so every helper can
//! be unit-tested on the host toolchain. The WASM runtime (`runtime.rs`) owns
//! the iframe and `window.postMessage` wiring; the Leptos view lives in
//! `component.rs`.
//!
//! Security and compliance constraints:
//! - Only the official embed `https://www.youtube.com/embed/<id>` is used.
//! - The postMessage-only widget bridge is used; no external `iframe_api`
//!   script is loaded in the app context.
//! - Outgoing messages always target exactly `https://www.youtube.com` (never
//!   `*`).
//! - Incoming messages are accepted only when `event.origin` is exactly
//!   `https://www.youtube.com` and `event.source` is the embedded iframe's
//!   content window.
//! - No stream URLs are extracted and no embedding, DRM, age, geo, or login
//!   restriction is bypassed.

use fetchly_shared::Language;
use fetchly_shared::media::is_valid_video_id as shared_is_valid_video_id;
use serde_json::{Value, json};

use crate::i18n::{MessageKey, t};

/// The only accepted YouTube origin for embeds and `postMessage` traffic.
pub const YOUTUBE_ORIGIN: &str = "https://www.youtube.com";
/// Base URL for the official YouTube IFrame embed.
pub const YOUTUBE_EMBED_BASE: &str = "https://www.youtube.com/embed/";
/// Widget player id echoed by the official embed in its `postMessage` payloads.
pub const DEFAULT_PLAYER_ID: &str = "fetchly-player";
/// Maximum volume accepted by the widget `setVolume` command.
pub const MAX_PLAYER_VOLUME: u8 = 100;
/// Widget events subscribed to after the first valid player response.
pub const WIDGET_EVENTS: [&str; 3] = ["onReady", "onStateChange", "onError"];

const INVALID_VIDEO_ID_CODE: i64 = -1;
const CONNECTION_TIMEOUT_CODE: i64 = -2;
const BRIDGE_UNAVAILABLE_CODE: i64 = -3;

/// Returns `true` when `video_id` has the exact shape of a YouTube video ID
/// (11 ASCII letters, digits, `-` or `_`). Reuses the shared structural check.
pub fn is_valid_video_id(video_id: &str) -> bool {
    shared_is_valid_video_id(video_id)
}

/// How the current page origin is passed to the official player.
///
/// YouTube expects an HTTP(S) `origin` query parameter. Development
/// (`http://localhost:1420`), Windows production (`http://tauri.localhost`),
/// and Linux production loopback HTTP (`http://127.0.0.1:<port>`) are real
/// HTTP origins and are forwarded as-is; custom-scheme origins such as
/// `tauri://localhost` are omitted from the URL. The bridge still validates
/// incoming messages by origin and source and never spoofs an origin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OriginPolicy {
    /// Origin of the host page as reported by the webview.
    pub page_origin: String,
    /// Value passed as the embed `origin` parameter, if the page is HTTP(S).
    pub iframe_origin_param: Option<String>,
}

impl OriginPolicy {
    /// Builds the policy for a page origin. Only `http://` and `https://`
    /// origins are forwarded to YouTube as the `origin` parameter.
    pub fn for_origin(origin: &str) -> Self {
        let origin = origin.trim();
        let is_http_origin = origin.starts_with("http://") || origin.starts_with("https://");
        Self {
            page_origin: origin.to_string(),
            iframe_origin_param: is_http_origin.then(|| origin.to_string()),
        }
    }
}

/// Builds the official embed URL with the JavaScript API enabled.
///
/// Includes `enablejsapi=1`, `playsinline=1`, `rel=0`, and `widgetid` (required
/// by the widget handshake). The `origin` parameter is appended only when the
/// page origin is HTTP(S). Returns `None` for an invalid video ID so arbitrary
/// input can never enter the URL.
pub fn embed_url(video_id: &str, policy: &OriginPolicy) -> Option<String> {
    if !is_valid_video_id(video_id) {
        return None;
    }

    let mut url = format!(
        "{YOUTUBE_EMBED_BASE}{video_id}?enablejsapi=1&playsinline=1&rel=0&widgetid={}",
        encode_query_value(DEFAULT_PLAYER_ID)
    );
    if let Some(origin) = &policy.iframe_origin_param {
        url.push_str("&origin=");
        url.push_str(&encode_query_value(origin));
    }
    Some(url)
}

fn encode_query_value(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut encoded = String::with_capacity(value.len() + 8);
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(byte as char);
            }
            _ => {
                encoded.push('%');
                encoded.push(HEX[(byte >> 4) as usize] as char);
                encoded.push(HEX[(byte & 0x0F) as usize] as char);
            }
        }
    }
    encoded
}

/// Commands sent from the host page to the YouTube iframe.
///
/// The public component exposes Play, Pause, SeekTo, Mute, UnMute, and
/// SetVolume; Stop and the info/subscription commands remain part of the
/// widget protocol used by the bridge and tests.
#[derive(Clone, Debug, PartialEq)]
pub enum PlayerCommand {
    /// Start or resume playback (`playVideo`).
    Play,
    /// Pause playback (`pauseVideo`).
    Pause,
    /// Stop playback (`stopVideo`).
    Stop,
    /// Seek to `seconds`; non-finite/negative values clamp to `0`.
    SeekTo {
        /// Target position in seconds.
        seconds: f64,
        /// Whether seeking ahead of the buffered range is allowed.
        allow_seek_ahead: bool,
    },
    /// Mute audio (`mute`).
    Mute,
    /// Unmute audio (`unMute`).
    UnMute,
    /// Set volume percentage (clamped to `0..=100`).
    SetVolume(u8),
    /// Request the current playback time (`getCurrentTime`).
    GetCurrentTime,
    /// Request the video duration (`getDuration`).
    GetDuration,
    /// Subscribe to a widget event such as `onReady`, `onStateChange`, or `onError`.
    AddEventListener(String),
}

impl PlayerCommand {
    fn func_and_args(&self) -> (&'static str, Vec<Value>) {
        match self {
            Self::Play => ("playVideo", Vec::new()),
            Self::Pause => ("pauseVideo", Vec::new()),
            Self::Stop => ("stopVideo", Vec::new()),
            Self::SeekTo {
                seconds,
                allow_seek_ahead,
            } => (
                "seekTo",
                vec![
                    json!(clamped_seek_seconds(*seconds)),
                    json!(allow_seek_ahead),
                ],
            ),
            Self::Mute => ("mute", Vec::new()),
            Self::UnMute => ("unMute", Vec::new()),
            Self::SetVolume(volume) => ("setVolume", vec![json!((*volume).min(MAX_PLAYER_VOLUME))]),
            Self::GetCurrentTime => ("getCurrentTime", Vec::new()),
            Self::GetDuration => ("getDuration", Vec::new()),
            Self::AddEventListener(event) => ("addEventListener", vec![json!(event)]),
        }
    }
}

/// Clamps a seek target to a finite, non-negative number of seconds.
pub fn clamped_seek_seconds(seconds: f64) -> f64 {
    if seconds.is_finite() {
        seconds.max(0.0)
    } else {
        0.0
    }
}

/// Converts a slider value into a `0..=100` widget volume percentage.
pub fn clamped_volume_percent(volume: f64) -> u8 {
    if !volume.is_finite() {
        return 0;
    }
    volume.clamp(0.0, f64::from(MAX_PLAYER_VOLUME)).round() as u8
}

/// Initial handshake message sent to the iframe until the player responds.
pub fn listening_message(player_id: &str) -> String {
    json!({
        "event": "listening",
        "id": player_id,
        "channel": "widget",
    })
    .to_string()
}

/// Wraps a host command in the widget `postMessage` envelope.
pub fn command_message(player_id: &str, command: &PlayerCommand) -> String {
    let (func, args) = command.func_and_args();
    json!({
        "event": "command",
        "func": func,
        "args": args,
        "id": player_id,
        "channel": "widget",
    })
    .to_string()
}

/// Player state codes reported by YouTube.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlayerState {
    /// Not started yet (`-1`).
    #[default]
    Unstarted,
    /// Playback finished (`0`).
    Ended,
    /// Playing (`1`).
    Playing,
    /// Paused (`2`).
    Paused,
    /// Buffering (`3`).
    Buffering,
    /// Video cued (`5`).
    VideoCued,
    /// Any other state code.
    Unknown(i64),
}

impl PlayerState {
    /// Maps a YouTube state code to a `PlayerState`.
    pub fn from_code(code: i64) -> Self {
        match code {
            -1 => Self::Unstarted,
            0 => Self::Ended,
            1 => Self::Playing,
            2 => Self::Paused,
            3 => Self::Buffering,
            5 => Self::VideoCued,
            other => Self::Unknown(other),
        }
    }

    /// Numeric state code as reported by YouTube.
    pub fn code(self) -> i64 {
        match self {
            Self::Unstarted => -1,
            Self::Ended => 0,
            Self::Playing => 1,
            Self::Paused => 2,
            Self::Buffering => 3,
            Self::VideoCued => 5,
            Self::Unknown(other) => other,
        }
    }

    /// Dictionary key for the human-readable playback state label.
    pub fn label_key(self) -> MessageKey {
        match self {
            Self::Unstarted => MessageKey::PlayerStateUnstarted,
            Self::Ended => MessageKey::PlayerStateEnded,
            Self::Playing => MessageKey::PlayerStatePlaying,
            Self::Paused => MessageKey::PlayerStatePaused,
            Self::Buffering => MessageKey::PlayerStateBuffering,
            Self::VideoCued => MessageKey::PlayerStateVideoCued,
            Self::Unknown(_) => MessageKey::PlayerStateUnknown,
        }
    }

    /// Localized human-readable label.
    pub fn label_in(self, language: Language) -> &'static str {
        t(language, self.label_key())
    }

    /// English playback-state wrapper.
    pub fn label(self) -> &'static str {
        self.label_in(Language::En)
    }
}

/// Understandable category of a player/embed error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerErrorKind {
    /// The supplied video ID failed structural validation.
    InvalidVideoId,
    /// YouTube error 2: invalid player request.
    InvalidRequest,
    /// YouTube error 5: HTML5 player failure.
    Html5Player,
    /// YouTube error 100: video unavailable/private/deleted.
    VideoUnavailable,
    /// YouTube error 101/150: embedding disabled or video unavailable in embed.
    EmbeddingDisabled,
    /// YouTube error 153: page origin rejected by YouTube.
    OriginConfiguration,
    /// The postMessage handshake timed out.
    ConnectionTimeout,
    /// The iframe/bridge could not be created or messaged.
    BridgeUnavailable,
    /// Any other YouTube error code.
    Unknown,
}

/// YouTube player error codes plus internal player states relevant to Fetchly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerError {
    code: i64,
}

impl PlayerError {
    /// Maps a YouTube `onError` code.
    pub fn from_code(code: i64) -> Self {
        Self { code }
    }

    /// Internal state for an invalid video ID prop.
    pub fn invalid_video_id() -> Self {
        Self {
            code: INVALID_VIDEO_ID_CODE,
        }
    }

    /// Internal state for a handshake timeout.
    pub fn connection_timeout() -> Self {
        Self {
            code: CONNECTION_TIMEOUT_CODE,
        }
    }

    /// Internal state for an iframe/bridge failure.
    pub fn bridge_unavailable() -> Self {
        Self {
            code: BRIDGE_UNAVAILABLE_CODE,
        }
    }

    /// Raw code (YouTube code or internal negative sentinel).
    pub fn code(self) -> i64 {
        self.code
    }

    /// The YouTube error code, if this is a YouTube-reported error.
    pub fn youtube_code(self) -> Option<i64> {
        (self.code >= 0).then_some(self.code)
    }

    /// Understandable error category.
    pub fn kind(self) -> PlayerErrorKind {
        match self.code {
            INVALID_VIDEO_ID_CODE => PlayerErrorKind::InvalidVideoId,
            2 => PlayerErrorKind::InvalidRequest,
            5 => PlayerErrorKind::Html5Player,
            100 => PlayerErrorKind::VideoUnavailable,
            101 | 150 => PlayerErrorKind::EmbeddingDisabled,
            153 => PlayerErrorKind::OriginConfiguration,
            CONNECTION_TIMEOUT_CODE => PlayerErrorKind::ConnectionTimeout,
            BRIDGE_UNAVAILABLE_CODE => PlayerErrorKind::BridgeUnavailable,
            _ => PlayerErrorKind::Unknown,
        }
    }

    /// Stable message key (translated in T-602).
    pub fn message_key(self) -> &'static str {
        match self.code {
            INVALID_VIDEO_ID_CODE => "player_error_invalid_video_id",
            2 => "player_error_invalid_request",
            5 => "player_error_html5_player",
            100 => "player_error_video_not_found",
            101 | 150 => "player_error_embedding_disabled",
            153 => "player_error_origin_configuration",
            CONNECTION_TIMEOUT_CODE => "player_error_connection_timeout",
            BRIDGE_UNAVAILABLE_CODE => "player_error_bridge_unavailable",
            _ => "player_error_unknown",
        }
    }

    /// Dictionary key for the user-facing explanation.
    pub fn user_message_key(self) -> MessageKey {
        match self.code {
            INVALID_VIDEO_ID_CODE => MessageKey::PlayerErrorInvalidVideoIdTitle,
            2 => MessageKey::PlayerErrorInvalidRequestTitle,
            5 => MessageKey::PlayerErrorHtml5PlayerTitle,
            100 => MessageKey::PlayerErrorVideoNotFoundTitle,
            101 | 150 => MessageKey::PlayerErrorEmbeddingDisabledTitle,
            153 => MessageKey::PlayerErrorOriginConfigurationTitle,
            CONNECTION_TIMEOUT_CODE => MessageKey::PlayerErrorConnectionTimeoutTitle,
            BRIDGE_UNAVAILABLE_CODE => MessageKey::PlayerErrorBridgeUnavailableTitle,
            _ => MessageKey::PlayerErrorUnknownTitle,
        }
    }

    /// Localized user-facing explanation.
    pub fn user_message_in(self, language: Language) -> &'static str {
        t(language, self.user_message_key())
    }

    /// English explanation wrapper.
    pub fn user_message(self) -> &'static str {
        self.user_message_in(Language::En)
    }

    /// Dictionary key for the suggested next step.
    pub fn user_guidance_key(self) -> MessageKey {
        match self.code {
            INVALID_VIDEO_ID_CODE => MessageKey::PlayerErrorInvalidVideoIdGuidance,
            2 => MessageKey::PlayerErrorInvalidRequestGuidance,
            5 => MessageKey::PlayerErrorHtml5PlayerGuidance,
            100 => MessageKey::PlayerErrorVideoNotFoundGuidance,
            101 | 150 => MessageKey::PlayerErrorEmbeddingDisabledGuidance,
            153 => MessageKey::PlayerErrorOriginConfigurationGuidance,
            CONNECTION_TIMEOUT_CODE => MessageKey::PlayerErrorConnectionTimeoutGuidance,
            BRIDGE_UNAVAILABLE_CODE => MessageKey::PlayerErrorBridgeUnavailableGuidance,
            _ => MessageKey::PlayerErrorUnknownGuidance,
        }
    }

    /// Localized suggested next step.
    pub fn user_guidance_in(self, language: Language) -> &'static str {
        t(language, self.user_guidance_key())
    }

    /// English guidance wrapper.
    pub fn user_guidance(self) -> &'static str {
        self.user_guidance_in(Language::En)
    }

    /// Whether this error means embedding is disabled/unavailable.
    pub fn is_embedding_disabled(self) -> bool {
        self.kind() == PlayerErrorKind::EmbeddingDisabled
    }

    /// Whether this error means the video itself is unavailable.
    pub fn is_unavailable(self) -> bool {
        self.kind() == PlayerErrorKind::VideoUnavailable
    }

    /// Whether this error is the production-origin rejection (error 153).
    pub fn is_origin_configuration(self) -> bool {
        self.kind() == PlayerErrorKind::OriginConfiguration
    }
}

/// Playback details parsed from an `infoDelivery` event.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerInfo {
    /// Current playback position in seconds.
    pub current_time: Option<f64>,
    /// Video duration in seconds.
    pub duration: Option<f64>,
    /// Player state reported alongside info updates.
    pub player_state: Option<PlayerState>,
    /// Whether audio is muted.
    pub muted: Option<bool>,
    /// Volume percentage reported by the player.
    pub volume: Option<f64>,
    /// Video title reported by the embed.
    pub video_title: Option<String>,
}

/// Parsed messages received from the official YouTube iframe.
#[derive(Clone, Debug, PartialEq)]
pub enum PlayerEvent {
    /// Player ready (`onReady`).
    Ready,
    /// Playback state changed (`onStateChange`).
    StateChanged(PlayerState),
    /// Time/duration/volume/title update (`infoDelivery` family).
    Info(PlayerInfo),
    /// Player/embed error (`onError`).
    Error(PlayerError),
    /// The player asked the host to (re)send the `listening` handshake.
    ReadyToListen,
    /// The player was already initialized before the handshake finished.
    AlreadyInitialized,
    /// Unrecognized but well-formed widget event.
    Unknown(String),
}

/// Why an incoming `message` event was rejected by the bridge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageRejection {
    /// `event.origin` is not exactly `https://www.youtube.com`.
    WrongOrigin,
    /// `event.source` is not the embedded iframe's content window.
    WrongSource,
    /// The payload was not a string.
    NonTextPayload,
    /// Malformed JSON, unrelated event, or another player id.
    Malformed,
}

/// Returns `true` only for the exact official YouTube origin.
pub fn is_youtube_origin(origin: &str) -> bool {
    origin == YOUTUBE_ORIGIN
}

/// Returns `true` only when both the origin and source checks pass.
pub fn message_allowed(origin: &str, source_matches: bool) -> bool {
    is_youtube_origin(origin) && source_matches
}

/// Validates origin and source, then decodes a raw `postMessage` payload.
///
/// This is the single decision point used by the WASM runtime before any
/// message is accepted.
pub fn decode_incoming_message(
    origin: &str,
    source_matches: bool,
    raw: Option<&str>,
    expected_player_id: &str,
) -> Result<PlayerEvent, MessageRejection> {
    if !is_youtube_origin(origin) {
        return Err(MessageRejection::WrongOrigin);
    }
    if !source_matches {
        return Err(MessageRejection::WrongSource);
    }
    let raw = raw.ok_or(MessageRejection::NonTextPayload)?;
    parse_player_message(raw, expected_player_id).ok_or(MessageRejection::Malformed)
}

/// Parses one raw string message from the YouTube iframe.
///
/// Messages carrying a different player `id` (string or numeric) are ignored.
/// Malformed or unrelated messages return `None`.
pub fn parse_player_message(raw: &str, expected_player_id: &str) -> Option<PlayerEvent> {
    let value: Value = serde_json::from_str(raw).ok()?;
    let event = value.get("event")?.as_str()?;

    if let Some(id) = value.get("id") {
        let matches = id
            .as_str()
            .map(|text| text == expected_player_id)
            .or_else(|| {
                id.as_i64()
                    .map(|number| number.to_string() == expected_player_id)
            })
            .unwrap_or(false);
        if !expected_player_id.is_empty() && !matches {
            return None;
        }
    }

    match event {
        "onReady" => Some(PlayerEvent::Ready),
        "onStateChange" => value
            .get("info")
            .and_then(value_as_i64)
            .map(|code| PlayerEvent::StateChanged(PlayerState::from_code(code))),
        "infoDelivery" | "initialDelivery" | "apiInfoDelivery" => value
            .get("info")
            .and_then(parse_info)
            .map(PlayerEvent::Info),
        "onError" => value
            .get("info")
            .and_then(value_as_i64)
            .map(|code| PlayerEvent::Error(PlayerError::from_code(code))),
        "readyToListen" => Some(PlayerEvent::ReadyToListen),
        "alreadyInitialized" => Some(PlayerEvent::AlreadyInitialized),
        other => Some(PlayerEvent::Unknown(other.to_string())),
    }
}

fn parse_info(value: &Value) -> Option<PlayerInfo> {
    let object = value.as_object()?;
    let video_title = object
        .get("videoData")
        .and_then(|data| data.get("title"))
        .and_then(Value::as_str)
        .map(str::to_owned);

    Some(PlayerInfo {
        current_time: object.get("currentTime").and_then(Value::as_f64),
        duration: object.get("duration").and_then(Value::as_f64),
        player_state: object
            .get("playerState")
            .and_then(value_as_i64)
            .map(PlayerState::from_code),
        muted: object.get("muted").and_then(Value::as_bool),
        volume: object.get("volume").and_then(Value::as_f64),
        video_title,
    })
}

fn value_as_i64(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_f64().map(|number| number as i64))
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

/// Formats seconds as `m:ss` or `h:mm:ss`.
pub fn format_time(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0.0 {
        return "0:00".to_string();
    }

    let total = seconds.floor() as u64;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let secs = total % 60;

    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

/// Connection lifecycle of the embedded player handshake.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConnectionState {
    /// No video has been loaded yet.
    #[default]
    Idle,
    /// Embed URL assigned; waiting for the iframe load event.
    Loading,
    /// Sending the `listening` handshake to the iframe.
    Listening,
    /// The widget responded and accepts commands.
    Connected,
    /// The handshake did not complete before the attempt limit.
    TimedOut,
}

impl ConnectionState {
    /// Dictionary key for the connection lifecycle label.
    pub const fn label_key(self) -> MessageKey {
        match self {
            Self::Idle => MessageKey::PlayerConnectionIdle,
            Self::Loading => MessageKey::PlayerConnectionLoadingEmbed,
            Self::Listening => MessageKey::PlayerConnectionListening,
            Self::Connected => MessageKey::PlayerConnectionConnected,
            Self::TimedOut => MessageKey::PlayerConnectionTimedOut,
        }
    }

    /// Localized connection lifecycle label.
    pub const fn label_in(self, language: Language) -> &'static str {
        t(language, self.label_key())
    }

    /// English connection label wrapper.
    pub const fn label(self) -> &'static str {
        self.label_in(Language::En)
    }
}

/// Bridge events emitted by the WASM runtime to the Leptos component.
///
/// `detail` fields are internal diagnostics only and are never rendered as raw
/// UI text.
#[derive(Clone, Debug, PartialEq)]
pub enum BridgeEvent {
    /// Page-origin policy computed on mount.
    Policy(OriginPolicy),
    /// A validated video URL was assigned to the iframe.
    LoadStarted {
        /// Video ID being loaded.
        video_id: String,
        /// Official embed URL assigned to the iframe.
        url: String,
    },
    /// The iframe fired its `load` event for the current video.
    IframeLoaded,
    /// A `listening` handshake attempt was posted.
    Listening {
        /// 1-based attempt number.
        attempt: u32,
        /// Exact target origin used for `postMessage`.
        target_origin: String,
    },
    /// The widget responded; event subscriptions were sent.
    HandshakeComplete {
        /// Number of listening attempts made.
        attempts: u32,
    },
    /// Handshake attempt limit reached without a valid response.
    HandshakeTimedOut {
        /// Number of listening attempts made.
        attempts: u32,
    },
    /// A validated player event was decoded.
    Player(PlayerEvent),
    /// A command was posted to the iframe.
    CommandSent {
        /// Command that was sent.
        command: PlayerCommand,
    },
    /// Posting a command/listening message failed.
    CommandFailed {
        /// Internal diagnostic detail; never shown raw to users.
        detail: String,
    },
}

/// Complete UI-facing state of one embedded YouTube player.
///
/// Pure and cloneable so state transitions can be unit-tested natively. The
/// component mirrors this state into reactive signals and the WASM runtime
/// feeds it `BridgeEvent`s.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerSession {
    /// Handshake lifecycle state.
    pub connection: ConnectionState,
    /// Latest playback state reported by the player.
    pub playback_state: PlayerState,
    /// Whether `onReady` has been received for the current video.
    pub ready: bool,
    /// Current playback position in seconds.
    pub current_time: f64,
    /// Video duration in seconds.
    pub duration: f64,
    /// Whether audio is muted.
    pub muted: bool,
    /// Current volume percentage (`0..=100`).
    pub volume: f64,
    /// Video title reported by the embed, if any.
    pub title: String,
    /// Active embed/player error, if any. Cleared when a new valid video loads.
    pub error: Option<PlayerError>,
    /// Currently loaded validated video ID, if any.
    pub active_video_id: Option<String>,
}

impl Default for PlayerSession {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerSession {
    /// Creates an idle session with default playback values.
    pub fn new() -> Self {
        Self {
            connection: ConnectionState::Idle,
            playback_state: PlayerState::Unstarted,
            ready: false,
            current_time: 0.0,
            duration: 0.0,
            muted: false,
            volume: f64::from(MAX_PLAYER_VOLUME),
            title: String::new(),
            error: None,
            active_video_id: None,
        }
    }

    /// Starts loading a video. Invalid IDs reset the session and set an
    /// understandable invalid-video-ID error without touching the iframe.
    pub fn load_video(&mut self, video_id: &str) -> Result<(), PlayerError> {
        if !is_valid_video_id(video_id) {
            let error = PlayerError::invalid_video_id();
            *self = Self {
                error: Some(error),
                ..Self::new()
            };
            return Err(error);
        }

        *self = Self {
            connection: ConnectionState::Loading,
            active_video_id: Some(video_id.to_string()),
            ..Self::new()
        };
        Ok(())
    }

    /// The iframe finished loading the current embed URL.
    pub fn on_iframe_loaded(&mut self) {
        if self.active_video_id.is_some() {
            self.connection = ConnectionState::Listening;
        }
    }

    /// The widget responded and accepts commands.
    pub fn on_handshake_complete(&mut self) {
        if self.active_video_id.is_some() {
            self.connection = ConnectionState::Connected;
        }
    }

    /// The handshake attempt limit was reached.
    pub fn on_handshake_timeout(&mut self) {
        if self.active_video_id.is_some() {
            self.connection = ConnectionState::TimedOut;
            if self.error.is_none() {
                self.error = Some(PlayerError::connection_timeout());
            }
        }
    }

    /// Records an internal or player error.
    pub fn set_error(&mut self, error: PlayerError) {
        self.error = Some(error);
    }

    /// Applies one decoded player event to the session.
    ///
    /// Events are ignored until a valid video is active so stale messages from
    /// a previous embed cannot pollute a new or invalid video state.
    pub fn apply_event(&mut self, event: PlayerEvent) {
        if self.active_video_id.is_none() {
            return;
        }

        match event {
            PlayerEvent::Ready => {
                self.connection = ConnectionState::Connected;
                self.ready = true;
            }
            PlayerEvent::StateChanged(state) => {
                self.connection = ConnectionState::Connected;
                self.playback_state = state;
            }
            PlayerEvent::Info(info) => {
                self.connection = ConnectionState::Connected;
                self.apply_info(info);
            }
            PlayerEvent::Error(error) => {
                self.error = Some(error);
            }
            PlayerEvent::ReadyToListen => {}
            PlayerEvent::AlreadyInitialized => {
                self.connection = ConnectionState::Connected;
            }
            PlayerEvent::Unknown(_) => {}
        }
    }

    fn apply_info(&mut self, info: PlayerInfo) {
        if let Some(time) = info.current_time
            && time.is_finite()
            && time >= 0.0
        {
            self.current_time = time;
        }
        if let Some(duration) = info.duration
            && duration.is_finite()
            && duration >= 0.0
        {
            self.duration = duration;
        }
        if let Some(state) = info.player_state {
            self.playback_state = state;
        }
        if let Some(muted) = info.muted {
            self.muted = muted;
        }
        if let Some(volume) = info.volume
            && volume.is_finite()
        {
            self.volume = volume.clamp(0.0, f64::from(MAX_PLAYER_VOLUME));
        }
        if let Some(title) = info.video_title
            && !title.is_empty()
        {
            self.title = title;
        }
    }

    /// Whether playback controls should be enabled.
    pub fn controls_enabled(&self) -> bool {
        self.connection == ConnectionState::Connected
            && self.error.is_none()
            && self.active_video_id.is_some()
    }

    /// Whether a valid video is currently active (for fallback actions).
    pub fn has_active_video(&self) -> bool {
        self.active_video_id.is_some()
    }

    /// Whether the player is currently playing.
    pub fn is_playing(&self) -> bool {
        self.playback_state == PlayerState::Playing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEV_ORIGIN: &str = "http://localhost:1420";
    const LINUX_PROD_ORIGIN: &str = "tauri://localhost";
    const WINDOWS_PROD_ORIGIN: &str = "http://tauri.localhost";
    const VIDEO_ID: &str = "jNQXAC9IVRw";

    #[test]
    fn dev_origin_is_passed_to_the_embed_and_url_encoded() {
        let policy = OriginPolicy::for_origin(DEV_ORIGIN);
        let url = embed_url(VIDEO_ID, &policy).expect("valid video id");

        assert_eq!(
            url,
            "https://www.youtube.com/embed/jNQXAC9IVRw?enablejsapi=1&playsinline=1&rel=0&widgetid=fetchly-player&origin=http%3A%2F%2Flocalhost%3A1420"
        );
        assert_eq!(policy.iframe_origin_param.as_deref(), Some(DEV_ORIGIN));
    }

    #[test]
    fn linux_loopback_http_origin_is_passed_to_the_embed_and_url_encoded() {
        const LOOPBACK_ORIGIN: &str = "http://127.0.0.1:43123";
        let policy = OriginPolicy::for_origin(LOOPBACK_ORIGIN);
        let url = embed_url(VIDEO_ID, &policy).expect("valid video id");

        assert_eq!(
            url,
            "https://www.youtube.com/embed/jNQXAC9IVRw?enablejsapi=1&playsinline=1&rel=0&widgetid=fetchly-player&origin=http%3A%2F%2F127.0.0.1%3A43123"
        );
        assert_eq!(policy.iframe_origin_param.as_deref(), Some(LOOPBACK_ORIGIN));
        assert_eq!(policy.page_origin, LOOPBACK_ORIGIN);
    }

    #[test]
    fn production_origins_are_handled_by_scheme_without_spoofing() {
        let windows = OriginPolicy::for_origin(WINDOWS_PROD_ORIGIN);
        assert_eq!(
            windows.iframe_origin_param.as_deref(),
            Some("http://tauri.localhost")
        );
        assert!(
            embed_url(VIDEO_ID, &windows)
                .unwrap()
                .contains("&origin=http%3A%2F%2Ftauri.localhost")
        );

        let linux = OriginPolicy::for_origin(LINUX_PROD_ORIGIN);
        assert_eq!(linux.iframe_origin_param, None);
        assert_eq!(
            embed_url(VIDEO_ID, &linux).unwrap(),
            "https://www.youtube.com/embed/jNQXAC9IVRw?enablejsapi=1&playsinline=1&rel=0&widgetid=fetchly-player"
        );

        let missing = OriginPolicy::for_origin("null");
        assert_eq!(missing.iframe_origin_param, None);
        assert_eq!(
            embed_url(VIDEO_ID, &missing).unwrap(),
            "https://www.youtube.com/embed/jNQXAC9IVRw?enablejsapi=1&playsinline=1&rel=0&widgetid=fetchly-player"
        );
    }

    #[test]
    fn invalid_video_ids_are_rejected_before_entering_the_url() {
        assert!(is_valid_video_id("jNQXAC9IVRw"));
        assert!(is_valid_video_id("dQw4w9WgXcQ"));
        assert!(is_valid_video_id("aaaaaaaaaaa"));
        assert!(is_valid_video_id("_-_-_-_-_-_"));
        assert!(!is_valid_video_id(""));
        assert!(!is_valid_video_id("short"));
        assert!(!is_valid_video_id("too-long-video-id"));
        assert!(!is_valid_video_id("jNQXAC9IVR!"));
        assert!(!is_valid_video_id("jNQXAC9IVR/"));
        assert!(!is_valid_video_id(" jNQXAC9IVRw"));
        assert!(embed_url("../../etc/passwd", &OriginPolicy::for_origin(DEV_ORIGIN)).is_none());
        assert!(
            embed_url(
                "jNQXAC9IVRw&origin=https://evil.example",
                &OriginPolicy::for_origin(DEV_ORIGIN)
            )
            .is_none()
        );
    }

    #[test]
    fn listening_message_matches_widget_handshake() {
        let value: Value = serde_json::from_str(&listening_message("p1")).unwrap();
        assert_eq!(value["event"], "listening");
        assert_eq!(value["id"], "p1");
        assert_eq!(value["channel"], "widget");
    }

    #[test]
    fn command_messages_match_widget_envelope_for_required_commands() {
        for (command, func) in [
            (PlayerCommand::Play, "playVideo"),
            (PlayerCommand::Pause, "pauseVideo"),
            (PlayerCommand::Mute, "mute"),
            (PlayerCommand::UnMute, "unMute"),
        ] {
            let value: Value = serde_json::from_str(&command_message("p1", &command)).unwrap();
            assert_eq!(value["event"], "command");
            assert_eq!(value["func"], func);
            assert_eq!(value["args"], json!([]));
            assert_eq!(value["id"], "p1");
            assert_eq!(value["channel"], "widget");
        }

        let seek: Value = serde_json::from_str(&command_message(
            "p1",
            &PlayerCommand::SeekTo {
                seconds: 7.5,
                allow_seek_ahead: true,
            },
        ))
        .unwrap();
        assert_eq!(seek["func"], "seekTo");
        assert_eq!(seek["args"], json!([7.5, true]));

        let volume: Value =
            serde_json::from_str(&command_message("p1", &PlayerCommand::SetVolume(42))).unwrap();
        assert_eq!(volume["func"], "setVolume");
        assert_eq!(volume["args"], json!([42]));
    }

    #[test]
    fn seek_and_volume_values_are_clamped() {
        assert_eq!(clamped_seek_seconds(-4.0), 0.0);
        assert_eq!(clamped_seek_seconds(f64::NAN), 0.0);
        assert_eq!(clamped_seek_seconds(f64::INFINITY), 0.0);
        assert_eq!(clamped_seek_seconds(12.25), 12.25);
        assert_eq!(clamped_volume_percent(-5.0), 0);
        assert_eq!(clamped_volume_percent(f64::NAN), 0);
        assert_eq!(clamped_volume_percent(55.4), 55);
        assert_eq!(clamped_volume_percent(55.5), 56);
        assert_eq!(clamped_volume_percent(250.0), 100);

        let seek: Value = serde_json::from_str(&command_message(
            "p",
            &PlayerCommand::SeekTo {
                seconds: -4.0,
                allow_seek_ahead: false,
            },
        ))
        .unwrap();
        assert_eq!(seek["args"], json!([0.0, false]));

        let nan_seek: Value = serde_json::from_str(&command_message(
            "p",
            &PlayerCommand::SeekTo {
                seconds: f64::NAN,
                allow_seek_ahead: true,
            },
        ))
        .unwrap();
        assert_eq!(nan_seek["args"], json!([0.0, true]));

        let volume: Value =
            serde_json::from_str(&command_message("p", &PlayerCommand::SetVolume(200))).unwrap();
        assert_eq!(volume["args"], json!([100]));
    }

    #[test]
    fn auxiliary_widget_commands_are_encoded() {
        let stop: Value =
            serde_json::from_str(&command_message("p", &PlayerCommand::Stop)).unwrap();
        assert_eq!(stop["func"], "stopVideo");
        let info: Value =
            serde_json::from_str(&command_message("p", &PlayerCommand::GetCurrentTime)).unwrap();
        assert_eq!(info["func"], "getCurrentTime");
        let duration: Value =
            serde_json::from_str(&command_message("p", &PlayerCommand::GetDuration)).unwrap();
        assert_eq!(duration["func"], "getDuration");

        let subscribe: Value = serde_json::from_str(&command_message(
            "p",
            &PlayerCommand::AddEventListener("onStateChange".to_string()),
        ))
        .unwrap();
        assert_eq!(subscribe["event"], "command");
        assert_eq!(subscribe["func"], "addEventListener");
        assert_eq!(subscribe["args"], json!(["onStateChange"]));
    }

    #[test]
    fn parses_on_ready_and_ignores_other_player_ids() {
        assert_eq!(
            parse_player_message(r#"{"event":"onReady","id":"p1"}"#, "p1"),
            Some(PlayerEvent::Ready)
        );
        assert_eq!(
            parse_player_message(r#"{"event":"onReady","id":1}"#, "1"),
            Some(PlayerEvent::Ready)
        );
        assert_eq!(
            parse_player_message(r#"{"event":"onReady","id":"other"}"#, "p1"),
            None
        );
        assert_eq!(
            parse_player_message(r#"{"event":"onReady","id":2}"#, "1"),
            None
        );
        // Messages without an id are accepted for widget compatibility.
        assert_eq!(
            parse_player_message(r#"{"event":"onReady"}"#, "p1"),
            Some(PlayerEvent::Ready)
        );
    }

    #[test]
    fn parses_widget_control_events() {
        assert_eq!(
            parse_player_message(r#"{"event":"readyToListen"}"#, "p1"),
            Some(PlayerEvent::ReadyToListen)
        );
        assert_eq!(
            parse_player_message(r#"{"event":"alreadyInitialized"}"#, "p1"),
            Some(PlayerEvent::AlreadyInitialized)
        );

        let initial = json!({
            "event": "initialDelivery",
            "id": "p1",
            "info": {
                "apiInterface": ["playVideo", "pauseVideo", "seekTo"],
                "currentTime": 0,
                "duration": 19,
                "playerState": 5
            }
        })
        .to_string();
        assert_eq!(
            parse_player_message(&initial, "p1"),
            Some(PlayerEvent::Info(PlayerInfo {
                current_time: Some(0.0),
                duration: Some(19.0),
                player_state: Some(PlayerState::VideoCued),
                ..PlayerInfo::default()
            }))
        );

        let api_info = json!({
            "event": "apiInfoDelivery",
            "id": "p1",
            "info": { "videoData": { "title": "Updated title" } }
        })
        .to_string();
        assert_eq!(
            parse_player_message(&api_info, "p1"),
            Some(PlayerEvent::Info(PlayerInfo {
                video_title: Some("Updated title".to_string()),
                ..PlayerInfo::default()
            }))
        );
    }

    #[test]
    fn parses_state_change_codes() {
        for (code, expected) in [
            (-1, PlayerState::Unstarted),
            (0, PlayerState::Ended),
            (1, PlayerState::Playing),
            (2, PlayerState::Paused),
            (3, PlayerState::Buffering),
            (5, PlayerState::VideoCued),
            (42, PlayerState::Unknown(42)),
        ] {
            let raw = json!({"event": "onStateChange", "info": code, "id": "p1"}).to_string();
            assert_eq!(
                parse_player_message(&raw, "p1"),
                Some(PlayerEvent::StateChanged(expected))
            );
            assert_eq!(expected.code(), code);
        }
    }

    #[test]
    fn parses_info_delivery() {
        let raw = json!({
            "event": "infoDelivery",
            "id": "p1",
            "info": {
                "currentTime": 12.5,
                "duration": 213.0,
                "playerState": 1,
                "muted": false,
                "volume": 100,
                "videoData": { "title": "Example title" }
            }
        })
        .to_string();

        assert_eq!(
            parse_player_message(&raw, "p1"),
            Some(PlayerEvent::Info(PlayerInfo {
                current_time: Some(12.5),
                duration: Some(213.0),
                player_state: Some(PlayerState::Playing),
                muted: Some(false),
                volume: Some(100.0),
                video_title: Some("Example title".to_string()),
            }))
        );
    }

    #[test]
    fn parses_partial_and_empty_info_delivery() {
        let raw = json!({"event": "infoDelivery", "info": {}}).to_string();
        assert_eq!(
            parse_player_message(&raw, "p1"),
            Some(PlayerEvent::Info(PlayerInfo::default()))
        );
        assert_eq!(
            parse_player_message(r#"{"event":"infoDelivery"}"#, "p1"),
            None
        );
    }

    #[test]
    fn origin_and_source_validation_helpers_are_strict() {
        assert!(is_youtube_origin("https://www.youtube.com"));
        assert!(!is_youtube_origin("https://www.youtube.com.evil.example"));
        assert!(!is_youtube_origin("https://www.youtube.com/"));
        assert!(!is_youtube_origin("http://www.youtube.com"));
        assert!(!is_youtube_origin("https://youtube.com"));
        assert!(!is_youtube_origin("https://m.youtube.com"));
        assert!(!is_youtube_origin("null"));
        assert!(!is_youtube_origin(""));

        assert!(message_allowed("https://www.youtube.com", true));
        assert!(!message_allowed("https://www.youtube.com", false));
        assert!(!message_allowed("https://evil.example", true));
    }

    #[test]
    fn decode_incoming_message_rejects_untrusted_origins_and_sources() {
        let ready = r#"{"event":"onReady","id":"fetchly-player"}"#;
        assert_eq!(
            decode_incoming_message(
                "https://www.youtube.com",
                true,
                Some(ready),
                DEFAULT_PLAYER_ID
            ),
            Ok(PlayerEvent::Ready)
        );
        assert_eq!(
            decode_incoming_message("https://evil.example", true, Some(ready), DEFAULT_PLAYER_ID),
            Err(MessageRejection::WrongOrigin)
        );
        assert_eq!(
            decode_incoming_message(
                "https://www.youtube.com",
                false,
                Some(ready),
                DEFAULT_PLAYER_ID
            ),
            Err(MessageRejection::WrongSource)
        );
        assert_eq!(
            decode_incoming_message("https://www.youtube.com", true, None, DEFAULT_PLAYER_ID),
            Err(MessageRejection::NonTextPayload)
        );
        assert_eq!(
            decode_incoming_message(
                "https://www.youtube.com",
                true,
                Some("not json"),
                DEFAULT_PLAYER_ID
            ),
            Err(MessageRejection::Malformed)
        );
        assert_eq!(
            decode_incoming_message(
                "https://www.youtube.com",
                true,
                Some(r#"{"event":"onReady","id":"other"}"#),
                DEFAULT_PLAYER_ID
            ),
            Err(MessageRejection::Malformed)
        );
        // Origin is checked before source so spoofed frames are always rejected.
        assert_eq!(
            decode_incoming_message(
                "https://evil.example",
                false,
                Some(ready),
                DEFAULT_PLAYER_ID
            ),
            Err(MessageRejection::WrongOrigin)
        );
    }

    #[test]
    fn maps_player_error_codes_to_kinds_keys_and_actions() {
        for (code, kind, key) in [
            (
                2,
                PlayerErrorKind::InvalidRequest,
                "player_error_invalid_request",
            ),
            (5, PlayerErrorKind::Html5Player, "player_error_html5_player"),
            (
                100,
                PlayerErrorKind::VideoUnavailable,
                "player_error_video_not_found",
            ),
            (
                101,
                PlayerErrorKind::EmbeddingDisabled,
                "player_error_embedding_disabled",
            ),
            (
                150,
                PlayerErrorKind::EmbeddingDisabled,
                "player_error_embedding_disabled",
            ),
            (
                153,
                PlayerErrorKind::OriginConfiguration,
                "player_error_origin_configuration",
            ),
            (999, PlayerErrorKind::Unknown, "player_error_unknown"),
        ] {
            let raw = json!({"event": "onError", "info": code, "id": "p1"}).to_string();
            let parsed = parse_player_message(&raw, "p1").expect("error event");
            assert_eq!(parsed, PlayerEvent::Error(PlayerError::from_code(code)));

            let PlayerEvent::Error(error) = parsed else {
                unreachable!();
            };
            assert_eq!(error.code(), code);
            assert_eq!(error.youtube_code(), Some(code));
            assert_eq!(error.kind(), kind);
            assert_eq!(error.message_key(), key);
            assert!(!error.user_message().is_empty());
            assert!(!error.user_guidance().is_empty());
        }

        let invalid = PlayerError::invalid_video_id();
        assert_eq!(invalid.kind(), PlayerErrorKind::InvalidVideoId);
        assert_eq!(invalid.youtube_code(), None);
        assert_eq!(invalid.message_key(), "player_error_invalid_video_id");
        let timeout = PlayerError::connection_timeout();
        assert_eq!(timeout.kind(), PlayerErrorKind::ConnectionTimeout);
        assert_eq!(timeout.message_key(), "player_error_connection_timeout");
        let bridge = PlayerError::bridge_unavailable();
        assert_eq!(bridge.kind(), PlayerErrorKind::BridgeUnavailable);
        assert_eq!(bridge.message_key(), "player_error_bridge_unavailable");
        assert_ne!(
            PlayerError::from_code(100).user_message_in(Language::En),
            PlayerError::from_code(100).user_message_in(Language::Ar)
        );
        assert!(
            PlayerError::from_code(101)
                .user_guidance_in(Language::Ar)
                .contains("Fetchly")
        );
        assert_ne!(
            ConnectionState::TimedOut.label_in(Language::En),
            ConnectionState::TimedOut.label_in(Language::Ar)
        );
        assert_ne!(
            PlayerState::Playing.label_in(Language::En),
            PlayerState::Playing.label_in(Language::Ar)
        );

        assert!(PlayerError::from_code(101).is_embedding_disabled());
        assert!(PlayerError::from_code(150).is_embedding_disabled());
        assert!(PlayerError::from_code(100).is_unavailable());
        assert!(PlayerError::from_code(153).is_origin_configuration());
        assert!(!PlayerError::from_code(100).is_embedding_disabled());
        assert!(!PlayerError::from_code(153).is_embedding_disabled());
    }

    #[test]
    fn malformed_and_unknown_messages_are_tolerated() {
        assert_eq!(parse_player_message("not json", "p1"), None);
        assert_eq!(parse_player_message(r#"{"id":"p1"}"#, "p1"), None);
        assert_eq!(
            parse_player_message(r#"{"event":"onReady","id":"p1"}"#, "p2"),
            None
        );
        assert_eq!(
            parse_player_message(r#"{"event":"onApiChange","id":"p1"}"#, "p1"),
            Some(PlayerEvent::Unknown("onApiChange".to_string()))
        );
    }

    #[test]
    fn formats_time_for_display() {
        assert_eq!(format_time(0.0), "0:00");
        assert_eq!(format_time(-3.0), "0:00");
        assert_eq!(format_time(f64::NAN), "0:00");
        assert_eq!(format_time(f64::INFINITY), "0:00");
        assert_eq!(format_time(5.9), "0:05");
        assert_eq!(format_time(75.2), "1:15");
        assert_eq!(format_time(213.0), "3:33");
        assert_eq!(format_time(3661.9), "1:01:01");
    }

    #[test]
    fn session_load_transitions_reset_state_and_validate_ids() {
        let mut session = PlayerSession::new();
        assert_eq!(session.connection, ConnectionState::Idle);
        assert!(!session.controls_enabled());
        assert!(!session.has_active_video());

        assert_eq!(session.load_video(VIDEO_ID), Ok(()));
        assert_eq!(session.connection, ConnectionState::Loading);
        assert_eq!(session.active_video_id.as_deref(), Some(VIDEO_ID));
        assert_eq!(session.playback_state, PlayerState::Unstarted);
        assert!(!session.ready);
        assert!(!session.controls_enabled());

        session.on_iframe_loaded();
        assert_eq!(session.connection, ConnectionState::Listening);
        session.on_handshake_complete();
        assert_eq!(session.connection, ConnectionState::Connected);
        assert!(session.controls_enabled());

        session.apply_event(PlayerEvent::Ready);
        assert!(session.ready);
        assert!(session.controls_enabled());

        // Loading a new valid video resets everything, including errors.
        session.set_error(PlayerError::from_code(150));
        assert!(!session.controls_enabled());
        assert_eq!(session.load_video("dQw4w9WgXcQ"), Ok(()));
        assert_eq!(session.active_video_id.as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(session.error, None);
        assert_eq!(session.connection, ConnectionState::Loading);
        assert_eq!(session.current_time, 0.0);
        assert_eq!(session.duration, 0.0);
        assert!(!session.ready);

        // An invalid ID clears any active video and surfaces an error.
        let err = session.load_video("bad id").expect_err("invalid id");
        assert_eq!(err.kind(), PlayerErrorKind::InvalidVideoId);
        assert_eq!(session.active_video_id, None);
        assert_eq!(session.error, Some(PlayerError::invalid_video_id()));
        assert!(!session.has_active_video());
        assert!(!session.controls_enabled());
    }

    #[test]
    fn session_applies_playback_state_and_info_events() {
        let mut session = PlayerSession::new();
        session.load_video(VIDEO_ID).unwrap();
        session.on_iframe_loaded();
        session.on_handshake_complete();

        for (state, playing) in [
            (PlayerState::Buffering, false),
            (PlayerState::Playing, true),
            (PlayerState::Paused, false),
            (PlayerState::Ended, false),
        ] {
            session.apply_event(PlayerEvent::StateChanged(state));
            assert_eq!(session.playback_state, state);
            assert_eq!(session.is_playing(), playing);
        }

        session.apply_event(PlayerEvent::Info(PlayerInfo {
            current_time: Some(12.5),
            duration: Some(213.0),
            player_state: Some(PlayerState::Playing),
            muted: Some(true),
            volume: Some(40.0),
            video_title: Some("Example title".to_string()),
        }));
        assert_eq!(session.current_time, 12.5);
        assert_eq!(session.duration, 213.0);
        assert_eq!(session.playback_state, PlayerState::Playing);
        assert!(session.muted);
        assert_eq!(session.volume, 40.0);
        assert_eq!(session.title, "Example title");

        // Partial info updates keep prior values; invalid values are ignored.
        session.apply_event(PlayerEvent::Info(PlayerInfo {
            current_time: Some(-1.0),
            duration: Some(f64::NAN),
            volume: Some(250.0),
            ..PlayerInfo::default()
        }));
        assert_eq!(session.current_time, 12.5);
        assert_eq!(session.duration, 213.0);
        assert_eq!(session.volume, 100.0);
        assert_eq!(session.title, "Example title");
    }

    #[test]
    fn session_surfaces_embed_errors_and_gates_controls_until_reload() {
        let mut session = PlayerSession::new();
        session.load_video(VIDEO_ID).unwrap();
        session.on_iframe_loaded();
        session.on_handshake_complete();
        session.apply_event(PlayerEvent::Ready);
        assert!(session.controls_enabled());

        session.apply_event(PlayerEvent::Error(PlayerError::from_code(150)));
        let error = session.error.expect("error surfaced");
        assert_eq!(error.kind(), PlayerErrorKind::EmbeddingDisabled);
        assert_eq!(error.message_key(), "player_error_embedding_disabled");
        assert!(!session.controls_enabled());

        // A late ready/info event does not clear the error or re-enable controls.
        session.apply_event(PlayerEvent::Ready);
        session.apply_event(PlayerEvent::StateChanged(PlayerState::Playing));
        assert_eq!(session.error, Some(error));
        assert!(!session.controls_enabled());

        // Only loading a new valid video recovers.
        session.load_video("dQw4w9WgXcQ").unwrap();
        assert_eq!(session.error, None);
        session.on_iframe_loaded();
        session.on_handshake_complete();
        assert!(session.controls_enabled());
    }

    #[test]
    fn session_handles_timeout_and_ignores_events_without_active_video() {
        let mut session = PlayerSession::new();
        session.apply_event(PlayerEvent::Ready);
        session.apply_event(PlayerEvent::Error(PlayerError::from_code(100)));
        assert_eq!(session.error, None);
        assert!(!session.ready);

        session.load_video(VIDEO_ID).unwrap();
        session.on_iframe_loaded();
        session.on_handshake_timeout();
        assert_eq!(session.connection, ConnectionState::TimedOut);
        assert_eq!(
            session.error.map(PlayerError::kind),
            Some(PlayerErrorKind::ConnectionTimeout)
        );
        assert!(!session.controls_enabled());

        session.apply_event(PlayerEvent::AlreadyInitialized);
        assert_eq!(session.connection, ConnectionState::Connected);
        assert!(!session.controls_enabled());

        session.apply_event(PlayerEvent::Unknown("onApiChange".to_string()));
        session.apply_event(PlayerEvent::ReadyToListen);
        assert_eq!(session.connection, ConnectionState::Connected);
    }
}
