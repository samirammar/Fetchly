//! Structured core-to-UI event emission helpers (T-105).
//!
//! Event names and payload wrappers live in `fetchly_shared::events` and are
//! the fixed contract with the UI. Services emit through the [`EventEmitter`]
//! trait so they can be tested with a recording emitter and stay independent
//! of Tauri. [`TauriEventEmitter`] forwards to Tauri's `Emitter` API in the
//! running app.

use fetchly_shared::{
    DownloadProgressEvent, DownloadStateEvent, EVENT_DOWNLOAD_PROGRESS, EVENT_DOWNLOAD_STATE,
    EVENT_PLAYLIST_SUMMARY, EVENT_YOUTUBE_AUTH_STATE, PlaylistSummaryEvent, YouTubeAuthStateEvent,
};
use tauri::{AppHandle, Emitter, Runtime};

/// Error returned when a structured event cannot be delivered to the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EventError {
    /// The Tauri emitter rejected the event (for example after shutdown).
    #[error("failed to emit event `{event}`")]
    Emit {
        /// Fixed event name that failed.
        event: &'static str,
    },
}

/// One structured event defined by the shared core/UI contract.
#[derive(Debug, Clone, PartialEq)]
pub enum AppEvent {
    /// Download progress update (`download://progress`).
    DownloadProgress(DownloadProgressEvent),
    /// Download job state or persisted summary snapshot (`download://state`).
    DownloadState(Box<DownloadStateEvent>),
    /// Playlist download group aggregate summary (`playlist://summary`).
    PlaylistSummary(PlaylistSummaryEvent),
    /// YouTube authentication status changes (`youtube://auth`).
    YouTubeAuth(YouTubeAuthStateEvent),
}

impl AppEvent {
    /// Fixed wire event name.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::DownloadProgress(_) => EVENT_DOWNLOAD_PROGRESS,
            Self::DownloadState(_) => EVENT_DOWNLOAD_STATE,
            Self::PlaylistSummary(_) => EVENT_PLAYLIST_SUMMARY,
            Self::YouTubeAuth(_) => EVENT_YOUTUBE_AUTH_STATE,
        }
    }
}

/// Sink for structured core-to-UI events.
///
/// Services depend on this trait rather than `AppHandle`, keeping them
/// testable and independent of the Tauri runtime.
pub trait EventEmitter: Send + Sync {
    /// Emits one structured event.
    fn emit(&self, event: &AppEvent) -> Result<(), EventError>;

    /// Emits a throttled download progress update.
    fn emit_download_progress(&self, payload: &DownloadProgressEvent) -> Result<(), EventError> {
        self.emit(&AppEvent::DownloadProgress(payload.clone()))
    }

    /// Emits an updated download job snapshot.
    fn emit_download_state(&self, payload: &DownloadStateEvent) -> Result<(), EventError> {
        self.emit(&AppEvent::DownloadState(Box::new(payload.clone())))
    }

    /// Emits an aggregate playlist summary update.
    fn emit_playlist_summary(&self, payload: &PlaylistSummaryEvent) -> Result<(), EventError> {
        self.emit(&AppEvent::PlaylistSummary(payload.clone()))
    }

    /// Emits an updated YouTube authentication status.
    fn emit_youtube_auth_state(&self, payload: &YouTubeAuthStateEvent) -> Result<(), EventError> {
        self.emit(&AppEvent::YouTubeAuth(payload.clone()))
    }
}

/// Production emitter backed by Tauri's `Emitter` implementation.
pub struct TauriEventEmitter<R: Runtime> {
    handle: AppHandle<R>,
}

impl<R: Runtime> TauriEventEmitter<R> {
    /// Creates an emitter for `handle`.
    pub fn new(handle: AppHandle<R>) -> Self {
        Self { handle }
    }
}

impl<R: Runtime> EventEmitter for TauriEventEmitter<R> {
    fn emit(&self, event: &AppEvent) -> Result<(), EventError> {
        let result = match event {
            AppEvent::DownloadProgress(payload) => {
                self.handle.emit(EVENT_DOWNLOAD_PROGRESS, payload.clone())
            }
            AppEvent::DownloadState(payload) => {
                self.handle.emit(EVENT_DOWNLOAD_STATE, payload.clone())
            }
            AppEvent::PlaylistSummary(payload) => {
                self.handle.emit(EVENT_PLAYLIST_SUMMARY, payload.clone())
            }
            AppEvent::YouTubeAuth(payload) => {
                self.handle.emit(EVENT_YOUTUBE_AUTH_STATE, payload.clone())
            }
        };
        result.map_err(|_| {
            let event = event.name();
            tracing::warn!(event, "failed to emit core event to UI");
            EventError::Emit { event }
        })
    }
}

/// Emitter that discards events; useful for tests and headless contexts.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopEventEmitter;

impl EventEmitter for NoopEventEmitter {
    fn emit(&self, _event: &AppEvent) -> Result<(), EventError> {
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::sync::Mutex;

    use super::*;

    /// Captures emitted events for assertions in unit tests.
    #[derive(Default)]
    pub(crate) struct RecordingEmitter {
        events: Mutex<Vec<AppEvent>>,
    }

    impl RecordingEmitter {
        pub(crate) fn new() -> Self {
            Self::default()
        }

        pub(crate) fn take(&self) -> Vec<AppEvent> {
            std::mem::take(&mut *self.events.lock().expect("recording emitter lock"))
        }
    }

    impl EventEmitter for RecordingEmitter {
        fn emit(&self, event: &AppEvent) -> Result<(), EventError> {
            self.events
                .lock()
                .expect("recording emitter lock")
                .push(event.clone());
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use fetchly_shared::{
        DownloadJob, DownloadStatus, FormatPreset, PlaylistSummary, YouTubeAuthStatus,
    };

    use super::test_support::RecordingEmitter;
    use super::*;

    fn progress_event() -> DownloadProgressEvent {
        DownloadProgressEvent {
            job_id: "job-1".into(),
            progress: Some(0.5),
            downloaded_bytes: Some(1024),
            total_bytes: Some(2048),
            total_bytes_estimate: None,
            speed_bps: Some(256),
            eta_seconds: Some(4),
            stage: None,
        }
    }

    fn state_event() -> DownloadStateEvent {
        DownloadStateEvent {
            job: DownloadJob {
                id: "job-1".into(),
                video_id: "dQw4w9WgXcQ".into(),
                playlist_id: None,
                playlist_index: None,
                title: "Example".into(),
                channel: None,
                duration_seconds: Some(213),
                preset: FormatPreset::Best,
                status: DownloadStatus::Running,
                progress: Some(0.5),
                downloaded_bytes: Some(1024),
                total_bytes: Some(2048),
                speed_bps: Some(256),
                eta_seconds: Some(4),
                dest_dir: None,
                file_path: None,
                error_code: None,
                error_message: None,
                retry_count: 0,
                created_at: "2026-12-21T00:00:00Z".into(),
                started_at: Some("2026-12-21T00:00:01Z".into()),
                finished_at: None,
            },
            reason: None,
        }
    }

    fn summary_event() -> PlaylistSummaryEvent {
        PlaylistSummaryEvent {
            summary: PlaylistSummary {
                playlist_id: "PL1".into(),
                title: None,
                total: 1,
                queued: 0,
                running: 1,
                paused: 0,
                completed: 0,
                failed: 0,
                canceled: 0,
                skipped: 0,
                overall_progress: Some(0.5),
                updated_at: "2026-12-21T00:00:02Z".into(),
            },
        }
    }

    fn auth_event() -> YouTubeAuthStateEvent {
        YouTubeAuthStateEvent {
            status: YouTubeAuthStatus {
                connected: true,
                connected_at: Some("2026-12-22T14:00:00.000Z".into()),
                account_name: Some("Sami Creator".into()),
            },
        }
    }

    #[test]
    fn app_event_names_match_the_fixed_shared_contract() {
        let progress = AppEvent::DownloadProgress(progress_event());
        let state = AppEvent::DownloadState(Box::new(state_event()));
        let summary = AppEvent::PlaylistSummary(summary_event());
        let auth = AppEvent::YouTubeAuth(auth_event());
        assert_eq!(progress.name(), EVENT_DOWNLOAD_PROGRESS);
        assert_eq!(state.name(), EVENT_DOWNLOAD_STATE);
        assert_eq!(summary.name(), EVENT_PLAYLIST_SUMMARY);
        assert_eq!(auth.name(), EVENT_YOUTUBE_AUTH_STATE);
        assert_eq!(progress.name(), "download://progress");
        assert_eq!(state.name(), "download://state");
        assert_eq!(summary.name(), "playlist://summary");
        assert_eq!(auth.name(), "youtube://auth");
    }

    #[test]
    fn trait_helpers_emit_exact_payloads_and_names() {
        let emitter = RecordingEmitter::new();
        let progress = progress_event();
        let state = state_event();
        let summary = summary_event();
        let auth = auth_event();

        emitter.emit_download_progress(&progress).unwrap();
        emitter.emit_download_state(&state).unwrap();
        emitter.emit_playlist_summary(&summary).unwrap();
        emitter.emit_youtube_auth_state(&auth).unwrap();

        let recorded = emitter.take();
        assert_eq!(
            recorded,
            vec![
                AppEvent::DownloadProgress(progress),
                AppEvent::DownloadState(Box::new(state)),
                AppEvent::PlaylistSummary(summary),
                AppEvent::YouTubeAuth(auth),
            ]
        );
        assert!(emitter.take().is_empty());
    }

    #[test]
    fn noop_emitter_accepts_all_event_kinds() {
        let emitter = NoopEventEmitter;
        assert!(emitter.emit_download_progress(&progress_event()).is_ok());
        assert!(emitter.emit_download_state(&state_event()).is_ok());
        assert!(emitter.emit_playlist_summary(&summary_event()).is_ok());
        assert!(emitter.emit_youtube_auth_state(&auth_event()).is_ok());
        assert_eq!(
            EventError::Emit {
                event: EVENT_DOWNLOAD_STATE
            }
            .to_string(),
            "failed to emit event `download://state`"
        );
    }
}
