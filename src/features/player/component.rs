//! Leptos `YouTubePlayer` component and reactive state store (T-205).
//!
//! # Component API for T-206
//!
//! ```ignore
//! let player_state = PlayerStateStore::new();
//! view! {
//!     <YouTubePlayer
//!         video_id=video_id_signal
//!         state=player_state
//!         on_ready=UnsyncCallback::new(|()| { /* ... */ })
//!         on_state_change=UnsyncCallback::new(|state| { /* ... */ })
//!         on_error_change=UnsyncCallback::new(|error| { /* ... */ })
//!         on_open_youtube=UnsyncCallback::new(|video_id| { /* open validated YouTube URL */ })
//!         on_download=UnsyncCallback::new(|video_id| { /* open T-307 quality dialog */ })
//!     />
//! }
//! ```
//!
//! ## Props
//! - `video_id: Signal<String>` — validated YouTube video ID. Changing the
//!   signal loads the new video in the same iframe and resets player state.
//! - `state: Option<PlayerStateStore>` — optional shared store (created
//!   internally when omitted) exposing reactive signals for connection,
//!   ready, playback state, current time, duration, muted, volume, title,
//!   active video ID, and the current `PlayerError`.
//! - `on_ready`, `on_state_change`, `on_error_change` — optional callbacks for
//!   state transitions (`on_ready` fires once per video on `onReady`;
//!   `on_error_change` receives `Some(error)` or `None` when a new video
//!   clears the error).
//! - `on_open_youtube: UnsyncCallback<String>` — called with the active
//!   validated video ID when the user activates "Open on YouTube" in the error
//!   panel. T-206 opens the validated watch URL with least-privilege opener
//!   scope; T-205 never navigates externally by itself.
//! - `on_download: UnsyncCallback<String>` — called with the active validated
//!   video ID when the user activates "Download" in the error panel (wired to
//!   the quality dialog in T-307).
//! - `reload_token: Option<Signal<u32>>` — optional monotonic token; a change
//!   reloads the active embed in the same iframe (T-806 auth completion).
//! - `class: Option<String>` — optional extra CSS class.
//!
//! ## Signals (`PlayerStateStore`)
//! `session()` (full `PlayerSession`), `connection()`, `ready()`,
//! `playback_state()`, `current_time()`, `duration()`, `muted()`, `volume()`,
//! `title()`, `error()`, `active_video_id()`. Built-in controls (Play, Pause,
//! Mute/Unmute, seek, volume) are disabled until the postMessage handshake is
//! connected and whenever an embed/player error is active.

use std::rc::Rc;

use leptos::html::Div;
use leptos::prelude::*;
use web_sys::HtmlDivElement;

use crate::components::{Button, ButtonVariant, Icon, IconName};
use crate::i18n::{MessageKey, player_error_code, t, time_of};
use crate::state::settings::language_signal;

use super::bridge::{
    BridgeEvent, ConnectionState, PlayerCommand, PlayerError, PlayerSession, PlayerState,
    clamped_seek_seconds, clamped_volume_percent, format_time, is_valid_video_id,
};
use super::runtime::PlayerBridge;
use super::shortcuts::{
    ShortcutAction, ShortcutReadiness, attach_document_shortcut_listener, clamped_seek_by,
    shortcut_allowed,
};

/// Copyable reactive state store for one `YouTubePlayer`.
///
/// T-206 can create a store, pass it to [`YouTubePlayer`], and read any of the
/// derived signals (or the full session) in its own view.
#[derive(Clone, Copy)]
pub struct PlayerStateStore {
    session: RwSignal<PlayerSession>,
}

impl Default for PlayerStateStore {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerStateStore {
    /// Creates an idle player state store.
    pub fn new() -> Self {
        Self {
            session: RwSignal::new(PlayerSession::new()),
        }
    }

    /// Full session state as a reactive signal.
    pub fn session(&self) -> ReadSignal<PlayerSession> {
        self.session.read_only()
    }

    /// Handshake lifecycle state.
    pub fn connection(&self) -> Signal<ConnectionState> {
        let session = self.session;
        Signal::derive(move || session.get().connection)
    }

    /// Whether `onReady` has been received for the active video.
    pub fn ready(&self) -> Signal<bool> {
        let session = self.session;
        Signal::derive(move || session.get().ready)
    }

    /// Latest playback state (playing/paused/ended/buffering/...).
    pub fn playback_state(&self) -> Signal<PlayerState> {
        let session = self.session;
        Signal::derive(move || session.get().playback_state)
    }

    /// Current playback position in seconds.
    pub fn current_time(&self) -> Signal<f64> {
        let session = self.session;
        Signal::derive(move || session.get().current_time)
    }

    /// Video duration in seconds.
    pub fn duration(&self) -> Signal<f64> {
        let session = self.session;
        Signal::derive(move || session.get().duration)
    }

    /// Whether audio is muted.
    pub fn muted(&self) -> Signal<bool> {
        let session = self.session;
        Signal::derive(move || session.get().muted)
    }

    /// Current volume percentage (`0..=100`).
    pub fn volume(&self) -> Signal<f64> {
        let session = self.session;
        Signal::derive(move || session.get().volume)
    }

    /// Video title reported by the embed, if available.
    pub fn title(&self) -> Signal<String> {
        let session = self.session;
        Signal::derive(move || session.get().title)
    }

    /// Active embed/player error, if any.
    pub fn error(&self) -> Signal<Option<PlayerError>> {
        let session = self.session;
        Signal::derive(move || session.get().error)
    }

    /// Currently loaded validated video ID, if any.
    pub fn active_video_id(&self) -> Signal<Option<String>> {
        let session = self.session;
        Signal::derive(move || session.get().active_video_id)
    }

    fn snapshot(&self) -> PlayerSession {
        self.session.get_untracked()
    }

    fn update_session(&self, update: impl FnOnce(&mut PlayerSession)) {
        self.session.update(update);
    }
}

fn apply_bridge_event(store: PlayerStateStore, event: BridgeEvent) {
    match event {
        BridgeEvent::Policy(_) => {}
        BridgeEvent::LoadStarted { video_id, .. } => {
            store.update_session(|session| {
                let _ = session.load_video(&video_id);
            });
        }
        BridgeEvent::IframeLoaded => store.update_session(PlayerSession::on_iframe_loaded),
        BridgeEvent::Listening { .. } => {}
        BridgeEvent::HandshakeComplete { .. } => {
            store.update_session(PlayerSession::on_handshake_complete);
        }
        BridgeEvent::HandshakeTimedOut { .. } => {
            store.update_session(PlayerSession::on_handshake_timeout);
        }
        BridgeEvent::Player(player_event) => {
            store.update_session(|session| session.apply_event(player_event));
        }
        BridgeEvent::CommandSent { .. } => {}
        // Transient listening failures are retried by the handshake loop;
        // explicit control command failures are handled by `send_command`.
        BridgeEvent::CommandFailed { .. } => {}
    }
}

fn notify_transition(
    before: &PlayerSession,
    after: &PlayerSession,
    on_ready: Option<UnsyncCallback<()>>,
    on_state_change: Option<UnsyncCallback<PlayerState>>,
    on_error_change: Option<UnsyncCallback<Option<PlayerError>>>,
) {
    if !before.ready
        && after.ready
        && let Some(callback) = on_ready
    {
        callback.run(());
    }
    if before.playback_state != after.playback_state
        && let Some(callback) = on_state_change
    {
        callback.run(after.playback_state);
    }
    if before.error != after.error
        && let Some(callback) = on_error_change
    {
        callback.run(after.error);
    }
}

/// Official embedded YouTube player with playback controls, state signals, and
/// understandable embed error states.
#[component]
pub fn YouTubePlayer(
    /// Validated 11-character YouTube video ID; reactive changes switch videos.
    #[prop(into)]
    video_id: Signal<String>,
    /// Optional externally owned state store for T-206.
    #[prop(optional, into)]
    state: Option<PlayerStateStore>,
    /// Called once per video when the player reports ready.
    #[prop(optional, into)]
    on_ready: Option<UnsyncCallback<()>>,
    /// Called when the playback state changes.
    #[prop(optional, into)]
    on_state_change: Option<UnsyncCallback<PlayerState>>,
    /// Called when the current error changes (`Some` on error, `None` on reload).
    #[prop(optional, into)]
    on_error_change: Option<UnsyncCallback<Option<PlayerError>>>,
    /// Called with the validated video ID for the "Open on YouTube" action.
    #[prop(optional, into)]
    on_open_youtube: Option<UnsyncCallback<String>>,
    /// Called with the validated video ID for the "Download" action.
    #[prop(optional, into)]
    on_download: Option<UnsyncCallback<String>>,
    /// Optional monotonic token; changing it reloads the active embed in the
    /// same iframe (for example after the user connects YouTube to view
    /// authorized private content).
    #[prop(optional, into)]
    reload_token: Option<Signal<u32>>,
    /// Optional extra CSS class for the root element.
    #[prop(optional, into)]
    class: Option<String>,
) -> impl IntoView {
    let store = state.unwrap_or_default();
    let language = language_signal();
    let host_ref = NodeRef::<Div>::new();
    let bridge = StoredValue::new_local(Option::<PlayerBridge>::None);
    let requested_video = RwSignal::new(Option::<String>::None);

    // Requests a video load in the bridge. Invalid IDs surface an
    // understandable error and unload the iframe; valid IDs emit LoadStarted
    // from the runtime, which resets the session state.
    let request_video: Rc<dyn Fn(String)> = Rc::new(move |candidate: String| {
        if requested_video.get_untracked().as_deref() == Some(candidate.as_str()) {
            return;
        }
        requested_video.set(Some(candidate.clone()));
        let before = store.snapshot();
        let mut updated_directly = false;
        bridge.with_value(|slot| {
            if let Some(player) = slot.as_ref() {
                if player.load_video(&candidate).is_err() {
                    store.update_session(|session| {
                        let _ = session.load_video(&candidate);
                    });
                    updated_directly = true;
                }
            } else if !is_valid_video_id(&candidate) {
                store.update_session(|session| {
                    let _ = session.load_video(&candidate);
                });
                updated_directly = true;
            }
        });
        if updated_directly {
            let after = store.snapshot();
            notify_transition(&before, &after, on_ready, on_state_change, on_error_change);
        }
    });

    {
        let request_video = Rc::clone(&request_video);
        host_ref.on_load(move |host: HtmlDivElement| {
            // A freshly mounted iframe must load the current video prop.
            requested_video.set(None);
            let handler = move |event: BridgeEvent| {
                let before = store.snapshot();
                apply_bridge_event(store, event);
                let after = store.snapshot();
                notify_transition(&before, &after, on_ready, on_state_change, on_error_change);
            };
            match PlayerBridge::mount(&host, handler) {
                Ok(player) => {
                    bridge.set_value(Some(player));
                    request_video(video_id.get_untracked());
                }
                Err(_detail) => {
                    let before = store.snapshot();
                    store.update_session(|session| {
                        session.set_error(PlayerError::bridge_unavailable());
                    });
                    let after = store.snapshot();
                    notify_transition(&before, &after, on_ready, on_state_change, on_error_change);
                }
            }
        });
    }

    // React to video_id changes (including the initial value if the host node
    // is already mounted). Deduplicated against the last requested video.
    {
        let request_video = Rc::clone(&request_video);
        Effect::new(move |_| {
            let current = video_id.get();
            request_video(current);
        });
    }

    // Optional explicit reload (same validated video, fresh embed). Used after
    // official YouTube sign-in completes so the iframe picks up the session.
    {
        let reload_signal = reload_token.unwrap_or_else(|| Signal::derive(|| 0_u32));
        let last_reload = StoredValue::new_local(reload_signal.get_untracked());
        let request_video = Rc::clone(&request_video);
        Effect::new(move |_| {
            let token = reload_signal.get();
            if token == last_reload.get_value() {
                return;
            }
            last_reload.set_value(token);
            let current = video_id.get_untracked();
            requested_video.set(None);
            request_video(current);
        });
    }

    // Drop the runtime bridge on component unmount: clears the handshake
    // interval, removes window/iframe listeners, stops the iframe, and removes
    // it from the DOM.
    let send_command: Rc<dyn Fn(PlayerCommand)> = Rc::new(move |command: PlayerCommand| {
        let sent = bridge.with_value(|slot| match slot.as_ref() {
            Some(player) => player.send_command(command),
            None => false,
        });
        if !sent {
            let before = store.snapshot();
            store.update_session(|session| {
                session.set_error(PlayerError::bridge_unavailable());
            });
            let after = store.snapshot();
            notify_transition(&before, &after, on_ready, on_state_change, on_error_change);
        }
    });

    // Keyboard shortcuts (Space/Arrows/M) using the shared T-603 guards. They
    // only act while this player is connected, has an active video, and has
    // no error; loading/switching videos disables controls and therefore
    // ignores shortcuts until the new video is ready.
    let shortcut_dispatch: Rc<dyn Fn(ShortcutAction) -> bool> = {
        let send = Rc::clone(&send_command);
        Rc::new(move |action: ShortcutAction| {
            let session = store.snapshot();
            let controls_enabled = session.controls_enabled();
            let has_known_duration = session.duration.is_finite() && session.duration > 0.0;
            let readiness = ShortcutReadiness {
                active: controls_enabled,
                can_play: controls_enabled,
                can_seek: controls_enabled && has_known_duration,
                can_mute: controls_enabled,
            };
            if !shortcut_allowed(action, readiness) {
                return false;
            }
            match action {
                ShortcutAction::TogglePlay => {
                    let command = if session.is_playing() {
                        PlayerCommand::Pause
                    } else {
                        PlayerCommand::Play
                    };
                    send(command);
                    true
                }
                ShortcutAction::SeekBackward | ShortcutAction::SeekForward => {
                    let Some(delta) = action.seek_delta() else {
                        return false;
                    };
                    let target = clamped_seek_by(session.current_time, delta, session.duration);
                    send(PlayerCommand::SeekTo {
                        seconds: target,
                        allow_seek_ahead: true,
                    });
                    store.update_session(|session| session.current_time = target);
                    true
                }
                ShortcutAction::ToggleMute => {
                    if session.muted {
                        send(PlayerCommand::UnMute);
                    } else {
                        send(PlayerCommand::Mute);
                    }
                    store.update_session(|session| session.muted = !session.muted);
                    true
                }
            }
        })
    };
    let shortcut_listener =
        StoredValue::new_local(Some(attach_document_shortcut_listener(shortcut_dispatch)));

    on_cleanup(move || {
        shortcut_listener.set_value(None);
        bridge.set_value(None);
    });

    let controls_enabled = move || store.session().get().controls_enabled();

    let play_handler = {
        let send = Rc::clone(&send_command);
        move |_: web_sys::MouseEvent| send(PlayerCommand::Play)
    };
    let pause_handler = {
        let send = Rc::clone(&send_command);
        move |_: web_sys::MouseEvent| send(PlayerCommand::Pause)
    };
    let mute_handler = {
        let send = Rc::clone(&send_command);
        move |_: web_sys::MouseEvent| {
            let muted = store.session().get_untracked().muted;
            if muted {
                send(PlayerCommand::UnMute);
            } else {
                send(PlayerCommand::Mute);
            }
            store.update_session(|session| session.muted = !muted);
        }
    };
    let seek_handler = {
        let send = Rc::clone(&send_command);
        move |event: web_sys::Event| {
            let raw = event_target_value(&event);
            if let Ok(seconds) = raw.parse::<f64>() {
                let seconds = clamped_seek_seconds(seconds);
                send(PlayerCommand::SeekTo {
                    seconds,
                    allow_seek_ahead: true,
                });
                store.update_session(|session| session.current_time = seconds);
            }
        }
    };
    let volume_handler = {
        let send = Rc::clone(&send_command);
        move |event: web_sys::Event| {
            let raw = event_target_value(&event);
            if let Ok(volume) = raw.parse::<f64>() {
                let percent = clamped_volume_percent(volume);
                store.update_session(|session| {
                    session.volume = f64::from(percent);
                });
                send(PlayerCommand::SetVolume(percent));
            }
        }
    };

    let root_class = match class
        .as_deref()
        .map(str::trim)
        .filter(|extra| !extra.is_empty())
    {
        Some(extra) => format!("youtube-player {extra}"),
        None => "youtube-player".to_string(),
    };

    view! {
        <section
            class=root_class
            role="region"
            aria-label=move || t(language.get(), MessageKey::PlayerSectionAria)
        >
            <div class="youtube-player-stage">
                <div class="youtube-player-frame" node_ref=host_ref></div>
            </div>

            {move || {
                let current_language = language.get();
                let session = store.session().get();
                let error = session.error?;
                let active_id = session
                    .active_video_id
                    .filter(|video_id| is_valid_video_id(video_id));
                Some(view! {
                    <div
                        class="youtube-player-error"
                        role="alert"
                        aria-atomic="true"
                        data-message-key=error.message_key()
                    >
                        <div class="youtube-player-error-head">
                            <Icon name=IconName::Alert/>
                            <p class="youtube-player-error-title">
                                {error.user_message_in(current_language)}
                            </p>
                        </div>
                        <p class="youtube-player-error-guidance">
                            {error.user_guidance_in(current_language)}
                        </p>
                        {error.youtube_code().map(|code| {
                            view! {
                                <p class="youtube-player-error-code">
                                    {player_error_code(current_language, code)}
                                </p>
                            }
                        })}
                        {active_id.map(|video_id| {
                            let open_callback = on_open_youtube.map(|callback| {
                                let video_id = video_id.clone();
                                UnsyncCallback::<()>::new(move |()| {
                                    callback.run(video_id.clone());
                                })
                            });
                            let download_callback = on_download.map(|callback| {
                                let video_id = video_id.clone();
                                UnsyncCallback::<()>::new(move |()| {
                                    callback.run(video_id.clone());
                                })
                            });
                            let open_disabled = open_callback.is_none();
                            let download_disabled = download_callback.is_none();
                            let open_on_click = open_callback
                                .unwrap_or_else(|| UnsyncCallback::<()>::new(|()| {}));
                            let download_on_click = download_callback
                                .unwrap_or_else(|| UnsyncCallback::<()>::new(|()| {}));
                            view! {
                                <div class="youtube-player-error-actions">
                                    <Button
                                        variant=ButtonVariant::Primary
                                        disabled=open_disabled
                                        on_click=open_on_click
                                    >
                                        {t(current_language, MessageKey::WatchOpenOnYouTube)}
                                    </Button>
                                    <Button
                                        disabled=download_disabled
                                        on_click=download_on_click
                                    >
                                        {t(current_language, MessageKey::WatchDownloadLabel)}
                                    </Button>
                                </div>
                            }
                        })}
                    </div>
                }.into_any())
            }}

            {move || {
                let current_language = language.get();
                let session = store.session().get();
                if session.error.is_some()
                    || matches!(session.connection, ConnectionState::Idle | ConnectionState::Connected)
                {
                    return None;
                }
                Some(view! {
                    <p class="youtube-player-status" role="status" aria-live="polite">
                        {session.connection.label_in(current_language)}
                    </p>
                })
            }}

            <div
                class="youtube-player-controls"
                role="group"
                aria-label=move || t(language.get(), MessageKey::PlayerControlsAria)
            >
                <button
                    type="button"
                    class="btn btn-primary"
                    disabled=move || !controls_enabled()
                    on:click=play_handler
                >
                    {move || t(language.get(), MessageKey::LibraryPlay)}
                </button>
                <button
                    type="button"
                    class="btn"
                    disabled=move || !controls_enabled()
                    on:click=pause_handler
                >
                    {move || t(language.get(), MessageKey::DownloadActionPause)}
                </button>
                <button
                    type="button"
                    class="btn"
                    disabled=move || !controls_enabled()
                    aria-pressed=move || store.session().get().muted.to_string()
                    on:click=mute_handler
                >
                    {move || {
                        if store.session().get().muted {
                            t(language.get(), MessageKey::LocalPlayerUnmute)
                        } else {
                            t(language.get(), MessageKey::LocalPlayerMute)
                        }
                    }}
                </button>
            </div>

            <div class="youtube-player-sliders">
                <label class="youtube-player-slider">
                    <span>{move || t(language.get(), MessageKey::LocalPlayerSeek)}</span>
                    <input
                        type="range"
                        min="0"
                        max=move || store.session().get().duration.max(1.0).to_string()
                        step="0.5"
                        prop:value=move || store.session().get().current_time.to_string()
                        disabled=move || !controls_enabled()
                        aria-label=move || t(language.get(), MessageKey::LocalPlayerSeek)
                        aria-valuemin="0"
                        aria-valuemax=move || store.session().get().duration.max(1.0).to_string()
                        aria-valuenow=move || store.session().get().current_time.to_string()
                        aria-valuetext=move || {
                            let session = store.session().get();
                            let current = format_time(session.current_time);
                            let total = format_time(session.duration);
                            time_of(language.get(), &current, &total)
                        }
                        on:input=seek_handler
                    />
                    <span
                        class="youtube-player-time"
                        aria-label=move || {
                            t(language.get(), MessageKey::LocalPlayerPlaybackTimeAria)
                        }
                    >
                        {move || {
                            let session = store.session().get();
                            format!(
                                "{} / {}",
                                format_time(session.current_time),
                                format_time(session.duration)
                            )
                        }}
                    </span>
                </label>
                <label class="youtube-player-slider">
                    <span>{move || t(language.get(), MessageKey::LocalPlayerVolume)}</span>
                    <input
                        type="range"
                        min="0"
                        max="100"
                        step="1"
                        prop:value=move || format!("{:.0}", store.session().get().volume)
                        disabled=move || !controls_enabled()
                        aria-label=move || t(language.get(), MessageKey::LocalPlayerVolume)
                        aria-valuemin="0"
                        aria-valuemax="100"
                        aria-valuenow=move || format!("{:.0}", store.session().get().volume)
                        on:input=volume_handler
                    />
                    <span
                        class="youtube-player-time"
                        aria-label=move || t(language.get(), MessageKey::PlayerVolumeLevelAria)
                    >
                        {move || format!("{:.0}%", store.session().get().volume)}
                    </span>
                </label>
            </div>
        </section>
    }
}
