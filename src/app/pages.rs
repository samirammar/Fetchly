//! Route outlet: the functional Home (T-208), Watch (T-206), Playlist
//! (T-207), Downloads (T-306), Library (T-503), and Settings (T-601) pages
//! plus a placeholder for the remaining About route (T-106).

use leptos::prelude::*;

use crate::app::router::Route;
use crate::components::{EmptyState, IconName};
use crate::features::downloads::DownloadsPage;
use crate::features::home::HomePage;
use crate::features::library::LibraryPage;
use crate::features::playlist::PlaylistPage;
use crate::features::settings::SettingsPage;
use crate::features::watch::WatchPage;

/// Renders the active route: Home, Watch, Playlist, Downloads, Library, and
/// Settings are functional; About remains a placeholder until T-605.
#[component]
pub fn RoutePages(#[prop(into)] route: Signal<Route>) -> impl IntoView {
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
                            <p class="eyebrow">"Fetchly · Phase 1 foundation"</p>
                            <h1 class="page-title">{current.title()}</h1>
                            <p class="page-description">{current.description()}</p>
                        </header>
                        <section
                            class="card page-card"
                            aria-label=format!("{} content", current.title())
                        >
                            {placeholder_for(current)}
                        </section>
                    </div>
                }
                .into_any()
            }
        }}
    }
}

fn placeholder_for(route: Route) -> AnyView {
    view! {
        <EmptyState
            icon=IconName::from_route(route)
            title=format!("{} page placeholder", route.title())
            description=route.description()
        />
    }
    .into_any()
}
