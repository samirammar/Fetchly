//! Reactive application update store and pure transition rules (T-801).
//!
//! The store performs one non-blocking, non-installing startup check per app
//! session, exposes manual checks, and runs an install only after the About
//! page confirmation flow supplies the exact available version the user
//! approved. All state transitions and guards are pure functions so they can
//! be unit-tested on the host toolchain.

use fetchly_shared::{ApiError, ErrorCode, UpdateInfo, UpdateInstallResult};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::ipc;

/// Which operation produced an update error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateErrorPhase {
    /// A check request failed.
    Check,
    /// An approved download/install request failed.
    Install,
}

/// Reactive state of the updater UI.
#[derive(Debug, Clone, PartialEq)]
pub enum UpdateStatus {
    /// No check has started yet.
    Idle,
    /// A check request is in flight.
    Checking,
    /// The running version is current (no newer release announced).
    UpToDate,
    /// A newer release is available and awaits explicit user approval.
    Available(UpdateInfo),
    /// The user approved an install; download/verify/install is in flight.
    Installing(UpdateInfo),
    /// The update installed successfully; a restart is required.
    Installed(UpdateInstallResult),
    /// A check or install failed safely. `attempted` preserves the approved
    /// update info for an explicit user-triggered install retry only.
    Error {
        /// Which operation failed.
        phase: UpdateErrorPhase,
        /// Safe core error (never raw plugin/network details).
        error: ApiError,
        /// Approved update info for install failures.
        attempted: Option<UpdateInfo>,
    },
}

impl UpdateStatus {
    /// Stable snake/camel wire name used for UI data attributes and tests.
    pub const fn wire_name(&self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Checking => "checking",
            Self::UpToDate => "upToDate",
            Self::Available(_) => "available",
            Self::Installing(_) => "installing",
            Self::Installed(_) => "installed",
            Self::Error { .. } => "error",
        }
    }

    /// Returns the current app version carried by update info when known.
    pub fn current_version(&self) -> Option<&str> {
        match self {
            Self::Available(info) | Self::Installing(info) => Some(info.current_version.as_str()),
            Self::Error {
                attempted: Some(info),
                ..
            } => Some(info.current_version.as_str()),
            _ => None,
        }
    }
}

/// Whether a new check may start from `status` (no concurrent checks/installs).
pub fn can_start_check(status: &UpdateStatus) -> bool {
    !matches!(status, UpdateStatus::Checking | UpdateStatus::Installing(_))
}

/// Pure check-start transition: `Some(Checking)` when allowed.
pub fn begin_check(status: &UpdateStatus) -> Option<UpdateStatus> {
    can_start_check(status).then_some(UpdateStatus::Checking)
}

/// Whether `expected` still matches the latest request generation.
pub fn generation_is_current(expected: u64, current: u64) -> bool {
    expected == current
}

/// Pure check-result transition. Results are only applied while `Checking`
/// (stale/non-checking states are returned unchanged).
pub fn apply_check_result(
    status: &UpdateStatus,
    result: Result<Option<UpdateInfo>, ApiError>,
) -> UpdateStatus {
    if !matches!(status, UpdateStatus::Checking) {
        return status.clone();
    }
    match result {
        Ok(Some(info)) => UpdateStatus::Available(info),
        Ok(None) => UpdateStatus::UpToDate,
        Err(error) => UpdateStatus::Error {
            phase: UpdateErrorPhase::Check,
            error,
            attempted: None,
        },
    }
}

/// Pure install gating: returns the approved update info only when the user's
/// expected version exactly matches the currently available update (or an
/// install retry for the same previously approved update).
///
/// This is the core of the explicit-confirmation contract: Idle, Checking,
/// UpToDate, Installing, Installed, check errors, and mismatched or empty
/// versions all return `None`, so no IPC install call is made.
pub fn install_request(status: &UpdateStatus, expected_version: &str) -> Option<UpdateInfo> {
    if expected_version.is_empty() {
        return None;
    }
    let candidate = match status {
        UpdateStatus::Available(info) => info,
        UpdateStatus::Error {
            phase: UpdateErrorPhase::Install,
            attempted: Some(info),
            ..
        } => info,
        _ => return None,
    };
    (candidate.version == expected_version).then(|| candidate.clone())
}

/// Pure install-start transition: `Some((Installing(info), info))` only when
/// [`install_request`] accepts the expected version.
pub fn begin_install(
    status: &UpdateStatus,
    expected_version: &str,
) -> Option<(UpdateStatus, UpdateInfo)> {
    let info = install_request(status, expected_version)?;
    Some((UpdateStatus::Installing(info.clone()), info))
}

/// Pure install-result transition. Only applies while `Installing`; a
/// successful result must report `installed: true` for the same approved
/// version, otherwise it is treated as a safe internal error.
pub fn apply_install_result(
    status: &UpdateStatus,
    result: Result<UpdateInstallResult, ApiError>,
) -> UpdateStatus {
    let UpdateStatus::Installing(info) = status else {
        return status.clone();
    };
    match result {
        Ok(install) if install.installed && install.version == info.version => {
            UpdateStatus::Installed(install)
        }
        Ok(_) => UpdateStatus::Error {
            phase: UpdateErrorPhase::Install,
            error: ApiError::new(ErrorCode::Internal),
            attempted: Some(info.clone()),
        },
        Err(error) => UpdateStatus::Error {
            phase: UpdateErrorPhase::Install,
            error,
            attempted: Some(info.clone()),
        },
    }
}

/// Whether the one-per-session startup check should run.
pub fn should_start_startup_check(already_started: bool, status: &UpdateStatus) -> bool {
    !already_started && can_start_check(status)
}

/// Copyable reactive update store provided in the app root.
#[derive(Clone, Copy)]
pub struct UpdateStore {
    status: RwSignal<UpdateStatus>,
    generation: RwSignal<u64>,
    startup_started: RwSignal<bool>,
}

impl Default for UpdateStore {
    fn default() -> Self {
        Self::new()
    }
}

impl UpdateStore {
    /// Creates an idle store.
    pub fn new() -> Self {
        Self {
            status: RwSignal::new(UpdateStatus::Idle),
            generation: RwSignal::new(0),
            startup_started: RwSignal::new(false),
        }
    }

    /// Reactive update status.
    pub fn status(&self) -> ReadSignal<UpdateStatus> {
        self.status.read_only()
    }

    /// Runs the non-blocking startup check once per app session. Failures are
    /// stored non-intrusively in `status`; nothing is downloaded or installed.
    pub fn start_startup_check(self) {
        let already_started = self.startup_started.get_untracked();
        let status = self.status.get_untracked();
        if !should_start_startup_check(already_started, &status) {
            return;
        }
        self.startup_started.set(true);
        self.check();
    }

    /// Starts a manual (or startup) update check if none is in flight.
    pub fn check(self) {
        if begin_check(&self.status.get_untracked()).is_none() {
            return;
        }
        let generation = self.generation.get_untracked().saturating_add(1);
        self.generation.set(generation);
        self.status.set(UpdateStatus::Checking);
        spawn_local(async move {
            let result = ipc::update_check().await;
            if !generation_is_current(generation, self.generation.get_untracked()) {
                return;
            }
            let next = apply_check_result(&self.status.get_untracked(), result);
            self.status.set(next);
        });
    }

    /// Requests installation of the explicitly approved `expected_version`.
    ///
    /// No-op unless the currently available update (or the same previously
    /// approved failed install) exactly matches `expected_version`, and no
    /// install is already in flight. The UI calls this only from the
    /// confirmation modal's primary action.
    pub fn install(self, expected_version: &str) {
        let current = self.status.get_untracked();
        let Some((next, info)) = begin_install(&current, expected_version) else {
            return;
        };
        let generation = self.generation.get_untracked().saturating_add(1);
        self.generation.set(generation);
        self.status.set(next);
        let expected = info.version.clone();
        spawn_local(async move {
            let result = ipc::update_install(&expected).await;
            if !generation_is_current(generation, self.generation.get_untracked()) {
                return;
            }
            let next = apply_install_result(&self.status.get_untracked(), result);
            self.status.set(next);
        });
    }
}

/// Reads the app-level update store, falling back to a fresh idle store when
/// rendered outside a mounted app (isolated component tests).
pub fn use_update_store() -> UpdateStore {
    use_context::<UpdateStore>().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(version: &str) -> UpdateInfo {
        UpdateInfo {
            current_version: "1.0.0".into(),
            version: version.into(),
            notes: Some("Release notes".into()),
            published_at: Some("2026-12-22T00:00:00Z".into()),
        }
    }

    fn install_result(version: &str) -> UpdateInstallResult {
        UpdateInstallResult {
            version: version.into(),
            installed: true,
            restart_required: true,
        }
    }

    #[test]
    fn check_transitions_are_guarded_and_never_auto_install() {
        assert_eq!(UpdateStatus::Idle.wire_name(), "idle");
        assert_eq!(
            begin_check(&UpdateStatus::Idle),
            Some(UpdateStatus::Checking)
        );
        assert_eq!(
            begin_check(&UpdateStatus::UpToDate),
            Some(UpdateStatus::Checking)
        );
        assert_eq!(
            begin_check(&UpdateStatus::Available(info("1.1.0"))),
            Some(UpdateStatus::Checking)
        );
        let check_error = UpdateStatus::Error {
            phase: UpdateErrorPhase::Check,
            error: ApiError::new(ErrorCode::Network),
            attempted: None,
        };
        assert_eq!(begin_check(&check_error), Some(UpdateStatus::Checking));

        // Duplicate checks and checks during install are ignored.
        assert_eq!(begin_check(&UpdateStatus::Checking), None);
        assert_eq!(begin_check(&UpdateStatus::Installing(info("1.1.0"))), None);
        assert!(!can_start_check(&UpdateStatus::Checking));
        assert!(!can_start_check(&UpdateStatus::Installing(info("1.1.0"))));
        assert!(can_start_check(&UpdateStatus::Installed(install_result(
            "1.1.0"
        ))));

        // Check result application.
        let checking = UpdateStatus::Checking;
        assert_eq!(
            apply_check_result(&checking, Ok(Some(info("1.1.0")))),
            UpdateStatus::Available(info("1.1.0"))
        );
        assert_eq!(
            apply_check_result(&checking, Ok(None)),
            UpdateStatus::UpToDate
        );
        let network_error = ApiError::new(ErrorCode::Network);
        assert_eq!(
            apply_check_result(&checking, Err(network_error.clone())),
            UpdateStatus::Error {
                phase: UpdateErrorPhase::Check,
                error: network_error,
                attempted: None,
            }
        );

        // A stale check result never overwrites a non-checking state.
        let available = UpdateStatus::Available(info("1.1.0"));
        assert_eq!(
            apply_check_result(&available, Ok(None)),
            available,
            "stale check result must be ignored"
        );
        assert_eq!(
            apply_check_result(&UpdateStatus::Idle, Ok(Some(info("1.1.0")))),
            UpdateStatus::Idle
        );
        assert!(generation_is_current(3, 3));
        assert!(!generation_is_current(2, 3));

        // A successful check only yields Available; it can never install.
        let after_check = apply_check_result(&checking, Ok(Some(info("1.1.0"))));
        assert!(matches!(after_check, UpdateStatus::Available(_)));
        assert_eq!(
            apply_install_result(&after_check, Ok(install_result("1.1.0"))),
            after_check
        );
    }

    #[test]
    fn install_requires_exact_approved_version_and_confirmation_state() {
        let available = UpdateStatus::Available(info("1.1.0"));
        assert_eq!(install_request(&available, "1.1.0"), Some(info("1.1.0")));
        // Mismatched, empty, or prefixed versions are rejected before any IPC.
        for expected in ["", "1.2.0", "1.0.0", "v1.1.0", "1.1.0 ", "1.1.0\n"] {
            assert_eq!(
                install_request(&available, expected),
                None,
                "expected version {expected:?} must not be approved"
            );
            assert_eq!(begin_install(&available, expected), None);
        }

        let (installing, approved) = begin_install(&available, "1.1.0").unwrap();
        assert_eq!(approved, info("1.1.0"));
        assert_eq!(installing, UpdateStatus::Installing(info("1.1.0")));

        // No install from Idle, Checking, UpToDate, Installing, Installed, or check errors.
        for status in [
            UpdateStatus::Idle,
            UpdateStatus::Checking,
            UpdateStatus::UpToDate,
            UpdateStatus::Installing(info("1.1.0")),
            UpdateStatus::Installed(install_result("1.1.0")),
            UpdateStatus::Error {
                phase: UpdateErrorPhase::Check,
                error: ApiError::new(ErrorCode::Network),
                attempted: None,
            },
        ] {
            assert_eq!(
                install_request(&status, "1.1.0"),
                None,
                "must not install from {}",
                status.wire_name()
            );
            assert_eq!(begin_install(&status, "1.1.0"), None);
        }

        // Explicit install-error retry is allowed only for the same approved update.
        let install_error = UpdateStatus::Error {
            phase: UpdateErrorPhase::Install,
            error: ApiError::new(ErrorCode::Network),
            attempted: Some(info("1.1.0")),
        };
        assert_eq!(
            install_request(&install_error, "1.1.0"),
            Some(info("1.1.0"))
        );
        assert_eq!(install_request(&install_error, "1.2.0"), None);
        assert_eq!(
            begin_install(&install_error, "1.1.0").unwrap().0,
            installing
        );
        let check_failed_with_attempted = UpdateStatus::Error {
            phase: UpdateErrorPhase::Check,
            error: ApiError::new(ErrorCode::Internal),
            attempted: Some(info("1.1.0")),
        };
        assert_eq!(install_request(&check_failed_with_attempted, "1.1.0"), None);
    }

    #[test]
    fn install_results_transition_to_installed_or_safe_error() {
        let installing = UpdateStatus::Installing(info("1.1.0"));
        assert_eq!(
            apply_install_result(&installing, Ok(install_result("1.1.0"))),
            UpdateStatus::Installed(install_result("1.1.0"))
        );

        let network_error = ApiError::new(ErrorCode::Network);
        assert_eq!(
            apply_install_result(&installing, Err(network_error.clone())),
            UpdateStatus::Error {
                phase: UpdateErrorPhase::Install,
                error: network_error,
                attempted: Some(info("1.1.0")),
            }
        );

        // Malformed/mismatched Ok results are treated as safe internal errors.
        for bad in [
            UpdateInstallResult {
                version: "1.1.0".into(),
                installed: false,
                restart_required: true,
            },
            install_result("1.2.0"),
        ] {
            assert_eq!(
                apply_install_result(&installing, Ok(bad)),
                UpdateStatus::Error {
                    phase: UpdateErrorPhase::Install,
                    error: ApiError::new(ErrorCode::Internal),
                    attempted: Some(info("1.1.0")),
                }
            );
        }

        // Non-installing states ignore late install results.
        let available = UpdateStatus::Available(info("1.1.0"));
        assert_eq!(
            apply_install_result(&available, Ok(install_result("1.1.0"))),
            available
        );
        assert_eq!(
            apply_install_result(&UpdateStatus::Idle, Err(ApiError::new(ErrorCode::Network))),
            UpdateStatus::Idle
        );
    }

    #[test]
    fn startup_check_runs_at_most_once_and_never_during_install() {
        assert!(should_start_startup_check(false, &UpdateStatus::Idle));
        assert!(!should_start_startup_check(true, &UpdateStatus::Idle));
        assert!(!should_start_startup_check(false, &UpdateStatus::Checking));
        assert!(!should_start_startup_check(
            false,
            &UpdateStatus::Installing(info("1.1.0"))
        ));
        assert!(should_start_startup_check(
            false,
            &UpdateStatus::Available(info("1.1.0"))
        ));
        assert!(should_start_startup_check(false, &UpdateStatus::UpToDate));
        assert!(!should_start_startup_check(
            true,
            &UpdateStatus::Error {
                phase: UpdateErrorPhase::Check,
                error: ApiError::new(ErrorCode::Network),
                attempted: None,
            }
        ));
    }

    #[test]
    fn wire_names_and_current_version_cover_every_status() {
        let statuses = [
            (UpdateStatus::Idle, "idle", None),
            (UpdateStatus::Checking, "checking", None),
            (UpdateStatus::UpToDate, "upToDate", None),
            (
                UpdateStatus::Available(info("1.1.0")),
                "available",
                Some("1.0.0"),
            ),
            (
                UpdateStatus::Installing(info("1.1.0")),
                "installing",
                Some("1.0.0"),
            ),
            (
                UpdateStatus::Installed(install_result("1.1.0")),
                "installed",
                None,
            ),
            (
                UpdateStatus::Error {
                    phase: UpdateErrorPhase::Check,
                    error: ApiError::new(ErrorCode::Network),
                    attempted: None,
                },
                "error",
                None,
            ),
            (
                UpdateStatus::Error {
                    phase: UpdateErrorPhase::Install,
                    error: ApiError::new(ErrorCode::Internal),
                    attempted: Some(info("1.1.0")),
                },
                "error",
                Some("1.0.0"),
            ),
        ];
        for (status, wire, current) in statuses {
            assert_eq!(status.wire_name(), wire);
            assert_eq!(status.current_version(), current);
        }
        assert_eq!(
            UpdateStore::new().status().get_untracked(),
            UpdateStatus::Idle
        );
    }
}
