//! Hash-based routing for the Tauri WebView (T-106, extended by T-206; the
//! About route is wired to the functional T-605 About & Diagnostics page).
//!
//! Tauri serves the packaged UI from a custom protocol without a server-side
//! fallback for deep links. Hash routing (`#/watch`) keeps every route inside
//! the current document, so navigation never reloads the app and works the
//! same under `trunk serve` and in packaged builds. `leptos_router`'s default
//! history provider reads `location.pathname`, so the shell uses this small
//! dedicated hash router instead (recorded as D-019 and D-026 in
//! `docs/PROGRESS.md`).
//!
//! ## Watch route contract (T-206)
//! - Canonical watch hash: `#/watch/<videoId>` with an optional
//!   `?list=<playlistId>` query preserved for the T-207 playlist panel.
//! - Alias accepted: `#/watch?v=<videoId>` and `#/watch?v=<videoId>&list=...`.
//! - `#/watch` (no video ID) is valid and shows the watch page's empty state.
//! - Video IDs must be valid 11-character YouTube IDs; playlist IDs use the
//!   T-201 range (10–64 `[A-Za-z0-9_-]`). Invalid watch paths fall back to the
//!   home route like any other unknown hash. A malformed optional `list`
//!   query is ignored rather than failing the watch route.
//! ## Playlist route contract (T-207)
//! - Canonical playlist hash: `#/playlist/<playlistId>`.
//! - Alias accepted: `#/playlist?list=<playlistId>` (the T-206 form).
//! - `#/playlist` (no playlist ID) is valid and shows the playlist page's
//!   empty state.
//! - Playlist IDs must satisfy the T-201 route contract (10–64
//!   `[A-Za-z0-9_-]`); an invalid path ID falls back to the home route, while
//!   an invalid optional `list` query is ignored. The route keeps the
//!   validated ID in [`RouteLocation::playlist_id`].
//! - Watch hashes carry their playlist context in [`WatchParams::playlist_id`];
//!   the playlist panel on the watch page consumes that context.
//! - Unknown/empty initial hashes are normalized to `#/` with
//!   `history.replaceState`; valid deep links keep their hash.

use fetchly_shared::Language;
use fetchly_shared::media::{is_valid_playlist_id, is_valid_video_id};
use leptos::prelude::*;

use crate::i18n::{MessageKey, t};

/// Minimum accepted playlist ID length for route parameters (matches T-201).
pub const MIN_PLAYLIST_ID_LENGTH: usize = 10;
/// Maximum accepted playlist ID length for route parameters (matches T-201).
pub const MAX_PLAYLIST_ID_LENGTH: usize = 64;

/// Returns `true` when a playlist ID is valid for a watch/playlist hash.
pub fn is_valid_playlist_route_id(value: &str) -> bool {
    (MIN_PLAYLIST_ID_LENGTH..=MAX_PLAYLIST_ID_LENGTH).contains(&value.len())
        && is_valid_playlist_id(value)
}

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

    /// Dictionary key for the navigation title.
    pub const fn title_key(self) -> MessageKey {
        match self {
            Self::Home => MessageKey::NavHome,
            Self::Watch => MessageKey::NavWatch,
            Self::Playlist => MessageKey::NavPlaylist,
            Self::Downloads => MessageKey::NavDownloads,
            Self::Library => MessageKey::NavLibrary,
            Self::Settings => MessageKey::NavSettings,
            Self::About => MessageKey::NavAbout,
        }
    }

    /// Localized navigation title.
    pub const fn title_in(self, language: Language) -> &'static str {
        t(language, self.title_key())
    }

    /// Dictionary key for the page description.
    pub const fn description_key(self) -> MessageKey {
        match self {
            Self::Home => MessageKey::RouteHomeDescription,
            Self::Watch => MessageKey::RouteWatchDescription,
            Self::Playlist => MessageKey::RoutePlaylistDescription,
            Self::Downloads => MessageKey::RouteDownloadsDescription,
            Self::Library => MessageKey::RouteLibraryDescription,
            Self::Settings => MessageKey::RouteSettingsDescription,
            Self::About => MessageKey::RouteAboutDescription,
        }
    }

    /// Localized page description.
    pub const fn description_in(self, language: Language) -> &'static str {
        t(language, self.description_key())
    }

    /// Parses a location hash (with or without a leading `#`) into a route.
    ///
    /// Query strings are ignored for non-watch route matching. Watch hashes
    /// resolve to [`Route::Watch`] and carry their parsed video/playlist
    /// parameters in [`RouteLocation`]. Empty or root hashes resolve to
    /// [`Route::Home`]. Returns `None` for unknown or malformed watch paths.
    #[allow(dead_code)]
    pub fn parse(hash: &str) -> Option<Self> {
        RouteLocation::parse(hash).map(|location| location.route)
    }

    /// Parses a hash and falls back to [`Route::Home`] for unknown paths.
    #[allow(dead_code)]
    pub fn resolve(hash: &str) -> Self {
        RouteLocation::resolve(hash).route
    }
}

/// Parsed watch route parameters from the hash.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WatchParams {
    /// Validated 11-character YouTube video ID, if present.
    pub video_id: Option<String>,
    /// Validated playlist ID from the optional `list` query, preserved for
    /// the T-207 playlist panel.
    pub playlist_id: Option<String>,
}

/// A parsed hash location: top-level route plus route-specific parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteLocation {
    /// Active top-level route.
    pub route: Route,
    /// Watch route parameters (empty for other routes).
    pub watch: WatchParams,
    /// Validated playlist ID for the playlist route (`None` for watch; watch
    /// carries its playlist context in [`WatchParams::playlist_id`]).
    pub playlist_id: Option<String>,
}

impl RouteLocation {
    /// Canonical home location.
    pub fn home() -> Self {
        Self::simple(Route::Home)
    }

    fn simple(route: Route) -> Self {
        Self {
            route,
            watch: WatchParams::default(),
            playlist_id: None,
        }
    }

    /// Parses a location hash (with or without a leading `#`).
    ///
    /// See the module documentation for the watch route contract.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn parse(hash: &str) -> Option<Self> {
        let trimmed = hash.trim();
        let without_hash = trimmed.strip_prefix('#').unwrap_or(trimmed);
        let (path_part, query_part) = match without_hash.split_once('?') {
            Some((path, query)) => (path, Some(query)),
            None => (without_hash, None),
        };
        let path = path_part.trim_end_matches('/');
        let path = path.strip_prefix('/').unwrap_or(path);

        // Top-level routes (case-insensitive path match, query-aware for watch
        // and playlist).
        match path.to_ascii_lowercase().as_str() {
            "" => return Some(Self::home()),
            "watch" => {
                let watch = parse_watch_params(None, query_part)?;
                return Some(Self {
                    route: Route::Watch,
                    watch,
                    playlist_id: None,
                });
            }
            "playlist" => {
                return Some(Self {
                    route: Route::Playlist,
                    watch: WatchParams::default(),
                    playlist_id: parse_playlist_query(query_part),
                });
            }
            "downloads" => return Some(Self::simple(Route::Downloads)),
            "library" => return Some(Self::simple(Route::Library)),
            "settings" => return Some(Self::simple(Route::Settings)),
            "about" => return Some(Self::simple(Route::About)),
            _ => {}
        }

        // Path-form routes: `/watch/<videoId>` and `/playlist/<playlistId>`
        // (preserving ID case).
        let mut segments = path.split('/');
        let head = segments.next().unwrap_or_default();
        if head.eq_ignore_ascii_case("watch") {
            let id_segment = segments.next()?;
            if segments.next().is_some() || !is_valid_video_id(id_segment) {
                return None;
            }
            let watch = parse_watch_params(Some(id_segment), query_part)?;
            return Some(Self {
                route: Route::Watch,
                watch,
                playlist_id: None,
            });
        }
        if head.eq_ignore_ascii_case("playlist") {
            let id_segment = segments.next()?;
            if segments.next().is_some() || !is_valid_playlist_route_id(id_segment) {
                return None;
            }
            return Some(Self {
                route: Route::Playlist,
                watch: WatchParams::default(),
                playlist_id: Some(id_segment.to_string()),
            });
        }
        None
    }

    /// Parses a hash and falls back to the home location for unknown paths.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn resolve(hash: &str) -> Self {
        Self::parse(hash).unwrap_or_else(Self::home)
    }

    /// Canonical hash for this location.
    #[allow(dead_code)]
    pub fn canonical_hash(&self) -> String {
        match self.route {
            Route::Watch => match &self.watch.video_id {
                Some(video_id) => match &self.watch.playlist_id {
                    Some(playlist_id) => format!("#/watch/{video_id}?list={playlist_id}"),
                    None => format!("#/watch/{video_id}"),
                },
                None => match &self.watch.playlist_id {
                    Some(playlist_id) => format!("#/watch?list={playlist_id}"),
                    None => "#/watch".to_string(),
                },
            },
            Route::Playlist => match &self.playlist_id {
                Some(playlist_id) => format!("#/playlist/{playlist_id}"),
                None => "#/playlist".to_string(),
            },
            route => route.hash(),
        }
    }
}

fn parse_playlist_query(query: Option<&str>) -> Option<String> {
    let query = query?;
    let mut seen = false;
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        if key == "list" {
            if seen {
                break;
            }
            seen = true;
            if is_valid_playlist_route_id(value) {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn parse_watch_params(path_video_id: Option<&str>, query: Option<&str>) -> Option<WatchParams> {
    let mut query_video_present = false;
    let mut query_video = None;
    let mut playlist_id = None;
    let mut playlist_present = false;

    if let Some(query) = query {
        for pair in query.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            match key {
                "v" if !query_video_present => {
                    query_video_present = true;
                    query_video = Some(value);
                }
                "list" if !playlist_present => {
                    playlist_present = true;
                    if is_valid_playlist_route_id(value) {
                        playlist_id = Some(value.to_string());
                    }
                }
                _ => {}
            }
        }
    }

    let video_id = match path_video_id {
        Some(video_id) => {
            if !is_valid_video_id(video_id) {
                return None;
            }
            Some(video_id.to_string())
        }
        None if query_video_present => query_video
            .filter(|value| is_valid_video_id(value))
            .map(str::to_string),
        None => None,
    };

    Some(WatchParams {
        video_id,
        playlist_id,
    })
}

/// Builds the canonical watch hash for a validated video ID and optional
/// playlist ID. Returns `None` for invalid IDs so arbitrary strings never
/// enter the hash.
pub fn watch_hash(video_id: &str, playlist_id: Option<&str>) -> Option<String> {
    if !is_valid_video_id(video_id) {
        return None;
    }
    match playlist_id {
        Some(playlist_id) => {
            if !is_valid_playlist_route_id(playlist_id) {
                return None;
            }
            Some(format!("#/watch/{video_id}?list={playlist_id}"))
        }
        None => Some(format!("#/watch/{video_id}")),
    }
}

/// Builds the canonical playlist hash (`#/playlist/<id>`) for a validated
/// playlist ID. The legacy `#/playlist?list=<id>` alias remains accepted by
/// the parser.
pub fn playlist_hash(playlist_id: &str) -> Option<String> {
    if !is_valid_playlist_route_id(playlist_id) {
        return None;
    }
    Some(format!("#/playlist/{playlist_id}"))
}

/// Reactive current route provided to the shell and pages.
#[derive(Clone, Copy, Debug)]
pub struct CurrentRoute(ReadSignal<RouteLocation>);

impl CurrentRoute {
    /// Reads the current top-level route (reactive).
    #[allow(dead_code)]
    pub fn get(self) -> Route {
        self.0.get().route
    }

    /// Reactive route signal for the shell navigation and page outlet.
    ///
    /// Memoized by [`Route`] so watch/playlist parameter changes (for example
    /// switching playlist entries) update the active page's props without
    /// remounting the page component.
    pub fn signal(self) -> Signal<Route> {
        let route = Memo::new(move |_| self.0.get().route);
        route.into()
    }

    /// Underlying reactive location signal, including watch parameters.
    pub fn location_signal(self) -> ReadSignal<RouteLocation> {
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
/// entry. Unknown or empty hashes are replaced with `#/`; valid deep links
/// (including watch hashes with video/list parameters) are preserved.
pub fn initial_location() -> RouteLocation {
    #[cfg(target_arch = "wasm32")]
    {
        let raw = current_location_hash();
        let parsed = RouteLocation::parse(&raw);
        let needs_replace = match &parsed {
            None => true,
            Some(location) => location.route == Route::Home && raw.trim() != "#/",
        };
        if needs_replace {
            if let Some(window) = web_sys::window() {
                match window.history() {
                    Ok(history) => {
                        let _ = history.replace_state_with_url(
                            &wasm_bindgen::JsValue::NULL,
                            "",
                            Some("#/"),
                        );
                    }
                    Err(_) => {
                        let _ = window.location().set_hash("#/");
                    }
                }
            }
            return RouteLocation::home();
        }
        parsed.unwrap_or_else(RouteLocation::home)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        RouteLocation::home()
    }
}

fn set_location_hash(hash: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = web_sys::window() {
        let _ = window.location().set_hash(hash);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = hash;
}

/// Programmatic navigation: changes only the hash so the WebView never
/// reloads the document.
#[allow(dead_code)]
pub fn navigate(route: Route) {
    set_location_hash(&route.hash());
}

/// Navigates to a validated video (and optional playlist context) using the
/// canonical `#/watch/<videoId>` hash. Returns `false` for invalid IDs.
pub fn navigate_to_watch(video_id: &str, playlist_id: Option<&str>) -> bool {
    let Some(hash) = watch_hash(video_id, playlist_id) else {
        return false;
    };
    set_location_hash(&hash);
    true
}

/// Navigates to the playlist route with a validated playlist ID preserved in
/// the `list` query (consumed by T-207). Returns `false` for invalid IDs.
pub fn navigate_to_playlist(playlist_id: &str) -> bool {
    let Some(hash) = playlist_hash(playlist_id) else {
        return false;
    };
    set_location_hash(&hash);
    true
}

/// Creates the reactive current location, wires the `hashchange` listener,
/// and cleans the listener up when the owning component is disposed.
pub fn use_hash_route() -> CurrentRoute {
    let (location, set_location) = signal(initial_location());

    #[cfg(target_arch = "wasm32")]
    {
        let handle = window_event_listener_untyped("hashchange", move |_| {
            set_location.set(RouteLocation::resolve(&current_location_hash()));
        });
        on_cleanup(move || handle.remove());
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = set_location;

    CurrentRoute(location)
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
        let titles: HashSet<&str> = Route::ALL
            .iter()
            .map(|route| route.title_in(Language::En))
            .collect();
        let keys: HashSet<MessageKey> = Route::ALL.iter().map(|route| route.title_key()).collect();
        assert_eq!(hashes.len(), Route::ALL.len());
        assert_eq!(titles.len(), Route::ALL.len());
        assert_eq!(keys.len(), Route::ALL.len());
        assert_eq!(Route::ALL.len(), 7);
        for route in Route::ALL {
            for language in [Language::En, Language::Ar] {
                assert!(!route.description_in(language).is_empty());
                assert!(!route.title_in(language).is_empty());
            }
        }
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
        for raw in [
            "#/unknown",
            "#/watch/extra",
            "#/watch/dQw4w9WgXcQ/extra",
            "#//watch",
            "#/playlists",
        ] {
            assert_eq!(Route::parse(raw), None, "raw: {raw:?}");
            assert_eq!(Route::resolve(raw), Route::Home, "raw: {raw:?}");
        }
    }

    #[test]
    fn watch_route_parses_path_and_query_forms_with_optional_list() {
        let video = "dQw4w9WgXcQ";
        let playlist = "PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz";

        let path = RouteLocation::parse(&format!("#/watch/{video}")).unwrap();
        assert_eq!(path.route, Route::Watch);
        assert_eq!(path.watch.video_id.as_deref(), Some(video));
        assert_eq!(path.watch.playlist_id, None);
        assert_eq!(path.canonical_hash(), format!("#/watch/{video}"));

        let with_list = RouteLocation::parse(&format!("#/watch/{video}?list={playlist}")).unwrap();
        assert_eq!(with_list.route, Route::Watch);
        assert_eq!(with_list.watch.video_id.as_deref(), Some(video));
        assert_eq!(with_list.watch.playlist_id.as_deref(), Some(playlist));
        assert_eq!(
            with_list.canonical_hash(),
            format!("#/watch/{video}?list={playlist}")
        );

        let alias = RouteLocation::parse(&format!("#/watch?v={video}&list={playlist}")).unwrap();
        assert_eq!(alias.route, Route::Watch);
        assert_eq!(alias.watch.video_id.as_deref(), Some(video));
        assert_eq!(alias.watch.playlist_id.as_deref(), Some(playlist));
        assert_eq!(
            alias.canonical_hash(),
            format!("#/watch/{video}?list={playlist}")
        );

        let bare = RouteLocation::parse("#/watch").unwrap();
        assert_eq!(bare.route, Route::Watch);
        assert_eq!(bare.watch, WatchParams::default());
        assert_eq!(bare.canonical_hash(), "#/watch");
    }

    #[test]
    fn watch_route_preserves_id_case_and_tolerates_path_case_and_trailing_slash() {
        let parsed = RouteLocation::parse("#/Watch/_OBlgSz8sSM/").unwrap();
        assert_eq!(parsed.route, Route::Watch);
        assert_eq!(parsed.watch.video_id.as_deref(), Some("_OBlgSz8sSM"));
    }

    #[test]
    fn watch_route_rejects_invalid_path_ids_and_ignores_invalid_query_params() {
        for raw in ["#/watch/short", "#/watch/dQw4w9WgXcQ!"] {
            assert_eq!(RouteLocation::parse(raw), None, "raw: {raw:?}");
        }

        // Malformed query values are ignored (tolerant query handling), so
        // the route still resolves to a bare Watch page.
        for raw in ["#/watch?v=short", "#/watch?v=", "#/watch/?v=abc&t=10"] {
            let parsed = RouteLocation::parse(raw).unwrap_or_else(|| panic!("raw: {raw:?}"));
            assert_eq!(parsed.route, Route::Watch);
            assert_eq!(parsed.watch.video_id, None);
        }

        // A valid video with a malformed list still resolves to Watch but
        // drops the invalid optional playlist state.
        let parsed = RouteLocation::parse("#/watch/dQw4w9WgXcQ?list=short").unwrap();
        assert_eq!(parsed.route, Route::Watch);
        assert_eq!(parsed.watch.video_id.as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(parsed.watch.playlist_id, None);

        let parsed =
            RouteLocation::parse("#/watch?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz").unwrap();
        assert_eq!(parsed.route, Route::Watch);
        assert_eq!(parsed.watch.video_id, None);
        assert_eq!(
            parsed.watch.playlist_id.as_deref(),
            Some("PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz")
        );
    }

    #[test]
    fn watch_and_playlist_hash_builders_validate_ids() {
        let video = "dQw4w9WgXcQ";
        let playlist = "PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz";
        assert_eq!(
            watch_hash(video, None).as_deref(),
            Some("#/watch/dQw4w9WgXcQ")
        );
        assert_eq!(
            watch_hash(video, Some(playlist)).as_deref(),
            Some("#/watch/dQw4w9WgXcQ?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz")
        );
        assert_eq!(watch_hash("short", None), None);
        assert_eq!(watch_hash(video, Some("short")), None);
        assert_eq!(
            playlist_hash(playlist).as_deref(),
            Some("#/playlist/PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz")
        );
        assert_eq!(playlist_hash("short"), None);
        assert!(is_valid_playlist_route_id(playlist));
        assert!(!is_valid_playlist_route_id("PL1234567890!"));

        // Round-trip every built watch hash through the parser.
        let hash = watch_hash(video, Some(playlist)).unwrap();
        let parsed = RouteLocation::parse(&hash).unwrap();
        assert_eq!(parsed.route, Route::Watch);
        assert_eq!(parsed.watch.video_id.as_deref(), Some(video));
        assert_eq!(parsed.watch.playlist_id.as_deref(), Some(playlist));
        assert_eq!(parsed.canonical_hash(), hash);

        // Round-trip the canonical playlist path hash through the parser.
        let hash = playlist_hash(playlist).unwrap();
        let parsed = RouteLocation::parse(&hash).unwrap();
        assert_eq!(parsed.route, Route::Playlist);
        assert_eq!(parsed.playlist_id.as_deref(), Some(playlist));
        assert_eq!(parsed.canonical_hash(), hash);
    }

    #[test]
    fn playlist_route_parses_path_query_alias_and_bare_forms() {
        let playlist = "PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz";

        let path = RouteLocation::parse(&format!("#/playlist/{playlist}")).unwrap();
        assert_eq!(path.route, Route::Playlist);
        assert_eq!(path.playlist_id.as_deref(), Some(playlist));
        assert_eq!(path.canonical_hash(), format!("#/playlist/{playlist}"));

        let alias = RouteLocation::parse(&format!("#/playlist?list={playlist}")).unwrap();
        assert_eq!(alias.route, Route::Playlist);
        assert_eq!(alias.playlist_id.as_deref(), Some(playlist));
        assert_eq!(alias.canonical_hash(), format!("#/playlist/{playlist}"));

        let bare = RouteLocation::parse("#/playlist").unwrap();
        assert_eq!(bare.route, Route::Playlist);
        assert_eq!(bare.playlist_id, None);
        assert_eq!(bare.canonical_hash(), "#/playlist");

        // Path route tolerates trailing slash and capitalisation of the
        // static segment while preserving playlist ID case.
        let tolerated = RouteLocation::parse("#/Playlist/PL_Aa_-0123456789/").unwrap();
        assert_eq!(tolerated.route, Route::Playlist);
        assert_eq!(tolerated.playlist_id.as_deref(), Some("PL_Aa_-0123456789"));

        // Invalid optional query is ignored; bare playlist page still opens.
        let bad_query = RouteLocation::parse("#/playlist?list=short").unwrap();
        assert_eq!(bad_query.route, Route::Playlist);
        assert_eq!(bad_query.playlist_id, None);

        // Invalid playlist IDs or extra path segments are rejected.
        for raw in [
            "#/playlist/short",
            "#/playlist/PL1234567890!",
            "#/playlist/PL1234567890/extra",
        ] {
            assert_eq!(RouteLocation::parse(raw), None, "raw: {raw:?}");
            assert_eq!(RouteLocation::resolve(raw), RouteLocation::home());
        }
    }
}
