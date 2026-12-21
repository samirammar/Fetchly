//! Root Leptos application: shell, hash routing, theme, and RTL foundation
//! (T-106).

pub mod pages;
pub mod router;
pub mod shell;
pub mod theme;

use leptos::prelude::*;

use crate::components::toast::ToastHost;
use crate::state::settings::SettingsStore;
use shell::AppShell;

/// Root application component mounted by `main.rs`.
#[component]
pub fn App() -> impl IntoView {
    let settings = SettingsStore::new();
    settings.load();
    provide_context(settings);

    let current = router::use_hash_route();
    provide_context(current);

    theme::init(settings);

    view! {
        <AppShell/>
        <ToastHost/>
    }
}
