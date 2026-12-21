//! Pure playlist loading state machine for the playlist panel (T-207).
//!
//! Mirrors the T-206 watch metadata state machine: every playlist target or
//! retry gets a monotonic request ID so late responses for a previously
//! selected playlist are discarded and can never overwrite the active
//! playlist. Free of DOM/async dependencies for host unit tests.

use fetchly_shared::ApiError;
use fetchly_shared::media::PlaylistInfo;

use crate::app::router::is_valid_playlist_route_id;

/// A playlist metadata fetch request with its monotonic race-tracking ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistRequest {
    /// Validated playlist ID to fetch.
    pub playlist_id: String,
    /// Monotonic generation ID used to discard stale responses.
    pub request_id: u64,
}

/// State of the playlist panel's metadata fetch for the active playlist.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PlaylistLoadState {
    /// No playlist selected (bare `#/playlist` or no watch `list` context).
    #[default]
    NoPlaylist,
    /// Metadata request in flight for `playlist_id`.
    Loading {
        /// Requested validated playlist ID.
        playlist_id: String,
        /// Generation ID of the in-flight request.
        request_id: u64,
    },
    /// Playlist metadata loaded successfully.
    Ready {
        /// Requested validated playlist ID.
        playlist_id: String,
        /// Generation ID that produced this data.
        request_id: u64,
        /// Flat playlist metadata from the core.
        info: PlaylistInfo,
    },
    /// Playlist metadata loading failed with a safe API error.
    Error {
        /// Requested validated playlist ID.
        playlist_id: String,
        /// Generation ID that produced this error.
        request_id: u64,
        /// UI-safe error from the core or IPC wrapper.
        error: ApiError,
    },
}

impl PlaylistLoadState {
    /// Playlist ID this state belongs to, if any.
    pub fn playlist_id(&self) -> Option<&str> {
        match self {
            Self::NoPlaylist => None,
            Self::Loading { playlist_id, .. }
            | Self::Ready { playlist_id, .. }
            | Self::Error { playlist_id, .. } => Some(playlist_id),
        }
    }

    /// Whether a playlist metadata request is currently in flight.
    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading { .. })
    }
}

/// Pure state machine for playlist metadata loading, playlist switching, and
/// retries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistStateMachine {
    next_request_id: u64,
    state: PlaylistLoadState,
}

impl Default for PlaylistStateMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl PlaylistStateMachine {
    /// Creates an idle state machine (no playlist selected).
    pub fn new() -> Self {
        Self {
            next_request_id: 0,
            state: PlaylistLoadState::NoPlaylist,
        }
    }

    /// Current load state.
    pub fn state(&self) -> &PlaylistLoadState {
        &self.state
    }

    /// Applies a route playlist target.
    ///
    /// Returns a new request when the target differs from the current state's
    /// playlist. Re-selecting the same target keeps the current state (and any
    /// in-flight request). Selecting `None` (or an invalid ID defensively)
    /// resets to [`PlaylistLoadState::NoPlaylist`] and invalidates in-flight
    /// work.
    pub fn select_playlist(&mut self, target: Option<&str>) -> Option<PlaylistRequest> {
        let target = target.filter(|playlist_id| is_valid_playlist_route_id(playlist_id));
        if self.state.playlist_id() == target {
            return None;
        }
        self.next_request_id = self.next_request_id.saturating_add(1);
        match target {
            Some(playlist_id) => {
                let request_id = self.next_request_id;
                let playlist_id = playlist_id.to_string();
                self.state = PlaylistLoadState::Loading {
                    playlist_id: playlist_id.clone(),
                    request_id,
                };
                Some(PlaylistRequest {
                    playlist_id,
                    request_id,
                })
            }
            None => {
                self.state = PlaylistLoadState::NoPlaylist;
                None
            }
        }
    }

    /// Starts a fresh request for the currently selected playlist (Retry).
    pub fn retry(&mut self) -> Option<PlaylistRequest> {
        let playlist_id = self.state.playlist_id()?.to_string();
        self.next_request_id = self.next_request_id.saturating_add(1);
        let request_id = self.next_request_id;
        self.state = PlaylistLoadState::Loading {
            playlist_id: playlist_id.clone(),
            request_id,
        };
        Some(PlaylistRequest {
            playlist_id,
            request_id,
        })
    }

    /// Applies a fetch completion. Returns `true` only when the completion
    /// belongs to the active in-flight request; stale completions leave the
    /// state untouched and return `false`.
    pub fn complete(&mut self, request_id: u64, result: Result<PlaylistInfo, ApiError>) -> bool {
        let playlist_id = match &self.state {
            PlaylistLoadState::Loading {
                playlist_id,
                request_id: active,
            } if *active == request_id => playlist_id.clone(),
            _ => return false,
        };

        match result {
            Ok(info) if info.id == playlist_id => {
                self.state = PlaylistLoadState::Ready {
                    playlist_id,
                    request_id,
                    info,
                };
            }
            Ok(_) => {
                // Defensive: the core adapter verifies the requested ID, but a
                // mismatched payload must never be shown as this playlist.
                self.state = PlaylistLoadState::Error {
                    playlist_id,
                    request_id,
                    error: ApiError::new(fetchly_shared::ErrorCode::EngineParseError),
                };
            }
            Err(error) => {
                self.state = PlaylistLoadState::Error {
                    playlist_id,
                    request_id,
                    error,
                };
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use fetchly_shared::ErrorCode;
    use fetchly_shared::media::PlaylistEntry;

    use super::*;

    const FIRST: &str = "PLfetchlyTestSmall01";
    const SECOND: &str = "PLfetchlyTestSecond2";

    fn sample_info(id: &str) -> PlaylistInfo {
        PlaylistInfo {
            id: id.to_string(),
            title: "Sample".to_string(),
            channel: None,
            item_count: 1,
            entries: vec![PlaylistEntry {
                video_id: Some("dQw4w9WgXcQ".to_string()),
                index: 1,
                title: "Entry".to_string(),
                channel: None,
                duration_seconds: Some(19),
                available: true,
                unavailable_reason: None,
            }],
        }
    }

    #[test]
    fn loads_playlist_and_ignores_stale_completions() {
        let mut machine = PlaylistStateMachine::new();
        assert_eq!(machine.state(), &PlaylistLoadState::NoPlaylist);
        assert_eq!(machine.retry(), None);

        let first = machine.select_playlist(Some(FIRST)).unwrap();
        assert_eq!(first.request_id, 1);
        assert!(matches!(
            machine.state(),
            PlaylistLoadState::Loading { playlist_id, request_id: 1 } if playlist_id == FIRST
        ));
        assert_eq!(machine.select_playlist(Some(FIRST)), None);

        let second = machine.select_playlist(Some(SECOND)).unwrap();
        assert_eq!(second.request_id, 2);
        assert!(!machine.complete(1, Ok(sample_info(FIRST))));
        assert!(matches!(
            machine.state(),
            PlaylistLoadState::Loading { playlist_id, request_id: 2 } if playlist_id == SECOND
        ));

        assert!(machine.complete(2, Ok(sample_info(SECOND))));
        assert!(matches!(
            machine.state(),
            PlaylistLoadState::Ready { playlist_id, info, .. }
                if playlist_id == SECOND && info.id == SECOND
        ));
        assert!(!machine.complete(1, Err(ApiError::new(ErrorCode::Network))));
    }

    #[test]
    fn selecting_none_or_invalid_playlist_invalidates_inflight_requests() {
        let mut machine = PlaylistStateMachine::new();
        let request = machine.select_playlist(Some(FIRST)).unwrap();
        assert_eq!(machine.select_playlist(None), None);
        assert_eq!(machine.state(), &PlaylistLoadState::NoPlaylist);
        assert!(!machine.complete(request.request_id, Ok(sample_info(FIRST))));

        assert_eq!(machine.select_playlist(Some("short")), None);
        assert_eq!(machine.state(), &PlaylistLoadState::NoPlaylist);
    }

    #[test]
    fn error_state_supports_retry_with_new_generation() {
        let mut machine = PlaylistStateMachine::new();
        let first = machine.select_playlist(Some(FIRST)).unwrap();
        let error = ApiError::new(ErrorCode::PlaylistUnavailable);
        assert!(machine.complete(first.request_id, Err(error.clone())));
        assert_eq!(
            machine.state(),
            &PlaylistLoadState::Error {
                playlist_id: FIRST.to_string(),
                request_id: first.request_id,
                error,
            }
        );

        let retry = machine.retry().unwrap();
        assert_eq!(retry.playlist_id, FIRST);
        assert_eq!(retry.request_id, first.request_id + 1);
        assert!(machine.state().is_loading());
        assert!(!machine.complete(first.request_id, Ok(sample_info(FIRST))));
        assert!(machine.complete(retry.request_id, Ok(sample_info(FIRST))));
        assert!(matches!(machine.state(), PlaylistLoadState::Ready { .. }));
    }

    #[test]
    fn mismatched_playlist_id_completion_becomes_parse_error() {
        let mut machine = PlaylistStateMachine::new();
        let request = machine.select_playlist(Some(FIRST)).unwrap();
        assert!(machine.complete(request.request_id, Ok(sample_info(SECOND))));
        assert!(matches!(
            machine.state(),
            PlaylistLoadState::Error { error, .. } if error.code == ErrorCode::EngineParseError
        ));
    }
}
