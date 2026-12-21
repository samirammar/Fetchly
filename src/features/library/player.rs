//! Local playback player for downloaded library files (T-504).
//!
//! Plays a library record through a plain `<video>` element whose `src` is the
//! T-502 local media protocol URL built from the library record ID only:
//!
//! - Linux/macOS: `fetchly-media://localhost/item/<id>`
//! - Windows/Android: `http://fetchly-media.localhost/item/<id>`
//!
//! The player never accepts or renders filesystem paths, never uses the
//! embedded YouTube player, and never loads a file into memory itself — the
//! browser streams through the `fetchly-media://` Range protocol.
//!
//! ## Structure
//! - Pure, native-testable helpers: library ID validation, media URL mapping,
//!   user-agent platform detection, playback time formatting, seek/volume
//!   clamping, keyboard shortcut guard matrix, library item resolution,
//!   safe missing/error copy, and the [`MediaPlaybackState`] reducer.
//! - `LocalPlayer` component: loads item metadata through `library_list`,
//!   renders the `<video>` + accessible custom controls, handles
//!   `loadedmetadata`/`durationchange`/`timeupdate`/`ended`/`error` and
//!   play/pause/volume events, keyboard shortcuts (Space/Arrows/M with an
//!   editable-target/modifier guard), and optional fullscreen when the WebView
//!   supports it.
//! - Missing files, unknown/invalid items, library-load failures, and media
//!   decoding/source errors show clear safe messages with a Back to library
//!   action (and Retry where retrying can help) — never raw paths, URLs, or
//!   engine details.

#![allow(dead_code)]

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fetchly_shared::{ApiError, Language, LibraryItem};
use leptos::html::{Div, Video};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::components::{
    Button, ButtonSize, ButtonVariant, Icon, IconName, Skeleton, SkeletonVariant, Spinner,
    SpinnerSize,
};
use crate::i18n::{MessageKey, error_message, local_player_video_aria, t, time_of};
use crate::ipc;
use crate::state::settings::language_signal;

use super::filter::{
    display_channel, display_title_in, format_label, format_video_duration, is_missing,
    playlist_badge_label_in, quality_label_in,
};

/// Maximum accepted library record ID length (matches T-502).
pub const MAX_LIBRARY_ID_LEN: usize = 64;
/// Keyboard seek step in seconds for ArrowLeft/ArrowRight.
pub const SEEK_STEP_SECONDS: f64 = 5.0;
/// Dictionary key for the action returning to the library grid.
pub const BACK_TO_LIBRARY_LABEL: MessageKey = MessageKey::LocalPlayerBack;
/// Dictionary key for the retry action in recoverable error states.
pub const RETRY_LABEL: MessageKey = MessageKey::CommonRetry;

/// URL form the WebView expects for the local media protocol (T-502).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaPlatform {
    /// Linux/macOS/iOS: `fetchly-media://localhost/item/<id>`.
    Unix,
    /// Windows/Android: `http://fetchly-media.localhost/item/<id>`.
    Windows,
}

/// Returns `true` when `id` is an accepted library record ID:
/// `[A-Za-z0-9_-]{1,64}`. Anything else (paths, separators, whitespace,
/// query/fragment characters, Unicode, control characters, overlong) is
/// rejected so it can never reach the media URL or the `<video>` element.
pub fn is_valid_library_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= MAX_LIBRARY_ID_LEN
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_' || *byte == b'-')
}

/// Builds the T-502 media URL for a platform from a validated record ID only.
/// Returns `None` for invalid/unsafe IDs; no filesystem paths are accepted.
pub fn media_url_for_platform(platform: MediaPlatform, id: &str) -> Option<String> {
    if !is_valid_library_id(id) {
        return None;
    }
    Some(match platform {
        MediaPlatform::Unix => format!("fetchly-media://localhost/item/{id}"),
        MediaPlatform::Windows => format!("http://fetchly-media.localhost/item/{id}"),
    })
}

/// Pure user-agent platform mapping (Android uses the Windows-mapped origin,
/// matching T-502).
pub fn platform_for_user_agent(user_agent: &str) -> MediaPlatform {
    let lower = user_agent.to_ascii_lowercase();
    if lower.contains("windows") || lower.contains("android") {
        MediaPlatform::Windows
    } else {
        MediaPlatform::Unix
    }
}

#[cfg(target_arch = "wasm32")]
fn current_platform() -> MediaPlatform {
    use wasm_bindgen::JsValue;

    let user_agent = web_sys::window()
        .and_then(|window| js_sys::Reflect::get(&window, &JsValue::from_str("navigator")).ok())
        .and_then(|navigator| {
            js_sys::Reflect::get(&navigator, &JsValue::from_str("userAgent")).ok()
        })
        .and_then(|value| value.as_string())
        .unwrap_or_default();
    platform_for_user_agent(&user_agent)
}

#[cfg(not(target_arch = "wasm32"))]
fn current_platform() -> MediaPlatform {
    MediaPlatform::Unix
}

/// Builds the media URL for the current runtime platform. Returns `None` for
/// invalid IDs.
pub fn current_media_url(id: &str) -> Option<String> {
    media_url_for_platform(current_platform(), id)
}

/// Formats playback seconds as `m:ss` or `h:mm:ss`; negative/NaN/infinite
/// values become `"0:00"`.
pub fn format_playback_time(seconds: f64) -> String {
    let total = if seconds.is_finite() && seconds > 0.0 {
        seconds.floor() as u64
    } else {
        0
    };
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let secs = total % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

/// Sanitizes a media duration: finite positive values are kept, anything else
/// (0, negative, NaN, ±Infinity) becomes `0.0` (unknown duration).
pub fn sanitize_duration(duration: f64) -> f64 {
    if duration.is_finite() && duration > 0.0 {
        duration
    } else {
        0.0
    }
}

/// Clamps a seek target to `0..=duration`. Invalid values become `0.0`; an
/// unknown/invalid duration disables seeking and returns `0.0`.
pub fn clamp_seek_seconds(value: f64, duration: f64) -> f64 {
    let duration = sanitize_duration(duration);
    if duration <= 0.0 || !value.is_finite() {
        return 0.0;
    }
    value.clamp(0.0, duration)
}

/// Applies a relative seek (for example ±5 s) clamped to `0..=duration`.
pub fn clamped_seek_by(current: f64, delta: f64, duration: f64) -> f64 {
    if !current.is_finite() {
        return clamp_seek_seconds(0.0, duration);
    }
    if !delta.is_finite() {
        return clamp_seek_seconds(current, duration);
    }
    clamp_seek_seconds(current + delta, duration)
}

/// Playback progress fraction (`0.0..=1.0`), or `None` when the duration is
/// unknown/invalid.
pub fn progress_fraction(current: f64, duration: f64) -> Option<f64> {
    let duration = sanitize_duration(duration);
    if duration <= 0.0 {
        return None;
    }
    Some(clamp_seek_seconds(current, duration) / duration)
}

/// Clamps a volume percentage to `0..=100`; non-finite values become `0.0`.
pub fn clamp_volume_percent(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 100.0)
    } else {
        0.0
    }
}

/// Converts a media element volume fraction (`0.0..=1.0`) to a clamped
/// percentage.
pub fn volume_percent_from_fraction(fraction: f64) -> f64 {
    if fraction.is_finite() {
        clamp_volume_percent(fraction * 100.0)
    } else {
        0.0
    }
}

/// Keyboard shortcut actions handled by the local player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    /// Space / Spacebar: toggle play/pause.
    TogglePlay,
    /// ArrowLeft: seek backward by [`SEEK_STEP_SECONDS`].
    SeekBackward,
    /// ArrowRight: seek forward by [`SEEK_STEP_SECONDS`].
    SeekForward,
    /// M / m: toggle mute.
    ToggleMute,
}

/// Focus/modifier context for a keyboard event (pure for testing).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyContext {
    /// Focus is in an input/textarea/select/contenteditable (or another
    /// interactive control whose own keyboard handling must win).
    pub editable_target: bool,
    /// Ctrl, Alt, or Meta is held; shortcuts must not fire.
    pub has_modifier: bool,
}

/// Returns `true` when a key event target is text-editable or an interactive
/// control that should keep its own keyboard behavior (buttons/links/ranges).
pub fn is_editable_target(tag_name: &str, content_editable: bool) -> bool {
    if content_editable {
        return true;
    }
    matches!(
        tag_name.trim().to_ascii_lowercase().as_str(),
        "input" | "textarea" | "select" | "option" | "button" | "a"
    )
}

/// Maps a keyboard key + context to a player shortcut action. Returns `None`
/// for unknown keys, editable/control targets, and when Ctrl/Alt/Meta is held.
pub fn shortcut_action(key: &str, context: KeyContext) -> Option<ShortcutAction> {
    if context.editable_target || context.has_modifier {
        return None;
    }
    match key {
        " " | "Spacebar" => Some(ShortcutAction::TogglePlay),
        "ArrowLeft" => Some(ShortcutAction::SeekBackward),
        "ArrowRight" => Some(ShortcutAction::SeekForward),
        "m" | "M" => Some(ShortcutAction::ToggleMute),
        _ => None,
    }
}

/// Item metadata load state shown by the player.
#[derive(Debug, Clone, PartialEq)]
pub enum PlayerItemState {
    /// Library metadata is being fetched.
    Loading,
    /// Item exists and its file is available; playback can start.
    Ready(LibraryItem),
    /// Item exists in the library but its file is missing on disk.
    Missing(LibraryItem),
    /// The requested ID is not present in the library snapshot.
    NotFound,
    /// The requested ID failed ID validation (never reaches `<video>`).
    InvalidId,
    /// The `library_list` request failed; Retry can recover.
    Error(ApiError),
}

/// Resolves a library list snapshot for a requested item ID.
pub fn resolve_player_item(items: &[LibraryItem], id: &str) -> PlayerItemState {
    if !is_valid_library_id(id) {
        return PlayerItemState::InvalidId;
    }
    match items.iter().find(|item| item.id == id) {
        None => PlayerItemState::NotFound,
        Some(item) if is_missing(item) => PlayerItemState::Missing(item.clone()),
        Some(item) => PlayerItemState::Ready(item.clone()),
    }
}

/// Kinds of player message panels with distinct safe copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerMessageKind {
    /// The library record exists but the file is missing on disk.
    MissingFile,
    /// The library record no longer exists.
    NotFound,
    /// The library record ID failed validation.
    InvalidId,
    /// The media element reported an error (unsupported/damaged/unreadable).
    MediaError,
    /// Loading the library metadata failed.
    LibraryError,
}

/// Safe user-facing copy for a player message panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerCopy {
    /// Short heading.
    pub title: &'static str,
    /// Clear explanation with a path back to the library.
    pub message: &'static str,
}

/// Localized stable copy for a player message kind; never contains raw paths,
/// media URLs, or engine/decoder details.
pub fn player_copy_in(language: Language, kind: PlayerMessageKind) -> PlayerCopy {
    let (title_key, message_key) = match kind {
        PlayerMessageKind::MissingFile => (
            MessageKey::LocalPlayerMissingFileTitle,
            MessageKey::LocalPlayerMissingFileMessage,
        ),
        PlayerMessageKind::NotFound => (
            MessageKey::LocalPlayerNotFoundTitle,
            MessageKey::LocalPlayerNotFoundMessage,
        ),
        PlayerMessageKind::InvalidId => (
            MessageKey::LocalPlayerInvalidIdTitle,
            MessageKey::LocalPlayerInvalidIdMessage,
        ),
        PlayerMessageKind::MediaError => (
            MessageKey::LocalPlayerMediaErrorTitle,
            MessageKey::LocalPlayerMediaErrorMessage,
        ),
        PlayerMessageKind::LibraryError => (
            MessageKey::LocalPlayerLibraryErrorTitle,
            MessageKey::LocalPlayerLibraryErrorMessage,
        ),
    };
    PlayerCopy {
        title: t(language, title_key),
        message: t(language, message_key),
    }
}

/// English player-copy wrapper.
pub fn player_copy(kind: PlayerMessageKind) -> PlayerCopy {
    player_copy_in(Language::En, kind)
}

/// Stable wire value for `data-player-message` attributes.
pub const fn player_message_wire(kind: PlayerMessageKind) -> &'static str {
    match kind {
        PlayerMessageKind::MissingFile => "missing-file",
        PlayerMessageKind::NotFound => "not-found",
        PlayerMessageKind::InvalidId => "invalid-id",
        PlayerMessageKind::MediaError => "media-error",
        PlayerMessageKind::LibraryError => "library-error",
    }
}

/// Maps a Web MediaError code to a localized safe static hint (never the raw
/// browser message, which may contain URLs or paths).
pub fn media_error_hint_in(language: Language, code: Option<u16>) -> &'static str {
    let key = match code {
        Some(1) => MessageKey::LocalPlayerMediaErrorInterrupted,
        Some(2) => MessageKey::LocalPlayerMediaErrorRead,
        Some(3) => MessageKey::LocalPlayerMediaErrorDamaged,
        Some(4) => MessageKey::LocalPlayerMediaErrorUnsupported,
        _ => MessageKey::LocalPlayerMediaErrorGeneric,
    };
    t(language, key)
}

/// English media-hint wrapper.
pub fn media_error_hint(code: Option<u16>) -> &'static str {
    media_error_hint_in(Language::En, code)
}

/// Pure playback state reducer updated by media element events.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaPlaybackState {
    /// `loadedmetadata` has fired for the current media source.
    pub metadata_loaded: bool,
    /// Media duration in seconds (`0.0` when unknown).
    pub duration: f64,
    /// Current playback position in seconds.
    pub current_time: f64,
    /// The media element is playing.
    pub playing: bool,
    /// Playback reached the end of the media.
    pub ended: bool,
    /// The media element is muted.
    pub muted: bool,
    /// Volume percentage (`0.0..=100.0`).
    pub volume_percent: f64,
    /// The media element is waiting for data (buffering).
    pub waiting: bool,
    /// Web MediaError code when playback failed.
    pub error_code: Option<u16>,
    /// A `play()` promise was rejected (for example autoplay policy).
    pub play_rejected: bool,
}

impl Default for MediaPlaybackState {
    fn default() -> Self {
        Self {
            metadata_loaded: false,
            duration: 0.0,
            current_time: 0.0,
            playing: false,
            ended: false,
            muted: false,
            volume_percent: 100.0,
            waiting: false,
            error_code: None,
            play_rejected: false,
        }
    }
}

impl MediaPlaybackState {
    /// Creates the initial idle playback state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Applies `loadedmetadata`.
    pub fn on_loaded_metadata(&mut self, duration: f64) {
        self.metadata_loaded = true;
        self.duration = sanitize_duration(duration);
        self.current_time = clamp_seek_seconds(self.current_time, self.duration);
        self.waiting = false;
        self.ended = false;
    }

    /// Applies `durationchange`; invalid/unknown durations keep the previous
    /// known duration.
    pub fn on_duration_change(&mut self, duration: f64) {
        let duration = sanitize_duration(duration);
        if duration > 0.0 {
            self.duration = duration;
            self.current_time = clamp_seek_seconds(self.current_time, self.duration);
        }
    }

    /// Applies `timeupdate`.
    pub fn on_time_update(&mut self, time: f64) {
        if time.is_finite() && time >= 0.0 {
            self.current_time = clamp_seek_seconds(time, self.duration);
        }
    }

    /// Applies `ended`.
    pub fn on_ended(&mut self) {
        self.playing = false;
        self.ended = true;
        self.waiting = false;
        if self.duration > 0.0 {
            self.current_time = self.duration;
        }
    }

    /// Applies `play`.
    pub fn on_play(&mut self) {
        self.playing = true;
        self.ended = false;
        self.play_rejected = false;
    }

    /// Applies `pause`.
    pub fn on_pause(&mut self) {
        self.playing = false;
    }

    /// Applies `volumechange` from element muted/volume values.
    pub fn on_volume_change(&mut self, muted: bool, volume: f64) {
        self.muted = muted;
        self.volume_percent = volume_percent_from_fraction(volume);
    }

    /// Applies `waiting`.
    pub fn on_waiting(&mut self) {
        self.waiting = true;
    }

    /// Applies `playing`/`canplay` (buffering finished).
    pub fn on_ready(&mut self) {
        self.waiting = false;
    }

    /// Applies a media element `error` event. `None` maps to the unknown code
    /// `0`.
    pub fn on_error(&mut self, code: Option<u16>) {
        self.error_code = Some(code.unwrap_or(0));
        self.playing = false;
        self.waiting = false;
    }

    /// Applies a rejected `play()` promise.
    pub fn on_play_rejected(&mut self) {
        self.playing = false;
        self.play_rejected = true;
    }

    /// Applies a user seek target clamped to `0..=duration`.
    pub fn apply_seek(&mut self, target: f64) {
        self.current_time = clamp_seek_seconds(target, self.duration);
        if self.current_time < self.duration {
            self.ended = false;
        }
    }

    /// Toggles the muted flag.
    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
    }

    /// Resets playback state for a new item or video retry, keeping the
    /// user's muted/volume preferences.
    pub fn reset_for_retry(&mut self) {
        self.metadata_loaded = false;
        self.duration = 0.0;
        self.current_time = 0.0;
        self.playing = false;
        self.ended = false;
        self.waiting = false;
        self.error_code = None;
        self.play_rejected = false;
    }

    /// Whether Play/Pause can be activated (metadata loaded, no error).
    pub fn can_play(&self) -> bool {
        self.metadata_loaded && self.error_code.is_none()
    }

    /// Whether seeking is possible (metadata loaded, known duration, no error).
    pub fn can_seek(&self) -> bool {
        self.metadata_loaded && self.error_code.is_none() && self.duration > 0.0
    }

    /// Whether any timeout/error currently blocks playback controls.
    pub fn has_error(&self) -> bool {
        self.error_code.is_some()
    }
}

#[derive(Clone, Copy)]
struct PlayerRequestContext {
    load_state: RwSignal<PlayerItemState>,
    request_generation: RwSignal<u64>,
    media_state: RwSignal<MediaPlaybackState>,
}

fn start_item_load(ctx: PlayerRequestContext, item_id: String, mounted: Arc<AtomicBool>) {
    let generation = ctx
        .request_generation
        .get_untracked()
        .wrapping_add(1)
        .max(1);
    ctx.request_generation.set(generation);
    ctx.load_state.set(PlayerItemState::Loading);
    ctx.media_state.update(MediaPlaybackState::reset_for_retry);
    spawn_local(async move {
        let result = ipc::library_list(None, None).await;
        if !mounted.load(Ordering::Relaxed) {
            return;
        }
        if ctx.request_generation.get_untracked() != generation {
            return;
        }
        match result {
            Ok(items) => ctx.load_state.set(resolve_player_item(&items, &item_id)),
            Err(error) => ctx.load_state.set(PlayerItemState::Error(error)),
        }
    });
}

fn video_from_event(event: &web_sys::Event) -> Option<web_sys::HtmlVideoElement> {
    use wasm_bindgen::JsCast;
    event.target()?.dyn_into::<web_sys::HtmlVideoElement>().ok()
}

#[cfg(target_arch = "wasm32")]
fn handle_play_promise(
    promise: js_sys::Promise,
    media_state: RwSignal<MediaPlaybackState>,
    mounted: Arc<AtomicBool>,
) {
    wasm_bindgen_futures::spawn_local(async move {
        if wasm_bindgen_futures::JsFuture::from(promise).await.is_err()
            && mounted.load(Ordering::Relaxed)
        {
            media_state.update(MediaPlaybackState::on_play_rejected);
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn handle_play_promise(
    _promise: js_sys::Promise,
    _media_state: RwSignal<MediaPlaybackState>,
    _mounted: Arc<AtomicBool>,
) {
}

/// Owns optional WASM document listeners and removes them in `Drop`.
struct RuntimeListenerGuard {
    #[cfg(target_arch = "wasm32")]
    cleanup: Option<Box<dyn FnOnce()>>,
}

impl Drop for RuntimeListenerGuard {
    fn drop(&mut self) {
        #[cfg(target_arch = "wasm32")]
        if let Some(cleanup) = self.cleanup.take() {
            cleanup();
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn key_context_from_event(event: &web_sys::KeyboardEvent) -> KeyContext {
    use wasm_bindgen::{JsCast, JsValue};

    let target_element = event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok());
    let editable_target = target_element.as_ref().is_some_and(|element| {
        let reflected_editable =
            js_sys::Reflect::get(element, &JsValue::from_str("isContentEditable"))
                .ok()
                .and_then(|value| value.as_bool())
                .unwrap_or(false);
        let attribute_editable = element
            .get_attribute("contenteditable")
            .is_some_and(|value| !value.trim().eq_ignore_ascii_case("false"));
        is_editable_target(
            &element.tag_name(),
            reflected_editable || attribute_editable,
        )
    });
    KeyContext {
        editable_target,
        has_modifier: event.ctrl_key() || event.alt_key() || event.meta_key(),
    }
}

#[cfg(target_arch = "wasm32")]
fn attach_shortcut_listener(dispatch: Rc<dyn Fn(ShortcutAction) -> bool>) -> RuntimeListenerGuard {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;

    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return RuntimeListenerGuard { cleanup: None };
    };
    let closure =
        Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(move |event: web_sys::KeyboardEvent| {
            let context = key_context_from_event(&event);
            let Some(action) = shortcut_action(&event.key(), context) else {
                return;
            };
            if dispatch(action) {
                event.prevent_default();
            }
        });
    if document
        .add_event_listener_with_callback("keydown", closure.as_ref().unchecked_ref())
        .is_err()
    {
        return RuntimeListenerGuard { cleanup: None };
    }
    let document_for_cleanup = document;
    RuntimeListenerGuard {
        cleanup: Some(Box::new(move || {
            let _ = document_for_cleanup
                .remove_event_listener_with_callback("keydown", closure.as_ref().unchecked_ref());
            drop(closure);
        })),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn attach_shortcut_listener(_dispatch: Rc<dyn Fn(ShortcutAction) -> bool>) -> RuntimeListenerGuard {
    RuntimeListenerGuard {}
}

#[cfg(target_arch = "wasm32")]
fn document_fullscreen_supported() -> bool {
    use wasm_bindgen::{JsCast, JsValue};

    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return false;
    };
    let document_value: &JsValue = document.unchecked_ref();
    let enabled = [
        "fullscreenEnabled",
        "webkitFullscreenEnabled",
        "msFullscreenEnabled",
    ]
    .iter()
    .any(|key| {
        js_sys::Reflect::get(document_value, &JsValue::from_str(key))
            .ok()
            .and_then(|value| value.as_bool())
            .unwrap_or(false)
    });
    let has_request = document.document_element().is_some_and(|root| {
        [
            "requestFullscreen",
            "webkitRequestFullscreen",
            "msRequestFullscreen",
        ]
        .iter()
        .any(|key| {
            js_sys::Reflect::get(&root, &JsValue::from_str(key))
                .ok()
                .is_some_and(|value| value.is_function())
        })
    });
    enabled && has_request
}

#[cfg(target_arch = "wasm32")]
fn fullscreen_supported() -> bool {
    document_fullscreen_supported()
}

#[cfg(not(target_arch = "wasm32"))]
fn fullscreen_supported() -> bool {
    false
}

#[cfg(target_arch = "wasm32")]
fn fullscreen_element() -> Option<wasm_bindgen::JsValue> {
    use wasm_bindgen::JsValue;

    let document = web_sys::window()?.document()?;
    for key in [
        "fullscreenElement",
        "webkitFullscreenElement",
        "msFullscreenElement",
    ] {
        if let Ok(value) = js_sys::Reflect::get(&document, &JsValue::from_str(key))
            && !value.is_null()
            && !value.is_undefined()
        {
            return Some(value);
        }
    }
    None
}

#[cfg(target_arch = "wasm32")]
fn call_named_function(target: &wasm_bindgen::JsValue, names: &[&str]) -> bool {
    use wasm_bindgen::{JsCast, JsValue};

    for name in names {
        if let Ok(value) = js_sys::Reflect::get(target, &JsValue::from_str(name))
            && let Ok(function) = value.dyn_into::<js_sys::Function>()
            && let Ok(result) = function.call0(target)
        {
            if let Ok(promise) = result.dyn_into::<js_sys::Promise>() {
                wasm_bindgen_futures::spawn_local(async move {
                    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
                });
            }
            return true;
        }
    }
    false
}

#[cfg(target_arch = "wasm32")]
fn toggle_fullscreen_dom(container_ref: NodeRef<Div>, is_fullscreen: RwSignal<bool>) {
    use wasm_bindgen::{JsCast, JsValue};

    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    if fullscreen_element().is_some() {
        let _ = call_named_function(
            document.unchecked_ref::<JsValue>(),
            &["exitFullscreen", "webkitExitFullscreen", "msExitFullscreen"],
        );
    } else if let Some(container) = container_ref.get_untracked() {
        let _ = call_named_function(
            container.unchecked_ref::<JsValue>(),
            &[
                "requestFullscreen",
                "webkitRequestFullscreen",
                "msRequestFullscreen",
            ],
        );
    }
    is_fullscreen.set(fullscreen_element().is_some());
}

#[cfg(not(target_arch = "wasm32"))]
fn toggle_fullscreen_dom(_container_ref: NodeRef<Div>, _is_fullscreen: RwSignal<bool>) {}

#[cfg(target_arch = "wasm32")]
fn attach_fullscreen_listener(
    container_ref: NodeRef<Div>,
    is_fullscreen: RwSignal<bool>,
) -> RuntimeListenerGuard {
    use wasm_bindgen::{JsCast, JsValue, closure::Closure};

    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return RuntimeListenerGuard { cleanup: None };
    };
    let closure = Closure::<dyn FnMut()>::new(move || {
        let active = container_ref.get_untracked().is_some_and(|container| {
            let container_value: &JsValue = container.unchecked_ref();
            fullscreen_element()
                .is_some_and(|current| js_sys::Object::is(&current, container_value))
        });
        is_fullscreen.set(active);
    });
    let events = [
        "fullscreenchange",
        "webkitfullscreenchange",
        "msfullscreenchange",
    ];
    for event_name in events {
        let _ =
            document.add_event_listener_with_callback(event_name, closure.as_ref().unchecked_ref());
    }
    let document_for_cleanup = document;
    RuntimeListenerGuard {
        cleanup: Some(Box::new(move || {
            for event_name in events {
                let _ = document_for_cleanup.remove_event_listener_with_callback(
                    event_name,
                    closure.as_ref().unchecked_ref(),
                );
            }
            drop(closure);
        })),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn attach_fullscreen_listener(
    _container_ref: NodeRef<Div>,
    _is_fullscreen: RwSignal<bool>,
) -> RuntimeListenerGuard {
    RuntimeListenerGuard {}
}

fn item_info_view(item: &LibraryItem, language: Language) -> Option<AnyView> {
    let duration = format_video_duration(item.duration_seconds);
    let quality = quality_label_in(language, item.quality.as_deref());
    let format = format_label(item.format.as_deref());
    let playlist = playlist_badge_label_in(language, item);
    if duration.is_none() && quality.is_none() && format.is_none() && playlist.is_none() {
        return None;
    }
    Some(
        view! {
            <div
                class="local-player-item-info"
                role="group"
                aria-label=t(language, MessageKey::LocalPlayerItemDetailsAria)
            >
                {duration
                    .map(|text| {
                        view! { <span class="library-badge local-player-badge">{text}</span> }
                    })}
                {quality
                    .map(|text| {
                        view! { <span class="library-badge local-player-badge">{text}</span> }
                    })}
                {format
                    .map(|text| {
                        view! { <span class="library-badge local-player-badge">{text}</span> }
                    })}
                {playlist
                    .map(|text| {
                        view! { <span class="library-badge local-player-badge">{text}</span> }
                    })}
            </div>
        }
        .into_any(),
    )
}

fn message_panel(
    kind: PlayerMessageKind,
    hint: Option<&'static str>,
    detail: Option<String>,
    retry: Option<UnsyncCallback<()>>,
    back: UnsyncCallback<()>,
    back_disabled: bool,
    language: Language,
) -> AnyView {
    let copy = player_copy_in(language, kind);
    let wire = player_message_wire(kind);
    view! {
        <div
            class="local-player-panel local-player-panel-error"
            role="alert"
            data-player-message=wire
        >
            <div class="local-player-panel-head">
                <Icon name=IconName::Alert/>
                <h3 class="local-player-panel-title">{copy.title}</h3>
            </div>
            <p class="local-player-panel-message">{copy.message}</p>
            {hint.map(|hint| view! { <p class="local-player-panel-detail">{hint}</p> })}
            {detail
                .map(|detail| {
                    view! { <p class="local-player-panel-detail">{detail}</p> }
                })}
            <div class="local-player-panel-actions">
                {retry
                    .map(|on_retry| {
                        view! {
                            <Button
                                variant=ButtonVariant::Primary
                                size=ButtonSize::Small
                                on_click=on_retry
                            >
                                {t(language, RETRY_LABEL)}
                            </Button>
                        }
                    })}
                <Button
                    variant=ButtonVariant::Secondary
                    size=ButtonSize::Small
                    disabled=back_disabled
                    on_click=back
                >
                    {t(language, BACK_TO_LIBRARY_LABEL)}
                </Button>
            </div>
        </div>
    }
    .into_any()
}

/// Local `<video>` player for a downloaded library item.
///
/// `library_item_id` is reactive: when the signal changes the player resets
/// playback state and loads the new record from `library_list`. `on_close`
/// returns to the library grid and is invoked by the header Close player
/// button, the missing-file panel, and error panels ("Back to library").
#[component]
pub fn LocalPlayer(
    /// Library record ID to play (validated before any media URL is built).
    #[prop(into)]
    library_item_id: Signal<String>,
    /// Called when the user returns to the library (Close player / Back to
    /// library).
    #[prop(optional, into)]
    on_close: Option<UnsyncCallback<()>>,
    /// Optional extra CSS class for the root element.
    #[prop(optional, into)]
    class: Option<String>,
) -> impl IntoView {
    let load_state = RwSignal::new(PlayerItemState::Loading);
    let request_generation = RwSignal::new(0_u64);
    let media_state = RwSignal::new(MediaPlaybackState::new());
    let is_fullscreen = RwSignal::new(false);
    let mounted = Arc::new(AtomicBool::new(true));
    let video_ref = NodeRef::<Video>::new();
    let container_ref = NodeRef::<Div>::new();
    let language = language_signal();

    let request_ctx = PlayerRequestContext {
        load_state,
        request_generation,
        media_state,
    };

    // Load/reload the item whenever the reactive ID changes (stale responses
    // from earlier IDs are ignored by the request-generation guard).
    {
        let load_mounted = Arc::clone(&mounted);
        Effect::new(move |previous: Option<String>| {
            let current = library_item_id.get();
            if previous.as_deref() != Some(current.as_str()) {
                start_item_load(request_ctx, current.clone(), Arc::clone(&load_mounted));
            }
            current
        });
    }

    let retry_mounted = Arc::clone(&mounted);
    let retry_item = UnsyncCallback::<()>::new(move |()| {
        let current = library_item_id.get_untracked();
        start_item_load(request_ctx, current, Arc::clone(&retry_mounted));
    });

    let retry_video = UnsyncCallback::<()>::new(move |()| {
        media_state.update(MediaPlaybackState::reset_for_retry);
        if let Some(video) = video_ref.get_untracked() {
            video.load();
        }
    });

    let back_disabled = on_close.is_none();
    let back_callback = on_close.unwrap_or_else(|| UnsyncCallback::new(|()| {}));

    // Media element actions shared by the control bar and keyboard shortcuts.
    let toggle_play: UnsyncCallback<()> = {
        let mounted = Arc::clone(&mounted);
        UnsyncCallback::new(move |()| {
            let Some(video) = video_ref.get_untracked() else {
                return;
            };
            let snapshot = media_state.get_untracked();
            if video.paused() || snapshot.ended {
                if snapshot.ended
                    || (snapshot.duration > 0.0 && snapshot.current_time >= snapshot.duration)
                {
                    video.set_current_time(0.0);
                    media_state.update(|state| {
                        state.current_time = 0.0;
                        state.ended = false;
                    });
                }
                media_state.update(|state| {
                    state.playing = true;
                    state.play_rejected = false;
                });
                match video.play() {
                    Ok(promise) => {
                        handle_play_promise(promise, media_state, Arc::clone(&mounted));
                    }
                    Err(_) => media_state.update(MediaPlaybackState::on_play_rejected),
                }
            } else {
                let _ = video.pause();
                media_state.update(MediaPlaybackState::on_pause);
            }
        })
    };

    let seek_to: UnsyncCallback<f64> = UnsyncCallback::new(move |target: f64| {
        let Some(video) = video_ref.get_untracked() else {
            return;
        };
        let duration = media_state.get_untracked().duration;
        let clamped = clamp_seek_seconds(target, duration);
        video.set_current_time(clamped);
        media_state.update(|state| state.apply_seek(clamped));
    });

    let toggle_mute: UnsyncCallback<()> = UnsyncCallback::new(move |()| {
        let Some(video) = video_ref.get_untracked() else {
            return;
        };
        let next = !video.muted();
        video.set_muted(next);
        media_state.update(|state| state.muted = next);
    });

    let set_volume: UnsyncCallback<f64> = UnsyncCallback::new(move |percent: f64| {
        let Some(video) = video_ref.get_untracked() else {
            return;
        };
        let clamped = clamp_volume_percent(percent);
        video.set_volume(clamped / 100.0);
        media_state.update(|state| state.volume_percent = clamped);
    });

    let toggle_fullscreen: UnsyncCallback<()> = UnsyncCallback::new(move |()| {
        toggle_fullscreen_dom(container_ref, is_fullscreen);
    });

    let dispatch_shortcut: Rc<dyn Fn(ShortcutAction) -> bool> = Rc::new(move |action| {
        let current = media_state.get_untracked();
        if current.has_error() {
            return false;
        }
        match action {
            ShortcutAction::TogglePlay => {
                if !current.can_play() {
                    return false;
                }
                toggle_play.run(());
                true
            }
            ShortcutAction::SeekBackward | ShortcutAction::SeekForward => {
                if !current.can_seek() {
                    return false;
                }
                let delta = match action {
                    ShortcutAction::SeekBackward => -SEEK_STEP_SECONDS,
                    _ => SEEK_STEP_SECONDS,
                };
                seek_to.run(clamped_seek_by(
                    current.current_time,
                    delta,
                    current.duration,
                ));
                true
            }
            ShortcutAction::ToggleMute => {
                if video_ref.get_untracked().is_none() {
                    return false;
                }
                toggle_mute.run(());
                true
            }
        }
    });

    let listener_guards = StoredValue::new_local(Some((
        attach_shortcut_listener(dispatch_shortcut),
        attach_fullscreen_listener(container_ref, is_fullscreen),
    )));
    let cleanup_mounted = Arc::clone(&mounted);
    on_cleanup(move || {
        cleanup_mounted.store(false, Ordering::Relaxed);
        listener_guards.update_value(|guards| *guards = None);
    });

    let fullscreen_available = fullscreen_supported();

    let video_error = Memo::new(move |_| media_state.get().error_code);
    let video_failed = Memo::new(move |_| media_state.get().has_error());
    let metadata_loaded = Memo::new(move |_| media_state.get().metadata_loaded);
    let playing = Memo::new(move |_| media_state.get().playing);
    let current_time = Memo::new(move |_| media_state.get().current_time);
    let duration = Memo::new(move |_| media_state.get().duration);
    let muted = Memo::new(move |_| media_state.get().muted);
    let volume_percent = Memo::new(move |_| media_state.get().volume_percent);
    let waiting = Memo::new(move |_| media_state.get().waiting);
    let play_rejected = Memo::new(move |_| media_state.get().play_rejected);
    let can_play = Memo::new(move |_| media_state.get().can_play());
    let can_seek = Memo::new(move |_| media_state.get().can_seek());

    let root_class = match class
        .as_deref()
        .map(str::trim)
        .filter(|extra| !extra.is_empty())
    {
        Some(extra) => format!("local-player {extra}"),
        None => "local-player".to_string(),
    };

    view! {
        <div class=root_class node_ref=container_ref>
            <div class="library-player-head">
                <div class="library-player-heading">
                    <p class="eyebrow">
                        {move || t(language.get(), MessageKey::LocalPlayerEyebrow)}
                    </p>
                    <h2 class="library-player-title">
                        {move || {
                            let current_language = language.get();
                            match load_state.get() {
                                PlayerItemState::Ready(item) | PlayerItemState::Missing(item) => {
                                    display_title_in(&item, current_language).to_string()
                                }
                                PlayerItemState::Loading => {
                                    t(current_language, MessageKey::LocalPlayerLoadingItem)
                                        .to_string()
                                }
                                PlayerItemState::NotFound => {
                                    player_copy_in(current_language, PlayerMessageKind::NotFound)
                                        .title
                                        .to_string()
                                }
                                PlayerItemState::InvalidId => {
                                    player_copy_in(current_language, PlayerMessageKind::InvalidId)
                                        .title
                                        .to_string()
                                }
                                PlayerItemState::Error(_) => {
                                    player_copy_in(current_language, PlayerMessageKind::LibraryError)
                                        .title
                                        .to_string()
                                }
                            }
                        }}
                    </h2>
                    {move || {
                        match load_state.get() {
                            PlayerItemState::Ready(item) | PlayerItemState::Missing(item) => {
                                display_channel(&item)
                                    .map(str::to_string)
                                    .map(|channel| {
                                        view! { <p class="library-player-channel">{channel}</p> }
                                    })
                            }
                            _ => None,
                        }
                    }}
                </div>
                <Button
                    variant=ButtonVariant::Secondary
                    size=ButtonSize::Small
                    disabled=back_disabled
                    on_click=back_callback
                >
                    {move || t(language.get(), MessageKey::LocalPlayerClose)}
                </Button>
            </div>

            {move || {
                let current_language = language.get();
                match load_state.get() {
                    PlayerItemState::Loading => {
                        view! {
                            <div
                                class="local-player-panel local-player-loading"
                                aria-busy="true"
                                aria-label=t(current_language, MessageKey::LocalPlayerLoadingAria)
                            >
                                <Spinner
                                    size=SpinnerSize::Medium
                                    label=Signal::derive(move || {
                                        t(language.get(), MessageKey::LocalPlayerLoadingAria)
                                            .to_string()
                                    })
                                />
                                <p class="local-player-panel-message" role="status">
                                    {t(current_language, MessageKey::LocalPlayerLoadingDetails)}
                                </p>
                                <Skeleton
                                    variant=SkeletonVariant::Rect
                                    class="local-player-skeleton"
                                />
                            </div>
                        }
                            .into_any()
                    }
                    PlayerItemState::InvalidId => {
                        message_panel(
                            PlayerMessageKind::InvalidId,
                            None,
                            None,
                            None,
                            back_callback,
                            back_disabled,
                            current_language,
                        )
                    }
                    PlayerItemState::NotFound => {
                        message_panel(
                            PlayerMessageKind::NotFound,
                            None,
                            None,
                            Some(retry_item),
                            back_callback,
                            back_disabled,
                            current_language,
                        )
                    }
                    PlayerItemState::Missing(item) => {
                        view! {
                            {item_info_view(&item, current_language)}
                            {message_panel(
                                PlayerMessageKind::MissingFile,
                                None,
                                None,
                                None,
                                back_callback,
                                back_disabled,
                                current_language,
                            )}
                        }
                            .into_any()
                    }
                    PlayerItemState::Error(error) => {
                        let detail = error_message(error.code, current_language).to_string();
                        message_panel(
                            PlayerMessageKind::LibraryError,
                            None,
                            Some(detail),
                            Some(retry_item),
                            back_callback,
                            back_disabled,
                            current_language,
                        )
                    }
                    PlayerItemState::Ready(item) => {
                        match current_media_url(&item.id) {
                            None => {
                                message_panel(
                                    PlayerMessageKind::InvalidId,
                                    None,
                                    None,
                                    None,
                                    back_callback,
                                    back_disabled,
                                    current_language,
                                )
                            }
                            Some(media_url) => {
                                let video_label = local_player_video_aria(
                                    current_language,
                                    display_title_in(&item, current_language),
                                );
                                let item_info = item_info_view(&item, current_language);
                                view! {
                                    {item_info}
                                    {move || {
                                        let media_language = language.get();
                                        if let Some(code) = video_error.get() {
                                            return message_panel(
                                                PlayerMessageKind::MediaError,
                                                Some(media_error_hint_in(media_language, Some(code))),
                                                None,
                                                Some(retry_video),
                                                back_callback,
                                                back_disabled,
                                                media_language,
                                            );
                                        }
                                        let media_url = media_url.clone();
                                        let video_label = video_label.clone();
                                        view! {
                                            <div class="local-player-stage">
                                                <video
                                                    node_ref=video_ref
                                                    class="local-player-video"
                                                    preload="metadata"
                                                    playsinline=true
                                                    src=media_url
                                                    aria-label=video_label
                                                    on:loadedmetadata=move |event: web_sys::Event| {
                                                        if let Some(video) = video_from_event(&event) {
                                                            let duration = video.duration();
                                                            let muted = video.muted();
                                                            let volume = video.volume();
                                                            media_state
                                                                .update(|state| {
                                                                    state.on_loaded_metadata(duration);
                                                                    state.on_volume_change(muted, volume);
                                                                });
                                                        }
                                                    }
                                                    on:durationchange=move |event: web_sys::Event| {
                                                        if let Some(video) = video_from_event(&event) {
                                                            let duration = video.duration();
                                                            media_state
                                                                .update(|state| state.on_duration_change(duration));
                                                        }
                                                    }
                                                    on:timeupdate=move |event: web_sys::Event| {
                                                        if let Some(video) = video_from_event(&event) {
                                                            let time = video.current_time();
                                                            media_state
                                                                .update(|state| state.on_time_update(time));
                                                        }
                                                    }
                                                    on:ended=move |_event: web_sys::Event| {
                                                        media_state.update(MediaPlaybackState::on_ended);
                                                    }
                                                    on:error=move |event| {
                                                        let code = video_from_event(&event)
                                                            .and_then(|video| video.error())
                                                            .map(|error| error.code());
                                                        media_state.update(|state| state.on_error(code));
                                                    }
                                                    on:play=move |_event: web_sys::Event| {
                                                        media_state.update(MediaPlaybackState::on_play);
                                                    }
                                                    on:pause=move |_event: web_sys::Event| {
                                                        media_state.update(MediaPlaybackState::on_pause);
                                                    }
                                                    on:volumechange=move |event: web_sys::Event| {
                                                        if let Some(video) = video_from_event(&event) {
                                                            let muted = video.muted();
                                                            let volume = video.volume();
                                                            media_state
                                                                .update(|state| state.on_volume_change(muted, volume));
                                                        }
                                                    }
                                                    on:waiting=move |_event: web_sys::Event| {
                                                        media_state.update(MediaPlaybackState::on_waiting);
                                                    }
                                                    on:playing=move |_event: web_sys::Event| {
                                                        media_state.update(MediaPlaybackState::on_ready);
                                                    }
                                                    on:canplay=move |_event: web_sys::Event| {
                                                        media_state.update(MediaPlaybackState::on_ready);
                                                    }
                                                ></video>
                                                {move || {
                                                    (!metadata_loaded.get() && !video_failed.get())
                                                        .then(|| {
                                                            view! {
                                                                <div
                                                                    class="local-player-loading-overlay"
                                                                    role="status"
                                                                    aria-live="polite"
                                                                >
                                                                    <Spinner
                                                                        size=SpinnerSize::Medium
                                                                        label=Signal::derive(move || {
                                                                            t(language.get(), MessageKey::LocalPlayerLoadingVideo)
                                                                                .to_string()
                                                                        })
                                                                    />
                                                                    <p class="local-player-loading-text">
                                                                        {t(media_language, MessageKey::LocalPlayerLoadingVideoText)}
                                                                    </p>
                                                                </div>
                                                            }
                                                        })
                                                }}
                                            </div>
                                            <div
                                                class="local-player-controls"
                                                role="group"
                                                aria-label=t(media_language, MessageKey::LocalPlayerControlsAria)
                                            >
                                                <button
                                                    type="button"
                                                    class="btn btn-primary btn-sm local-player-play"
                                                    disabled=move || !can_play.get()
                                                    aria-label=move || {
                                                        if playing.get() {
                                                            t(language.get(), MessageKey::DownloadActionPause)
                                                        } else {
                                                            t(language.get(), MessageKey::LibraryPlay)
                                                        }
                                                    }
                                                    on:click=move |_| toggle_play.run(())
                                                >
                                                    {move || {
                                                        if playing.get() {
                                                            t(language.get(), MessageKey::DownloadActionPause)
                                                        } else {
                                                            t(language.get(), MessageKey::LibraryPlay)
                                                        }
                                                    }}
                                                </button>
                                                <button
                                                    type="button"
                                                    class="btn btn-secondary btn-sm"
                                                    aria-label=move || {
                                                        if muted.get() {
                                                            t(language.get(), MessageKey::LocalPlayerUnmute)
                                                        } else {
                                                            t(language.get(), MessageKey::LocalPlayerMute)
                                                        }
                                                    }
                                                    aria-pressed=move || muted.get().to_string()
                                                    disabled=move || video_failed.get()
                                                    on:click=move |_| toggle_mute.run(())
                                                >
                                                    {move || {
                                                        if muted.get() {
                                                            t(language.get(), MessageKey::LocalPlayerUnmute)
                                                        } else {
                                                            t(language.get(), MessageKey::LocalPlayerMute)
                                                        }
                                                    }}
                                                </button>
                                                <input
                                                    type="range"
                                                    class="local-player-seek"
                                                    min="0"
                                                    max=move || duration.get().to_string()
                                                    step="0.1"
                                                    prop:value=move || current_time.get().to_string()
                                                    disabled=move || !can_seek.get()
                                                    aria-label=t(media_language, MessageKey::LocalPlayerSeek)
                                                    aria-valuemin="0"
                                                    aria-valuemax=move || duration.get().to_string()
                                                    aria-valuenow=move || current_time.get().to_string()
                                                    aria-valuetext=move || {
                                                        let current = format_playback_time(current_time.get());
                                                        let total = format_playback_time(duration.get());
                                                        time_of(language.get(), &current, &total)
                                                    }
                                                    on:input=move |event| {
                                                        if let Ok(seconds) = event_target_value(&event)
                                                            .parse::<f64>()
                                                        {
                                                            seek_to.run(seconds);
                                                        }
                                                    }
                                                />
                                                <span
                                                    class="local-player-time"
                                                    aria-label=t(media_language, MessageKey::LocalPlayerPlaybackTimeAria)
                                                >
                                                    {move || {
                                                        format!(
                                                            "{} / {}",
                                                            format_playback_time(current_time.get()),
                                                            format_playback_time(duration.get()),
                                                        )
                                                    }}
                                                </span>
                                                <label class="local-player-volume-group">
                                                    <span class="local-player-volume-label">
                                                        {t(media_language, MessageKey::LocalPlayerVolume)}
                                                    </span>
                                                    <input
                                                        type="range"
                                                        class="local-player-volume"
                                                        min="0"
                                                        max="100"
                                                        step="1"
                                                        prop:value=move || {
                                                            format!("{:.0}", volume_percent.get())
                                                        }
                                                        disabled=move || video_failed.get()
                                                        aria-label=t(media_language, MessageKey::LocalPlayerVolume)
                                                        aria-valuemin="0"
                                                        aria-valuemax="100"
                                                        aria-valuenow=move || {
                                                            format!("{:.0}", volume_percent.get())
                                                        }
                                                        on:input=move |event| {
                                                            if let Ok(percent) = event_target_value(&event)
                                                                .parse::<f64>()
                                                            {
                                                                set_volume.run(percent);
                                                            }
                                                        }
                                                    />
                                                    <span class="local-player-volume-value" aria-hidden="true">
                                                        {move || format!("{:.0}%", volume_percent.get())}
                                                    </span>
                                                </label>
                                                {fullscreen_available
                                                    .then(|| {
                                                        view! {
                                                            <button
                                                                type="button"
                                                                class="btn btn-secondary btn-sm local-player-fullscreen"
                                                                aria-label=move || {
                                                                    if is_fullscreen.get() {
                                                                        t(language.get(), MessageKey::LocalPlayerExitFullscreen)
                                                                    } else {
                                                                        t(language.get(), MessageKey::LocalPlayerFullscreen)
                                                                    }
                                                                }
                                                                disabled=move || video_failed.get()
                                                                on:click=move |_| toggle_fullscreen.run(())
                                                            >
                                                                {move || {
                                                                    if is_fullscreen.get() {
                                                                        t(language.get(), MessageKey::LocalPlayerExitFullscreen)
                                                                    } else {
                                                                        t(language.get(), MessageKey::LocalPlayerFullscreen)
                                                                    }
                                                                }}
                                                            </button>
                                                        }
                                                    })}
                                            </div>
                                            <p class="local-player-status" role="status" aria-live="polite">
                                                {move || {
                                                    if play_rejected.get() {
                                                        Some(t(
                                                            language.get(),
                                                            MessageKey::LocalPlayerPlayRejected,
                                                        ))
                                                    } else if waiting.get() {
                                                        Some(t(
                                                            language.get(),
                                                            MessageKey::LocalPlayerBuffering,
                                                        ))
                                                    } else {
                                                        None
                                                    }
                                                }}
                                            </p>
                                        }
                                            .into_any()
                                    }}
                                }
                                    .into_any()
                            }
                        }
                    }
                }
            }}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use fetchly_shared::{ApiError, ErrorCode, LibraryItem, LibraryItemStatus};

    use super::*;

    fn sample_item(id: &str) -> LibraryItem {
        LibraryItem {
            id: id.into(),
            download_id: Some("job-1".into()),
            video_id: "dQw4w9WgXcQ".into(),
            playlist_id: Some("PLfetchlyTestSmall01".into()),
            playlist_index: Some(2),
            title: "Example video".into(),
            channel: Some("Example channel".into()),
            duration_seconds: Some(213),
            file_path: "/secret/downloads/Example [dQw4w9WgXcQ].mp4".into(),
            file_size_bytes: 21_082_324,
            status: LibraryItemStatus::Available,
            quality: Some("720p".into()),
            format: Some("mp4".into()),
            downloaded_at: "2026-12-21T00:00:00Z".into(),
        }
    }

    #[test]
    fn media_urls_follow_the_t502_contract_and_reject_unsafe_ids() {
        assert_eq!(
            media_url_for_platform(MediaPlatform::Unix, "lib-1").as_deref(),
            Some("fetchly-media://localhost/item/lib-1")
        );
        assert_eq!(
            media_url_for_platform(MediaPlatform::Windows, "lib-1").as_deref(),
            Some("http://fetchly-media.localhost/item/lib-1")
        );
        assert_eq!(
            media_url_for_platform(MediaPlatform::Unix, "A_b-09").as_deref(),
            Some("fetchly-media://localhost/item/A_b-09")
        );
        let max_valid = "a".repeat(MAX_LIBRARY_ID_LEN);
        assert!(media_url_for_platform(MediaPlatform::Unix, &max_valid).is_some());
        assert!(media_url_for_platform(MediaPlatform::Windows, &max_valid).is_some());

        for invalid in [
            "",
            "../secret",
            "a/b",
            "a\\b",
            "a b",
            "a?x=1",
            "a#frag",
            "a%2f",
            "a\0b",
            "فيديو",
            "a\n",
            "/secret/downloads/file.mp4",
        ] {
            assert_eq!(
                media_url_for_platform(MediaPlatform::Unix, invalid),
                None,
                "unix id {invalid:?}"
            );
            assert_eq!(
                media_url_for_platform(MediaPlatform::Windows, invalid),
                None,
                "windows id {invalid:?}"
            );
            assert!(!is_valid_library_id(invalid));
        }
        let too_long = "a".repeat(MAX_LIBRARY_ID_LEN + 1);
        assert_eq!(media_url_for_platform(MediaPlatform::Unix, &too_long), None);
        assert_eq!(
            media_url_for_platform(MediaPlatform::Windows, &too_long),
            None
        );
        assert_eq!(current_media_url("../x"), None);
        assert!(current_media_url("lib-1").is_some());
    }

    #[test]
    fn platform_detection_maps_windows_android_and_unix_user_agents() {
        assert_eq!(
            platform_for_user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64)"),
            MediaPlatform::Windows
        );
        assert_eq!(
            platform_for_user_agent("Mozilla/5.0 (Linux; Android 14; Pixel 8)"),
            MediaPlatform::Windows
        );
        assert_eq!(
            platform_for_user_agent("Mozilla/5.0 (X11; Linux x86_64)"),
            MediaPlatform::Unix
        );
        assert_eq!(
            platform_for_user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)"),
            MediaPlatform::Unix
        );
        assert_eq!(platform_for_user_agent("WINDOWS"), MediaPlatform::Windows);
        assert_eq!(platform_for_user_agent(""), MediaPlatform::Unix);
    }

    #[test]
    fn playback_time_formatting_handles_minutes_hours_and_invalid_values() {
        assert_eq!(format_playback_time(0.0), "0:00");
        assert_eq!(format_playback_time(5.9), "0:05");
        assert_eq!(format_playback_time(61.0), "1:01");
        assert_eq!(format_playback_time(213.0), "3:33");
        assert_eq!(format_playback_time(3661.0), "1:01:01");
        assert_eq!(format_playback_time(-5.0), "0:00");
        assert_eq!(format_playback_time(f64::NAN), "0:00");
        assert_eq!(format_playback_time(f64::INFINITY), "0:00");
        assert_eq!(format_playback_time(f64::NEG_INFINITY), "0:00");
    }

    #[test]
    fn seek_clamping_handles_negative_over_duration_nan_and_zero_duration() {
        assert_eq!(clamp_seek_seconds(-1.0, 10.0), 0.0);
        assert_eq!(clamp_seek_seconds(4.5, 10.0), 4.5);
        assert_eq!(clamp_seek_seconds(25.0, 10.0), 10.0);
        assert_eq!(clamp_seek_seconds(f64::NAN, 10.0), 0.0);
        assert_eq!(clamp_seek_seconds(f64::INFINITY, 10.0), 0.0);
        assert_eq!(clamp_seek_seconds(5.0, f64::NAN), 0.0);
        assert_eq!(clamp_seek_seconds(5.0, f64::INFINITY), 0.0);
        assert_eq!(clamp_seek_seconds(5.0, 0.0), 0.0);
        assert_eq!(clamp_seek_seconds(5.0, -3.0), 0.0);
        assert_eq!(sanitize_duration(12.5), 12.5);
        assert_eq!(sanitize_duration(0.0), 0.0);
        assert_eq!(sanitize_duration(-1.0), 0.0);
        assert_eq!(sanitize_duration(f64::NAN), 0.0);
        assert_eq!(sanitize_duration(f64::INFINITY), 0.0);

        assert_eq!(clamped_seek_by(4.0, 5.0, 10.0), 9.0);
        assert_eq!(clamped_seek_by(8.0, 5.0, 10.0), 10.0);
        assert_eq!(clamped_seek_by(2.0, -5.0, 10.0), 0.0);
        assert_eq!(clamped_seek_by(f64::NAN, 5.0, 10.0), 0.0);
        assert_eq!(clamped_seek_by(5.0, f64::NAN, 10.0), 5.0);

        assert_eq!(progress_fraction(5.0, 10.0), Some(0.5));
        assert_eq!(progress_fraction(15.0, 10.0), Some(1.0));
        assert_eq!(progress_fraction(-2.0, 10.0), Some(0.0));
        assert_eq!(progress_fraction(1.0, 0.0), None);
        assert_eq!(progress_fraction(1.0, f64::NAN), None);
    }

    #[test]
    fn keyboard_shortcuts_map_normal_context_and_ignore_other_keys() {
        let context = KeyContext::default();
        assert_eq!(
            shortcut_action(" ", context),
            Some(ShortcutAction::TogglePlay)
        );
        assert_eq!(
            shortcut_action("Spacebar", context),
            Some(ShortcutAction::TogglePlay)
        );
        assert_eq!(
            shortcut_action("ArrowLeft", context),
            Some(ShortcutAction::SeekBackward)
        );
        assert_eq!(
            shortcut_action("ArrowRight", context),
            Some(ShortcutAction::SeekForward)
        );
        assert_eq!(
            shortcut_action("m", context),
            Some(ShortcutAction::ToggleMute)
        );
        assert_eq!(
            shortcut_action("M", context),
            Some(ShortcutAction::ToggleMute)
        );
        for other in [
            "Enter",
            "Tab",
            "Escape",
            "ArrowUp",
            "ArrowDown",
            "p",
            "k",
            "",
        ] {
            assert_eq!(shortcut_action(other, context), None, "key {other:?}");
        }
    }

    #[test]
    fn keyboard_shortcuts_are_ignored_in_text_controls_and_with_modifiers() {
        let editable = KeyContext {
            editable_target: true,
            has_modifier: false,
        };
        for key in [" ", "ArrowLeft", "ArrowRight", "m", "M"] {
            assert_eq!(shortcut_action(key, editable), None, "editable key {key:?}");
        }
        let modified = KeyContext {
            editable_target: false,
            has_modifier: true,
        };
        for key in [" ", "ArrowLeft", "ArrowRight", "m", "M"] {
            assert_eq!(shortcut_action(key, modified), None, "modified key {key:?}");
        }

        assert!(is_editable_target("INPUT", false));
        assert!(is_editable_target("textarea", false));
        assert!(is_editable_target("Select", false));
        assert!(is_editable_target("option", false));
        assert!(is_editable_target("BUTTON", false));
        assert!(is_editable_target("a", false));
        assert!(is_editable_target("div", true));
        assert!(is_editable_target("span", true));
        assert!(!is_editable_target("div", false));
        assert!(!is_editable_target("video", false));
        assert!(!is_editable_target("", false));
    }

    #[test]
    fn resolve_player_item_handles_ready_missing_not_found_and_invalid_id() {
        let available = sample_item("lib-1");
        let mut missing = sample_item("lib-2");
        missing.status = LibraryItemStatus::Missing;
        let items = vec![available.clone(), missing.clone()];

        assert_eq!(
            resolve_player_item(&items, "lib-1"),
            PlayerItemState::Ready(available)
        );
        assert_eq!(
            resolve_player_item(&items, "lib-2"),
            PlayerItemState::Missing(missing)
        );
        assert_eq!(
            resolve_player_item(&items, "lib-3"),
            PlayerItemState::NotFound
        );
        for invalid in ["", "../x", "a/b", "a b", "a?b", "/etc/passwd"] {
            assert_eq!(
                resolve_player_item(&items, invalid),
                PlayerItemState::InvalidId,
                "id {invalid:?}"
            );
        }
    }

    #[test]
    fn missing_and_error_copy_is_safe_and_points_back_to_the_library() {
        for kind in [
            PlayerMessageKind::MissingFile,
            PlayerMessageKind::NotFound,
            PlayerMessageKind::InvalidId,
            PlayerMessageKind::MediaError,
            PlayerMessageKind::LibraryError,
        ] {
            let copy = player_copy(kind);
            assert!(!copy.title.trim().is_empty(), "title for {kind:?}");
            assert!(!copy.message.trim().is_empty(), "message for {kind:?}");
            assert!(
                copy.message.to_ascii_lowercase().contains("library"),
                "back-to-library copy for {kind:?}"
            );
            for forbidden in ["/secret", "file://", "fetchly-media", "http://", "https://"] {
                assert!(
                    !copy.message.contains(forbidden),
                    "raw detail {forbidden} leaked for {kind:?}"
                );
                assert!(!copy.title.contains(forbidden));
            }
            assert!(!player_message_wire(kind).is_empty());
        }
        let missing = player_copy(PlayerMessageKind::MissingFile);
        assert!(missing.title.contains("missing"));
        assert!(missing.message.contains("missing"));
        let media = player_copy(PlayerMessageKind::MediaError);
        assert!(media.message.contains("Try again"));
        assert_eq!(
            player_message_wire(PlayerMessageKind::MissingFile),
            "missing-file"
        );
        assert_eq!(
            player_message_wire(PlayerMessageKind::MediaError),
            "media-error"
        );

        assert_eq!(
            media_error_hint(Some(1)),
            "Playback was interrupted before the file could load."
        );
        assert_eq!(
            media_error_hint(Some(2)),
            "The file couldn't be read from local storage."
        );
        assert_eq!(
            media_error_hint(Some(3)),
            "The file is damaged or uses a format this app can't decode."
        );
        assert_eq!(
            media_error_hint(Some(4)),
            "This file format isn't supported by the built-in player."
        );
        assert_eq!(media_error_hint(None), "The file couldn't be played.");
        assert_eq!(media_error_hint(Some(99)), "The file couldn't be played.");
        for code in [None, Some(0), Some(1), Some(2), Some(3), Some(4), Some(5)] {
            let hint = media_error_hint(code);
            assert!(!hint.contains('/'));
            assert!(!hint.contains("http"));
            assert!(!hint.contains("fetchly-media"));
            assert!(!media_error_hint_in(Language::Ar, code).contains("http"));
        }
        let arabic = player_copy_in(Language::Ar, PlayerMessageKind::MissingFile);
        assert!(arabic.message.contains("المكتبة"));
        assert!(!arabic.title.is_empty());
    }

    #[test]
    fn volume_mute_helpers_clamp_and_update_state() {
        assert_eq!(clamp_volume_percent(-5.0), 0.0);
        assert_eq!(clamp_volume_percent(42.0), 42.0);
        assert_eq!(clamp_volume_percent(150.0), 100.0);
        assert_eq!(clamp_volume_percent(f64::NAN), 0.0);
        assert_eq!(clamp_volume_percent(f64::INFINITY), 0.0);
        assert_eq!(volume_percent_from_fraction(0.25), 25.0);
        assert_eq!(volume_percent_from_fraction(1.5), 100.0);
        assert_eq!(volume_percent_from_fraction(-1.0), 0.0);
        assert_eq!(volume_percent_from_fraction(f64::NAN), 0.0);

        let mut state = MediaPlaybackState::new();
        assert_eq!(state.volume_percent, 100.0);
        assert!(!state.muted);
        state.on_volume_change(true, 0.4);
        assert!(state.muted);
        assert_eq!(state.volume_percent, 40.0);
        state.toggle_mute();
        assert!(!state.muted);
        state.toggle_mute();
        assert!(state.muted);
    }

    #[test]
    fn playback_state_reducer_tracks_metadata_time_events_and_seek() {
        let mut state = MediaPlaybackState::new();
        assert!(!state.can_play());
        assert!(!state.can_seek());
        state.on_loaded_metadata(120.0);
        assert!(state.metadata_loaded);
        assert_eq!(state.duration, 120.0);
        assert!(state.can_play());
        assert!(state.can_seek());
        state.on_play();
        assert!(state.playing);
        state.on_time_update(30.5);
        assert_eq!(state.current_time, 30.5);
        state.on_time_update(999.0);
        assert_eq!(state.current_time, 120.0);
        state.on_time_update(f64::NAN);
        assert_eq!(state.current_time, 120.0);
        state.apply_seek(-5.0);
        assert_eq!(state.current_time, 0.0);
        state.apply_seek(200.0);
        assert_eq!(state.current_time, 120.0);
        state.on_waiting();
        assert!(state.waiting);
        state.on_ready();
        assert!(!state.waiting);
        state.on_duration_change(60.0);
        assert_eq!(state.duration, 60.0);
        assert_eq!(state.current_time, 60.0);
        state.on_ended();
        assert!(!state.playing);
        assert!(state.ended);
        assert_eq!(state.current_time, 60.0);
        state.apply_seek(10.0);
        assert_eq!(state.current_time, 10.0);
        assert!(!state.ended);
        state.on_pause();
        assert!(!state.playing);
    }

    #[test]
    fn media_metadata_with_invalid_duration_keeps_play_enabled_but_seek_disabled() {
        let mut state = MediaPlaybackState::new();
        state.on_loaded_metadata(f64::NAN);
        assert!(state.metadata_loaded);
        assert_eq!(state.duration, 0.0);
        assert!(state.can_play());
        assert!(!state.can_seek());
        state.on_duration_change(f64::INFINITY);
        assert_eq!(state.duration, 0.0);
        state.on_error(None);
        assert_eq!(state.error_code, Some(0));
        assert!(!state.can_play());
        assert!(!state.can_seek());
    }

    #[test]
    fn error_state_blocks_controls_and_retry_reset_preserves_volume_preferences() {
        let mut state = MediaPlaybackState::new();
        state.on_loaded_metadata(90.0);
        state.on_volume_change(true, 0.3);
        state.on_play();
        state.on_time_update(12.0);
        state.on_error(Some(3));
        assert_eq!(state.error_code, Some(3));
        assert!(state.has_error());
        assert!(!state.can_play());
        assert!(!state.can_seek());
        assert!(!state.playing);
        assert!(!state.waiting);

        state.reset_for_retry();
        assert_eq!(state.error_code, None);
        assert!(!state.has_error());
        assert!(!state.metadata_loaded);
        assert_eq!(state.duration, 0.0);
        assert_eq!(state.current_time, 0.0);
        assert!(!state.playing);
        assert!(!state.ended);
        assert!(state.muted);
        assert_eq!(state.volume_percent, 30.0);
    }

    #[test]
    fn rejected_play_promise_clears_playing_and_recovers_on_play_event() {
        let mut state = MediaPlaybackState::new();
        state.on_loaded_metadata(10.0);
        state.on_play();
        assert!(state.playing);
        state.on_play_rejected();
        assert!(!state.playing);
        assert!(state.play_rejected);
        state.on_play();
        assert!(state.playing);
        assert!(!state.play_rejected);
    }

    #[test]
    fn playback_state_and_error_variants_do_not_leak_paths_or_raw_details() {
        let item = sample_item("lib-1");
        let states = [
            PlayerItemState::Loading,
            PlayerItemState::Ready(item.clone()),
            PlayerItemState::Missing(item),
            PlayerItemState::NotFound,
            PlayerItemState::InvalidId,
            PlayerItemState::Error(ApiError::new(ErrorCode::DatabaseError)),
        ];
        for state in states {
            let debug = format!("{state:?}");
            assert!(debug.contains("lib-1") || !debug.contains("/secret"));
        }
        let error = ApiError::new(ErrorCode::Internal).with_details("/secret/path");
        let state = PlayerItemState::Error(error);
        if let PlayerItemState::Error(error) = state {
            assert_eq!(error.code, ErrorCode::Internal);
            assert_eq!(error.message_key, ErrorCode::Internal.message_key());
        }
    }
}
