//! Tauri-backed source of the app's own YouTube WebView cookies (T-807).
//!
//! Cookies are read only from the app's main WebView (same shared data
//! directory used by the official sign-in window) for `youtube.com` URLs and
//! only after the non-secret connected flag is set (the caller
//! [`YouTubeSessionService`] enforces that gate). Only YouTube-domain cookies
//! are mapped; values are never logged or exposed through IPC.

use std::collections::BTreeMap;

use tauri::webview::Cookie;
use tauri::{AppHandle, Manager, Runtime};
use url::Url;

use crate::loopback::MAIN_WINDOW_LABEL;
use crate::services::{CookieJarError, SessionCookie, YouTubeCookieProvider};

const YOUTUBE_COOKIE_URLS: [&str; 3] = [
    "https://www.youtube.com/",
    "https://youtube.com/",
    "https://m.youtube.com/",
];

/// Production cookie provider backed by the main Tauri WebView cookie store.
#[derive(Clone)]
pub struct TauriYouTubeCookieProvider<R: Runtime> {
    app: AppHandle<R>,
}

impl<R: Runtime> TauriYouTubeCookieProvider<R> {
    /// Creates a provider for the running app.
    pub fn new(app: AppHandle<R>) -> Self {
        Self { app }
    }
}

fn valid_youtube_domain(domain: &str) -> bool {
    let bare = domain.strip_prefix('.').unwrap_or(domain);
    bare == "youtube.com" || bare.ends_with(".youtube.com")
}

/// Maps one Tauri/WebView cookie to a safe YouTube session cookie record.
///
/// Non-YouTube domains, expired cookies, and empty names are ignored.
pub fn session_cookie_from_tauri(
    cookie: &Cookie<'static>,
    fallback_host: &str,
    now_unix: i64,
) -> Option<SessionCookie> {
    let name = cookie.name().to_owned();
    let value = cookie.value().to_owned();
    if name.is_empty() {
        return None;
    }
    let raw_domain = cookie
        .domain()
        .map(str::trim)
        .filter(|domain| !domain.trim_start_matches('.').is_empty())
        .unwrap_or(fallback_host);
    // The cookie crate strips leading dots; restore the domain-cookie form so
    // yt-dlp sends the app's YouTube cookies to all youtube.com subdomains.
    let domain = format!(
        ".{}",
        raw_domain.trim_start_matches('.').to_ascii_lowercase()
    );
    if !valid_youtube_domain(&domain) {
        return None;
    }
    let expires = cookie
        .expires()
        .and_then(|expiration| expiration.datetime())
        .map(|datetime| datetime.unix_timestamp())
        .unwrap_or(0);
    let expires_unix = if expires > 0 && expires <= now_unix {
        return None;
    } else {
        expires.max(0)
    };
    let include_subdomains = domain.starts_with('.');
    let path = cookie
        .path()
        .filter(|path| path.starts_with('/'))
        .unwrap_or("/")
        .to_owned();
    Some(SessionCookie {
        name,
        value,
        domain,
        include_subdomains,
        path,
        secure: cookie.secure().unwrap_or(false),
        http_only: cookie.http_only().unwrap_or(false),
        expires_unix,
    })
}

impl<R: Runtime> YouTubeCookieProvider for TauriYouTubeCookieProvider<R> {
    fn load_cookies(&self) -> Result<Vec<SessionCookie>, CookieJarError> {
        let window = self
            .app
            .get_webview_window(MAIN_WINDOW_LABEL)
            .ok_or(CookieJarError::Unavailable)?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_secs() as i64)
            .unwrap_or(0);
        let mut unique: BTreeMap<(String, String, String), SessionCookie> = BTreeMap::new();
        let mut any_success = false;
        for raw_url in YOUTUBE_COOKIE_URLS {
            let parsed = Url::parse(raw_url).map_err(|_| CookieJarError::Unavailable)?;
            let fallback_host = parsed
                .host_str()
                .ok_or(CookieJarError::Unavailable)?
                .to_owned();
            let Ok(cookies) = window.cookies_for_url(parsed) else {
                continue;
            };
            any_success = true;
            for cookie in &cookies {
                if let Some(session_cookie) = session_cookie_from_tauri(cookie, &fallback_host, now)
                {
                    unique.insert(
                        (
                            session_cookie.domain.clone(),
                            session_cookie.path.clone(),
                            session_cookie.name.clone(),
                        ),
                        session_cookie,
                    );
                }
            }
        }
        if !any_success {
            return Err(CookieJarError::Unavailable);
        }
        Ok(unique.into_values().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tauri_cookie(name: &'static str, value: &'static str) -> Cookie<'static> {
        let mut cookie = Cookie::new(name, value);
        cookie.set_domain(".youtube.com");
        cookie.set_path("/");
        cookie.set_secure(true);
        cookie.set_http_only(true);
        cookie
    }

    #[test]
    fn maps_youtube_cookies_and_redacts_debug_values() {
        let cookie = tauri_cookie("SID", "secret-value");
        let mapped = session_cookie_from_tauri(&cookie, "www.youtube.com", 1_700_000_000).unwrap();
        assert_eq!(mapped.name, "SID");
        assert_eq!(mapped.value, "secret-value");
        assert_eq!(mapped.domain, ".youtube.com");
        assert!(mapped.include_subdomains);
        assert_eq!(mapped.path, "/");
        assert!(mapped.secure);
        assert!(mapped.http_only);
        assert_eq!(mapped.expires_unix, 0);
        let debug = format!("{mapped:?}");
        assert!(!debug.contains("secret-value"));
        assert!(debug.contains("<redacted>"));
    }

    #[test]
    fn filters_non_youtube_and_empty_name_cookies() {
        let mut google = Cookie::new("SID", "secret");
        google.set_domain(".google.com");
        assert!(session_cookie_from_tauri(&google, "www.youtube.com", 0).is_none());

        let host_only = Cookie::new("HSID", "value");
        let mapped = session_cookie_from_tauri(&host_only, "www.youtube.com", 0).unwrap();
        assert_eq!(mapped.domain, ".www.youtube.com");
        assert!(mapped.include_subdomains);
        assert_eq!(mapped.path, "/");

        let empty_name = Cookie::new("", "value");
        assert!(session_cookie_from_tauri(&empty_name, "www.youtube.com", 0).is_none());
    }
}
