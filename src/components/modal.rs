//! Shared accessible modal dialog: focus trap, Escape to close, backdrop
//! click to close, initial focus, and focus restoration.

use std::sync::atomic::{AtomicU64, Ordering};

use leptos::ev::keydown;
use leptos::html::Div;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{HtmlElement, KeyboardEvent};

use crate::i18n::close_named;
use crate::state::settings::language_signal;

use super::icon::{Icon, IconName};

/// Selector matching the focusable elements inside a dialog.
pub const FOCUSABLE_SELECTOR: &str = "a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex='-1'])";

static NEXT_MODAL_ID: AtomicU64 = AtomicU64::new(1);

fn next_modal_id() -> u64 {
    NEXT_MODAL_ID.fetch_add(1, Ordering::Relaxed)
}

/// Builds the unique title/description element IDs used for the dialog's
/// `aria-labelledby` and `aria-describedby` attributes.
pub fn modal_aria_ids(sequence: u64) -> (String, String) {
    (
        format!("fetchly-modal-title-{sequence}"),
        format!("fetchly-modal-description-{sequence}"),
    )
}

/// Computes the next focus-trap index for Tab/Shift+Tab cycling.
///
/// * `current` is the index of the currently focused element within the
///   dialog, or `None` if focus is outside/not on a focusable element.
/// * `count` is the number of focusable elements in the dialog.
/// * `backwards` is `true` for Shift+Tab.
///
/// Returns `None` when there is nothing focusable.
pub fn next_focus_index(current: Option<usize>, count: usize, backwards: bool) -> Option<usize> {
    if count == 0 {
        return None;
    }
    match current {
        None => Some(if backwards { count - 1 } else { 0 }),
        Some(index) if index >= count => Some(if backwards { count - 1 } else { 0 }),
        Some(index) if backwards => Some(if index == 0 { count - 1 } else { index - 1 }),
        Some(index) => Some((index + 1) % count),
    }
}

/// Returns whether a key name closes the dialog.
pub fn is_escape_key(key: &str) -> bool {
    key == "Escape" || key == "Esc"
}

fn collect_focusable(dialog: &HtmlElement) -> Vec<HtmlElement> {
    let Ok(nodes) = dialog.query_selector_all(FOCUSABLE_SELECTOR) else {
        return Vec::new();
    };
    (0..nodes.length())
        .filter_map(|index| nodes.item(index))
        .filter_map(|node| node.dyn_into::<HtmlElement>().ok())
        .collect()
}

/// Shared modal dialog.
#[component]
pub fn Modal(
    #[prop(into)] open: Signal<bool>,
    #[prop(into)] title: Signal<String>,
    #[prop(into)] on_close: UnsyncCallback<()>,
    #[prop(optional, into)] description: Signal<String>,
    children: ChildrenFn,
) -> impl IntoView {
    let language = language_signal();
    let dialog_ref = NodeRef::<Div>::new();
    let restore_focus = StoredValue::new_local(Option::<HtmlElement>::None);
    let was_open = StoredValue::new_local(false);
    let (title_id, description_id) = modal_aria_ids(next_modal_id());
    let title_id_heading = title_id.clone();
    let described_by_id = description_id.clone();

    // Initial focus on open and focus restoration on close.
    Effect::new(move |_| {
        let is_open = open.get();
        let previously_open = was_open.get_value();
        if is_open && !previously_open {
            let active = web_sys::window()
                .and_then(|window| window.document())
                .and_then(|document| document.active_element())
                .and_then(|element| element.dyn_into::<HtmlElement>().ok());
            restore_focus.set_value(active);
            if let Some(dialog) = dialog_ref.get() {
                let focusables = collect_focusable(&dialog);
                if let Some(first) = focusables.first() {
                    let _ = first.focus();
                } else {
                    let _ = dialog.focus();
                }
            }
        } else if !is_open && previously_open {
            if let Some(previous) = restore_focus.get_value() {
                let _ = previous.focus();
            }
            restore_focus.set_value(None);
        }
        was_open.set_value(is_open);
    });

    // Escape closes; Tab/Shift+Tab cycles inside the dialog.
    let key_handle = window_event_listener(keydown, move |event: KeyboardEvent| {
        if !open.get_untracked() || event.is_composing() {
            return;
        }
        if is_escape_key(&event.key()) {
            event.prevent_default();
            on_close.run(());
            return;
        }
        if event.key() != "Tab" {
            return;
        }
        let Some(dialog) = dialog_ref.get_untracked() else {
            event.prevent_default();
            return;
        };
        let focusables = collect_focusable(&dialog);
        let active = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.active_element());
        let current_index = active.and_then(|active| {
            focusables
                .iter()
                .position(|element| element.is_same_node(Some(&active)))
        });
        match next_focus_index(current_index, focusables.len(), event.shift_key()) {
            Some(index) => {
                event.prevent_default();
                let _ = focusables[index].focus();
            }
            None => event.prevent_default(),
        }
    });
    on_cleanup(move || key_handle.remove());

    view! {
        <div
            class=move || if open.get() { "modal-backdrop" } else { "modal-backdrop hidden" }
            aria-hidden=move || (!open.get()).to_string()
            on:click=move |event: web_sys::MouseEvent| {
                // Only a click on the backdrop itself closes the dialog
                // (clicks inside the dialog bubble but have a different target).
                let target = event
                    .target()
                    .and_then(|target| target.dyn_into::<web_sys::Node>().ok());
                let current = event
                    .current_target()
                    .and_then(|current| current.dyn_into::<web_sys::Node>().ok());
                if target.is_some_and(|target| {
                    current.is_some_and(|current| target.is_same_node(Some(&current)))
                }) {
                    on_close.run(());
                }
            }
        >
            <div
                class="modal-dialog"
                role="dialog"
                aria-modal="true"
                aria-label=move || title.get()
                aria-labelledby=title_id
                aria-describedby=move || {
                    if description.get().trim().is_empty() {
                        String::new()
                    } else {
                        described_by_id.clone()
                    }
                }
                tabindex="-1"
                node_ref=dialog_ref
            >
                <div class="modal-header">
                    <div class="modal-heading">
                        <h2 class="modal-title" id=title_id_heading>
                            {move || title.get()}
                        </h2>
                        {move || {
                            let text = description.get();
                            (!text.trim().is_empty())
                                .then(|| {
                                    view! {
                                        <p class="modal-description" id=description_id.clone()>
                                            {text}
                                        </p>
                                    }
                                })
                        }}
                    </div>
                    <button
                        type="button"
                        class="modal-close"
                        aria-label=move || close_named(language.get(), &title.get())
                        on:click=move |_| on_close.run(())
                    >
                        <Icon name=IconName::Close/>
                    </button>
                </div>
                <div class="modal-body">{children()}</div>
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_trap_wraps_forward_and_backward() {
        assert_eq!(next_focus_index(Some(0), 3, false), Some(1));
        assert_eq!(next_focus_index(Some(1), 3, false), Some(2));
        assert_eq!(next_focus_index(Some(2), 3, false), Some(0));
        assert_eq!(next_focus_index(Some(0), 3, true), Some(2));
        assert_eq!(next_focus_index(Some(2), 3, true), Some(1));
    }

    #[test]
    fn focus_trap_handles_entry_from_outside_and_empty_dialogs() {
        assert_eq!(next_focus_index(None, 2, false), Some(0));
        assert_eq!(next_focus_index(None, 2, true), Some(1));
        assert_eq!(next_focus_index(Some(99), 2, false), Some(0));
        assert_eq!(next_focus_index(Some(99), 2, true), Some(1));
        assert_eq!(next_focus_index(None, 0, false), None);
        assert_eq!(next_focus_index(Some(0), 0, true), None);
    }

    #[test]
    fn escape_key_variants_are_recognized() {
        assert!(is_escape_key("Escape"));
        assert!(is_escape_key("Esc"));
        assert!(!is_escape_key("Enter"));
        assert!(!is_escape_key("Tab"));
    }

    #[test]
    fn modal_aria_ids_are_stable_and_unique_per_dialog() {
        let (title_a, description_a) = modal_aria_ids(1);
        let (title_b, description_b) = modal_aria_ids(2);
        assert_eq!(title_a, "fetchly-modal-title-1");
        assert_eq!(description_a, "fetchly-modal-description-1");
        assert_eq!(title_b, "fetchly-modal-title-2");
        assert_eq!(description_b, "fetchly-modal-description-2");
        assert_ne!(title_a, description_a);
        assert_ne!(title_a, title_b);
        assert_ne!(description_a, description_b);
    }
}
