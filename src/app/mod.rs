//! Root Leptos application: shell, hash routing, theme, and RTL foundation
//! (T-106).

pub mod pages;
pub mod router;
pub mod shell;
pub mod splash;
pub mod theme;

use leptos::prelude::*;

use crate::components::toast::ToastHost;
use crate::state::settings::SettingsStore;
use crate::state::update::UpdateStore;
use crate::state::youtube_auth::YouTubeAuthStore;
use shell::AppShell;

/// Root application component mounted by `main.rs`.
#[component]
pub fn App() -> impl IntoView {
    let settings = SettingsStore::new();
    settings.load();

    // Keep the branded startup splash visible until the initial settings load
    // settles so the first visible shell paint already uses the stored theme
    // and language, then fade it out.
    Effect::new(move |_| {
        if !settings.loading().get() {
            splash::dismiss_splash();
        }
    });
    provide_context(settings);

    // T-801: one non-blocking startup update check per app session. It only
    // fetches release metadata; updates are never downloaded or installed
    // without explicit user approval in the About page.
    let updates = UpdateStore::new();
    updates.start_startup_check();
    provide_context(updates);

    // T-806: load the non-secret YouTube account connection flag and subscribe
    // to auth status updates for the app lifetime. No credentials are handled.
    let youtube_auth = YouTubeAuthStore::new();
    youtube_auth.start();
    provide_context(youtube_auth);

    let current = router::use_hash_route();
    provide_context(current);

    theme::init(settings);

    view! {
        <AppShell/>
        <ToastHost/>
    }
}
