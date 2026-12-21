//! Leptos PoC view for the official embedded YouTube player.
//!
//! Only compiled for WASM: the pure protocol module is shared with native
//! unit tests.

use std::{cell::RefCell, rc::Rc};

use leptos::ev::SubmitEvent;
use leptos::html::Div;
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::prelude::*;
use web_sys::HtmlDivElement;

use super::bridge::{BridgeEvent, PlayerBridge};
use super::protocol::{
    DEFAULT_VIDEO_ID, LONG_PUBLIC_VIDEO_ID, PlayerCommand, PlayerError, PlayerEvent, PlayerState,
    UNAVAILABLE_VIDEO_ID, format_time, is_valid_video_id,
};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"])]
    async fn invoke(cmd: &str, args: JsValue) -> JsValue;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConnectionState {
    Loading,
    Listening,
    Connected,
    TimedOut,
}

impl ConnectionState {
    fn label(self) -> &'static str {
        match self {
            Self::Loading => "Loading embed",
            Self::Listening => "Listening handshake",
            Self::Connected => "Connected",
            Self::TimedOut => "Handshake timed out",
        }
    }
}

#[component]
pub fn PlayerPoc() -> impl IntoView {
    let (video_input, set_video_input) = signal(DEFAULT_VIDEO_ID.to_string());
    let (active_video_id, set_active_video_id) = signal(DEFAULT_VIDEO_ID.to_string());
    let (input_error, set_input_error) = signal(Option::<String>::None);
    let (bridge_error, set_bridge_error) = signal(Option::<String>::None);
    let (connection, set_connection) = signal(ConnectionState::Loading);
    let (player_state, set_player_state) = signal(PlayerState::Unstarted);
    let (current_time, set_current_time) = signal(0.0_f64);
    let (duration, set_duration) = signal(0.0_f64);
    let (muted, set_muted) = signal(false);
    let (volume, set_volume) = signal(100.0_f64);
    let (video_title, set_video_title) = signal(String::new());
    let (error, set_error) = signal(Option::<PlayerError>::None);
    let (page_origin, set_page_origin) = signal(String::new());
    let (origin_param, set_origin_param) = signal(Option::<String>::None);

    let (log_seq, set_log_seq) = signal(0_u64);
    let (events, set_events) = signal(Vec::<(u64, String)>::new());
    let log = move |message: String| {
        let seq = log_seq.get_untracked() + 1;
        set_log_seq.set(seq);
        set_events.update(|entries| {
            entries.insert(0, (seq, message));
            if entries.len() > 60 {
                entries.truncate(60);
            }
        });
    };

    // Non-reactive container for the WASM bridge; dropping the last Rc runs
    // PlayerBridge::drop, which clears timers, listeners, and removes the iframe.
    let bridge: Rc<RefCell<Option<PlayerBridge>>> = Rc::new(RefCell::new(None));
    let host_ref = NodeRef::<Div>::new();

    let on_bridge_event = move |event: BridgeEvent| match event {
        BridgeEvent::Policy(policy) => {
            set_page_origin.set(policy.page_origin.clone());
            set_origin_param.set(policy.iframe_origin_param.clone());
            log(format!(
                "Origin policy: page={}, embed origin param={}",
                policy.page_origin,
                policy
                    .iframe_origin_param
                    .as_deref()
                    .unwrap_or("(omitted for non-HTTP origin)")
            ));
        }
        BridgeEvent::LoadStarted { video_id, url } => {
            set_active_video_id.set(video_id.clone());
            set_connection.set(ConnectionState::Loading);
            set_error.set(None);
            set_bridge_error.set(None);
            set_player_state.set(PlayerState::Unstarted);
            set_current_time.set(0.0);
            set_duration.set(0.0);
            set_muted.set(false);
            set_volume.set(100.0);
            set_video_title.set(String::new());
            log(format!("Load video {video_id}: {url}"));
        }
        BridgeEvent::IframeLoaded => {
            set_connection.set(ConnectionState::Listening);
            log("iframe load event: starting listening handshake".to_string());
        }
        BridgeEvent::Listening {
            attempt,
            target_origin,
        } => {
            set_connection.update(|state| {
                if *state == ConnectionState::Loading {
                    *state = ConnectionState::Listening;
                }
            });
            if attempt == 1 || attempt.is_multiple_of(20) {
                log(format!(
                    "→ listening (attempt {attempt}, targetOrigin={target_origin})"
                ));
            }
        }
        BridgeEvent::HandshakeComplete { attempts } => {
            set_connection.set(ConnectionState::Connected);
            log(format!(
                "postMessage handshake complete after {attempts} listening attempt(s)"
            ));
        }
        BridgeEvent::HandshakeTimedOut { attempts } => {
            set_connection.set(ConnectionState::TimedOut);
            log(format!(
                "Handshake timed out after {attempts} listening attempts"
            ));
        }
        BridgeEvent::Player(player_event) => match player_event {
            PlayerEvent::Ready => {
                set_connection.set(ConnectionState::Connected);
                set_error.set(None);
                log("event onReady".to_string());
            }
            PlayerEvent::StateChanged(state) => {
                set_connection.set(ConnectionState::Connected);
                set_player_state.set(state);
                log(format!(
                    "event onStateChange: {} ({})",
                    state.label(),
                    state.code()
                ));
            }
            PlayerEvent::Info(info) => {
                set_connection.update(|state| {
                    if *state != ConnectionState::Connected {
                        *state = ConnectionState::Connected;
                    }
                });
                if let Some(time) = info.current_time {
                    set_current_time.set(time);
                }
                if let Some(new_duration) = info.duration {
                    set_duration.set(new_duration);
                }
                if let Some(state) = info.player_state {
                    set_player_state.set(state);
                }
                if let Some(is_muted) = info.muted {
                    set_muted.set(is_muted);
                }
                if let Some(level) = info.volume {
                    set_volume.set(level);
                }
                if let Some(title) = info.video_title
                    && !title.is_empty()
                {
                    set_video_title.set(title);
                }
            }
            PlayerEvent::Error(player_error) => {
                set_error.set(Some(player_error));
                log(format!(
                    "event onError: code {} ({})",
                    player_error.code(),
                    player_error.message_key()
                ));
            }
            PlayerEvent::ReadyToListen => {
                log("event readyToListen → responding with listening".to_string());
            }
            PlayerEvent::AlreadyInitialized => {
                set_connection.set(ConnectionState::Connected);
                log("event alreadyInitialized".to_string());
            }
            PlayerEvent::Unknown(name) => {
                log(format!("event {name}"));
            }
        },
        BridgeEvent::CommandSent { command } => {
            log(format!("→ command {command:?}"));
        }
        BridgeEvent::CommandFailed { detail } => {
            log(format!("postMessage failed: {detail}"));
        }
        BridgeEvent::IgnoredMessage { origin, reason } => {
            log(format!("ignored message from {origin}: {reason}"));
        }
    };

    {
        let bridge_slot = Rc::clone(&bridge);
        host_ref.on_load(move |host: HtmlDivElement| {
            let callbacks = move |event: BridgeEvent| on_bridge_event(event);
            match PlayerBridge::mount(&host, DEFAULT_VIDEO_ID, callbacks) {
                Ok(player) => {
                    *bridge_slot.borrow_mut() = Some(player);
                }
                Err(detail) => {
                    set_bridge_error.set(Some(detail.clone()));
                    log(format!("Bridge mount failed: {detail}"));
                }
            }
        });
    }

    let send: Rc<dyn Fn(PlayerCommand)> = {
        let bridge = Rc::clone(&bridge);
        Rc::new(move |command: PlayerCommand| {
            let slot = bridge.borrow();
            if let Some(player) = slot.as_ref() {
                player.send_command(command);
            }
        })
    };

    let load_video: Rc<dyn Fn(String)> = {
        let bridge = Rc::clone(&bridge);
        Rc::new(move |video_id: String| {
            let candidate = video_id.trim().to_string();
            if !is_valid_video_id(&candidate) {
                set_input_error.set(Some(
                    "Enter an 11-character YouTube video ID (letters, digits, - or _).".to_string(),
                ));
                return;
            }
            set_input_error.set(None);
            let result = match bridge.borrow().as_ref() {
                Some(player) => player.load_video(&candidate),
                None => Err("Player bridge is not mounted yet.".to_string()),
            };
            if let Err(detail) = result {
                set_bridge_error.set(Some(detail.clone()));
                log(format!("Failed to load video: {detail}"));
            }
        })
    };

    let controls_enabled = move || {
        connection.get() == ConnectionState::Connected
            && error.get().is_none()
            && bridge_error.get().is_none()
    };

    let play_handler = {
        let send = Rc::clone(&send);
        move |_: web_sys::MouseEvent| {
            send(PlayerCommand::Play);
        }
    };
    let pause_handler = {
        let send = Rc::clone(&send);
        move |_: web_sys::MouseEvent| {
            send(PlayerCommand::Pause);
        }
    };
    let stop_handler = {
        let send = Rc::clone(&send);
        move |_: web_sys::MouseEvent| {
            send(PlayerCommand::Stop);
        }
    };
    let mute_handler = {
        let send = Rc::clone(&send);
        move |_: web_sys::MouseEvent| {
            if muted.get_untracked() {
                send(PlayerCommand::UnMute);
                set_muted.set(false);
            } else {
                send(PlayerCommand::Mute);
                set_muted.set(true);
            }
        }
    };
    let seek_handler = {
        let send = Rc::clone(&send);
        move |ev: web_sys::Event| {
            let raw = event_target_value(&ev);
            if let Ok(seconds) = raw.parse::<f64>() {
                send(PlayerCommand::SeekTo {
                    seconds,
                    allow_seek_ahead: true,
                });
            }
        }
    };
    let video_input_handler =
        move |ev: web_sys::Event| set_video_input.set(event_target_value(&ev));

    let preset_short = {
        let load = Rc::clone(&load_video);
        move |_: web_sys::MouseEvent| {
            set_video_input.set(DEFAULT_VIDEO_ID.to_string());
            load(DEFAULT_VIDEO_ID.to_string());
        }
    };
    let preset_long = {
        let load = Rc::clone(&load_video);
        move |_: web_sys::MouseEvent| {
            set_video_input.set(LONG_PUBLIC_VIDEO_ID.to_string());
            load(LONG_PUBLIC_VIDEO_ID.to_string());
        }
    };
    let preset_unavailable = {
        let load = Rc::clone(&load_video);
        move |_: web_sys::MouseEvent| {
            set_video_input.set(UNAVAILABLE_VIDEO_ID.to_string());
            load(UNAVAILABLE_VIDEO_ID.to_string());
        }
    };

    // Starter greet command kept as a WASM + Tauri IPC sanity check.
    let (greet_name, set_greet_name) = signal(String::new());
    let (greet_msg, set_greet_msg) = signal(String::new());
    let greet_input_handler = move |ev: web_sys::Event| set_greet_name.set(event_target_value(&ev));
    let greet_submit = move |ev: SubmitEvent| {
        ev.prevent_default();
        let name = greet_name.get_untracked().trim().to_string();
        if name.is_empty() {
            return;
        }
        spawn_local(async move {
            let args = serde_wasm_bindgen::to_value(&serde_json::json!({ "name": name }))
                .unwrap_or(JsValue::NULL);
            match invoke("greet", args).await.as_string() {
                Some(message) => set_greet_msg.set(message),
                None => set_greet_msg.set("IPC call returned a non-string response.".to_string()),
            }
        });
    };

    view! {
        <main class="poc-page">
            <header class="poc-header">
                <p class="eyebrow">"Fetchly · Phase 0 PoC · T-003"</p>
                <h1>"Embedded YouTube Player Proof of Concept"</h1>
                <p class="subtitle">
                    "Official YouTube IFrame embed controlled through a postMessage-only bridge (no external iframe_api script). Ads and content restrictions are respected."
                </p>
            </header>

            <section class="card player-card" aria-labelledby="player-heading">
                <h2 id="player-heading">"Official embedded player"</h2>

                <div class="player-stage">
                    <div class="player-frame" node_ref=host_ref></div>
                </div>

                <div
                    class=move || {
                        if error.get().is_some() {
                            "banner banner-error"
                        } else {
                            "banner banner-error hidden"
                        }
                    }
                    role="alert"
                >
                    <p class="banner-title">
                        {move || {
                            error
                                .get()
                                .map(|err| format!("YouTube player error {} ({})", err.code(), err.message_key()))
                                .unwrap_or_default()
                        }}
                    </p>
                    <p>{move || error.get().map(PlayerError::user_message).unwrap_or("")}</p>
                    <p class="banner-guidance">
                        {move || error.get().map(PlayerError::user_guidance).unwrap_or("")}
                    </p>
                </div>

                <div
                    class=move || {
                        if bridge_error.get().is_some() {
                            "banner banner-error"
                        } else {
                            "banner banner-error hidden"
                        }
                    }
                    role="alert"
                >
                    <p class="banner-title">"Player bridge problem"</p>
                    <p>{move || bridge_error.get().unwrap_or_default()}</p>
                </div>

                <div
                    class=move || {
                        if connection.get() == ConnectionState::TimedOut {
                            "banner banner-warning"
                        } else {
                            "banner banner-warning hidden"
                        }
                    }
                    role="status"
                >
                    <p class="banner-title">"Handshake timed out"</p>
                    <p>
                        "The embed may be blocked by CSP, the network, or an unsupported webview. Check the event log and WebView console."
                    </p>
                </div>

                <div class="controls" role="group" aria-label="Playback controls">
                    <button
                        type="button"
                        class="btn btn-primary"
                        disabled=move || !controls_enabled()
                        on:click=play_handler
                    >
                        "Play"
                    </button>
                    <button
                        type="button"
                        class="btn"
                        disabled=move || !controls_enabled()
                        on:click=pause_handler
                    >
                        "Pause"
                    </button>
                    <button
                        type="button"
                        class="btn"
                        disabled=move || !controls_enabled()
                        on:click=stop_handler
                    >
                        "Stop"
                    </button>
                    <button
                        type="button"
                        class="btn"
                        disabled=move || !controls_enabled()
                        on:click=mute_handler
                    >
                        {move || if muted.get() { "Unmute" } else { "Mute" }}
                    </button>
                </div>

                <div class="time-row">
                    <label for="seek-slider">"Seek"</label>
                    <input
                        id="seek-slider"
                        type="range"
                        min="0"
                        max=move || duration.get().max(1.0).to_string()
                        step="0.5"
                        prop:value=move || current_time.get().to_string()
                        disabled=move || !controls_enabled()
                        on:input=seek_handler
                    />
                    <span class="time-display" aria-label="Playback time">
                        {move || {
                            format!(
                                "{} / {}",
                                format_time(current_time.get()),
                                format_time(duration.get())
                            )
                        }}
                    </span>
                </div>

                <dl class="status-line" aria-live="polite">
                    <div>
                        <dt>"State"</dt>
                        <dd>{move || format!("{} ({})", player_state.get().label(), player_state.get().code())}</dd>
                    </div>
                    <div>
                        <dt>"Connection"</dt>
                        <dd>{move || connection.get().label()}</dd>
                    </div>
                    <div>
                        <dt>"Muted"</dt>
                        <dd>{move || if muted.get() { "yes" } else { "no" }}</dd>
                    </div>
                </dl>
            </section>

            <section class="card source-card" aria-labelledby="source-heading">
                <h2 id="source-heading">"Test video"</h2>
                <form class="video-form" on:submit=move |ev: SubmitEvent| {
                    ev.prevent_default();
                    load_video(video_input.get_untracked());
                }>
                    <label for="video-id-input">"YouTube video ID (11 characters)"</label>
                    <div class="form-row">
                        <input
                            id="video-id-input"
                            type="text"
                            maxlength="11"
                            autocomplete="off"
                            spellcheck="false"
                            prop:value=move || video_input.get()
                            on:input=video_input_handler
                        />
                        <button type="submit" class="btn btn-primary">
                            "Load in player"
                        </button>
                    </div>
                </form>
                <p class="field-error" role="alert">
                    {move || input_error.get().unwrap_or_default()}
                </p>
                <div class="presets">
                    <span class="presets-label">"Presets:"</span>
                    <button type="button" class="btn btn-ghost" on:click=preset_short>
                        "Public short (jNQXAC9IVRw)"
                    </button>
                    <button type="button" class="btn btn-ghost" on:click=preset_long>
                        "Public long (dQw4w9WgXcQ)"
                    </button>
                    <button type="button" class="btn btn-ghost" on:click=preset_unavailable>
                        "Unavailable (aaaaaaaaaaa)"
                    </button>
                </div>
                <p class="hint">
                    "The unavailable sample produced YouTube error 150 in dev. Codes 2, 5, 100, 101, 150, and 153 map to stable message keys and UX guidance in the protocol module and docs/poc_report.md; no bypass is attempted."
                </p>
            </section>

            <section class="card diagnostics-card" aria-labelledby="diagnostics-heading">
                <h2 id="diagnostics-heading">"Diagnostics"</h2>
                <dl class="facts">
                    <div>
                        <dt>"Page origin"</dt>
                        <dd>{move || page_origin.get()}</dd>
                    </div>
                    <div>
                        <dt>"Embed origin param"</dt>
                        <dd>
                            {move || {
                                origin_param
                                    .get()
                                    .unwrap_or_else(|| "(omitted — non-HTTP origin)".to_string())
                            }}
                        </dd>
                    </div>
                    <div>
                        <dt>"Active video ID"</dt>
                        <dd>{move || active_video_id.get()}</dd>
                    </div>
                    <div>
                        <dt>"Video title"</dt>
                        <dd>
                            {move || {
                                let title = video_title.get();
                                if title.is_empty() { "—".to_string() } else { title }
                            }}
                        </dd>
                    </div>
                    <div>
                        <dt>"Volume"</dt>
                        <dd>{move || format!("{:.0}", volume.get())}</dd>
                    </div>
                </dl>

                <h3>"postMessage event log"</h3>
                <p class="hint">
                    "Newest first. Frequent infoDelivery updates are applied to the UI without being logged individually."
                </p>
                <ol class="event-log">
                    <For
                        each=move || events.get()
                        key=|(seq, _)| *seq
                        children=move |(seq, line)| {
                            view! {
                                <li>
                                    <span class="log-seq">{format!("#{seq:04}")}</span>
                                    " "
                                    {line}
                                </li>
                            }
                        }
                    />
                </ol>

                <details class="plan-details">
                    <summary>"Error handling plan (codes 2, 5, 100, 101, 150, 153)"</summary>
                    <ul>
                        <li>"2 — invalid player request: show error, keep the app usable, offer reload."</li>
                        <li>"5 — HTML5 player failure: show error, mention webview/GStreamer codecs, offer reload."</li>
                        <li>"100 — video not found/private/deleted: explain, keep the ID editable, never auto-retry in a loop."</li>
                        <li>"101/150 — embedding disabled or video unavailable in embed: do not bypass; explain and offer an explicit action to open the validated watch URL on YouTube."</li>
                        <li>"153 — origin rejected (production custom scheme): explain the app can play in dev only until the production origin strategy is resolved; never bypass."</li>
                    </ul>
                </details>
            </section>

            <section class="card ipc-card" aria-labelledby="ipc-heading">
                <h2 id="ipc-heading">"WASM + IPC check"</h2>
                <details>
                    <summary>"Minimal greet command (T-001 starter sanity check)"</summary>
                    <form class="greet-form" on:submit=greet_submit>
                        <label for="greet-input">"Name"</label>
                        <input
                            id="greet-input"
                            type="text"
                            placeholder="Enter a name..."
                            on:input=greet_input_handler
                        />
                        <button type="submit" class="btn">"Greet"</button>
                    </form>
                    <p class="greet-result" aria-live="polite">
                        {move || greet_msg.get()}
                    </p>
                </details>
            </section>
        </main>
    }
}
