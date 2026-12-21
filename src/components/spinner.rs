//! Shared spinner with an accessible status label.

use leptos::prelude::*;

use crate::i18n::{MessageKey, t};
use crate::state::settings::language_signal;

/// Spinner diameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpinnerSize {
    /// Small inline spinner.
    Small,
    /// Default spinner.
    #[default]
    Medium,
    /// Large block spinner.
    Large,
}

impl SpinnerSize {
    /// CSS class appended for this spinner size.
    pub const fn css_class(self) -> &'static str {
        match self {
            Self::Small => "spinner-sm",
            Self::Medium => "spinner-md",
            Self::Large => "spinner-lg",
        }
    }
}

/// Renders an animated spinner with a screen-reader status label.
#[component]
pub fn Spinner(
    #[prop(optional, into)] size: SpinnerSize,
    /// Accessible status text; defaults to the localized "Loading".
    #[prop(optional, into)]
    label: Signal<String>,
) -> impl IntoView {
    let language = language_signal();
    let class = format!("spinner {}", size.css_class());
    view! {
        <span class=class role="status" aria-live="polite">
            <span class="spinner-circle" aria-hidden="true"></span>
            <span class="sr-only">
                {move || {
                    let text = label.get();
                    if text.trim().is_empty() {
                        t(language.get(), MessageKey::CommonLoading).to_string()
                    } else {
                        text
                    }
                }}
            </span>
        </span>
    }
}
