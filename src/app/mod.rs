//! Root Leptos application: shell, hash routing, theme, and RTL foundation
//! (T-106).

pub mod pages;
pub mod router;
pub mod shell;
pub mod theme;

use leptos::prelude::*;

use crate::components::toast::ToastHost;
use crate::state::settings::SettingsStore;
use crate::state::update::UpdateStore;
use shell::AppShell;

/// Root application component mounted by `main.rs`.
#[component]
pub fn App() -> impl IntoView {
    let settings = SettingsStore::new();
    settings.load();
    provide_context(settings);

    // T-801: one non-blocking startup update check per app session. It only
    // fetches release metadata; updates are never downloaded or installed
    // without explicit user approval in the About page.
    let updates = UpdateStore::new();
    updates.start_startup_check();
    provide_context(updates);

    let current = router::use_hash_route();
    provide_context(current);

    theme::init(settings);

    view! {
        <AppShell/>
        <ToastHost/>
    }
}
