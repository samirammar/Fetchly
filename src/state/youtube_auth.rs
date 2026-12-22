//! Reactive YouTube authentication store shared by Watch, Settings, and the
//! sidebar account card (T-806, T-808, D-071).
//!
//! The store loads the non-secret status flag and optional sanitized display
//! name through `youtube_auth_*` commands and listens to the `youtube://auth`
//! event. Sign-in itself happens in the official Google/YouTube WebView
//! window; no credentials or cookies are handled here.

#![allow(dead_code)]

use fetchly_shared::{ApiError, YouTubeAuthStatus, is_valid_auth_account_name};
use leptos::prelude::*;
use leptos::reactive::owner::LocalStorage;
use leptos::task::spawn_local;

use crate::i18n::MessageKey;
use crate::ipc::{self, YouTubeAuthEventSubscription};

/// Pure feedback for an authoritative auth status event.
///
/// Returns `(pending, notice_key)`: pending is always cleared, a connected
/// status shows the connected notice, and closing/disconnecting without a
/// connection while pending shows the not-completed notice.
pub fn auth_event_feedback(
    was_pending: bool,
    status: &YouTubeAuthStatus,
) -> (bool, Option<MessageKey>) {
    let notice = if status.connected {
        Some(MessageKey::SettingsYouTubeAccountConnectedNotice)
    } else if was_pending {
        Some(MessageKey::SettingsYouTubeAccountNotCompleted)
    } else {
        None
    };
    (false, notice)
}

/// Whether a connected status still needs its account display name fetched.
pub fn should_refresh_account_name(status: &YouTubeAuthStatus) -> bool {
    status.connected
        && status
            .account_name
            .as_deref()
            .is_none_or(|name| !is_valid_auth_account_name(name))
}

/// Copyable reactive store for YouTube authentication state.
#[derive(Clone, Copy)]
pub struct YouTubeAuthStore {
    status: RwSignal<YouTubeAuthStatus>,
    loading: RwSignal<bool>,
    pending: RwSignal<bool>,
    notice: RwSignal<Option<MessageKey>>,
    error: RwSignal<Option<ApiError>>,
    generation: RwSignal<u64>,
    profile_generation: RwSignal<u64>,
    profile_in_flight: RwSignal<bool>,
    started: RwSignal<bool>,
}

impl Default for YouTubeAuthStore {
    fn default() -> Self {
        Self::new()
    }
}

impl YouTubeAuthStore {
    /// Creates a disconnected store; call [`Self::start`] once in the app root.
    pub fn new() -> Self {
        Self {
            status: RwSignal::new(YouTubeAuthStatus::default()),
            loading: RwSignal::new(true),
            pending: RwSignal::new(false),
            notice: RwSignal::new(None),
            error: RwSignal::new(None),
            generation: RwSignal::new(0),
            profile_generation: RwSignal::new(0),
            profile_in_flight: RwSignal::new(false),
            started: RwSignal::new(false),
        }
    }

    /// Reactive non-secret connection status.
    pub fn status(&self) -> ReadSignal<YouTubeAuthStatus> {
        self.status.read_only()
    }

    /// Reactive connected boolean.
    pub fn connected(&self) -> Signal<bool> {
        let status = self.status;
        Signal::derive(move || status.get().connected)
    }

    /// Whether the initial/status request is in flight.
    pub fn loading(&self) -> ReadSignal<bool> {
        self.loading.read_only()
    }

    /// Whether the official sign-in window is awaiting completion.
    pub fn pending(&self) -> ReadSignal<bool> {
        self.pending.read_only()
    }

    /// Last safe notice key (sign-in opened/not completed/connected/disconnected).
    pub fn notice(&self) -> ReadSignal<Option<MessageKey>> {
        self.notice.read_only()
    }

    /// Last safe API error from a status/connect/disconnect command.
    pub fn error(&self) -> ReadSignal<Option<ApiError>> {
        self.error.read_only()
    }

    /// Starts the initial status load and keeps the event subscription alive
    /// for the app lifetime. Idempotent per store.
    pub fn start(self) {
        if self.started.get_untracked() {
            return;
        }
        self.started.set(true);
        self.load_status();

        let subscription_slot: StoredValue<Option<YouTubeAuthEventSubscription>, LocalStorage> =
            StoredValue::new_local(None);
        spawn_local(async move {
            if let Ok(subscription) = ipc::subscribe_youtube_auth_events(move |event| {
                self.apply_event(event.status);
            })
            .await
            {
                subscription_slot.update_value(|slot| *slot = Some(subscription));
            }
        });
    }

    /// Manually retries loading the persisted status.
    pub fn refresh(self) {
        self.load_status();
    }

    fn load_status(self) {
        let sequence = self.generation.get_untracked().saturating_add(1);
        self.generation.set(sequence);
        self.loading.set(true);
        self.error.set(None);
        spawn_local(async move {
            let result = ipc::youtube_auth_status().await;
            if self.generation.get_untracked() != sequence {
                return;
            }
            match result {
                Ok(status) => {
                    let refresh_profile = should_refresh_account_name(&status);
                    self.status.set(status);
                    self.loading.set(false);
                    self.apply_profile_refresh_flag(refresh_profile);
                }
                Err(error) => {
                    self.error.set(Some(error));
                    self.loading.set(false);
                }
            }
        });
    }

    /// Applies one authoritative status event, invalidating stale loads and
    /// clearing the pending sign-in state.
    pub fn apply_event(self, next: YouTubeAuthStatus) {
        let was_pending = self.pending.get_untracked();
        self.generation.update(|generation| {
            *generation = generation.saturating_add(1);
        });
        let (pending, notice) = auth_event_feedback(was_pending, &next);
        let refresh_profile = should_refresh_account_name(&next);
        self.loading.set(false);
        self.status.set(next);
        self.pending.set(pending);
        self.error.set(None);
        match notice {
            Some(notice) => self.notice.set(Some(notice)),
            None => {
                // Clear stale connected notices after a disconnect event, but
                // keep an explicit disconnected notice if the command result
                // already arrived before this event.
                if !matches!(
                    self.notice.get_untracked(),
                    Some(MessageKey::SettingsYouTubeAccountDisconnectedNotice)
                ) {
                    self.notice.set(None);
                }
            }
        }
        self.apply_profile_refresh_flag(refresh_profile);
    }

    fn apply_profile_refresh_flag(self, refresh: bool) {
        if refresh {
            self.refresh_profile();
        } else {
            self.reset_profile_refresh();
        }
    }

    fn reset_profile_refresh(self) {
        self.profile_generation.update(|generation| {
            *generation = generation.saturating_add(1);
        });
        self.profile_in_flight.set(false);
    }

    /// Fetches the signed-in account display name at most once in flight.
    /// Failures are silent so the card keeps its generic title.
    fn refresh_profile(self) {
        if self.profile_in_flight.get_untracked() {
            return;
        }
        let token = self.profile_generation.get_untracked().saturating_add(1);
        self.profile_generation.set(token);
        self.profile_in_flight.set(true);
        spawn_local(async move {
            let result = ipc::youtube_auth_refresh_account().await;
            if self.profile_generation.get_untracked() != token {
                return;
            }
            self.profile_in_flight.set(false);
            if let Ok(next) = result
                && self.status.get_untracked().connected
                && next.connected
            {
                self.status.set(next);
            }
        });
    }

    /// Opens the official YouTube sign-in window (or reports already connected).
    pub fn connect(self) {
        if self.pending.get_untracked() {
            return;
        }
        self.error.set(None);
        self.notice.set(None);
        self.pending.set(true);
        let sequence = self.generation.get_untracked().saturating_add(1);
        self.generation.set(sequence);
        spawn_local(async move {
            let result = ipc::youtube_auth_connect().await;
            if self.generation.get_untracked() != sequence {
                return;
            }
            match result {
                Ok(status) => {
                    let connected = status.connected;
                    let refresh_profile = should_refresh_account_name(&status);
                    self.status.set(status);
                    self.pending.set(false);
                    if connected {
                        self.notice
                            .set(Some(MessageKey::SettingsYouTubeAccountConnectedNotice));
                    } else {
                        self.notice
                            .set(Some(MessageKey::SettingsYouTubeAccountOpened));
                    }
                    self.apply_profile_refresh_flag(refresh_profile);
                }
                Err(error) => {
                    self.pending.set(false);
                    self.error.set(Some(error));
                }
            }
        });
    }

    /// Disconnects the account and clears the app WebView's local session.
    pub fn disconnect(self) {
        if self.pending.get_untracked() {
            return;
        }
        self.error.set(None);
        let sequence = self.generation.get_untracked().saturating_add(1);
        self.generation.set(sequence);
        spawn_local(async move {
            let result = ipc::youtube_auth_disconnect().await;
            match result {
                Ok(status) => {
                    // The core emits a disconnected status event before the
                    // command returns; apply_event may already have applied
                    // it. Always record the final status and user feedback.
                    self.status.set(status);
                    self.pending.set(false);
                    self.reset_profile_refresh();
                    self.notice
                        .set(Some(MessageKey::SettingsYouTubeAccountDisconnectedNotice));
                }
                Err(error) => {
                    if self.generation.get_untracked() == sequence {
                        self.error.set(Some(error));
                    }
                }
            }
        });
    }

    /// Clears the last auth action error.
    pub fn dismiss_error(self) {
        self.error.set(None);
    }

    /// Clears the last auth notice.
    pub fn dismiss_notice(self) {
        self.notice.set(None);
    }
}

/// Reads the shared auth store from context (defaults to a disconnected store
/// when rendered in isolation by tests).
pub fn use_youtube_auth_store() -> YouTubeAuthStore {
    use_context::<YouTubeAuthStore>().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_feedback_clears_pending_and_selects_safe_notice() {
        let connected = YouTubeAuthStatus {
            connected: true,
            connected_at: Some("2026-12-22T14:00:00.000Z".into()),
            account_name: Some("Sami Creator".into()),
        };
        assert_eq!(
            auth_event_feedback(false, &connected),
            (
                false,
                Some(MessageKey::SettingsYouTubeAccountConnectedNotice)
            )
        );
        assert_eq!(
            auth_event_feedback(true, &YouTubeAuthStatus::default()),
            (false, Some(MessageKey::SettingsYouTubeAccountNotCompleted))
        );
        assert_eq!(
            auth_event_feedback(false, &YouTubeAuthStatus::default()),
            (false, None)
        );
    }

    #[test]
    fn account_name_refresh_is_requested_only_for_connected_status_without_name() {
        let connected_without_name = YouTubeAuthStatus {
            connected: true,
            connected_at: Some("2026-12-22T14:00:00.000Z".into()),
            account_name: None,
        };
        assert!(should_refresh_account_name(&connected_without_name));
        let connected_with_name = YouTubeAuthStatus {
            account_name: Some("Sami Creator".into()),
            ..connected_without_name.clone()
        };
        assert!(!should_refresh_account_name(&connected_with_name));
        assert!(!should_refresh_account_name(&YouTubeAuthStatus::default()));
        let connected_with_invalid_name = YouTubeAuthStatus {
            account_name: Some("bad\u{202E}name".into()),
            ..connected_without_name
        };
        assert!(should_refresh_account_name(&connected_with_invalid_name));
    }
}
