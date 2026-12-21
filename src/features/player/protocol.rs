//! Pure helpers for the official YouTube IFrame player `postMessage` protocol.
//!
//! This module contains no DOM or network access so it can be unit-tested on
//! the host toolchain. The WASM bridge (`bridge.rs`) handles the DOM/JS wiring.
//!
//! Only the official embed (`https://www.youtube.com/embed/<id>`) is used.
//! No stream URLs are extracted and no ads or restrictions are bypassed.

#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use serde_json::{Value, json};

pub const YOUTUBE_ORIGIN: &str = "https://www.youtube.com";
pub const YOUTUBE_EMBED_BASE: &str = "https://www.youtube.com/embed/";
pub const DEFAULT_PLAYER_ID: &str = "fetchly-player";
/// "Me at the zoo" — public, 19 seconds, no embedding restrictions.
pub const DEFAULT_VIDEO_ID: &str = "jNQXAC9IVRw";
/// A syntactically valid ID for a missing video, used to exercise error code 100.
pub const UNAVAILABLE_VIDEO_ID: &str = "aaaaaaaaaaa";
/// Longer public video for manual control checks.
pub const LONG_PUBLIC_VIDEO_ID: &str = "dQw4w9WgXcQ";

const VIDEO_ID_LEN: usize = 11;

/// Commands sent from the host page to the YouTube iframe.
///
/// Some commands are covered by protocol tests and reserved for T-205 even if
/// the PoC UI does not expose a control for them yet.
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq)]
pub enum PlayerCommand {
    Play,
    Pause,
    Stop,
    SeekTo {
        seconds: f64,
        allow_seek_ahead: bool,
    },
    Mute,
    UnMute,
    SetVolume(u8),
    GetCurrentTime,
    GetDuration,
    /// Subscribes to a widget event such as `onReady`, `onStateChange`, or `onError`.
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
            } => {
                let seconds = if seconds.is_finite() {
                    seconds.max(0.0)
                } else {
                    0.0
                };
                ("seekTo", vec![json!(seconds), json!(allow_seek_ahead)])
            }
            Self::Mute => ("mute", Vec::new()),
            Self::UnMute => ("unMute", Vec::new()),
            Self::SetVolume(volume) => ("setVolume", vec![json!((*volume).min(100))]),
            Self::GetCurrentTime => ("getCurrentTime", Vec::new()),
            Self::GetDuration => ("getDuration", Vec::new()),
            Self::AddEventListener(event) => ("addEventListener", vec![json!(event)]),
        }
    }
}

/// How the current page origin is passed to the official player.
///
/// YouTube expects an HTTP(S) `origin` query parameter. Custom-scheme origins
/// such as Tauri's production `tauri://localhost` (Linux) are omitted from the
/// URL; the bridge still validates incoming messages by origin and source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OriginPolicy {
    pub page_origin: String,
    pub iframe_origin_param: Option<String>,
}

impl OriginPolicy {
    pub fn for_origin(origin: &str) -> Self {
        let origin = origin.trim();
        let is_http_origin = origin.starts_with("http://") || origin.starts_with("https://");
        Self {
            page_origin: origin.to_string(),
            iframe_origin_param: is_http_origin.then(|| origin.to_string()),
        }
    }
}

/// Validates a YouTube video ID before it is placed into an embed URL.
pub fn is_valid_video_id(video_id: &str) -> bool {
    video_id.len() == VIDEO_ID_LEN
        && video_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

/// Builds the official embed URL with the JavaScript API enabled.
///
/// `widgetid` makes the embedded player echo the expected player id in its
/// `postMessage` payloads, matching the official widget bridge handshake.
/// Returns `None` when the video ID is invalid.
pub fn embed_url(video_id: &str, policy: &OriginPolicy) -> Option<String> {
    if !is_valid_video_id(video_id) {
        return None;
    }

    let mut url = format!(
        "{YOUTUBE_EMBED_BASE}{video_id}?enablejsapi=1&playsinline=1&widgetid={}",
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

/// Initial handshake message sent to the iframe until the player reports ready.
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerState {
    Unstarted,
    Ended,
    Playing,
    Paused,
    Buffering,
    VideoCued,
    Unknown(i64),
}

impl PlayerState {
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

    pub fn label(self) -> &'static str {
        match self {
            Self::Unstarted => "Unstarted",
            Self::Ended => "Ended",
            Self::Playing => "Playing",
            Self::Paused => "Paused",
            Self::Buffering => "Buffering",
            Self::VideoCued => "Video cued",
            Self::Unknown(_) => "Unknown",
        }
    }
}

/// YouTube player error codes relevant to Fetchly's embedded playback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerError {
    code: i64,
}

impl PlayerError {
    pub fn from_code(code: i64) -> Self {
        Self { code }
    }

    pub fn code(self) -> i64 {
        self.code
    }

    pub fn message_key(self) -> &'static str {
        match self.code {
            2 => "player_error_invalid_request",
            5 => "player_error_html5_player",
            100 => "player_error_video_not_found",
            101 | 150 => "player_error_embedding_disabled",
            153 => "player_error_origin_configuration",
            _ => "player_error_unknown",
        }
    }

    pub fn user_message(self) -> &'static str {
        match self.code {
            2 => "YouTube rejected the player request as invalid.",
            5 => "YouTube's HTML5 player could not play this video in the app webview.",
            100 => "This video is unavailable because it was removed, made private, or deleted.",
            101 | 150 => {
                "This video cannot be played in an embedded player: embedding is disabled by the owner, or the video is unavailable."
            }
            153 => {
                "YouTube rejected the embed because the app origin is not an acceptable HTTP(S) web origin (error 153)."
            }
            _ => "YouTube reported an unknown player error.",
        }
    }

    pub fn user_guidance(self) -> &'static str {
        match self.code {
            2 => "Reload the player or try another public video.",
            5 => {
                "Reload the player, check WebKitGTK/WebView2 and GStreamer codecs, or try another video."
            }
            100 => "Check the video ID or try another public video.",
            101 | 150 => {
                "Fetchly never bypasses embedding restrictions. The watch page (T-206) will explain this and offer an explicit action to open the validated watch URL on YouTube; for now choose another public video."
            }
            153 => {
                "Known Tauri custom-protocol limitation for production builds on Linux (tauri://localhost). Verify in dev or resolve the production origin strategy in T-205."
            }
            _ => "Reload the player or try another public video.",
        }
    }

    #[allow(dead_code)]
    pub fn is_embedding_disabled(self) -> bool {
        matches!(self.code, 101 | 150)
    }
}

/// Playback details parsed from an `infoDelivery` event.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerInfo {
    pub current_time: Option<f64>,
    pub duration: Option<f64>,
    pub player_state: Option<PlayerState>,
    pub muted: Option<bool>,
    pub volume: Option<f64>,
    pub video_title: Option<String>,
}

/// Parsed messages received from the official YouTube iframe.
#[derive(Clone, Debug, PartialEq)]
pub enum PlayerEvent {
    Ready,
    StateChanged(PlayerState),
    Info(PlayerInfo),
    Error(PlayerError),
    /// The player asked the host to (re)send the `listening` handshake.
    ReadyToListen,
    /// The player was already initialized before the host handshake finished.
    AlreadyInitialized,
    Unknown(String),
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

/// Formats seconds as `m:ss` or `h:mm:ss` for the PoC status display.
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

#[cfg(test)]
mod tests {
    use super::*;

    const DEV_ORIGIN: &str = "http://localhost:1420";
    const LINUX_PROD_ORIGIN: &str = "tauri://localhost";
    const WINDOWS_PROD_ORIGIN: &str = "http://tauri.localhost";

    #[test]
    fn dev_origin_is_passed_to_the_embed_and_url_encoded() {
        let policy = OriginPolicy::for_origin(DEV_ORIGIN);
        let url = embed_url(DEFAULT_VIDEO_ID, &policy).expect("valid video id");

        assert_eq!(
            url,
            "https://www.youtube.com/embed/jNQXAC9IVRw?enablejsapi=1&playsinline=1&widgetid=fetchly-player&origin=http%3A%2F%2Flocalhost%3A1420"
        );
        assert_eq!(policy.iframe_origin_param.as_deref(), Some(DEV_ORIGIN));
    }

    #[test]
    fn production_origins_are_handled_by_scheme() {
        let windows = OriginPolicy::for_origin(WINDOWS_PROD_ORIGIN);
        assert_eq!(
            windows.iframe_origin_param.as_deref(),
            Some("http://tauri.localhost")
        );
        assert!(
            embed_url(DEFAULT_VIDEO_ID, &windows)
                .unwrap()
                .contains("&origin=http%3A%2F%2Ftauri.localhost")
        );

        let linux = OriginPolicy::for_origin(LINUX_PROD_ORIGIN);
        assert_eq!(linux.iframe_origin_param, None);
        assert_eq!(
            embed_url(DEFAULT_VIDEO_ID, &linux).unwrap(),
            "https://www.youtube.com/embed/jNQXAC9IVRw?enablejsapi=1&playsinline=1&widgetid=fetchly-player"
        );
    }

    #[test]
    fn invalid_video_ids_are_rejected() {
        assert!(is_valid_video_id("jNQXAC9IVRw"));
        assert!(is_valid_video_id("dQw4w9WgXcQ"));
        assert!(is_valid_video_id("aaaaaaaaaaa"));
        assert!(is_valid_video_id("_-_-_-_-_-_"));
        assert!(!is_valid_video_id(""));
        assert!(!is_valid_video_id("short"));
        assert!(!is_valid_video_id("too-long-video-id"));
        assert!(!is_valid_video_id("jNQXAC9IVR!"));
        assert!(!is_valid_video_id("jNQXAC9IVR/"));
        assert!(embed_url("../../etc/passwd", &OriginPolicy::for_origin(DEV_ORIGIN)).is_none());
    }

    #[test]
    fn listening_message_matches_widget_handshake() {
        let value: Value = serde_json::from_str(&listening_message("p1")).unwrap();
        assert_eq!(value["event"], "listening");
        assert_eq!(value["id"], "p1");
        assert_eq!(value["channel"], "widget");
    }

    #[test]
    fn command_messages_match_widget_envelope() {
        let value: Value =
            serde_json::from_str(&command_message("p1", &PlayerCommand::Play)).unwrap();
        assert_eq!(value["event"], "command");
        assert_eq!(value["func"], "playVideo");
        assert_eq!(value["args"], json!([]));
        assert_eq!(value["id"], "p1");
        assert_eq!(value["channel"], "widget");

        let pause: Value =
            serde_json::from_str(&command_message("p1", &PlayerCommand::Pause)).unwrap();
        assert_eq!(pause["func"], "pauseVideo");

        let mute: Value =
            serde_json::from_str(&command_message("p1", &PlayerCommand::Mute)).unwrap();
        assert_eq!(mute["func"], "mute");
        let unmute: Value =
            serde_json::from_str(&command_message("p1", &PlayerCommand::UnMute)).unwrap();
        assert_eq!(unmute["func"], "unMute");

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
    }

    #[test]
    fn seek_and_volume_values_are_clamped() {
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
    fn info_and_duration_commands_are_available() {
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
    fn maps_player_error_codes_and_keys() {
        for (code, key) in [
            (2, "player_error_invalid_request"),
            (5, "player_error_html5_player"),
            (100, "player_error_video_not_found"),
            (101, "player_error_embedding_disabled"),
            (150, "player_error_embedding_disabled"),
            (153, "player_error_origin_configuration"),
            (999, "player_error_unknown"),
        ] {
            let raw = json!({"event": "onError", "info": code, "id": "p1"}).to_string();
            let parsed = parse_player_message(&raw, "p1").expect("error event");
            assert_eq!(parsed, PlayerEvent::Error(PlayerError::from_code(code)));

            let PlayerEvent::Error(error) = parsed else {
                unreachable!();
            };
            assert_eq!(error.code(), code);
            assert_eq!(error.message_key(), key);
            assert!(!error.user_message().is_empty());
            assert!(!error.user_guidance().is_empty());
        }

        assert!(PlayerError::from_code(101).is_embedding_disabled());
        assert!(PlayerError::from_code(150).is_embedding_disabled());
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
}
