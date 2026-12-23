//! Local inline SVG icon set (no CDN or icon fonts, per the UI rules).

use leptos::prelude::*;

use crate::app::router::Route;

/// Icon identifiers used across the shell and shared components.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IconName {
    /// Home route.
    Home,
    /// Watch route.
    Watch,
    /// Playlist route.
    Playlist,
    /// Downloads route.
    Downloads,
    /// Library route.
    Library,
    /// Settings route.
    Settings,
    /// About route.
    About,
    /// System theme option.
    Monitor,
    /// Light theme option.
    Sun,
    /// Dark theme option.
    Moon,
    /// Language option.
    Translate,
    /// Account avatar in the sidebar account card.
    User,
    /// Error/warning banner.
    Alert,
    /// Dialog close control.
    Close,
    /// Empty-state illustration.
    #[default]
    Film,
}

impl IconName {
    /// Maps a shell route to its navigation icon.
    pub const fn from_route(route: Route) -> Self {
        match route {
            Route::Home => Self::Home,
            Route::Watch => Self::Watch,
            Route::Playlist => Self::Playlist,
            Route::Downloads => Self::Downloads,
            Route::Library => Self::Library,
            Route::Settings => Self::Settings,
            Route::About => Self::About,
        }
    }
}

/// Renders one icon as an inline SVG that inherits `currentColor`.
#[component]
pub fn Icon(name: IconName, #[prop(optional, into)] class: String) -> impl IntoView {
    let class = if class.trim().is_empty() {
        "icon".to_string()
    } else {
        format!("icon {}", class.trim())
    };
    view! {
        <svg
            class=class
            viewBox="0 0 24 24"
            width="20"
            height="20"
            fill="none"
            stroke="currentColor"
            stroke-width="1.8"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
            focusable="false"
        >
            {icon_paths(name)}
        </svg>
    }
}

fn icon_paths(name: IconName) -> AnyView {
    match name {
        IconName::Home => view! {
            <path d="M3 10.5 12 3l9 7.5"/>
            <path d="M5 9.5V21h14V9.5"/>
            <path d="M9.5 21v-6h5v6"/>
        }
        .into_any(),
        IconName::Watch => view! {
            <circle cx="12" cy="12" r="9"/>
            <path d="M10 8.2 16 12l-6 3.8z"/>
        }
        .into_any(),
        IconName::Playlist => view! {
            <path d="M4 6h11"/>
            <path d="M4 12h11"/>
            <path d="M4 18h7"/>
            <path d="M17 13.5v7l5.5-3.5z"/>
        }
        .into_any(),
        IconName::Downloads => view! {
            <path d="M12 3v12"/>
            <path d="m7 10 5 5 5-5"/>
            <path d="M4 20h16"/>
        }
        .into_any(),
        IconName::Library => view! {
            <path d="M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>
            <path d="m10 11 4.5 2.5L10 16z"/>
        }
        .into_any(),
        IconName::Settings => view! {
            <path d="M4 6h8"/>
            <path d="M17 6h3"/>
            <circle cx="14.5" cy="6" r="2"/>
            <path d="M4 12h3"/>
            <path d="M12 12h8"/>
            <circle cx="9.5" cy="12" r="2"/>
            <path d="M4 18h8"/>
            <path d="M17 18h3"/>
            <circle cx="14.5" cy="18" r="2"/>
        }
        .into_any(),
        IconName::About => view! {
            <circle cx="12" cy="12" r="9"/>
            <path d="M12 11v5"/>
            <path d="M12 7.5h.01"/>
        }
        .into_any(),
        IconName::Monitor => view! {
            <rect x="3" y="4" width="18" height="12" rx="2"/>
            <path d="M8 20h8"/>
            <path d="M12 16v4"/>
        }
        .into_any(),
        IconName::Sun => view! {
            <circle cx="12" cy="12" r="4"/>
            <path d="M12 2v2"/>
            <path d="M12 20v2"/>
            <path d="m4.9 4.9 1.4 1.4"/>
            <path d="m17.7 17.7 1.4 1.4"/>
            <path d="M2 12h2"/>
            <path d="M20 12h2"/>
            <path d="m4.9 19.1 1.4-1.4"/>
            <path d="m17.7 6.3 1.4-1.4"/>
        }
        .into_any(),
        IconName::Moon => view! {
            <path d="M20 14.5A8.5 8.5 0 1 1 9.5 4a7 7 0 0 0 10.5 10.5z"/>
        }
        .into_any(),
        IconName::Translate => view! {
            <path d="M4 5h9"/>
            <path d="M8.5 3v2"/>
            <path d="M5.5 5c.4 3.7 3.2 6.7 7 8"/>
            <path d="M11.5 5c-.5 3.7-3.2 6.7-7 8"/>
            <path d="m14 20 4-9 4 9"/>
            <path d="M15.6 17h4.8"/>
        }
        .into_any(),
        IconName::User => view! {
            <circle cx="12" cy="8" r="4"/>
            <path d="M4 21c0-4 3.5-6.5 8-6.5s8 2.5 8 6.5"/>
        }
        .into_any(),
        IconName::Alert => view! {
            <path d="M12 3 2.5 20h19z"/>
            <path d="M12 9v5"/>
            <path d="M12 17h.01"/>
        }
        .into_any(),
        IconName::Close => view! {
            <path d="m6 6 12 12"/>
            <path d="M18 6 6 18"/>
        }
        .into_any(),
        IconName::Film => view! {
            <rect x="3" y="4" width="18" height="16" rx="2"/>
            <path d="M7 4v16"/>
            <path d="M17 4v16"/>
            <path d="M3 9h4"/>
            <path d="M3 15h4"/>
            <path d="M17 9h4"/>
            <path d="M17 15h4"/>
            <path d="m10.5 9 4 3-4 3z"/>
        }
        .into_any(),
    }
}

/// Visual scale of the Fetchly brand mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BrandMarkVariant {
    /// Compact mark shown in the shell top bar.
    #[default]
    Shell,
    /// Larger presentation mark used on the About page.
    Large,
}

macro_rules! brand_mark_svg {
    ($class:literal, $tile_fill:literal, $tile_id:literal, $glyph_fill:literal, $glyph_id:literal) => {
        // Leptos's static-SVG optimization wraps static child elements in
        // `<g>`, which breaks `<linearGradient>` `<stop>` children. Render the
        // stops through view blocks so they are mounted directly.
        view! {
            <svg
                class=$class
                viewBox="0 0 64 64"
                width="32"
                height="32"
                aria-hidden="true"
                focusable="false"
            >
                <defs>
                    <linearGradient
                        id=$tile_id
                        x1="60"
                        y1="60"
                        x2="4"
                        y2="4"
                        gradientUnits="userSpaceOnUse"
                    >
                        {view! {
                            <stop offset="0" stop-color="#08113a"/>
                            <stop offset="0.42" stop-color="#1d4ed8"/>
                            <stop offset="0.74" stop-color="#4f46e5"/>
                            <stop offset="1" stop-color="#8b5cf6"/>
                        }}
                    </linearGradient>
                    <linearGradient
                        id=$glyph_id
                        x1="32"
                        y1="17"
                        x2="32"
                        y2="48"
                        gradientUnits="userSpaceOnUse"
                    >
                        {view! {
                            <stop offset="0" stop-color="#ffffff"/>
                            <stop offset="1" stop-color="#e6eeff"/>
                        }}
                    </linearGradient>
                </defs>
                <rect
                    x="4"
                    y="4"
                    width="56"
                    height="56"
                    rx="14"
                    fill=$tile_fill
                />
                <rect
                    x="4.15"
                    y="4.15"
                    width="55.7"
                    height="55.7"
                    rx="13.85"
                    fill="none"
                    stroke="#ffffff"
                    stroke-opacity="0.24"
                    stroke-width="0.25"
                />
                <g fill=$glyph_fill>
                    <rect x="20.625" y="16.875" width="8.25" height="31.25" rx="4.125"/>
                    <rect
                        x="20.625"
                        y="16.875"
                        width="24.375"
                        height="9.125"
                        rx="4.5625"
                    />
                    <path d="M 22.000 32.625 C 22.000 31.175 23.113 30.378 24.486 30.844 L 42.889 37.093 C 44.262 37.560 44.262 38.315 42.889 38.782 L 24.486 45.031 C 23.113 45.497 22.000 44.700 22.000 43.250 L 22.000 32.625 Z"/>
                </g>
            </svg>
        }
    };
}

/// Fetchly brand mark: a rounded app tile with the F-play monogram.
///
/// The geometry mirrors the PhotoCraft master logo (`docs/brand/`): the
/// letter F fuses with a right-pointing play wedge so the mark reads as
/// "fetch" + "play" at both large and icon sizes.
#[component]
pub fn BrandMark(#[prop(optional)] variant: BrandMarkVariant) -> impl IntoView {
    match variant {
        BrandMarkVariant::Shell => brand_mark_svg!(
            "brand-svg",
            "url(#fetchly-brand-gradient)",
            "fetchly-brand-gradient",
            "url(#fetchly-brand-glyph)",
            "fetchly-brand-glyph"
        ),
        BrandMarkVariant::Large => brand_mark_svg!(
            "brand-svg brand-svg-large",
            "url(#fetchly-brand-gradient-large)",
            "fetchly-brand-gradient-large",
            "url(#fetchly-brand-glyph-large)",
            "fetchly-brand-glyph-large"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_route_maps_to_a_nav_icon() {
        for route in Route::ALL {
            let icon = IconName::from_route(route);
            // The compiler guarantees a total mapping; this also ensures no
            // route accidentally shares the default film placeholder.
            assert_ne!(icon, IconName::Film, "route: {route:?}");
        }
    }
}
