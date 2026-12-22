//! Local YouTube authentication status service (T-806, D-071).
//!
//! The service owns the non-secret connection flag, UTC timestamp, and
//! optional sanitized account display name persisted in SQLite, plus the
//! sanitized `youtube://auth` event. The actual YouTube login session lives in
//! the app WebView's browsing data store and is never read, exported, or
//! logged here. Allowed components may hand only the app's own WebView
//! YouTube cookies to local `yt-dlp` (`YouTubeSessionService`, T-807) or use
//! them in memory for a single account-display-name request to YouTube
//! (D-071). Cookie values, email addresses, and tokens are never logged or
//! stored.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use fetchly_shared::{
    EVENT_YOUTUBE_AUTH_STATE, MAX_AUTH_ACCOUNT_NAME_CHARS, YouTubeAuthStateEvent,
    YouTubeAuthStatus, is_bidi_control, is_valid_auth_account_name,
};
use sqlx::SqlitePool;

use crate::app::events::EventEmitter;
use crate::database::DatabaseError;
use crate::repositories::{
    YouTubeAuthRecord, get_youtube_auth, set_youtube_auth, set_youtube_auth_account_name,
};

use super::download_manager::utc_now;

/// Safe errors returned by [`YouTubeAuthService`].
#[derive(Debug, thiserror::Error)]
pub enum YouTubeAuthError {
    /// Persisting or reading the non-secret auth state failed.
    #[error(transparent)]
    Database(#[from] DatabaseError),
}

impl YouTubeAuthError {
    /// Stable, non-sensitive category for sanitized logs.
    pub const fn category(&self) -> &'static str {
        match self {
            Self::Database(_) => "database",
        }
    }
}

/// Safe error categories for fetching the signed-in account display name.
///
/// Displays contain only static text; response bodies, cookies, and account
/// identifiers are never included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AccountNameError {
    /// The app's WebView cookie store was unavailable.
    #[error("account session cookies unavailable")]
    Cookies,
    /// No applicable app-owned YouTube session cookies were found.
    #[error("no applicable account session cookies")]
    NoCookies,
    /// A cookie could not be safely formatted for the request header.
    #[error("account session cookies invalid")]
    InvalidCookie,
    /// The HTTP client could not be constructed.
    #[error("account name client unavailable")]
    Client,
    /// The HTTP request failed or timed out.
    #[error("account name request failed")]
    Network,
    /// YouTube rejected the session as unauthenticated.
    #[error("account session unauthorized")]
    Unauthorized,
    /// YouTube returned an unexpected HTTP status.
    #[error("account name response unavailable")]
    Http,
    /// The cookie header or response exceeded safety limits.
    #[error("account name response too large")]
    TooLarge,
    /// The YouTube response could not be parsed safely.
    #[error("account name response invalid")]
    Parse,
}

impl AccountNameError {
    /// Stable, non-sensitive category for sanitized logs.
    pub const fn category(self) -> &'static str {
        match self {
            Self::Cookies => "cookies",
            Self::NoCookies => "no_cookies",
            Self::InvalidCookie => "invalid_cookie",
            Self::Client => "client",
            Self::Network => "network",
            Self::Unauthorized => "unauthorized",
            Self::Http => "http",
            Self::TooLarge => "too_large",
            Self::Parse => "parse",
        }
    }
}

/// Future returned by [`YouTubeAccountNameProvider`].
pub type AccountNameFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Option<String>, AccountNameError>> + Send + 'a>>;

/// Source of the signed-in YouTube account display name.
///
/// Production uses the app's own main-WebView YouTube cookies for one HTTPS
/// request to YouTube; tests inject fakes. Only the display name is returned;
/// email addresses and other account identifiers are discarded.
pub trait YouTubeAccountNameProvider: Send + Sync {
    /// Fetches the raw display name of the currently authenticated account.
    fn fetch_account_name(&self) -> AccountNameFuture<'_>;
}

/// Normalizes a raw display name from YouTube into a safe, bounded label.
///
/// Collapses whitespace, removes control/bidirectional formatting characters,
/// trims, and caps the length at [`MAX_AUTH_ACCOUNT_NAME_CHARS`]. Returns
/// `None` when nothing valid remains.
pub fn sanitize_account_name(raw: &str) -> Option<String> {
    let mut output = String::new();
    let mut count = 0usize;
    let mut pending_space = false;
    for ch in raw.chars() {
        if ch.is_whitespace() {
            if count > 0 {
                pending_space = true;
            }
            continue;
        }
        if ch.is_control() || is_bidi_control(ch) {
            continue;
        }
        if pending_space {
            if count >= MAX_AUTH_ACCOUNT_NAME_CHARS {
                break;
            }
            output.push(' ');
            count += 1;
            pending_space = false;
        }
        if count >= MAX_AUTH_ACCOUNT_NAME_CHARS {
            break;
        }
        output.push(ch);
        count += 1;
    }
    is_valid_auth_account_name(&output).then_some(output)
}

/// Converts a persisted record into the safe UI DTO.
pub fn status_from_record(record: YouTubeAuthRecord) -> YouTubeAuthStatus {
    YouTubeAuthStatus {
        connected: record.connected,
        connected_at: record.connected_at,
        account_name: record.account_name,
    }
}

/// Manageable YouTube authentication status marker.
#[derive(Clone)]
pub struct YouTubeAuthService {
    pool: SqlitePool,
    events: Arc<dyn EventEmitter>,
    transition_lock: Arc<tokio::sync::Mutex<()>>,
    account_name_provider: Arc<Mutex<Option<Arc<dyn YouTubeAccountNameProvider>>>>,
}

impl YouTubeAuthService {
    /// Creates the service over the shared SQLite pool and event emitter.
    pub fn new(pool: SqlitePool, events: Arc<dyn EventEmitter>) -> Self {
        Self {
            pool,
            events,
            transition_lock: Arc::new(tokio::sync::Mutex::new(())),
            account_name_provider: Arc::new(Mutex::new(None)),
        }
    }

    /// Installs/replaces the provider used to fetch the account display name.
    pub fn install_account_name_provider(&self, provider: Arc<dyn YouTubeAccountNameProvider>) {
        match self.account_name_provider.lock() {
            Ok(mut guard) => *guard = Some(provider),
            Err(poisoned) => *poisoned.into_inner() = Some(provider),
        }
    }

    fn account_name_provider(&self) -> Option<Arc<dyn YouTubeAccountNameProvider>> {
        match self.account_name_provider.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    /// Current persisted connection status.
    pub async fn status(&self) -> Result<YouTubeAuthStatus, YouTubeAuthError> {
        let record = get_youtube_auth(&self.pool).await?;
        Ok(status_from_record(record))
    }

    /// Marks the account connected after official YouTube sign-in completed.
    ///
    /// Idempotent: if already connected, the original timestamp and any stored
    /// display name are preserved and no duplicate event is emitted.
    pub async fn mark_connected(&self) -> Result<YouTubeAuthStatus, YouTubeAuthError> {
        let _guard = self.transition_lock.lock().await;
        let current = get_youtube_auth(&self.pool).await?;
        if current.connected {
            return Ok(status_from_record(current));
        }

        let connected_at = utc_now();
        let record = set_youtube_auth(&self.pool, true, Some(&connected_at)).await?;
        let status = status_from_record(record);
        self.emit_status(&status);
        Ok(status)
    }

    /// Fetches and persists the signed-in account's display name.
    ///
    /// Does nothing (and never reads cookies) while disconnected or when no
    /// provider is installed. Provider failures are logged by safe category
    /// only and leave the connection status untouched, so the account card
    /// safely falls back to its generic title. An updated name emits one
    /// sanitized `youtube://auth` status event; an unchanged name emits none.
    pub async fn refresh_account_name(&self) -> Result<YouTubeAuthStatus, YouTubeAuthError> {
        let Some(provider) = self.account_name_provider() else {
            return self.status().await;
        };
        let current = get_youtube_auth(&self.pool).await?;
        if !current.connected {
            return Ok(status_from_record(current));
        }

        let fetched = match provider.fetch_account_name().await {
            Ok(name) => name.and_then(|raw| sanitize_account_name(&raw)),
            Err(error) => {
                tracing::warn!(
                    category = error.category(),
                    "failed to fetch YouTube account display name"
                );
                None
            }
        };
        let Some(name) = fetched else {
            return Ok(status_from_record(current));
        };

        let _guard = self.transition_lock.lock().await;
        let latest = get_youtube_auth(&self.pool).await?;
        if !latest.connected {
            return Ok(status_from_record(latest));
        }
        if latest.account_name.as_deref() == Some(name.as_str()) {
            return Ok(status_from_record(latest));
        }
        let record = set_youtube_auth_account_name(&self.pool, Some(&name)).await?;
        let status = status_from_record(record);
        self.emit_status(&status);
        Ok(status)
    }

    /// Marks the account disconnected and clears the stored timestamp/name.
    ///
    /// Callers are responsible for clearing the WebView browsing data first
    /// (or alongside) so local session cookies are removed as well.
    pub async fn disconnect(&self) -> Result<YouTubeAuthStatus, YouTubeAuthError> {
        let _guard = self.transition_lock.lock().await;
        let record = set_youtube_auth(&self.pool, false, None).await?;
        let status = status_from_record(record);
        self.emit_status(&status);
        Ok(status)
    }

    /// Re-emits the current persisted status without changing it.
    ///
    /// Used when the sign-in window closes before completion so the UI can
    /// leave its pending state without reading any credentials.
    pub async fn emit_current_status(&self) -> Result<YouTubeAuthStatus, YouTubeAuthError> {
        let status = self.status().await?;
        self.emit_status(&status);
        Ok(status)
    }

    fn emit_status(&self, status: &YouTubeAuthStatus) {
        if self
            .events
            .emit_youtube_auth_state(&YouTubeAuthStateEvent {
                status: status.clone(),
            })
            .is_err()
        {
            tracing::warn!(
                event = EVENT_YOUTUBE_AUTH_STATE,
                "failed to emit YouTube authentication status"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::app::events::AppEvent;
    use crate::app::events::test_support::RecordingEmitter;
    use crate::database::initialize_in_memory;

    struct FakeNameProvider {
        result: Result<Option<String>, AccountNameError>,
        calls: AtomicUsize,
    }

    impl FakeNameProvider {
        fn new(result: Result<Option<String>, AccountNameError>) -> Self {
            Self {
                result,
                calls: AtomicUsize::new(0),
            }
        }
    }

    impl YouTubeAccountNameProvider for FakeNameProvider {
        fn fetch_account_name(&self) -> AccountNameFuture<'_> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let result = self.result.clone();
            Box::pin(async move { result })
        }
    }

    async fn service() -> (YouTubeAuthService, Arc<RecordingEmitter>, SqlitePool) {
        let pool = initialize_in_memory().await.unwrap();
        let emitter = Arc::new(RecordingEmitter::new());
        let events: Arc<dyn EventEmitter> = emitter.clone();
        let service = YouTubeAuthService::new(pool.clone(), events);
        (service, emitter, pool)
    }

    #[tokio::test]
    async fn fresh_status_is_disconnected_without_events() {
        let (service, emitter, _) = service().await;
        assert_eq!(
            service.status().await.unwrap(),
            YouTubeAuthStatus::default()
        );
        assert!(emitter.take().is_empty());
        assert!(!service.emit_current_status().await.unwrap().connected);
        let events = emitter.take();
        assert_eq!(events.len(), 1);
        match &events[0] {
            AppEvent::YouTubeAuth(event) => {
                assert!(!event.status.connected);
                assert_eq!(event.status.connected_at, None);
                assert_eq!(event.status.account_name, None);
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[tokio::test]
    async fn mark_connected_persists_timestamp_emits_once_and_survives_restart() {
        let (service, emitter, pool) = service().await;
        let first = service.mark_connected().await.unwrap();
        assert!(first.connected);
        assert_eq!(first.account_name, None);
        let timestamp = first.connected_at.clone().expect("connected timestamp");
        assert!(timestamp.ends_with('Z'));
        assert!(timestamp.len() <= fetchly_shared::MAX_AUTH_TIMESTAMP_LEN);

        let events = emitter.take();
        assert_eq!(events.len(), 1);
        match &events[0] {
            AppEvent::YouTubeAuth(event) => assert_eq!(event.status, first),
            other => panic!("unexpected event: {other:?}"),
        }

        let again = service.mark_connected().await.unwrap();
        assert_eq!(again, first);
        assert!(
            emitter.take().is_empty(),
            "idempotent connect emits no duplicate"
        );

        let events: Arc<dyn EventEmitter> = Arc::new(RecordingEmitter::new());
        let restarted = YouTubeAuthService::new(pool, events);
        assert_eq!(restarted.status().await.unwrap(), first);
    }

    #[tokio::test]
    async fn refresh_account_name_fetches_only_when_connected_and_sanitizes() {
        let (service, emitter, pool) = service().await;
        let provider = Arc::new(FakeNameProvider::new(Ok(Some(
            "  Sami \n\tCreator  ".into(),
        ))));
        service.install_account_name_provider(provider.clone());

        // Disconnected: no cookie/name provider read, no state change.
        assert_eq!(
            service.refresh_account_name().await.unwrap(),
            YouTubeAuthStatus::default()
        );
        assert_eq!(provider.calls.load(Ordering::SeqCst), 0);
        assert!(emitter.take().is_empty());

        service.mark_connected().await.unwrap();
        let _ = emitter.take();
        let with_name = service.refresh_account_name().await.unwrap();
        assert_eq!(with_name.account_name.as_deref(), Some("Sami Creator"));
        assert_eq!(provider.calls.load(Ordering::SeqCst), 1);
        let events = emitter.take();
        assert_eq!(events.len(), 1);
        match &events[0] {
            AppEvent::YouTubeAuth(event) => assert_eq!(event.status, with_name),
            other => panic!("unexpected event: {other:?}"),
        }
        assert_eq!(service.status().await.unwrap(), with_name);

        // Same fetched name is idempotent and emits nothing.
        assert_eq!(service.refresh_account_name().await.unwrap(), with_name);
        assert_eq!(provider.calls.load(Ordering::SeqCst), 2);
        assert!(emitter.take().is_empty());

        // Disconnect clears the stored display name; reconnect starts empty.
        let disconnected = service.disconnect().await.unwrap();
        assert_eq!(disconnected, YouTubeAuthStatus::default());
        let _ = emitter.take();
        let reconnected = service.mark_connected().await.unwrap();
        assert_eq!(reconnected.account_name, None);
        let _ = emitter.take();
        assert_eq!(
            service.refresh_account_name().await.unwrap().account_name,
            Some("Sami Creator".into())
        );
        assert_eq!(
            get_youtube_auth(&pool)
                .await
                .unwrap()
                .account_name
                .as_deref(),
            Some("Sami Creator")
        );
    }

    #[tokio::test]
    async fn account_name_provider_failures_and_invalid_names_keep_generic_state() {
        let (service, emitter, _) = service().await;
        let provider = Arc::new(FakeNameProvider::new(Err(AccountNameError::NoCookies)));
        service.install_account_name_provider(provider);
        let connected = service.mark_connected().await.unwrap();
        let _ = emitter.take();

        assert_eq!(service.refresh_account_name().await.unwrap(), connected);
        assert!(emitter.take().is_empty());

        let unsafe_provider = Arc::new(FakeNameProvider::new(Ok(Some("\u{202E}\u{0000}".into()))));
        service.install_account_name_provider(unsafe_provider);
        assert_eq!(service.refresh_account_name().await.unwrap(), connected);
        assert!(emitter.take().is_empty());
        assert_eq!(service.status().await.unwrap().account_name, None);
    }

    #[test]
    fn sanitize_account_name_collapses_controls_and_bounds_length() {
        assert_eq!(
            sanitize_account_name("  Sami   Creator  ").as_deref(),
            Some("Sami Creator")
        );
        assert_eq!(
            sanitize_account_name("قناة\u{202E} سامي\nالتعليمية").as_deref(),
            Some("قناة سامي التعليمية")
        );
        assert_eq!(sanitize_account_name("\u{200F}\u{0000} \n\t"), None);
        let long = format!("{}   tail", "a".repeat(MAX_AUTH_ACCOUNT_NAME_CHARS));
        let sanitized = sanitize_account_name(&long).unwrap();
        assert_eq!(sanitized.chars().count(), MAX_AUTH_ACCOUNT_NAME_CHARS);
        assert!(is_valid_auth_account_name(&sanitized));
    }

    #[tokio::test]
    async fn disconnect_clears_timestamp_and_emits_disconnected_state() {
        let (service, emitter, pool) = service().await;
        service.mark_connected().await.unwrap();
        service.disconnect().await.unwrap();
        let _ = emitter.take();
        service.mark_connected().await.unwrap();
        let provider = Arc::new(FakeNameProvider::new(Ok(Some("Sami Creator".into()))));
        service.install_account_name_provider(provider);
        service.refresh_account_name().await.unwrap();
        let _ = emitter.take();

        let disconnected = service.disconnect().await.unwrap();
        assert_eq!(disconnected, YouTubeAuthStatus::default());
        let events = emitter.take();
        assert_eq!(events.len(), 1);
        match &events[0] {
            AppEvent::YouTubeAuth(event) => assert_eq!(event.status, disconnected),
            other => panic!("unexpected event: {other:?}"),
        }
        assert_eq!(
            get_youtube_auth(&pool).await.unwrap(),
            YouTubeAuthRecord::default()
        );
    }

    #[tokio::test]
    async fn database_failures_map_to_safe_error() {
        let (service, _emitter, pool) = service().await;
        pool.close().await;
        let error = service.status().await.unwrap_err();
        assert_eq!(error.category(), "database");
    }
}
