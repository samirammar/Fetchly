//! WASM/WebView runtime for the official YouTube IFrame player (T-205).
//!
//! Uses only `window.postMessage` and the widget handshake protocol. The
//! official `iframe_api` script is deliberately never loaded, keeping the
//! production CSP free of external script origins. All outgoing messages use
//! the exact target origin `https://www.youtube.com`; incoming messages pass
//! through `bridge::decode_incoming_message` (origin + iframe source window +
//! player id validation) before any state changes.
//!
//! `PlayerBridge::drop` clears the handshake interval, removes both listeners,
//! navigates the iframe to `about:blank`, and detaches it from the DOM.

use std::{cell::RefCell, rc::Rc};

use fetchly_shared::Language;
use wasm_bindgen::{JsCast, JsValue, prelude::Closure};
use web_sys::{HtmlDivElement, HtmlIFrameElement, MessageEvent, Window};

use crate::i18n::{MessageKey, t};

use super::bridge::{
    BridgeEvent, DEFAULT_PLAYER_ID, OriginPolicy, PlayerCommand, PlayerEvent, WIDGET_EVENTS,
    YOUTUBE_ORIGIN, command_message, decode_incoming_message, embed_url, listening_message,
};

const HANDSHAKE_INTERVAL_MS: i32 = 250;
const MAX_HANDSHAKE_ATTEMPTS: u32 = 120;

struct Inner {
    iframe: HtmlIFrameElement,
    policy: OriginPolicy,
    player_id: String,
    active_video: Option<String>,
    awaiting_load: bool,
    listening_active: bool,
    events_subscribed: bool,
    handshake_attempts: u32,
    handshake_handle: Option<i32>,
    destroyed: bool,
    on_event: Box<dyn FnMut(BridgeEvent)>,
}

impl Inner {
    fn emit(&mut self, event: BridgeEvent) {
        (self.on_event)(event);
    }

    fn post_payload(&self, payload: &str) -> Result<(), String> {
        if self.destroyed {
            return Err("player bridge is destroyed".to_string());
        }
        let iframe_window = self
            .iframe
            .content_window()
            .ok_or_else(|| "iframe has no content window".to_string())?;
        let value = JsValue::from_str(payload);
        iframe_window
            .post_message(&value, YOUTUBE_ORIGIN)
            .map_err(|error| format!("{error:?}"))
    }

    fn send_listening(&mut self) {
        let payload = listening_message(&self.player_id);
        match self.post_payload(&payload) {
            Ok(()) => {
                self.handshake_attempts = self.handshake_attempts.saturating_add(1);
                self.emit(BridgeEvent::Listening {
                    attempt: self.handshake_attempts,
                    target_origin: YOUTUBE_ORIGIN.to_string(),
                });
            }
            Err(detail) => self.emit(BridgeEvent::CommandFailed { detail }),
        }
    }

    fn subscribe_widget_events(&mut self) {
        if self.events_subscribed {
            return;
        }
        self.events_subscribed = true;
        for event_name in WIDGET_EVENTS {
            let payload = command_message(
                &self.player_id,
                &PlayerCommand::AddEventListener(event_name.to_string()),
            );
            if let Err(detail) = self.post_payload(&payload) {
                self.emit(BridgeEvent::CommandFailed { detail });
                break;
            }
        }
    }

    fn on_iframe_load(&mut self) {
        if self.destroyed || !self.awaiting_load || self.active_video.is_none() {
            return;
        }
        self.awaiting_load = false;
        self.listening_active = true;
        self.events_subscribed = false;
        self.handshake_attempts = 0;
        self.emit(BridgeEvent::IframeLoaded);
        self.send_listening();
    }

    fn handshake_tick(&mut self) {
        if self.destroyed || !self.listening_active {
            return;
        }
        if self.handshake_attempts >= MAX_HANDSHAKE_ATTEMPTS {
            self.listening_active = false;
            self.emit(BridgeEvent::HandshakeTimedOut {
                attempts: self.handshake_attempts,
            });
            return;
        }
        self.send_listening();
    }

    fn complete_handshake(&mut self) {
        if !self.listening_active {
            return;
        }
        self.listening_active = false;
        self.emit(BridgeEvent::HandshakeComplete {
            attempts: self.handshake_attempts,
        });
    }

    fn handle_message(&mut self, event: &MessageEvent) {
        if self.destroyed || self.active_video.is_none() || self.awaiting_load {
            return;
        }

        let origin = event.origin();
        let source_matches = match (event.source(), self.iframe.content_window()) {
            (Some(source), Some(iframe_window)) => {
                let source: &JsValue = source.unchecked_ref();
                let iframe_window: &JsValue = iframe_window.unchecked_ref();
                js_sys::Object::is(source, iframe_window)
            }
            _ => false,
        };
        let data = event.data();
        let raw = data.as_string();
        let Ok(parsed) =
            decode_incoming_message(&origin, source_matches, raw.as_deref(), &self.player_id)
        else {
            // Rejected origins/sources/malformed payloads are ignored silently.
            return;
        };

        // The player is now listening; subscribe once for the widget events.
        self.subscribe_widget_events();

        if parsed == PlayerEvent::ReadyToListen {
            // The player explicitly asks for another listening message; keep
            // the handshake interval alive until a real event arrives.
            let payload = listening_message(&self.player_id);
            if let Err(detail) = self.post_payload(&payload) {
                self.emit(BridgeEvent::CommandFailed { detail });
            }
        } else {
            self.complete_handshake();
        }

        self.emit(BridgeEvent::Player(parsed));
    }

    fn send_command(&mut self, command: &PlayerCommand) -> bool {
        let payload = command_message(&self.player_id, command);
        match self.post_payload(&payload) {
            Ok(()) => {
                self.emit(BridgeEvent::CommandSent {
                    command: command.clone(),
                });
                true
            }
            Err(detail) => {
                self.emit(BridgeEvent::CommandFailed { detail });
                false
            }
        }
    }

    fn unload(&mut self) {
        self.active_video = None;
        self.awaiting_load = false;
        self.listening_active = false;
        self.events_subscribed = false;
        self.handshake_attempts = 0;
        self.iframe.set_src("about:blank");
    }

    fn load_video(&mut self, video_id: &str) -> Result<String, String> {
        let url = match embed_url(video_id, &self.policy) {
            Some(url) => url,
            None => {
                self.unload();
                return Err("invalid YouTube video ID".to_string());
            }
        };
        self.active_video = Some(video_id.to_string());
        self.awaiting_load = true;
        self.listening_active = false;
        self.events_subscribed = false;
        self.handshake_attempts = 0;
        self.iframe.set_src(&url);
        self.emit(BridgeEvent::LoadStarted {
            video_id: video_id.to_string(),
            url: url.clone(),
        });
        Ok(url)
    }
}

/// Owns the iframe, event listeners, and handshake interval for one embedded
/// official YouTube player. Cleanup runs in [`Drop`].
pub struct PlayerBridge {
    inner: Rc<RefCell<Inner>>,
    message_closure: Closure<dyn FnMut(MessageEvent)>,
    load_closure: Closure<dyn FnMut(web_sys::Event)>,
    handshake_closure: Closure<dyn FnMut()>,
}

impl PlayerBridge {
    /// Creates the iframe inside `host`, attaches origin/source-validated
    /// listeners, and computes the page-origin policy. Call `load_video` to
    /// assign the first validated video URL.
    pub fn mount(
        host: &HtmlDivElement,
        on_event: impl FnMut(BridgeEvent) + 'static,
    ) -> Result<Self, String> {
        let window = web_sys::window().ok_or_else(|| "no window object".to_string())?;
        let document = window
            .document()
            .ok_or_else(|| "no document object".to_string())?;

        let page_origin = window
            .location()
            .origin()
            .unwrap_or_else(|_| "null".to_string());
        let policy = OriginPolicy::for_origin(&page_origin);

        let iframe = document
            .create_element("iframe")
            .map_err(|error| format!("createElement failed: {error:?}"))?
            .dyn_into::<HtmlIFrameElement>()
            .map_err(|_| "created element is not an iframe".to_string())?;
        iframe.set_id(DEFAULT_PLAYER_ID);
        let set_attribute = |name: &str, value: &str| {
            iframe
                .set_attribute(name, value)
                .map_err(|error| format!("setAttribute({name}) failed: {error:?}"))
        };
        set_attribute("class", "youtube-player-iframe")?;
        let iframe_language = if document
            .document_element()
            .and_then(|root| root.get_attribute("lang"))
            .as_deref()
            == Some("ar")
        {
            Language::Ar
        } else {
            Language::En
        };
        iframe.set_title(t(iframe_language, MessageKey::PlayerSectionAria));
        set_attribute("frameborder", "0")?;
        set_attribute(
            "allow",
            "accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture; web-share",
        )?;
        set_attribute("referrerpolicy", "strict-origin-when-cross-origin")?;
        iframe.set_allow_fullscreen(true);

        let inner = Rc::new(RefCell::new(Inner {
            iframe: iframe.clone(),
            policy: policy.clone(),
            player_id: DEFAULT_PLAYER_ID.to_string(),
            active_video: None,
            awaiting_load: false,
            listening_active: false,
            events_subscribed: false,
            handshake_attempts: 0,
            handshake_handle: None,
            destroyed: false,
            on_event: Box::new(on_event),
        }));

        let message_closure = {
            let weak = Rc::downgrade(&inner);
            Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
                if let Some(inner) = weak.upgrade() {
                    inner.borrow_mut().handle_message(&event);
                }
            })
        };

        let load_closure = {
            let weak = Rc::downgrade(&inner);
            Closure::<dyn FnMut(web_sys::Event)>::new(move |_event: web_sys::Event| {
                if let Some(inner) = weak.upgrade() {
                    inner.borrow_mut().on_iframe_load();
                }
            })
        };

        let handshake_closure = {
            let weak = Rc::downgrade(&inner);
            Closure::<dyn FnMut()>::new(move || {
                if let Some(inner) = weak.upgrade() {
                    inner.borrow_mut().handshake_tick();
                }
            })
        };

        let attach_result = (|| -> Result<i32, String> {
            window
                .add_event_listener_with_callback(
                    "message",
                    message_closure.as_ref().unchecked_ref(),
                )
                .map_err(|error| format!("message listener failed: {error:?}"))?;
            iframe
                .add_event_listener_with_callback("load", load_closure.as_ref().unchecked_ref())
                .map_err(|error| format!("load listener failed: {error:?}"))?;
            host.append_child(&iframe)
                .map_err(|error| format!("appendChild failed: {error:?}"))?;
            window
                .set_interval_with_callback_and_timeout_and_arguments_0(
                    handshake_closure.as_ref().unchecked_ref(),
                    HANDSHAKE_INTERVAL_MS,
                )
                .map_err(|error| format!("handshake interval failed: {error:?}"))
        })();

        let handshake_handle = match attach_result {
            Ok(handle) => handle,
            Err(detail) => {
                let _ = window.remove_event_listener_with_callback(
                    "message",
                    message_closure.as_ref().unchecked_ref(),
                );
                let _ = iframe.remove_event_listener_with_callback(
                    "load",
                    load_closure.as_ref().unchecked_ref(),
                );
                if let Some(parent) = iframe.parent_node() {
                    let _ = parent.remove_child(&iframe);
                }
                return Err(detail);
            }
        };

        {
            let mut inner_mut = inner.borrow_mut();
            inner_mut.handshake_handle = Some(handshake_handle);
            inner_mut.emit(BridgeEvent::Policy(policy));
        }

        Ok(Self {
            inner,
            message_closure,
            load_closure,
            handshake_closure,
        })
    }

    /// Sends a widget command to the official player at the exact YouTube
    /// origin. Returns `false` when the command could not be posted.
    pub fn send_command(&self, command: PlayerCommand) -> bool {
        self.inner.borrow_mut().send_command(&command)
    }

    /// Loads another validated public video into the same official iframe.
    /// An invalid ID unloads the iframe (`about:blank`) and returns an error.
    pub fn load_video(&self, video_id: &str) -> Result<String, String> {
        self.inner.borrow_mut().load_video(video_id)
    }
}

impl Drop for PlayerBridge {
    fn drop(&mut self) {
        let (window, iframe, handle) = {
            let mut inner = self.inner.borrow_mut();
            inner.destroyed = true;
            inner.active_video = None;
            inner.awaiting_load = false;
            inner.listening_active = false;
            (
                web_sys::window(),
                inner.iframe.clone(),
                inner.handshake_handle.take(),
            )
        };

        if let Some(window) = window {
            if let Some(handle) = handle {
                window.clear_interval_with_handle(handle);
            }
            let _ = window.remove_event_listener_with_callback(
                "message",
                self.message_closure.as_ref().unchecked_ref(),
            );
        }
        let _ = iframe.remove_event_listener_with_callback(
            "load",
            self.load_closure.as_ref().unchecked_ref(),
        );
        // Stop playback/network activity before detaching the iframe.
        iframe.set_src("about:blank");
        if let Some(parent) = iframe.parent_node() {
            let _ = parent.remove_child(&iframe);
        }
        // Keep the handshake closure referenced until the interval is cleared.
        let _ = &self.handshake_closure;
    }
}
