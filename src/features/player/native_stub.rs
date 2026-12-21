//! Native stub so `cargo test -p fetchly-ui` can compile the UI crate and run
//! the pure protocol tests on the host toolchain.

use leptos::prelude::*;

#[component]
pub fn PlayerPoc() -> impl IntoView {
    view! {
        <main class="poc-page">
            <h1>"Fetchly — Embedded YouTube Player PoC"</h1>
            <p>"The interactive player is only available in the WASM build."</p>
        </main>
    }
}
