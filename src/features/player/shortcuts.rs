//! Shared keyboard shortcuts for the Watch online player and the Library
//! local player (T-603).
//!
//! The pure guard/context logic lives here so both players use the same
//! rules: shortcuts are ignored while typing in inputs, textareas, selects,
//! contenteditable regions, buttons, and links; ignored when Ctrl, Alt, or
//! Meta is held (which also covers AltGr); ignored while an IME is composing;
//! and `preventDefault()` is only called when the player actually handled the
//! action. The WASM listener attaches one document-level `keydown` handler
//! and removes it in `Drop`/component cleanup.
//!
//! [`PLAYER_SHORTCUTS`] is the stable metadata list intended for the About /
//! help page (T-605) to render and localize.

use std::rc::Rc;

/// Keyboard seek step in seconds for ArrowLeft/ArrowRight.
pub const SEEK_STEP_SECONDS: f64 = 5.0;

/// Keyboard shortcut actions shared by both players.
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

impl ShortcutAction {
    /// Stable identifier used by the shortcut metadata/docs.
    pub const fn stable_id(self) -> &'static str {
        match self {
            Self::TogglePlay => "play_pause",
            Self::SeekBackward => "seek_back",
            Self::SeekForward => "seek_forward",
            Self::ToggleMute => "mute",
        }
    }

    /// Signed seek delta in seconds for seek actions, `None` otherwise.
    pub const fn seek_delta(self) -> Option<f64> {
        match self {
            Self::SeekBackward => Some(-SEEK_STEP_SECONDS),
            Self::SeekForward => Some(SEEK_STEP_SECONDS),
            Self::TogglePlay | Self::ToggleMute => None,
        }
    }
}

/// Focus/modifier context for a keyboard event (pure for testing).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyContext {
    /// Focus is in an input/textarea/select/contenteditable (or another
    /// interactive control whose own keyboard handling must win).
    pub editable_target: bool,
    /// Ctrl, Alt, or Meta is held (also true for AltGr combinations); shortcuts
    /// must not fire.
    pub has_modifier: bool,
    /// An IME composition session is active.
    pub composing: bool,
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
/// for unknown keys, editable/control targets, active IME composition, and
/// when Ctrl/Alt/Meta is held.
pub fn shortcut_action(key: &str, context: KeyContext) -> Option<ShortcutAction> {
    if context.editable_target || context.has_modifier || context.composing {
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

/// Snapshot of player readiness used to decide whether a shortcut action may
/// run (pure for testing).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShortcutReadiness {
    /// The relevant player is mounted, connected/active, and not blocked by an
    /// error or a video/item switch.
    pub active: bool,
    /// Play/pause controls can run (media metadata loaded / embed ready).
    pub can_play: bool,
    /// Seek controls can run (known positive duration).
    pub can_seek: bool,
    /// Mute control is available.
    pub can_mute: bool,
}

/// Returns whether `action` should be handled for this readiness snapshot.
/// Shortcuts are ignored entirely while the player is not active/ready.
pub const fn shortcut_allowed(action: ShortcutAction, readiness: ShortcutReadiness) -> bool {
    if !readiness.active {
        return false;
    }
    match action {
        ShortcutAction::TogglePlay => readiness.can_play,
        ShortcutAction::SeekBackward | ShortcutAction::SeekForward => readiness.can_seek,
        ShortcutAction::ToggleMute => readiness.can_mute,
    }
}

/// Applies a relative seek (for example ±5 s) clamped to `0..=duration`.
/// Non-finite current/duration values clamp to `0.0`; a non-finite delta keeps
/// the (clamped) current position.
pub fn clamped_seek_by(current: f64, delta: f64, duration: f64) -> f64 {
    let duration = if duration.is_finite() && duration > 0.0 {
        duration
    } else {
        0.0
    };
    if duration <= 0.0 || !current.is_finite() {
        return 0.0;
    }
    if !delta.is_finite() {
        return current.clamp(0.0, duration);
    }
    (current + delta).clamp(0.0, duration)
}

/// Which player(s) a shortcut applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutScope {
    /// Watch page embedded YouTube player.
    Watch,
    /// Library local `<video>` player.
    Library,
    /// Both players.
    Both,
}

impl ShortcutScope {
    /// Stable scope label for documentation/metadata consumers.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Watch => "watch",
            Self::Library => "library",
            Self::Both => "watch, library",
        }
    }

    /// Whether the scope includes the Watch online player.
    pub const fn applies_to_watch(self) -> bool {
        matches!(self, Self::Watch | Self::Both)
    }

    /// Whether the scope includes the Library local player.
    pub const fn applies_to_library(self) -> bool {
        matches!(self, Self::Library | Self::Both)
    }
}

/// Stable metadata for one player keyboard shortcut.
///
/// T-605's About/help page can render this list directly and localize labels
/// using the stable `id` (English `label`/`description` fallbacks included).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerShortcutInfo {
    /// Stable identifier (`play_pause`, `seek_back`, `seek_forward`, `mute`).
    pub id: &'static str,
    /// Which player(s) support the shortcut.
    pub scope: ShortcutScope,
    /// Key name shown in documentation.
    pub key: &'static str,
    /// English fallback label.
    pub label: &'static str,
    /// English fallback description.
    pub description: &'static str,
    /// The action produced by [`shortcut_action`].
    pub action: ShortcutAction,
}

/// Stable keyboard shortcut metadata for the Watch and Library players.
pub const PLAYER_SHORTCUTS: [PlayerShortcutInfo; 4] = [
    PlayerShortcutInfo {
        id: "play_pause",
        scope: ShortcutScope::Both,
        key: "Space",
        label: "Play / Pause",
        description: "Toggle playback when the player is ready.",
        action: ShortcutAction::TogglePlay,
    },
    PlayerShortcutInfo {
        id: "seek_back",
        scope: ShortcutScope::Both,
        key: "ArrowLeft",
        label: "Seek backward 5 seconds",
        description: "Move the playhead back 5 seconds.",
        action: ShortcutAction::SeekBackward,
    },
    PlayerShortcutInfo {
        id: "seek_forward",
        scope: ShortcutScope::Both,
        key: "ArrowRight",
        label: "Seek forward 5 seconds",
        description: "Move the playhead forward 5 seconds.",
        action: ShortcutAction::SeekForward,
    },
    PlayerShortcutInfo {
        id: "mute",
        scope: ShortcutScope::Both,
        key: "M",
        label: "Mute / Unmute",
        description: "Toggle audio mute.",
        action: ShortcutAction::ToggleMute,
    },
];

/// Looks up shortcut metadata by stable ID.
pub fn shortcut_info(id: &str) -> Option<&'static PlayerShortcutInfo> {
    PLAYER_SHORTCUTS.iter().find(|shortcut| shortcut.id == id)
}

/// Owns the optional WASM document listener and removes it in `Drop`.
pub struct ShortcutListenerGuard {
    #[cfg(target_arch = "wasm32")]
    cleanup: Option<Box<dyn FnOnce()>>,
}

impl Drop for ShortcutListenerGuard {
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
        composing: event.is_composing(),
    }
}

/// Attaches a document-level `keydown` listener that maps keys through
/// [`shortcut_action`] and calls `prevent_default()` only when `dispatch`
/// reports that the action was handled. The listener is removed when the
/// returned guard is dropped (or the owning component unmounts).
#[cfg(target_arch = "wasm32")]
pub fn attach_document_shortcut_listener(
    dispatch: Rc<dyn Fn(ShortcutAction) -> bool>,
) -> ShortcutListenerGuard {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;

    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return ShortcutListenerGuard { cleanup: None };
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
        return ShortcutListenerGuard { cleanup: None };
    }
    let document_for_cleanup = document;
    ShortcutListenerGuard {
        cleanup: Some(Box::new(move || {
            let _ = document_for_cleanup
                .remove_event_listener_with_callback("keydown", closure.as_ref().unchecked_ref());
            drop(closure);
        })),
    }
}

/// Native no-op listener guard (shortcuts are exercised in WASM builds/tests).
#[cfg(not(target_arch = "wasm32"))]
pub fn attach_document_shortcut_listener(
    _dispatch: Rc<dyn Fn(ShortcutAction) -> bool>,
) -> ShortcutListenerGuard {
    ShortcutListenerGuard {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_all_shortcut_keys_and_ignores_unrelated_keys() {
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
    fn ignores_editable_targets_modifiers_and_ime_composition() {
        for context in [
            KeyContext {
                editable_target: true,
                ..KeyContext::default()
            },
            KeyContext {
                has_modifier: true,
                ..KeyContext::default()
            },
            KeyContext {
                composing: true,
                ..KeyContext::default()
            },
        ] {
            for key in [" ", "ArrowLeft", "ArrowRight", "m", "M"] {
                assert_eq!(shortcut_action(key, context), None, "key {key:?}");
            }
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
    fn readiness_gates_each_action_for_active_ready_players_only() {
        let inactive = ShortcutReadiness {
            active: false,
            can_play: true,
            can_seek: true,
            can_mute: true,
        };
        for action in [
            ShortcutAction::TogglePlay,
            ShortcutAction::SeekBackward,
            ShortcutAction::SeekForward,
            ShortcutAction::ToggleMute,
        ] {
            assert!(!shortcut_allowed(action, inactive), "inactive {action:?}");
        }

        let ready_playback = ShortcutReadiness {
            active: true,
            can_play: true,
            can_seek: false,
            can_mute: true,
        };
        assert!(shortcut_allowed(ShortcutAction::TogglePlay, ready_playback));
        assert!(shortcut_allowed(ShortcutAction::ToggleMute, ready_playback));
        assert!(!shortcut_allowed(
            ShortcutAction::SeekBackward,
            ready_playback
        ));
        assert!(!shortcut_allowed(
            ShortcutAction::SeekForward,
            ready_playback
        ));

        let ready_seek = ShortcutReadiness {
            active: true,
            can_play: true,
            can_seek: true,
            can_mute: false,
        };
        assert!(shortcut_allowed(ShortcutAction::SeekBackward, ready_seek));
        assert!(shortcut_allowed(ShortcutAction::SeekForward, ready_seek));
        assert!(!shortcut_allowed(ShortcutAction::ToggleMute, ready_seek));

        let blocked_play = ShortcutReadiness {
            active: true,
            can_play: false,
            can_seek: false,
            can_mute: true,
        };
        assert!(!shortcut_allowed(ShortcutAction::TogglePlay, blocked_play));
        assert!(!shortcut_allowed(
            ShortcutAction::SeekBackward,
            blocked_play
        ));
        assert!(shortcut_allowed(ShortcutAction::ToggleMute, blocked_play));
    }

    #[test]
    fn seek_helpers_clamp_to_known_duration_and_handle_invalid_values() {
        assert_eq!(ShortcutAction::SeekBackward.seek_delta(), Some(-5.0));
        assert_eq!(ShortcutAction::SeekForward.seek_delta(), Some(5.0));
        assert_eq!(ShortcutAction::TogglePlay.seek_delta(), None);
        assert_eq!(ShortcutAction::ToggleMute.seek_delta(), None);

        assert_eq!(clamped_seek_by(4.0, 5.0, 10.0), 9.0);
        assert_eq!(clamped_seek_by(8.0, 5.0, 10.0), 10.0);
        assert_eq!(clamped_seek_by(2.0, -5.0, 10.0), 0.0);
        assert_eq!(clamped_seek_by(f64::NAN, 5.0, 10.0), 0.0);
        assert_eq!(clamped_seek_by(5.0, f64::NAN, 10.0), 5.0);
        assert_eq!(clamped_seek_by(5.0, 5.0, 0.0), 0.0);
        assert_eq!(clamped_seek_by(5.0, 5.0, f64::NAN), 0.0);
    }

    #[test]
    fn shortcut_metadata_has_stable_ids_actions_and_scopes() {
        let ids: Vec<&str> = PLAYER_SHORTCUTS.iter().map(|item| item.id).collect();
        assert_eq!(ids, vec!["play_pause", "seek_back", "seek_forward", "mute"]);

        for item in PLAYER_SHORTCUTS {
            assert_eq!(item.id, item.action.stable_id());
            assert_eq!(shortcut_info(item.id), Some(&item));
            assert!(!item.key.trim().is_empty());
            assert!(!item.label.trim().is_empty());
            assert!(!item.description.trim().is_empty());
            assert!(item.scope.applies_to_watch());
            assert!(item.scope.applies_to_library());
            assert_eq!(item.scope.label(), "watch, library");
        }
        assert_eq!(shortcut_info("missing"), None);
        assert_eq!(
            shortcut_action(" ", KeyContext::default()).map(ShortcutAction::stable_id),
            Some("play_pause")
        );
        assert_eq!(
            shortcut_action("ArrowLeft", KeyContext::default()).map(ShortcutAction::stable_id),
            Some("seek_back")
        );
        assert_eq!(
            shortcut_action("ArrowRight", KeyContext::default()).map(ShortcutAction::stable_id),
            Some("seek_forward")
        );
        assert_eq!(
            shortcut_action("m", KeyContext::default()).map(ShortcutAction::stable_id),
            Some("mute")
        );
        assert_eq!(ShortcutScope::Watch.label(), "watch");
        assert_eq!(ShortcutScope::Library.label(), "library");
        assert!(ShortcutScope::Watch.applies_to_watch());
        assert!(!ShortcutScope::Watch.applies_to_library());
    }
}
