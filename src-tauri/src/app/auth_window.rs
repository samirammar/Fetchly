//! Official YouTube sign-in window and local session clearing (T-806).
//!
//! The sign-in window is a separate Tauri WebView window that loads only the
//! official HTTPS Google/YouTube login flow. It shares the app's persistent
//! WebView data directory with the main webview so the official embedded
//! player can use the resulting authorized YouTube session for private
//! content the user is allowed to view and download. Fetchly never reads page
//! DOM, tokens, passwords, or cookies from the sign-in window; completion is
//! detected only from the top-level navigation URL reaching YouTube after the
//! official account flow.
//!
//! All HTML/JS login traffic stays inside the official Google/YouTube pages
//! with no Fetchly IPC capability exposed to the auth window. Authorized
//! private-content downloads may hand only the app's own main-WebView YouTube
//! cookies to the local `yt-dlp` process through a temporary `0600` cookie jar
//! deleted after each job (T-807); credential values are never logged.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use url::Url;

use crate::app::paths::AppPaths;
use crate::loopback::MAIN_WINDOW_LABEL;
use crate::services::YouTubeAuthService;

/// Window label for the official YouTube sign-in window.
pub const AUTH_WINDOW_LABEL: &str = "youtube-auth";
/// Window title for the official YouTube sign-in window.
pub const AUTH_WINDOW_TITLE: &str = "Sign in to YouTube - Fetchly";
/// Sign-in window width in logical pixels.
pub const AUTH_WINDOW_WIDTH: f64 = 520.0;
/// Sign-in window height in logical pixels.
pub const AUTH_WINDOW_HEIGHT: f64 = 720.0;
/// Official Google sign-in entry URL for YouTube.
///
/// Google redirects back to `https://www.youtube.com/` after successful
/// authentication, which the navigation tracker detects without reading any
/// cookies or page content.
pub const YOUTUBE_LOGIN_URL: &str = "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fwww.youtube.com%2F";

/// One navigation decision for the sign-in window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthNavigation {
    /// Allow the official Google/YouTube navigation to continue.
    Allow,
    /// Block any non-official/unexpected navigation.
    Block,
    /// Account sign-in returned to YouTube; complete the connection.
    Complete,
}

/// Safe error categories for opening/clearing the auth window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AuthWindowError {
    /// The private WebView data directory could not be created/protected.
    #[error("webview data directory unavailable")]
    DataDirectory,
    /// The official sign-in window could not be created or focused.
    #[error("sign-in window unavailable")]
    Window,
    /// Local WebView browsing data could not be cleared.
    #[error("local session could not be cleared")]
    SessionClear,
    /// The login URL could not be constructed.
    #[error("invalid login URL")]
    LoginUrl,
}

impl AuthWindowError {
    /// Stable, non-sensitive category for sanitized logs.
    pub const fn category(self) -> &'static str {
        match self {
            Self::DataDirectory => "data_directory",
            Self::Window => "window",
            Self::SessionClear => "session_clear",
            Self::LoginUrl => "login_url",
        }
    }
}

fn is_domain_or_subdomain(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|prefix| prefix.ends_with('.'))
}

fn parsed_https_url(url: &Url) -> Option<String> {
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    Some(host)
}

/// Returns `true` only for HTTPS Google/YouTube pages with no userinfo or
/// custom port. These are the only top-level pages the sign-in window may
/// navigate to.
pub fn is_allowed_auth_navigation(url: &Url) -> bool {
    let Some(host) = parsed_https_url(url) else {
        return false;
    };
    is_domain_or_subdomain(&host, "google.com") || is_domain_or_subdomain(&host, "youtube.com")
}

fn is_google_host(host: &str) -> bool {
    is_domain_or_subdomain(host, "google.com")
}

/// Returns `true` only for the final YouTube website root reached after the
/// official account flow (never a `/signin` page or consent subdomain).
pub fn is_login_completion_url(url: &Url) -> bool {
    let Some(host) = parsed_https_url(url) else {
        return false;
    };
    if !matches!(
        host.as_str(),
        "www.youtube.com" | "youtube.com" | "m.youtube.com"
    ) {
        return false;
    }
    matches!(url.path(), "" | "/") && url.fragment().is_none()
}

/// Pure top-level navigation tracker for the official sign-in flow.
///
/// Completion is only accepted after a Google page was observed and after the
/// navigation reaches a YouTube root URL; later navigations are blocked.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AuthNavigationTracker {
    saw_google: bool,
    completed: bool,
}

impl AuthNavigationTracker {
    /// Creates a tracker before the first navigation is observed.
    pub fn new() -> Self {
        Self::default()
    }

    /// Observes one top-level URL and returns the allow/block/complete action.
    pub fn observe(&mut self, url: &Url) -> AuthNavigation {
        if self.completed {
            return AuthNavigation::Block;
        }
        if !is_allowed_auth_navigation(url) {
            return AuthNavigation::Block;
        }
        let Some(host) = parsed_https_url(url) else {
            return AuthNavigation::Block;
        };
        if is_google_host(&host) {
            self.saw_google = true;
        }
        if self.saw_google && is_login_completion_url(url) {
            self.completed = true;
            return AuthNavigation::Complete;
        }
        AuthNavigation::Allow
    }

    /// Whether completion was already observed.
    pub const fn completed(&self) -> bool {
        self.completed
    }
}

/// Prepares and restricts the shared WebView data directory.
///
/// On Unix the directory is restricted to the current user (`0700`) because it
/// contains the WebView's own persisted login session. Callers never inspect
/// or export anything inside it.
pub fn prepare_webview_data_dir(paths: &AppPaths) -> Result<PathBuf, AuthWindowError> {
    let dir = paths.webview_data_dir();
    std::fs::create_dir_all(&dir).map_err(|_| AuthWindowError::DataDirectory)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|_| AuthWindowError::DataDirectory)?;
    }
    Ok(dir)
}

/// Opens (or focuses) the official YouTube sign-in window.
///
/// The window starts at the official Google sign-in URL. Top-level navigation
/// is restricted to HTTPS Google/YouTube pages; reaching the YouTube root after
/// the Google account flow marks the status connected (a non-secret flag) and
/// closes the window. Closing the window without finishing emits the current
/// status so the UI can reset its pending state. No cookies, tokens, or page
/// content are read.
pub fn open_login_window(app: &AppHandle, auth: YouTubeAuthService) -> Result<(), AuthWindowError> {
    if let Some(existing) = app.get_webview_window(AUTH_WINDOW_LABEL) {
        existing.show().map_err(|_| AuthWindowError::Window)?;
        existing.set_focus().map_err(|_| AuthWindowError::Window)?;
        return Ok(());
    }

    let login_url = Url::parse(YOUTUBE_LOGIN_URL).map_err(|_| AuthWindowError::LoginUrl)?;
    let paths = app
        .try_state::<crate::app::AppState>()
        .ok_or(AuthWindowError::Window)?
        .paths()
        .clone();
    let data_dir = prepare_webview_data_dir(&paths)?;

    let tracker = Arc::new(Mutex::new(AuthNavigationTracker::new()));
    if let Ok(mut guard) = tracker.lock() {
        let _ = guard.observe(&login_url);
    }
    let completed = Arc::new(AtomicBool::new(false));

    let nav_app = app.clone();
    let nav_auth = auth.clone();
    let nav_tracker = Arc::clone(&tracker);
    let nav_completed = Arc::clone(&completed);
    let window = WebviewWindowBuilder::new(app, AUTH_WINDOW_LABEL, WebviewUrl::External(login_url))
        .title(AUTH_WINDOW_TITLE)
        .inner_size(AUTH_WINDOW_WIDTH, AUTH_WINDOW_HEIGHT)
        .resizable(true)
        .center()
        .data_directory(data_dir)
        .on_navigation(move |url| {
            let decision = match nav_tracker.lock() {
                Ok(mut guard) => guard.observe(url),
                Err(_) => AuthNavigation::Block,
            };
            match decision {
                AuthNavigation::Allow => true,
                AuthNavigation::Block => {
                    tracing::debug!("blocked unexpected YouTube sign-in navigation");
                    false
                }
                AuthNavigation::Complete => {
                    if nav_completed.swap(true, Ordering::SeqCst) {
                        return false;
                    }
                    let app = nav_app.clone();
                    let auth = nav_auth.clone();
                    tauri::async_runtime::spawn(async move {
                        match auth.mark_connected().await {
                            Ok(status) => {
                                tracing::info!(
                                    connected = status.connected,
                                    "official YouTube sign-in completed"
                                );
                            }
                            Err(error) => {
                                tracing::warn!(
                                    category = error.category(),
                                    "failed to persist YouTube sign-in state"
                                );
                                let _ = auth.emit_current_status().await;
                            }
                        }
                        if let Some(window) = app.get_webview_window(AUTH_WINDOW_LABEL) {
                            let _ = window.close();
                        }
                    });
                    false
                }
            }
        })
        .build()
        .map_err(|_| AuthWindowError::Window)?;

    let close_auth = auth;
    let close_completed = Arc::clone(&completed);
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) && !close_completed.swap(true, Ordering::SeqCst)
        {
            let auth = close_auth.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(error) = auth.emit_current_status().await {
                    tracing::warn!(
                        category = error.category(),
                        "failed to emit YouTube sign-in cancellation state"
                    );
                }
                tracing::info!("YouTube sign-in window closed before completion");
            });
        }
    });

    tracing::info!("opened official YouTube sign-in window");
    Ok(())
}

/// Abstraction over clearing local WebView session data so commands/services
/// can be tested without a Tauri runtime.
pub trait AuthSessionCleaner {
    /// Clears local browsing data/session state without exposing cookies.
    fn clear_local_session(&self) -> Result<(), AuthWindowError>;
}

/// Production clearer backed by Tauri's WebView browsing-data API.
pub struct TauriAuthSessionCleaner<'a> {
    app: &'a AppHandle,
}

impl<'a> TauriAuthSessionCleaner<'a> {
    /// Creates a clearer for the running Tauri app.
    pub fn new(app: &'a AppHandle) -> Self {
        Self { app }
    }
}

impl AuthSessionCleaner for TauriAuthSessionCleaner<'_> {
    fn clear_local_session(&self) -> Result<(), AuthWindowError> {
        if let Some(auth_window) = self.app.get_webview_window(AUTH_WINDOW_LABEL) {
            let _ = auth_window.close();
        }
        let main = self
            .app
            .get_webview_window(MAIN_WINDOW_LABEL)
            .ok_or(AuthWindowError::Window)?;
        main.clear_all_browsing_data()
            .map_err(|_| AuthWindowError::SessionClear)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(raw: &str) -> Url {
        Url::parse(raw).unwrap()
    }

    #[test]
    fn login_url_is_official_https_google_with_youtube_continue() {
        let login = url(YOUTUBE_LOGIN_URL);
        assert_eq!(login.scheme(), "https");
        assert_eq!(login.host_str(), Some("accounts.google.com"));
        assert!(
            login
                .query()
                .unwrap_or_default()
                .contains("service=youtube")
        );
        assert!(
            login
                .query()
                .unwrap_or_default()
                .contains("continue=https%3A%2F%2Fwww.youtube.com%2F")
        );
        assert!(is_allowed_auth_navigation(&login));
    }

    #[test]
    fn navigation_allow_list_accepts_only_https_google_and_youtube_hosts() {
        for allowed in [
            "https://accounts.google.com/ServiceLogin?service=youtube",
            "https://accounts.youtube.com/accounts/SetSID",
            "https://consent.youtube.com/m",
            "https://www.youtube.com/signin?action_handle_signin=true",
            "https://myaccount.google.com/",
            "https://youtube.com/",
        ] {
            assert!(
                is_allowed_auth_navigation(&url(allowed)),
                "expected allowed: {allowed}"
            );
        }

        for blocked in [
            "http://accounts.google.com/ServiceLogin",
            "https://accounts.google.com.evil.example/",
            "https://evilgoogle.com/",
            "https://www.youtube.com.evil.example/",
            "https://user:pass@accounts.google.com/",
            "https://accounts.google.com:8443/",
            "https://example.com/",
            "javascript:alert(1)",
            "ftp://youtube.com/",
        ] {
            assert!(
                !is_allowed_auth_navigation(&url(blocked)),
                "expected blocked: {blocked}"
            );
        }
    }

    #[test]
    fn tracker_completes_only_after_google_flow_reaches_youtube_root() {
        let mut tracker = AuthNavigationTracker::new();
        assert_eq!(
            tracker.observe(&url(
                "https://accounts.google.com/ServiceLogin?service=youtube"
            )),
            AuthNavigation::Allow
        );
        assert_eq!(
            tracker.observe(&url("https://accounts.google.com/v3/signin/challenge")),
            AuthNavigation::Allow
        );
        assert_eq!(
            tracker.observe(&url("https://consent.youtube.com/m")),
            AuthNavigation::Allow
        );
        assert_eq!(
            tracker.observe(&url(
                "https://www.youtube.com/signin?action_handle_signin=true"
            )),
            AuthNavigation::Allow
        );
        assert_eq!(
            tracker.observe(&url("https://www.youtube.com/")),
            AuthNavigation::Complete
        );
        assert!(tracker.completed());
        assert_eq!(
            tracker.observe(&url("https://www.youtube.com/")),
            AuthNavigation::Block
        );
    }

    #[test]
    fn completion_url_rejects_subdomains_paths_queries_fragments_and_non_youtube() {
        for complete in [
            "https://www.youtube.com/",
            "https://www.youtube.com",
            "https://youtube.com/",
            "https://m.youtube.com/",
            "https://www.youtube.com/?app=desktop",
        ] {
            assert!(
                is_login_completion_url(&url(complete)),
                "expected completion: {complete}"
            );
        }
        for not_complete in [
            "https://consent.youtube.com/",
            "https://www.youtube.com/signin",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com/#fragment",
            "https://accounts.google.com/",
            "http://www.youtube.com/",
            "https://user:pass@www.youtube.com/",
        ] {
            assert!(
                !is_login_completion_url(&url(not_complete)),
                "expected not completion: {not_complete}"
            );
        }
    }

    #[test]
    fn direct_youtube_root_without_google_flow_does_not_complete() {
        let mut tracker = AuthNavigationTracker::new();
        assert_eq!(
            tracker.observe(&url("https://www.youtube.com/")),
            AuthNavigation::Allow
        );
        assert!(!tracker.completed());
    }

    #[test]
    fn unexpected_navigation_blocks_without_marking_google_flow() {
        let mut tracker = AuthNavigationTracker::new();
        assert_eq!(
            tracker.observe(&url("https://example.com/")),
            AuthNavigation::Block
        );
        assert_eq!(
            tracker.observe(&url("https://www.youtube.com/")),
            AuthNavigation::Allow
        );
        assert!(!tracker.completed());
    }
}
