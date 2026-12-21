//! Shared error banner for safe, user-facing error messages.

use leptos::prelude::*;

use super::button::{Button, ButtonSize, ButtonVariant};
use super::icon::{Icon, IconName};

/// Renders a dismissible error banner. `message` and `details` must already be
/// UI-safe (stable keys or translated text), never raw engine output.
#[component]
pub fn ErrorBanner(
    #[prop(into)] title: String,
    #[prop(into)] message: String,
    #[prop(optional, into)] details: Option<String>,
    #[prop(optional, into)] on_dismiss: Option<UnsyncCallback<()>>,
) -> impl IntoView {
    let details = details.filter(|details| !details.trim().is_empty());
    view! {
        <div class="error-banner" role="alert">
            <span class="error-banner-icon">
                <Icon name=IconName::Alert/>
            </span>
            <div class="error-banner-body">
                <p class="error-banner-title">{title}</p>
                <p class="error-banner-message">{message}</p>
                {details.map(|details| view! { <p class="error-banner-details">{details}</p> })}
            </div>
            {on_dismiss
                .map(|on_dismiss| {
                    view! {
                        <Button
                            variant=ButtonVariant::Ghost
                            size=ButtonSize::Small
                            aria_label="Dismiss message"
                            on_click=on_dismiss
                        >
                            <Icon name=IconName::Close/>
                        </Button>
                    }
                })}
        </div>
    }
}
