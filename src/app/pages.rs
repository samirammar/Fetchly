//! Route outlet: the functional Home (T-208), Watch (T-206), Playlist
//! (T-207), Downloads (T-306), and Library (T-503) pages plus placeholders
//! for the remaining shell routes (T-106).
//!
//! Functional page content for the other routes is delivered in Phases 2–6;
//! each placeholder route renders a descriptive placeholder so navigation,
//! theming, and RTL layout can be verified end to end.

use leptos::prelude::*;

use crate::app::router::Route;
use crate::components::{EmptyState, IconName, Skeleton, SkeletonVariant};
use crate::features::downloads::DownloadsPage;
use crate::features::home::HomePage;
use crate::features::library::LibraryPage;
use crate::features::playlist::PlaylistPage;
use crate::features::watch::WatchPage;

/// Renders the active route: Home, Watch, Playlist, Downloads, and Library are
/// functional, the rest are placeholders.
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
    match route {
        Route::Settings => view! {
            <EmptyState
                icon=IconName::Settings
                title="Settings shell ready"
                description="Theme (light/dark/system) and language (English/Arabic) switch instantly from the top bar and persist through the settings service. The full settings page arrives in T-601."
            >
                <div class="skeleton-stack" aria-hidden="true">
                    <Skeleton variant=SkeletonVariant::Text class="skeleton-line-lg"/>
                    <Skeleton variant=SkeletonVariant::Text class="skeleton-line-md"/>
                    <Skeleton variant=SkeletonVariant::Rect class="skeleton-block"/>
                </div>
            </EmptyState>
        }
        .into_any(),
        other => view! {
            <EmptyState
                icon=IconName::from_route(other)
                title=format!("{} page placeholder", other.title())
                description=other.description()
            />
        }
        .into_any(),
    }
}
