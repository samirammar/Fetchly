mod app;
mod components;
mod features;
mod i18n;
mod ipc;
mod state;

use app::App;
use leptos::prelude::*;

#[cfg(target_arch = "wasm32")]
fn mount_application() {
    use leptos::mount::mount_to;
    use wasm_bindgen::JsCast;

    let root = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("app-root"))
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok());
    match root {
        Some(root) => {
            mount_to(root, || view! { <App/> }).forget();
        }
        None => {
            mount_to_body(|| {
                view! {
                    <App/>
                }
            });
        }
    }
    app::splash::schedule_splash_failsafe();
}

fn main() {
    console_error_panic_hook::set_once();
    #[cfg(target_arch = "wasm32")]
    mount_application();
    #[cfg(not(target_arch = "wasm32"))]
    mount_to_body(|| {
        view! {
            <App/>
        }
    });
}
