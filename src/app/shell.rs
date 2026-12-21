//! Application shell: top bar, responsive sidebar navigation, theme and
//! language controls, and the active route outlet.

use fetchly_shared::{Language, Theme};
use leptos::prelude::*;

use crate::app::pages::RoutePages;
use crate::app::router::{CurrentRoute, Route};
use crate::components::{BrandMark, ErrorBanner, Icon, IconName, Spinner, SpinnerSize};
use crate::i18n::{MessageKey, t};
use crate::state::settings::{SettingsStore, language_signal};

const THEME_OPTIONS: [(Theme, MessageKey, IconName); 3] = [
    (
        Theme::System,
        MessageKey::ShellThemeSystem,
        IconName::Monitor,
    ),
    (Theme::Light, MessageKey::ShellThemeLight, IconName::Sun),
    (Theme::Dark, MessageKey::ShellThemeDark, IconName::Moon),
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
    let language = language_signal();

    // Move focus of the viewport back to the top when the route changes.
    Effect::new(move |_| {
        let _ = current.get();
        scroll_to_top();
    });

    view! {
        <div class="app-shell">
            <header class="app-topbar">
                <a
                    class="brand"
                    href="#/"
                    aria-label=move || t(language.get(), MessageKey::ShellBrandHomeAria)
                >
                    <BrandMark/>
                    <span class="brand-name">"Fetchly"</span>
                </a>
                <div class="topbar-actions">
                    {move || {
                        store
                            .loading()
                            .get()
                            .then(|| {
                                view! {
                                    <Spinner
                                        size=SpinnerSize::Small
                                        label=Signal::derive(move || {
                                            t(language.get(), MessageKey::ShellLoadingSettings)
                                                .to_string()
                                        })
                                    />
                                }
                            })
                    }}
                    <div
                        class="segmented"
                        role="group"
                        aria-label=move || t(language.get(), MessageKey::ShellThemeGroupAria)
                    >
                        {THEME_OPTIONS
                            .into_iter()
                            .map(|(theme, label_key, icon)| {
                                let is_active = move || settings.get().theme == theme;
                                let label = move || t(language.get(), label_key);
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
                    <div
                        class="segmented"
                        role="group"
                        aria-label=move || t(language.get(), MessageKey::ShellLanguageGroupAria)
                    >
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
                            {move || t(language.get(), MessageKey::LanguageNameEnglish)}
                        </button>
                        <button
                            type="button"
                            class="segmented-btn segmented-btn-text"
                            class:segmented-btn-active=move || settings.get().language == Language::Ar
                            aria-pressed=move || (settings.get().language == Language::Ar).to_string()
                            lang="ar"
                            on:click=move |_| store.set_language(Language::Ar)
                        >
                            {move || t(language.get(), MessageKey::LanguageNameArabic)}
                        </button>
                    </div>
                </div>
            </header>

            <aside class="app-sidebar">
                <nav
                    class="app-nav"
                    aria-label=move || t(language.get(), MessageKey::ShellPrimaryNavAria)
                >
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
                                            <span class="nav-label">
                                                {move || item.title_in(language.get())}
                                            </span>
                                        </a>
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                </nav>
                <p class="sidebar-note">
                    {move || t(language.get(), MessageKey::ShellSidebarNote)}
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
                                        title=Signal::derive(move || {
                                            t(language.get(), MessageKey::ShellSettingsUnavailable)
                                                .to_string()
                                        })
                                        code=error.code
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
                                        title=Signal::derive(move || {
                                            t(language.get(), MessageKey::ShellPreferenceNotSaved)
                                                .to_string()
                                        })
                                        code=error.code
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
