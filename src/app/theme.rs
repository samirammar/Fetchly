//! Theme and document-direction wiring for the UI shell (T-106).
//!
//! The stored `theme` setting (`system`, `light`, `dark`) resolves to a
//! concrete `data-theme="light|dark"` attribute on the document element. CSS
//! tokens in `styles.css` switch instantly on that attribute. For `system`,
//! the `prefers-color-scheme` media query is observed live. The language
//! setting drives the document `lang` and `dir` attributes so the entire
//! layout mirrors for Arabic (RTL) using logical CSS properties.

use fetchly_shared::{Language, Theme};
use leptos::prelude::*;

use crate::state::settings::SettingsStore;

/// Concrete theme applied to the document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedTheme {
    /// Light design tokens.
    Light,
    /// Dark design tokens.
    Dark,
}

impl ResolvedTheme {
    /// Value written to the document element's `data-theme` attribute.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

/// Resolves the stored theme preference against the current OS preference.
pub const fn resolve_theme(theme: Theme, system_prefers_dark: bool) -> ResolvedTheme {
    match theme {
        Theme::Light => ResolvedTheme::Light,
        Theme::Dark => ResolvedTheme::Dark,
        Theme::System => {
            if system_prefers_dark {
                ResolvedTheme::Dark
            } else {
                ResolvedTheme::Light
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn system_prefers_dark() -> bool {
    web_sys::window()
        .and_then(|window| window.match_media("(prefers-color-scheme: dark)").ok())
        .flatten()
        .map(|query| query.matches())
        .unwrap_or(false)
}

#[cfg(not(target_arch = "wasm32"))]
fn system_prefers_dark() -> bool {
    false
}

#[cfg(target_arch = "wasm32")]
fn listen_system_preference(set_system_dark: WriteSignal<bool>) {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;

    let Some(query) = web_sys::window()
        .and_then(|window| window.match_media("(prefers-color-scheme: dark)").ok())
        .flatten()
    else {
        return;
    };

    set_system_dark.set(query.matches());

    let query_for_callback = query.clone();
    let closure = Closure::<dyn FnMut()>::new(move || {
        set_system_dark.set(query_for_callback.matches());
    });
    let _ = query.add_event_listener_with_callback("change", closure.as_ref().unchecked_ref());
    // The listener lives for the lifetime of the app root; forgetting the
    // closure keeps its JS callback valid without leaking per route change.
    closure.forget();
}

#[cfg(not(target_arch = "wasm32"))]
fn listen_system_preference(_set_system_dark: WriteSignal<bool>) {}

#[cfg(target_arch = "wasm32")]
fn apply_theme_dom(resolved: ResolvedTheme) {
    if let Some(root) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.document_element())
    {
        let _ = root.set_attribute("data-theme", resolved.as_str());
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn apply_theme_dom(_resolved: ResolvedTheme) {}

#[cfg(target_arch = "wasm32")]
fn apply_language_dom(language: Language) {
    use crate::i18n::{direction_for, lang_code};

    if let Some(root) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.document_element())
    {
        let _ = root.set_attribute("lang", lang_code(language));
        let _ = root.set_attribute("dir", direction_for(language).as_str());
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn apply_language_dom(_language: Language) {}

/// Installs theme and language/direction effects. Must be called from a
/// reactive owner (the `App` component).
pub fn init(store: SettingsStore) {
    let (system_dark, set_system_dark) = signal(system_prefers_dark());
    listen_system_preference(set_system_dark);

    Effect::new(move |_| {
        let theme = store.settings().get().theme;
        let resolved = resolve_theme(theme, system_dark.get());
        apply_theme_dom(resolved);
    });

    Effect::new(move |_| {
        let language = store.settings().get().language;
        apply_language_dom(language);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_theme_follows_the_os_preference() {
        assert_eq!(resolve_theme(Theme::System, false), ResolvedTheme::Light);
        assert_eq!(resolve_theme(Theme::System, true), ResolvedTheme::Dark);
    }

    #[test]
    fn explicit_theme_overrides_the_os_preference() {
        assert_eq!(resolve_theme(Theme::Light, true), ResolvedTheme::Light);
        assert_eq!(resolve_theme(Theme::Dark, false), ResolvedTheme::Dark);
    }

    #[test]
    fn resolved_theme_maps_to_stable_document_attribute_values() {
        assert_eq!(ResolvedTheme::Light.as_str(), "light");
        assert_eq!(ResolvedTheme::Dark.as_str(), "dark");
    }
}
