//! Production YouTube account display-name provider (D-071).
//!
//! Uses only the app's own main-WebView YouTube session cookies in memory to
//! make one authenticated HTTPS request to YouTube's account menu endpoint.
//! Only the signed-in account's display name is extracted; email addresses,
//! channel handles, tokens, and cookies are never logged, returned, or stored.
//! Redirects are refused so the Cookie header cannot be forwarded elsewhere.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::header::{ACCEPT, ACCEPT_LANGUAGE, COOKIE};
use reqwest::{Client, StatusCode, redirect::Policy};
use serde_json::Value;
use tauri::{AppHandle, Runtime};

use crate::app::youtube_session::TauriYouTubeCookieProvider;
use crate::services::{
    AccountNameError, AccountNameFuture, SessionCookie, YouTubeAccountNameProvider,
    YouTubeCookieProvider,
};

/// Fixed official YouTube endpoint used by YouTube's own account menu.
pub const YOUTUBE_ACCOUNT_ENDPOINT: &str = "https://www.youtube.com/getAccountSwitcherEndpoint";
/// Fixed endpoint path used for cookie path matching.
const YOUTUBE_ACCOUNT_ENDPOINT_PATH: &str = "/getAccountSwitcherEndpoint";
/// Maximum time allowed for the account display-name request.
pub const YOUTUBE_ACCOUNT_TIMEOUT: Duration = Duration::from_secs(10);
/// Maximum accepted response body size (256 KiB).
pub const MAX_YOUTUBE_ACCOUNT_RESPONSE_BYTES: usize = 256 * 1024;
/// Maximum accepted Cookie header size (16 KiB).
pub const MAX_YOUTUBE_ACCOUNT_COOKIE_HEADER_BYTES: usize = 16 * 1024;

/// Production provider backed by the app's own main WebView cookies.
pub struct TauriYouTubeAccountNameProvider<R: Runtime> {
    cookies: TauriYouTubeCookieProvider<R>,
}

impl<R: Runtime> TauriYouTubeAccountNameProvider<R> {
    /// Creates a provider for the running app.
    pub fn new(app: AppHandle<R>) -> Self {
        Self {
            cookies: TauriYouTubeCookieProvider::new(app),
        }
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

fn safe_cookie_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 256
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

fn safe_cookie_value(value: &str) -> bool {
    value.len() <= 8192
        && value
            .bytes()
            .all(|byte| (0x21..=0x7E).contains(&byte) && !matches!(byte, b';' | b',' | b'"'))
}

fn cookie_applies_to_endpoint(cookie: &SessionCookie, now_unix: i64) -> bool {
    if cookie.expires_unix > 0 && cookie.expires_unix <= now_unix {
        return false;
    }
    if !YOUTUBE_ACCOUNT_ENDPOINT_PATH.starts_with(&cookie.path) {
        return false;
    }
    let bare_domain = cookie.domain.trim_start_matches('.');
    let domain_matches = bare_domain == "www.youtube.com"
        || (cookie.include_subdomains && bare_domain == "youtube.com");
    domain_matches && safe_cookie_name(&cookie.name) && safe_cookie_value(&cookie.value)
}

/// Builds a minimal `Cookie` header value for the fixed YouTube endpoint.
///
/// Only non-expired YouTube cookies applicable to `www.youtube.com` and the
/// endpoint path are included; malformed cookies are skipped. Returns
/// `NoCookies` when nothing applies and `TooLarge` when the header would
/// exceed the safety limit.
pub fn build_account_cookie_header(
    cookies: &[SessionCookie],
    now_unix: i64,
) -> Result<String, AccountNameError> {
    let mut header = String::new();
    for cookie in cookies {
        if !cookie_applies_to_endpoint(cookie, now_unix) {
            continue;
        }
        let pair_len = cookie.name.len() + 1 + cookie.value.len();
        let separator = usize::from(!header.is_empty());
        if header.len() + separator + pair_len > MAX_YOUTUBE_ACCOUNT_COOKIE_HEADER_BYTES {
            return Err(AccountNameError::TooLarge);
        }
        if !header.is_empty() {
            header.push_str("; ");
        }
        header.push_str(&cookie.name);
        header.push('=');
        header.push_str(&cookie.value);
    }
    if header.is_empty() {
        return Err(AccountNameError::NoCookies);
    }
    Ok(header)
}

fn text_value(value: &Value) -> Option<&str> {
    if let Some(text) = value.as_str() {
        return Some(text);
    }
    if let Some(text) = value.get("simpleText").and_then(Value::as_str) {
        return Some(text);
    }
    value
        .get("runs")
        .and_then(Value::as_array)
        .and_then(|runs| runs.first())
        .and_then(|run| run.get("text"))
        .and_then(Value::as_str)
}

/// Extracts the active account display name from an account-switcher payload.
///
/// Iterates iteratively (no recursion limit on untrusted JSON) and reads only
/// `accountItem.accountName`; `email`, `channelHandle`, and all other fields
/// are ignored.
fn extract_account_name(value: &Value) -> Option<String> {
    let mut stack = vec![value];
    while let Some(current) = stack.pop() {
        match current {
            Value::Object(map) => {
                if let Some(account_item) = map.get("accountItem").and_then(Value::as_object)
                    && let Some(name) = account_item
                        .get("accountName")
                        .and_then(text_value)
                        .map(str::trim)
                        .filter(|name| !name.is_empty())
                {
                    return Some(name.to_owned());
                }
                for child in map.values().rev() {
                    stack.push(child);
                }
            }
            Value::Array(items) => {
                for child in items.iter().rev() {
                    stack.push(child);
                }
            }
            _ => {}
        }
    }
    None
}

/// Parses a YouTube account-switcher response, tolerating the anti-XSSI
/// prefix and returning only the display name.
pub fn parse_account_name_response(bytes: &[u8]) -> Result<Option<String>, AccountNameError> {
    let text = std::str::from_utf8(bytes).map_err(|_| AccountNameError::Parse)?;
    let text = text.trim_start_matches('\u{feff}').trim();
    let text = if let Some(rest) = text.strip_prefix(")]}'") {
        rest.trim_start_matches(['\r', '\n']).trim()
    } else {
        text
    };
    if text.is_empty() || text.len() > MAX_YOUTUBE_ACCOUNT_RESPONSE_BYTES {
        return Err(AccountNameError::Parse);
    }
    let value: Value = serde_json::from_str(text).map_err(|_| AccountNameError::Parse)?;
    Ok(extract_account_name(&value))
}

impl<R: Runtime> YouTubeAccountNameProvider for TauriYouTubeAccountNameProvider<R> {
    fn fetch_account_name(&self) -> AccountNameFuture<'_> {
        Box::pin(async move {
            let cookies = self
                .cookies
                .load_cookies()
                .map_err(|_| AccountNameError::Cookies)?;
            let cookie_header = build_account_cookie_header(&cookies, unix_now())?;

            // `reqwest` is configured with `rustls-no-provider`; install the
            // same ring provider used by the updater path when none is set.
            let _ = rustls::crypto::ring::default_provider().install_default();
            let client = Client::builder()
                .timeout(YOUTUBE_ACCOUNT_TIMEOUT)
                .redirect(Policy::none())
                .user_agent(concat!("Fetchly/", env!("CARGO_PKG_VERSION")))
                .build()
                .map_err(|_| AccountNameError::Client)?;

            let response = client
                .get(YOUTUBE_ACCOUNT_ENDPOINT)
                .header(COOKIE, cookie_header)
                .header(ACCEPT, "application/json")
                .header(ACCEPT_LANGUAGE, "en-US,en;q=0.9")
                .send()
                .await
                .map_err(|_| AccountNameError::Network)?;

            if matches!(
                response.status(),
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
            ) {
                return Err(AccountNameError::Unauthorized);
            }
            if response.status() != StatusCode::OK {
                return Err(AccountNameError::Http);
            }
            if response
                .content_length()
                .is_some_and(|length| length > MAX_YOUTUBE_ACCOUNT_RESPONSE_BYTES as u64)
            {
                return Err(AccountNameError::TooLarge);
            }
            let body = response
                .bytes()
                .await
                .map_err(|_| AccountNameError::Network)?;
            if body.len() > MAX_YOUTUBE_ACCOUNT_RESPONSE_BYTES {
                return Err(AccountNameError::TooLarge);
            }
            parse_account_name_response(&body)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cookie(name: &str, value: &str) -> SessionCookie {
        SessionCookie {
            name: name.into(),
            value: value.into(),
            domain: ".youtube.com".into(),
            include_subdomains: true,
            path: "/".into(),
            secure: true,
            http_only: true,
            expires_unix: 0,
        }
    }

    #[test]
    fn cookie_header_includes_only_applicable_youtube_cookies() {
        let mut expired = cookie("OLD", "value");
        expired.expires_unix = 1_000;
        let mut other_path = cookie("PATH", "value");
        other_path.path = "/other".into();
        let mut other_domain = cookie("M", "value");
        other_domain.domain = ".m.youtube.com".into();
        let mut www_cookie = cookie("WWW", "value");
        www_cookie.domain = ".www.youtube.com".into();
        let mut bad_value = cookie("BAD", "a;b");
        bad_value.path = "/".into();
        let mut bad_name = cookie("BAD;NAME", "value");
        bad_name.path = "/".into();

        let header = build_account_cookie_header(
            &[
                cookie("SID", "secret=1"),
                expired,
                other_path,
                other_domain,
                www_cookie,
                bad_value,
                bad_name,
            ],
            2_000,
        )
        .unwrap();
        assert_eq!(header, "SID=secret=1; WWW=value");
        assert_eq!(
            build_account_cookie_header(&[], 2_000),
            Err(AccountNameError::NoCookies)
        );
    }

    #[test]
    fn cookie_header_enforces_size_limit() {
        let mut big = cookie("BIG", &"a".repeat(8_000));
        big.path = "/".into();
        let too_small_for_two = build_account_cookie_header(&[cookie("A", "b"), big.clone()], 0);
        assert!(too_small_for_two.is_ok());
        let many: Vec<SessionCookie> = (0..3)
            .map(|index| cookie(&format!("C{index}"), &"a".repeat(8_000)))
            .collect();
        assert_eq!(
            build_account_cookie_header(&many, 0),
            Err(AccountNameError::TooLarge)
        );
    }

    #[test]
    fn parses_account_name_from_youtube_payload_and_ignores_email() {
        let payload = br#")]}'
{"data":{"actions":[{"getMultiPageMenuAction":{"menu":{"multiPageMenuRenderer":{"sections":[{"accountSectionListRenderer":{"header":{"googleAccountHeaderRenderer":{"email":{"simpleText":"private@example.com"}}},"contents":[{"accountItemSectionRenderer":{"contents":[{"accountItem":{"accountName":{"simpleText":"  Sami Creator  "},"channelHandle":{"simpleText":"@sami"},"googleAccount":{"email":{"simpleText":"private@example.com"}}}}]}}]}}]}}}}]}}"#;
        assert_eq!(
            parse_account_name_response(payload).unwrap().as_deref(),
            Some("Sami Creator")
        );

        let runs = br#"{"accountItem":{"accountName":{"runs":[{"text":"Arabic \u0642\u0646\u0627\u0629"}]}}}"#;
        assert_eq!(
            parse_account_name_response(runs).unwrap().as_deref(),
            Some("Arabic قناة")
        );

        let missing = br#"{"data":{"accountItem":{"email":{"simpleText":"private@example.com"}}}}"#;
        assert_eq!(parse_account_name_response(missing).unwrap(), None);
        assert_eq!(
            parse_account_name_response(b"not json"),
            Err(AccountNameError::Parse)
        );
        assert_eq!(
            parse_account_name_response(b"\xff\xfe"),
            Err(AccountNameError::Parse)
        );
        assert_eq!(
            parse_account_name_response(b"{\"data\":{\"x\":1}}").unwrap(),
            None
        );
    }

    #[test]
    fn account_name_error_categories_are_static_and_safe() {
        for error in [
            AccountNameError::Cookies,
            AccountNameError::NoCookies,
            AccountNameError::InvalidCookie,
            AccountNameError::Client,
            AccountNameError::Network,
            AccountNameError::Unauthorized,
            AccountNameError::Http,
            AccountNameError::TooLarge,
            AccountNameError::Parse,
        ] {
            let category = error.category();
            assert!(!category.is_empty());
            assert!(
                category
                    .chars()
                    .all(|ch| ch.is_ascii_lowercase() || ch == '_')
            );
            let message = error.to_string();
            assert!(!message.contains('/'));
            assert!(!message.contains('@'));
            assert!(!message.contains("secret"));
        }
    }
}
