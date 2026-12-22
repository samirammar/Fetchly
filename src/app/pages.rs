//! Route outlet: the functional Home (T-208), Watch (T-206), Playlist
//! (T-207), Downloads (T-306), Library (T-503), Settings (T-601), and About
//! & Diagnostics (T-605) pages.

use leptos::prelude::*;

use crate::app::router::Route;
use crate::features::about::AboutPage;
use crate::features::downloads::DownloadsPage;
use crate::features::home::HomePage;
use crate::features::library::LibraryPage;
use crate::features::playlist::PlaylistPage;
use crate::features::settings::SettingsPage;
use crate::features::watch::WatchPage;

/// Renders the active route: all seven routes are functional pages.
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
                view! { <AboutPage/> }.into_any()
            }
        }}
    }
}
