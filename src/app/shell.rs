//! Application shell: top bar, responsive sidebar navigation, theme and
//! language controls, and the active route outlet.

use fetchly_shared::{Language, Theme};
use leptos::prelude::*;

use crate::app::pages::RoutePages;
use crate::app::router::{CurrentRoute, Route};
use crate::components::{BrandMark, ErrorBanner, Icon, IconName, Spinner, SpinnerSize};
use crate::state::settings::SettingsStore;

const THEME_OPTIONS: [(Theme, &str, IconName); 3] = [
    (Theme::System, "System", IconName::Monitor),
    (Theme::Light, "Light", IconName::Sun),
    (Theme::Dark, "Dark", IconName::Moon),
];

#[cfg(target_arch = "wasm32")]
fn scroll_to_top() {
    if let Some(window) = web_sys::window() {
        window.scroll_to_with_x_and_y(0.0, 0.0);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn scroll_to_top() {}

/// Root layout of the application.
#[component]
pub fn AppShell() -> impl IntoView {
    let store = use_context::<SettingsStore>().expect("SettingsStore context is provided by App");
    let route = use_context::<CurrentRoute>().expect("CurrentRoute context is provided by App");
    let settings = store.settings();
    let current = route.signal();

    // Move focus of the viewport back to the top when the route changes.
    Effect::new(move |_| {
        let _ = current.get();
        scroll_to_top();
    });

    view! {
        <div class="app-shell">
            <header class="app-topbar">
                <a class="brand" href="#/" aria-label="Fetchly home">
                    <BrandMark/>
                    <span class="brand-name">"Fetchly"</span>
                </a>
                <div class="topbar-actions">
                    {move || {
                        store
                            .loading()
                            .get()
                            .then(|| view! { <Spinner size=SpinnerSize::Small label="Loading settings"/> })
                    }}
                    <div class="segmented" role="group" aria-label="Theme">
                        {THEME_OPTIONS
                            .into_iter()
                            .map(|(theme, label, icon)| {
                                let is_active = move || settings.get().theme == theme;
                                view! {
                                    <button
                                        type="button"
                                        class="segmented-btn"
                                        class:segmented-btn-active=move || is_active()
                                        aria-pressed=move || is_active().to_string()
                                        aria-label=label
                                        title=label
                                        on:click=move |_| store.set_theme(theme)
                                    >
                                        <Icon name=icon/>
                                        <span class="segmented-label">{label}</span>
                                    </button>
                                }
                            })
                            .collect_view()}
                    </div>
                    <div class="segmented" role="group" aria-label="Language">
                        <span class="segmented-leading" aria-hidden="true">
                            <Icon name=IconName::Translate/>
                        </span>
                        <button
                            type="button"
                            class="segmented-btn segmented-btn-text"
                            class:segmented-btn-active=move || settings.get().language == Language::En
                            aria-pressed=move || (settings.get().language == Language::En).to_string()
                            lang="en"
                            on:click=move |_| store.set_language(Language::En)
                        >
                            "English"
                        </button>
                        <button
                            type="button"
                            class="segmented-btn segmented-btn-text"
                            class:segmented-btn-active=move || settings.get().language == Language::Ar
                            aria-pressed=move || (settings.get().language == Language::Ar).to_string()
                            lang="ar"
                            on:click=move |_| store.set_language(Language::Ar)
                        >
                            "العربية"
                        </button>
                    </div>
                </div>
            </header>

            <aside class="app-sidebar">
                <nav class="app-nav" aria-label="Primary navigation">
                    <ul class="nav-list">
                        {Route::ALL
                            .into_iter()
                            .map(|item| {
                                let is_active = move || current.get() == item;
                                view! {
                                    <li class="nav-item">
                                        <a
                                            class="nav-link"
                                            class:nav-link-active=move || is_active()
                                            href=item.hash()
                                            aria-current=move || if is_active() { "page" } else { "false" }
                                        >
                                            <Icon name=IconName::from_route(item)/>
                                            <span class="nav-label">{item.title()}</span>
                                        </a>
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                </nav>
                <p class="sidebar-note">
                    "Local-only YouTube player and downloader. No telemetry, no accounts."
                </p>
            </aside>

            <div class="app-main">
                <main class="app-content" id="main-content" tabindex="-1">
                    {move || {
                        store
                            .load_error()
                            .get()
                            .map(|error| {
                                view! {
                                    <ErrorBanner
                                        title="Saved settings unavailable"
                                        message="Default preferences are active for this session."
                                        details=error.message_key
                                        on_dismiss=move || store.clear_load_error()
                                    />
                                }
                            })
                    }}
                    {move || {
                        store
                            .save_error()
                            .get()
                            .map(|error| {
                                view! {
                                    <ErrorBanner
                                        title="Preference not saved"
                                        message="Your change is active for this session, but it couldn't be saved."
                                        details=error.message_key
                                        on_dismiss=move || store.clear_save_error()
                                    />
                                }
                            })
                    }}
                    <RoutePages route=current/>
                </main>
            </div>
        </div>
    }
}
