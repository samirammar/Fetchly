//! Route outlet: the functional Home (T-208), Watch (T-206), Playlist
//! (T-207), Downloads (T-306), Library (T-503), and Settings (T-601) pages
//! plus a placeholder for the remaining About route (T-106).

use fetchly_shared::Language;
use leptos::prelude::*;

use crate::app::router::Route;
use crate::components::{EmptyState, IconName};
use crate::features::downloads::DownloadsPage;
use crate::features::home::HomePage;
use crate::features::library::LibraryPage;
use crate::features::playlist::PlaylistPage;
use crate::features::settings::SettingsPage;
use crate::features::watch::WatchPage;
use crate::i18n::{MessageKey, about_content_aria, about_page_placeholder, t};
use crate::state::settings::language_signal;

/// Renders the active route: Home, Watch, Playlist, Downloads, Library, and
/// Settings are functional; About remains a placeholder until T-605.
#[component]
pub fn RoutePages(#[prop(into)] route: Signal<Route>) -> impl IntoView {
    let language = language_signal();
    view! {
        {move || {
            let current = route.get();
            if current == Route::Home {
                view! { <HomePage/> }.into_any()
            } else if current == Route::Watch {
                view! { <WatchPage/> }.into_any()
            } else if current == Route::Playlist {
                view! { <PlaylistPage/> }.into_any()
            } else if current == Route::Downloads {
                view! { <DownloadsPage/> }.into_any()
            } else if current == Route::Library {
                view! { <LibraryPage/> }.into_any()
            } else if current == Route::Settings {
                view! { <SettingsPage/> }.into_any()
            } else {
                view! {
                    <div class="page">
                        <header class="page-header">
                            <p class="eyebrow">
                                {move || t(language.get(), MessageKey::AboutEyebrow)}
                            </p>
                            <h1 class="page-title">
                                {move || current.title_in(language.get())}
                            </h1>
                            <p class="page-description">
                                {move || current.description_in(language.get())}
                            </p>
                        </header>
                        <section
                            class="card page-card"
                            aria-label=move || {
                                about_content_aria(
                                    language.get(),
                                    current.title_in(language.get()),
                                )
                            }
                        >
                            {move || placeholder_for(current, language.get())}
                        </section>
                    </div>
                }
                .into_any()
            }
        }}
    }
}

fn placeholder_for(route: Route, language: Language) -> AnyView {
    let title = route.title_in(language);
    view! {
        <EmptyState
            icon=IconName::from_route(route)
            title=about_page_placeholder(language, title)
            description=route.description_in(language)
        />
    }
    .into_any()
}
