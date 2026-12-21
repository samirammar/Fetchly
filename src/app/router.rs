//! Hash-based routing for the Tauri WebView (T-106).
//!
//! Tauri serves the packaged UI from a custom protocol without a server-side
//! fallback for deep links. Hash routing (`#/watch`) keeps every route inside
//! the current document, so navigation never reloads the app and works the
//! same under `trunk serve` and in packaged builds. `leptos_router`'s default
//! history provider reads `location.pathname`, so the shell uses this small
//! dedicated hash router instead (recorded as D-019 in `docs/PROGRESS.md`).

use leptos::prelude::*;

/// Top-level routes in the application shell, in navigation order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Route {
    /// Home / search entry point.
    Home,
    /// Watch page with the official embedded player.
    Watch,
    /// Playlist inspection and navigation.
    Playlist,
    /// Download queue and job actions.
    Downloads,
    /// Local library of completed downloads.
    Library,
    /// Application settings.
    Settings,
    /// About and diagnostics.
    About,
}

impl Route {
    /// Every route in sidebar navigation order.
    pub const ALL: [Route; 7] = [
        Route::Home,
        Route::Watch,
        Route::Playlist,
        Route::Downloads,
        Route::Library,
        Route::Settings,
        Route::About,
    ];

    /// Path portion used after the `#` in the URL.
    pub const fn path(self) -> &'static str {
        match self {
            Self::Home => "/",
            Self::Watch => "/watch",
            Self::Playlist => "/playlist",
            Self::Downloads => "/downloads",
            Self::Library => "/library",
            Self::Settings => "/settings",
            Self::About => "/about",
        }
    }

    /// Canonical hash link (for example `#/watch`).
    pub fn hash(self) -> String {
        format!("#{}", self.path())
    }

    /// Placeholder English navigation title (localized in T-602).
    pub const fn title(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Watch => "Watch",
            Self::Playlist => "Playlist",
            Self::Downloads => "Downloads",
            Self::Library => "Library",
            Self::Settings => "Settings",
            Self::About => "About",
        }
    }

    /// Placeholder English page description (localized in T-602).
    pub const fn description(self) -> &'static str {
        match self {
            Self::Home => {
                "Search YouTube or open a pasted link. Home search and results arrive in T-208."
            }
            Self::Watch => {
                "The official embedded YouTube player and video details arrive in T-205 and T-206."
            }
            Self::Playlist => {
                "Playlist inspection, entry selection, and download planning arrive in T-207 and T-403."
            }
            Self::Downloads => {
                "Queue, progress, and job actions (pause, resume, cancel, retry) arrive in T-306."
            }
            Self::Library => {
                "Indexed downloads, local playback, and safe file actions arrive in T-503 and T-504."
            }
            Self::Settings => {
                "Download, engine, language, and theme preferences arrive in T-601. Theme and language switches are available in the top bar now."
            }
            Self::About => "Version, engine status, and diagnostics arrive in T-605.",
        }
    }

    /// Parses a location hash (with or without a leading `#`) into a route.
    ///
    /// Query strings are ignored for route matching so future deep links such
    /// as `#/watch?v=VIDEO_ID` resolve to [`Route::Watch`]. Empty or root
    /// hashes resolve to [`Route::Home`]. Returns `None` for unknown paths.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn parse(hash: &str) -> Option<Self> {
        let trimmed = hash.trim();
        let without_hash = trimmed.strip_prefix('#').unwrap_or(trimmed);
        let path = without_hash.split('?').next().unwrap_or_default();
        let path = path.trim_end_matches('/');
        let path = path.strip_prefix('/').unwrap_or(path).to_ascii_lowercase();
        match path.as_str() {
            "" => Some(Self::Home),
            "watch" => Some(Self::Watch),
            "playlist" => Some(Self::Playlist),
            "downloads" => Some(Self::Downloads),
            "library" => Some(Self::Library),
            "settings" => Some(Self::Settings),
            "about" => Some(Self::About),
            _ => None,
        }
    }

    /// Parses a hash and falls back to [`Route::Home`] for unknown paths.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn resolve(hash: &str) -> Self {
        Self::parse(hash).unwrap_or(Self::Home)
    }
}

/// Reactive current route provided to the shell and pages.
#[derive(Clone, Copy, Debug)]
pub struct CurrentRoute(ReadSignal<Route>);

impl CurrentRoute {
    /// Reads the current route (reactive).
    #[allow(dead_code)]
    pub fn get(self) -> Route {
        self.0.get()
    }

    /// Underlying read-only route signal.
    pub fn signal(self) -> ReadSignal<Route> {
        self.0
    }
}

#[cfg(target_arch = "wasm32")]
fn current_location_hash() -> String {
    web_sys::window()
        .and_then(|window| window.location().hash().ok())
        .unwrap_or_default()
}

/// Reads and normalizes the initial location hash without adding a history
/// entry. Empty or unknown hashes are replaced with the canonical home hash.
pub fn initial_route() -> Route {
    #[cfg(target_arch = "wasm32")]
    {
        let raw = current_location_hash();
        let route = Route::resolve(&raw);
        let canonical = route.hash();
        if raw != canonical
            && let Some(window) = web_sys::window()
        {
            match window.history() {
                Ok(history) => {
                    let _ = history.replace_state_with_url(
                        &wasm_bindgen::JsValue::NULL,
                        "",
                        Some(&canonical),
                    );
                }
                Err(_) => {
                    let _ = window.location().set_hash(&canonical);
                }
            }
        }
        route
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Route::Home
    }
}

/// Programmatic navigation: changes only the hash so the WebView never
/// reloads the document.
#[allow(dead_code)]
pub fn navigate(route: Route) {
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = web_sys::window() {
        let _ = window.location().set_hash(&route.hash());
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = route;
}

/// Creates the reactive current route, wires the `hashchange` listener, and
/// cleans the listener up when the owning component is disposed.
pub fn use_hash_route() -> CurrentRoute {
    let (route, set_route) = signal(initial_route());

    #[cfg(target_arch = "wasm32")]
    {
        let handle = window_event_listener_untyped("hashchange", move |_| {
            set_route.set(Route::resolve(&current_location_hash()));
        });
        on_cleanup(move || handle.remove());
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = set_route;

    CurrentRoute(route)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_route_round_trips_through_its_canonical_hash() {
        for route in Route::ALL {
            let hash = route.hash();
            assert!(hash.starts_with("#/"), "hash should start with #/: {hash}");
            assert_eq!(Route::parse(&hash), Some(route), "hash: {hash}");
        }
    }

    #[test]
    fn hashes_and_titles_are_unique_and_complete() {
        let hashes: HashSet<String> = Route::ALL.iter().map(|route| route.hash()).collect();
        let titles: HashSet<&str> = Route::ALL.iter().map(|route| route.title()).collect();
        assert_eq!(hashes.len(), Route::ALL.len());
        assert_eq!(titles.len(), Route::ALL.len());
        assert_eq!(Route::ALL.len(), 7);
        assert!(
            Route::ALL
                .iter()
                .all(|route| !route.description().is_empty())
        );
    }

    #[test]
    fn empty_and_root_hashes_resolve_to_home() {
        for raw in ["", "#", "#/", "/", "  #/  "] {
            assert_eq!(Route::parse(raw), Some(Route::Home), "raw: {raw:?}");
        }
    }

    #[test]
    fn parsing_tolerates_query_strings_trailing_slashes_case_and_missing_hash() {
        assert_eq!(Route::parse("#/watch?v=dQw4w9WgXcQ"), Some(Route::Watch));
        assert_eq!(Route::parse("#/watch/?v=abc&t=10"), Some(Route::Watch));
        assert_eq!(Route::parse("#/Downloads"), Some(Route::Downloads));
        assert_eq!(Route::parse("settings"), Some(Route::Settings));
        assert_eq!(Route::parse("#/library/"), Some(Route::Library));
    }

    #[test]
    fn unknown_hashes_are_rejected_by_parse_and_fall_back_to_home() {
        for raw in ["#/unknown", "#/watch/extra", "#//watch", "#/playlists"] {
            assert_eq!(Route::parse(raw), None, "raw: {raw:?}");
            assert_eq!(Route::resolve(raw), Route::Home, "raw: {raw:?}");
        }
    }
}
