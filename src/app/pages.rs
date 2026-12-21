//! Placeholder page content for the seven shell routes (T-106).
//!
//! Functional page content is delivered in Phases 2–6; each route currently
//! renders a descriptive placeholder so navigation, theming, and RTL layout
//! can be verified end to end.

use leptos::prelude::*;

use crate::app::router::{Route, navigate};
use crate::components::{Button, ButtonVariant, EmptyState, IconName, Skeleton, SkeletonVariant};

/// Renders the placeholder for the active route.
#[component]
pub fn RoutePages(#[prop(into)] route: Signal<Route>) -> impl IntoView {
    view! {
        <div class="page">
            <header class="page-header">
                <p class="eyebrow">"Fetchly · Phase 1 foundation"</p>
                <h1 class="page-title">{move || route.get().title()}</h1>
                <p class="page-description">{move || route.get().description()}</p>
            </header>
            {move || {
                let current = route.get();
                view! {
                    <section class="card page-card" aria-label=format!("{} content", current.title())>
                        {placeholder_for(current)}
                    </section>
                }
            }}
        </div>
    }
}

fn placeholder_for(route: Route) -> AnyView {
    match route {
        Route::Home => view! {
            <EmptyState
                icon=IconName::Home
                title="The shell is ready for search and playback"
                description="Use the navigation to move between the seven core routes without reloading. Home search and results arrive in T-208."
            >
                <Button
                    variant=ButtonVariant::Primary
                    on_click=move || navigate(Route::Watch)
                >
                    "Open Watch"
                </Button>
                <Button on_click=move || navigate(Route::Settings)>"Open Settings"</Button>
            </EmptyState>
        }
        .into_any(),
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
