//! Local YouTube authentication status service (T-806).
//!
//! The service owns only the non-secret connection flag persisted in SQLite
//! and the sanitized `youtube://auth` event. The actual YouTube login session
//! lives in the app WebView's browsing data store and is never read, exported,
//! or logged here. Authorized private-content downloads may hand only the
//! app's own WebView YouTube cookies to the local `yt-dlp` process through
//! `YouTubeSessionService` and a temporary `0600` cookie jar deleted after
//! each job (T-807); no credential values are ever logged or stored.

use std::sync::Arc;

use fetchly_shared::{EVENT_YOUTUBE_AUTH_STATE, YouTubeAuthStateEvent, YouTubeAuthStatus};
use sqlx::SqlitePool;

use crate::app::events::EventEmitter;
use crate::database::DatabaseError;
use crate::repositories::{YouTubeAuthRecord, get_youtube_auth, set_youtube_auth};

use super::download_manager::utc_now;

/// Safe errors returned by [`YouTubeAuthService`].
#[derive(Debug, thiserror::Error)]
pub enum YouTubeAuthError {
    /// Persisting or reading the non-secret flag failed.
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

/// Converts a persisted record into the safe UI DTO.
pub fn status_from_record(record: YouTubeAuthRecord) -> YouTubeAuthStatus {
    YouTubeAuthStatus {
        connected: record.connected,
        connected_at: record.connected_at,
    }
}

/// Manageable YouTube authentication status marker.
#[derive(Clone)]
pub struct YouTubeAuthService {
    pool: SqlitePool,
    events: Arc<dyn EventEmitter>,
    transition_lock: Arc<tokio::sync::Mutex<()>>,
}

impl YouTubeAuthService {
    /// Creates the service over the shared SQLite pool and event emitter.
    pub fn new(pool: SqlitePool, events: Arc<dyn EventEmitter>) -> Self {
        Self {
            pool,
            events,
            transition_lock: Arc::new(tokio::sync::Mutex::new(())),
        }
    }

    /// Current persisted connection status.
    pub async fn status(&self) -> Result<YouTubeAuthStatus, YouTubeAuthError> {
        let record = get_youtube_auth(&self.pool).await?;
        Ok(status_from_record(record))
    }

    /// Marks the account connected after official YouTube sign-in completed.
    ///
    /// Idempotent: if already connected, the original timestamp is preserved
    /// and no duplicate event is emitted.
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

    /// Marks the account disconnected and clears the stored timestamp.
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
    use super::*;
    use crate::app::events::AppEvent;
    use crate::app::events::test_support::RecordingEmitter;
    use crate::database::initialize_in_memory;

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
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[tokio::test]
    async fn mark_connected_persists_timestamp_emits_once_and_survives_restart() {
        let (service, emitter, pool) = service().await;
        let first = service.mark_connected().await.unwrap();
        assert!(first.connected);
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
    async fn disconnect_clears_timestamp_and_emits_disconnected_state() {
        let (service, emitter, pool) = service().await;
        service.mark_connected().await.unwrap();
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
