//! Application shell: top bar, responsive sidebar navigation, theme and
//! language controls, and the active route outlet.

use fetchly_shared::{Language, Theme, YouTubeAuthStatus, is_valid_auth_account_name};
use leptos::prelude::*;

use crate::app::pages::RoutePages;
use crate::app::router::{CurrentRoute, Route};
use crate::components::{
    BrandMark, Button, ButtonSize, ButtonVariant, ErrorBanner, Icon, IconName, Spinner, SpinnerSize,
};
use crate::features::library::filter::download_date_label_in;
use crate::i18n::{MessageKey, error_summary, sidebar_account_connected_since, t};
use crate::state::settings::{SettingsStore, language_signal};
use crate::state::youtube_auth::use_youtube_auth_store;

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
    // The main pane is the single scroll container of the fixed app shell.
    // Scroll only that pane (never the document) so the sidebar and top bar
    // stay put and route changes start at the top without disturbing header
    // or list scroll state during reactive updates.
    if let Some(main) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("app-main"))
    {
        main.set_scroll_top(0);
    } else if let Some(window) = web_sys::window() {
        window.scroll_to_with_x_and_y(0.0, 0.0);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn scroll_to_top() {}

/// Localized "signed in since …" label for the sidebar account card.
///
/// Returns `None` when the non-secret timestamp is missing or invalid.
pub fn sidebar_account_connected_since_label(
    language: Language,
    connected_at: Option<&str>,
) -> Option<String> {
    let raw = connected_at?;
    let date = download_date_label_in(language, raw)?;
    Some(sidebar_account_connected_since(language, &date))
}

/// Title shown in the connected sidebar account card: the sanitized YouTube
/// display name when present, otherwise the localized generic account label.
pub fn sidebar_account_title(language: Language, status: &YouTubeAuthStatus) -> String {
    if status.connected
        && let Some(name) = status.account_name.as_deref()
        && is_valid_auth_account_name(name)
    {
        return name.to_owned();
    }
    t(language, MessageKey::SettingsYouTubeAccountTitle).to_owned()
}

/// Responsive sidebar account card: shows the signed-in display name or
/// connection status, non-secret connection time, and sign-in/sign-out actions
/// instead of the old static sidebar note. No credentials or email addresses
/// are handled here.
#[component]
fn SidebarAccount() -> impl IntoView {
    let auth = use_youtube_auth_store();
    let language = language_signal();

    view! {
        {move || {
            let current_language = language.get();
            let title = t(current_language, MessageKey::SettingsYouTubeAccountTitle);
            if auth.loading().get() {
                return view! {
                    <section
                        class="sidebar-account"
                        data-youtube-auth="true"
                        data-account-state="loading"
                        aria-label=title
                    >
                        <div class="sidebar-account-loading" role="status" aria-live="polite">
                            <Spinner size=SpinnerSize::Small/>
                            <span>
                                {t(current_language, MessageKey::SettingsYouTubeAccountLoading)}
                            </span>
                        </div>
                    </section>
                }
                    .into_any();
            }

            let status = auth.status().get();
            let connected = status.connected;
            let pending = auth.pending().get();
            let notice = auth.notice().get();
            let error = auth.error().get();
            let connected_since = connected
                .then(|| {
                    sidebar_account_connected_since_label(
                        current_language,
                        status.connected_at.as_deref(),
                    )
                })
                .flatten();
            let status_key = if connected {
                MessageKey::SettingsYouTubeAccountConnected
            } else {
                MessageKey::SettingsYouTubeAccountDisconnected
            };

            if connected {
                let display_title = sidebar_account_title(current_language, &status);
                let disconnect = UnsyncCallback::<()>::new(move |()| {
                    auth.disconnect();
                });
                view! {
                    <section
                        class="sidebar-account"
                        data-youtube-auth="true"
                        data-account-state="connected"
                        data-connected="true"
                        aria-label=title
                    >
                        <div class="sidebar-account-head">
                            <span class="sidebar-account-avatar" aria-hidden="true">
                                <Icon name=IconName::User/>
                            </span>
                            <div class="sidebar-account-identity">
                                <p class="sidebar-account-title">{display_title}</p>
                                <p class="sidebar-account-status">
                                    {t(current_language, status_key)}
                                </p>
                            </div>
                        </div>
                        {connected_since
                            .map(|label| {
                                view! { <p class="sidebar-account-meta">{label}</p> }
                            })}
                        <p class="sidebar-account-note">
                            {t(current_language, MessageKey::ShellSidebarAccountConnectedNote)}
                        </p>
                        {error
                            .map(|error| {
                                let message = error_summary(error.code, current_language);
                                let dismiss = UnsyncCallback::<()>::new(move |()| {
                                    auth.dismiss_error();
                                });
                                view! {
                                    <div
                                        class="sidebar-account-error"
                                        role="alert"
                                        data-error-code=error.code.message_key()
                                    >
                                        <p class="sidebar-account-error-title">
                                            {t(
                                                current_language,
                                                MessageKey::SettingsYouTubeAccountActionErrorTitle,
                                            )}
                                        </p>
                                        <p class="sidebar-account-error-text">{message}</p>
                                        <Button
                                            variant=ButtonVariant::Ghost
                                            size=ButtonSize::Small
                                            on_click=dismiss
                                        >
                                            {t(current_language, MessageKey::CommonDismiss)}
                                        </Button>
                                    </div>
                                }
                            })}
                        <div class="sidebar-account-actions">
                            <Button
                                variant=ButtonVariant::Secondary
                                size=ButtonSize::Small
                                class="sidebar-account-signout"
                                disabled=pending
                                loading=pending
                                on_click=disconnect
                            >
                                {t(current_language, MessageKey::ShellSidebarAccountSignOut)}
                            </Button>
                        </div>
                    </section>
                }
                    .into_any()
            } else {
                let connect = UnsyncCallback::<()>::new(move |()| {
                    auth.connect();
                });
                let sign_in_notice = notice.filter(|key| {
                    matches!(
                        key,
                        MessageKey::SettingsYouTubeAccountOpened
                            | MessageKey::SettingsYouTubeAccountNotCompleted
                    )
                });
                view! {
                    <section
                        class="sidebar-account"
                        data-youtube-auth="true"
                        data-account-state="disconnected"
                        data-connected="false"
                        aria-label=title
                    >
                        <div class="sidebar-account-head">
                            <span class="sidebar-account-avatar" aria-hidden="true">
                                <Icon name=IconName::User/>
                            </span>
                            <div class="sidebar-account-identity">
                                <p class="sidebar-account-title">{title}</p>
                                <p class="sidebar-account-status">
                                    {t(current_language, status_key)}
                                </p>
                            </div>
                        </div>
                        <p class="sidebar-account-note">
                            {t(current_language, MessageKey::ShellSidebarAccountSignedOutNote)}
                        </p>
                        {sign_in_notice
                            .map(|key| {
                                view! {
                                    <p class="sidebar-account-notice" role="status" aria-live="polite">
                                        {t(current_language, key)}
                                    </p>
                                }
                            })}
                        {error
                            .map(|error| {
                                let message = error_summary(error.code, current_language);
                                let dismiss = UnsyncCallback::<()>::new(move |()| {
                                    auth.dismiss_error();
                                });
                                view! {
                                    <div
                                        class="sidebar-account-error"
                                        role="alert"
                                        data-error-code=error.code.message_key()
                                    >
                                        <p class="sidebar-account-error-title">
                                            {t(
                                                current_language,
                                                MessageKey::SettingsYouTubeAccountActionErrorTitle,
                                            )}
                                        </p>
                                        <p class="sidebar-account-error-text">{message}</p>
                                        <Button
                                            variant=ButtonVariant::Ghost
                                            size=ButtonSize::Small
                                            on_click=dismiss
                                        >
                                            {t(current_language, MessageKey::CommonDismiss)}
                                        </Button>
                                    </div>
                                }
                            })}
                        <div class="sidebar-account-actions">
                            <Button
                                variant=ButtonVariant::Primary
                                size=ButtonSize::Small
                                class="sidebar-account-signin"
                                disabled=pending
                                loading=pending
                                on_click=connect
                            >
                                {t(current_language, MessageKey::SettingsYouTubeAccountSignIn)}
                            </Button>
                        </div>
                    </section>
                }
                    .into_any()
            }
        }}
    }
}

/// Root layout of the application.
#[component]
pub fn AppShell() -> impl IntoView {
    let store = use_context::<SettingsStore>().expect("SettingsStore context is provided by App");
    let route = use_context::<CurrentRoute>().expect("CurrentRoute context is provided by App");
    let settings = store.settings();
    let current = route.signal();
    let language = language_signal();

    // Return the main scroll pane to the top only when the top-level route
    // actually changes. Route-parameter updates (for example switching videos
    // or playlist entries) and live data refreshes keep their scroll position.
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
                <SidebarAccount/>
            </aside>

            <div class="app-main" id="app-main">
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_account_since_label_localizes_and_validates_timestamp() {
        assert_eq!(
            sidebar_account_connected_since_label(Language::En, Some("2026-12-22T14:00:00.000Z"))
                .as_deref(),
            Some("Signed in since Dec 22, 2026 · 14:00 UTC")
        );
        assert_eq!(
            sidebar_account_connected_since_label(Language::Ar, Some("2026-12-22T14:00:00.000Z"))
                .as_deref(),
            Some("مسجّل الدخول منذ 22 ديسمبر 2026 · 14:00 UTC")
        );
        assert_eq!(
            sidebar_account_connected_since_label(Language::En, None),
            None
        );
        assert_eq!(
            sidebar_account_connected_since_label(Language::Ar, Some("not-a-date")),
            None
        );
    }

    #[test]
    fn sidebar_account_title_prefers_valid_display_name_and_falls_back() {
        let connected_with_name = YouTubeAuthStatus {
            connected: true,
            connected_at: Some("2026-12-22T14:00:00.000Z".into()),
            account_name: Some("Sami Creator".into()),
        };
        assert_eq!(
            sidebar_account_title(Language::En, &connected_with_name),
            "Sami Creator"
        );
        assert_eq!(
            sidebar_account_title(Language::Ar, &connected_with_name),
            "Sami Creator"
        );

        let connected_without_name = YouTubeAuthStatus {
            account_name: None,
            ..connected_with_name.clone()
        };
        assert_eq!(
            sidebar_account_title(Language::En, &connected_without_name),
            "YouTube account"
        );
        let connected_with_invalid_name = YouTubeAuthStatus {
            account_name: Some("bad\u{202E}name".into()),
            ..connected_with_name
        };
        assert_eq!(
            sidebar_account_title(Language::Ar, &connected_with_invalid_name),
            "حساب YouTube"
        );
        assert_eq!(
            sidebar_account_title(Language::En, &YouTubeAuthStatus::default()),
            "YouTube account"
        );
    }
}
