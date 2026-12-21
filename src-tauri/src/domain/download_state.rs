//! Pure download job state machine (T-303).
//!
//! The state machine is the single authority for job lifecycle transitions:
//!
//! ```text
//! queued ──► running ──► completed
//!   │           │  ├──► failed ──(retry, bounded retry_count)──► queued
//!   │           │  ├──► paused ──(resume)──────────────────────► queued
//!   │           │  └──► canceled
//!   └───────────┴──(cancel from queued/running/paused)─────────► canceled
//! ```
//!
//! Completed is absorbing (no action is allowed). Failed and canceled only allow
//! a bounded retry back to queued (incrementing `retry_count` is the caller's
//! responsibility; the state machine only validates the bound). Invalid actions
//! return [`DownloadStateError`], which maps safely to
//! [`ErrorCode::InvalidStateTransition`]. No I/O, database, or engine state is
//! touched here.

use fetchly_shared::{DownloadStatus, ErrorCode};

/// Default maximum number of manual retries per job.
pub const DEFAULT_MAX_RETRIES: u32 = 3;

/// A lifecycle action requested for a download job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DownloadAction {
    /// Scheduler picked a queued job and started running it.
    Start,
    /// The engine finished and the final file path was verified.
    Complete,
    /// The engine or a core pre-flight step failed.
    Fail,
    /// User requested a pause (process terminated, partial files kept).
    Pause,
    /// User requested resuming a paused job (re-enqueued with `--continue`).
    Resume,
    /// User requested canceling the job (process terminated, partials removed).
    Cancel,
    /// User requested retrying a failed/canceled job (bounded).
    Retry,
}

impl DownloadAction {
    /// All actions in deterministic order (for exhaustive tests/logs).
    pub const ALL: [Self; 7] = [
        Self::Start,
        Self::Complete,
        Self::Fail,
        Self::Pause,
        Self::Resume,
        Self::Cancel,
        Self::Retry,
    ];

    /// Stable snake_case action key for logs and safe details.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Complete => "complete",
            Self::Fail => "fail",
            Self::Pause => "pause",
            Self::Resume => "resume",
            Self::Cancel => "cancel",
            Self::Retry => "retry",
        }
    }

    /// Stable shared error code for a rejected transition.
    pub const fn error_code(self) -> ErrorCode {
        ErrorCode::InvalidStateTransition
    }
}

impl std::fmt::Display for DownloadAction {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Pure transition validation errors.
///
/// `Display` is static and contains only the enum/action names, never paths or
/// user input, so it is safe for UI details and sanitized logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DownloadStateError {
    /// The action is not allowed from the current status.
    #[error("download action `{action}` is not allowed from status `{from:?}`")]
    InvalidTransition {
        /// Status the job was in when the action was requested.
        from: DownloadStatus,
        /// Rejected action.
        action: DownloadAction,
    },
    /// Retry was requested after the bounded retry count was reached.
    #[error("download retry limit reached ({max_retries})")]
    RetryLimitReached {
        /// Maximum retries configured for the manager.
        max_retries: u32,
    },
}

impl DownloadStateError {
    /// Stable shared error code for safe `ApiError` mapping.
    pub const fn code(&self) -> ErrorCode {
        ErrorCode::InvalidStateTransition
    }

    /// Stable snake_case detail key for safe `ApiError::details`.
    pub const fn detail_key(&self) -> &'static str {
        match self {
            Self::InvalidTransition { .. } => "state",
            Self::RetryLimitReached { .. } => "retry",
        }
    }
}

/// Validates `action` against `from` and returns the resulting status.
///
/// `retry_count` is the number of retries already performed; a retry is allowed
/// while `retry_count < max_retries`. The returned status never mutates or
/// increments `retry_count`; the caller persists that change together with the
/// transition.
pub fn transition(
    from: DownloadStatus,
    action: DownloadAction,
    retry_count: u32,
    max_retries: u32,
) -> Result<DownloadStatus, DownloadStateError> {
    use DownloadAction as A;
    use DownloadStatus as S;

    let next = match (from, action) {
        (S::Queued, A::Start) => S::Running,
        (S::Running, A::Complete) => S::Completed,
        (S::Running, A::Fail) => S::Failed,
        (S::Queued | S::Running, A::Pause) => S::Paused,
        (S::Paused, A::Resume) => S::Queued,
        (S::Queued | S::Running | S::Paused, A::Cancel) => S::Canceled,
        (S::Failed | S::Canceled, A::Retry) => {
            if retry_count >= max_retries {
                return Err(DownloadStateError::RetryLimitReached { max_retries });
            }
            S::Queued
        }
        _ => {
            return Err(DownloadStateError::InvalidTransition { from, action });
        }
    };
    Ok(next)
}

/// Returns `true` when `action` is allowed from `from` under the retry bound.
pub fn can_transition(
    from: DownloadStatus,
    action: DownloadAction,
    retry_count: u32,
    max_retries: u32,
) -> bool {
    transition(from, action, retry_count, max_retries).is_ok()
}

/// Pure startup reconciliation rule (T-404): a job left `running` by a
/// previous application session becomes `paused` (interrupted by app
/// shutdown); every other status is left unchanged (`None`).
///
/// Startup reconciliation applies this rule without emitting events and
/// without auto-starting or auto-resuming any job.
pub const fn startup_reconcile_status(from: DownloadStatus) -> Option<DownloadStatus> {
    match from {
        DownloadStatus::Running => Some(DownloadStatus::Paused),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expected_transition(from: DownloadStatus, action: DownloadAction) -> Option<DownloadStatus> {
        use DownloadAction as A;
        use DownloadStatus as S;
        match (from, action) {
            (S::Queued, A::Start) => Some(S::Running),
            (S::Running, A::Complete) => Some(S::Completed),
            (S::Running, A::Fail) => Some(S::Failed),
            (S::Queued | S::Running, A::Pause) => Some(S::Paused),
            (S::Paused, A::Resume) => Some(S::Queued),
            (S::Queued | S::Running | S::Paused, A::Cancel) => Some(S::Canceled),
            (S::Failed | S::Canceled, A::Retry) => Some(S::Queued),
            _ => None,
        }
    }

    #[test]
    fn every_status_action_pair_matches_the_documented_transition_table() {
        let statuses = [
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Completed,
            DownloadStatus::Failed,
            DownloadStatus::Paused,
            DownloadStatus::Canceled,
        ];
        for status in statuses {
            for action in DownloadAction::ALL {
                let expected = expected_transition(status, action);
                let result = transition(status, action, 0, DEFAULT_MAX_RETRIES);
                match expected {
                    Some(next) => {
                        assert_eq!(result, Ok(next), "{status:?} + {action:?}");
                        assert!(can_transition(status, action, 0, DEFAULT_MAX_RETRIES));
                    }
                    None => {
                        assert_eq!(
                            result,
                            Err(DownloadStateError::InvalidTransition {
                                from: status,
                                action
                            }),
                            "{status:?} + {action:?} must be rejected"
                        );
                        assert!(!can_transition(status, action, 0, DEFAULT_MAX_RETRIES));
                    }
                }
            }
        }
    }

    #[test]
    fn queued_can_start_pause_or_cancel_but_not_complete_fail_resume_retry() {
        let queued = DownloadStatus::Queued;
        assert_eq!(
            transition(queued, DownloadAction::Start, 0, 3),
            Ok(DownloadStatus::Running)
        );
        assert_eq!(
            transition(queued, DownloadAction::Pause, 0, 3),
            Ok(DownloadStatus::Paused)
        );
        assert_eq!(
            transition(queued, DownloadAction::Cancel, 0, 3),
            Ok(DownloadStatus::Canceled)
        );
        for action in [
            DownloadAction::Complete,
            DownloadAction::Fail,
            DownloadAction::Resume,
            DownloadAction::Retry,
        ] {
            assert!(matches!(
                transition(queued, action, 0, 3),
                Err(DownloadStateError::InvalidTransition { .. })
            ));
        }
    }

    #[test]
    fn running_can_finish_fail_pause_or_cancel_but_not_restart_resume_or_retry() {
        let running = DownloadStatus::Running;
        assert_eq!(
            transition(running, DownloadAction::Complete, 0, 3),
            Ok(DownloadStatus::Completed)
        );
        assert_eq!(
            transition(running, DownloadAction::Fail, 0, 3),
            Ok(DownloadStatus::Failed)
        );
        assert_eq!(
            transition(running, DownloadAction::Pause, 0, 3),
            Ok(DownloadStatus::Paused)
        );
        assert_eq!(
            transition(running, DownloadAction::Cancel, 0, 3),
            Ok(DownloadStatus::Canceled)
        );
        for action in [
            DownloadAction::Start,
            DownloadAction::Resume,
            DownloadAction::Retry,
        ] {
            assert!(matches!(
                transition(running, action, 0, 3),
                Err(DownloadStateError::InvalidTransition { .. })
            ));
        }
    }

    #[test]
    fn paused_resumes_or_cancels_only() {
        let paused = DownloadStatus::Paused;
        assert_eq!(
            transition(paused, DownloadAction::Resume, 0, 3),
            Ok(DownloadStatus::Queued)
        );
        assert_eq!(
            transition(paused, DownloadAction::Cancel, 0, 3),
            Ok(DownloadStatus::Canceled)
        );
        for action in [
            DownloadAction::Start,
            DownloadAction::Complete,
            DownloadAction::Fail,
            DownloadAction::Pause,
            DownloadAction::Retry,
        ] {
            assert!(matches!(
                transition(paused, action, 0, 3),
                Err(DownloadStateError::InvalidTransition { .. })
            ));
        }
    }

    #[test]
    fn terminal_states_absorb_all_actions_except_bounded_retry() {
        for terminal in [
            DownloadStatus::Completed,
            DownloadStatus::Failed,
            DownloadStatus::Canceled,
        ] {
            assert!(terminal.is_terminal());
            for action in DownloadAction::ALL {
                let result = transition(terminal, action, 0, 3);
                if terminal == DownloadStatus::Completed || action != DownloadAction::Retry {
                    assert_eq!(
                        result,
                        Err(DownloadStateError::InvalidTransition {
                            from: terminal,
                            action
                        }),
                        "{terminal:?} must absorb {action:?}"
                    );
                } else {
                    assert_eq!(result, Ok(DownloadStatus::Queued));
                }
            }
        }
    }

    #[test]
    fn retry_is_bounded_by_retry_count_and_max_retries() {
        for terminal in [DownloadStatus::Failed, DownloadStatus::Canceled] {
            assert_eq!(
                transition(terminal, DownloadAction::Retry, 0, 2),
                Ok(DownloadStatus::Queued)
            );
            assert_eq!(
                transition(terminal, DownloadAction::Retry, 1, 2),
                Ok(DownloadStatus::Queued)
            );
            assert_eq!(
                transition(terminal, DownloadAction::Retry, 2, 2),
                Err(DownloadStateError::RetryLimitReached { max_retries: 2 })
            );
            assert_eq!(
                transition(terminal, DownloadAction::Retry, 3, 2),
                Err(DownloadStateError::RetryLimitReached { max_retries: 2 })
            );
            assert_eq!(
                transition(terminal, DownloadAction::Retry, 0, 0),
                Err(DownloadStateError::RetryLimitReached { max_retries: 0 })
            );
            assert!(!can_transition(terminal, DownloadAction::Retry, 2, 2));
            assert!(!can_transition(terminal, DownloadAction::Retry, 0, 0));
        }
    }

    #[test]
    fn startup_reconciliation_only_pauses_running_jobs() {
        assert_eq!(
            startup_reconcile_status(DownloadStatus::Running),
            Some(DownloadStatus::Paused)
        );
        for status in [
            DownloadStatus::Queued,
            DownloadStatus::Paused,
            DownloadStatus::Completed,
            DownloadStatus::Failed,
            DownloadStatus::Canceled,
        ] {
            assert_eq!(startup_reconcile_status(status), None, "status: {status:?}");
        }
    }

    #[test]
    fn default_retry_bound_is_three_and_errors_map_to_invalid_state_transition() {
        assert_eq!(DEFAULT_MAX_RETRIES, 3);
        let invalid = DownloadStateError::InvalidTransition {
            from: DownloadStatus::Completed,
            action: DownloadAction::Pause,
        };
        assert_eq!(invalid.code(), ErrorCode::InvalidStateTransition);
        assert_eq!(invalid.detail_key(), "state");
        assert_eq!(
            invalid.to_string(),
            "download action `pause` is not allowed from status `Completed`"
        );
        let limited = DownloadStateError::RetryLimitReached { max_retries: 3 };
        assert_eq!(limited.code(), ErrorCode::InvalidStateTransition);
        assert_eq!(limited.detail_key(), "retry");
        assert_eq!(limited.to_string(), "download retry limit reached (3)");
        for action in DownloadAction::ALL {
            assert_eq!(action.error_code(), ErrorCode::InvalidStateTransition);
            assert!(!action.as_str().is_empty());
        }
        assert_eq!(DownloadAction::ALL.len(), 7);
    }
}
