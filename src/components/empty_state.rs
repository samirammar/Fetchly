//! Shared empty-state placeholder for pages without content yet.

use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// Renders an illustrative icon, title, optional description, and optional
/// action area (`children`).
#[component]
pub fn EmptyState(
    #[prop(into)] title: String,
    #[prop(optional, into)] description: Option<String>,
    #[prop(optional, into)] icon: IconName,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    view! {
        <div class="empty-state">
            <span class="empty-state-icon">
                <Icon name=icon/>
            </span>
            <h2 class="empty-state-title">{title}</h2>
            {description
                .filter(|description| !description.trim().is_empty())
                .map(|description| view! { <p class="empty-state-description">{description}</p> })}
            {children.map(|children| view! { <div class="empty-state-actions">{children()}</div> })}
        </div>
    }
}
