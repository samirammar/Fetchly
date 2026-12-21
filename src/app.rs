//! Root Leptos application component.
//!
//! T-101 leaves a minimal placeholder screen after removing the starter
//! template. The application shell, routing, and pages arrive in T-106.

use leptos::prelude::*;

#[component]
pub fn App() -> impl IntoView {
    view! {
        <main class="app-placeholder">
            <h1>"Fetchly"</h1>
            <p>"Workspace skeleton ready — feature screens are implemented in later tasks."</p>
        </main>
    }
}
