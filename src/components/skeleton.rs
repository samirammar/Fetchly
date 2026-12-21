//! Shared skeleton placeholder for loading content.

use leptos::prelude::*;

/// Skeleton shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SkeletonVariant {
    /// A single line of text.
    #[default]
    Text,
    /// A rounded rectangle (cards, thumbnails).
    Rect,
    /// A circle (avatars, icons).
    Circle,
}

impl SkeletonVariant {
    /// CSS class appended for this skeleton shape.
    pub const fn css_class(self) -> &'static str {
        match self {
            Self::Text => "skeleton-text",
            Self::Rect => "skeleton-rect",
            Self::Circle => "skeleton-circle",
        }
    }
}

/// Renders a decorative loading placeholder hidden from assistive tech.
#[component]
pub fn Skeleton(
    #[prop(optional, into)] variant: SkeletonVariant,
    /// Optional extra CSS class (for example width/height utilities).
    #[prop(optional, into)]
    class: Option<String>,
) -> impl IntoView {
    let class = match class.map(|class| class.trim().to_string()) {
        Some(extra) if !extra.is_empty() => format!("skeleton {} {extra}", variant.css_class()),
        _ => format!("skeleton {}", variant.css_class()),
    };
    view! { <span class=class aria-hidden="true"></span> }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skeleton_variants_have_stable_classes() {
        assert_eq!(SkeletonVariant::Text.css_class(), "skeleton-text");
        assert_eq!(SkeletonVariant::Rect.css_class(), "skeleton-rect");
        assert_eq!(SkeletonVariant::Circle.css_class(), "skeleton-circle");
    }
}
