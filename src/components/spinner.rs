//! Shared spinner with an accessible status label.

use leptos::prelude::*;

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
    /// Accessible status text; defaults to "Loading".
    #[prop(optional, into)]
    label: String,
) -> impl IntoView {
    let label = if label.trim().is_empty() {
        "Loading".to_string()
    } else {
        label
    };
    let class = format!("spinner {}", size.css_class());
    view! {
        <span class=class role="status" aria-live="polite">
            <span class="spinner-circle" aria-hidden="true"></span>
            <span class="sr-only">{label}</span>
        </span>
    }
}
