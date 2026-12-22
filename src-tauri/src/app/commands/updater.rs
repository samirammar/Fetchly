//! Thin update IPC commands (T-801): check for updates and install a
//! user-approved version.
//!
//! The core calls `tauri-plugin-updater` through its Rust API, so the UI does
//! not need any JavaScript updater capability/permissions. Commands validate
//! and map errors to safe existing [`ApiError`] codes; raw plugin/network
//! errors, URLs, signatures, and paths never reach the UI or logs.

use fetchly_shared::{ApiError, ErrorCode, UpdateInfo, UpdateInstallResult};
use tauri::AppHandle;

use crate::services::updater::{
    TauriUpdaterBackend, UpdaterBackend, UpdaterError, check_for_update, install_update,
};

/// Tauri command name: check the configured endpoint for a newer release.
pub const COMMAND_UPDATE_CHECK: &str = "update_check";
/// Tauri command name: download, verify, and install a confirmed version.
pub const COMMAND_UPDATE_INSTALL: &str = "update_install";

/// Maps updater service errors to safe stable [`ApiError`] values.
///
/// Non-network failures become `internal`; the user-facing update UI provides
/// localized update-specific copy and never displays raw backend details.
pub fn map_updater_error(error: UpdaterError) -> ApiError {
    tracing::warn!(category = error.category(), "updater operation failed");
    match error {
        UpdaterError::InvalidVersion => {
            ApiError::new(ErrorCode::InvalidInput).with_details("expectedVersion: invalid version")
        }
        UpdaterError::VersionMismatch => ApiError::new(ErrorCode::InvalidInput)
            .with_details("expectedVersion: does not match the available update"),
        UpdaterError::NoUpdateAvailable => ApiError::new(ErrorCode::InvalidInput)
            .with_details("expectedVersion: no update available"),
        UpdaterError::Network => ApiError::new(ErrorCode::Network),
        UpdaterError::InvalidRemoteData | UpdaterError::Backend => {
            ApiError::new(ErrorCode::Internal)
        }
    }
}

/// Testable update check helper over an injectable backend.
///
/// Never downloads or installs; returns `Ok(None)` when up to date.
pub async fn check_for_update_with_backend<B: UpdaterBackend + ?Sized>(
    backend: &B,
    current_version: &str,
) -> Result<Option<UpdateInfo>, ApiError> {
    check_for_update(backend, current_version)
        .await
        .map_err(map_updater_error)
}

/// Testable confirmed install helper over an injectable backend.
///
/// The UI sends only the exact version the user approved; the service
/// re-checks availability and rejects any mismatch before installing.
pub async fn install_update_with_backend<B: UpdaterBackend + ?Sized>(
    backend: &B,
    current_version: &str,
    expected_version: &str,
) -> Result<UpdateInstallResult, ApiError> {
    install_update(backend, current_version, expected_version)
        .await
        .map_err(map_updater_error)
}

/// Checks the configured GitHub Releases updater endpoint.
///
/// Returns the safe sanitized [`UpdateInfo`] when a newer version is
/// available, or `None` when the running version is up to date.
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<UpdateInfo>, ApiError> {
    let current_version = app.package_info().version.to_string();
    let backend = TauriUpdaterBackend::new(app);
    check_for_update_with_backend(&backend, &current_version).await
}

/// Downloads, signature-verifies, and installs the update whose version
/// exactly matches `expected_version` (the version the user explicitly
/// approved in the UI).
///
/// The plugin enforces signature validation and signed-version binding with
/// the embedded updater public key before installing; mismatches or invalid
/// signatures fail safely without installing.
#[tauri::command]
pub async fn update_install(
    app: AppHandle,
    expected_version: String,
) -> Result<UpdateInstallResult, ApiError> {
    let current_version = app.package_info().version.to_string();
    let backend = TauriUpdaterBackend::new(app);
    install_update_with_backend(&backend, &current_version, &expected_version).await
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::services::updater::{RemoteUpdate, UpdaterBackendError};

    struct FakeBackend {
        check_result: Result<Option<RemoteUpdate>, UpdaterBackendError>,
        install_result: Result<(), UpdaterBackendError>,
        checks: Arc<AtomicUsize>,
        installs: Arc<AtomicUsize>,
    }

    impl FakeBackend {
        fn new(
            check_result: Result<Option<RemoteUpdate>, UpdaterBackendError>,
            install_result: Result<(), UpdaterBackendError>,
        ) -> Self {
            Self {
                check_result,
                install_result,
                checks: Arc::new(AtomicUsize::new(0)),
                installs: Arc::new(AtomicUsize::new(0)),
            }
        }
    }

    impl UpdaterBackend for FakeBackend {
        fn check(
            &self,
        ) -> Pin<
            Box<dyn Future<Output = Result<Option<RemoteUpdate>, UpdaterBackendError>> + Send + '_>,
        > {
            Box::pin(async move {
                self.checks.fetch_add(1, Ordering::SeqCst);
                self.check_result.clone()
            })
        }

        fn install<'a>(
            &'a self,
            _expected_version: &'a str,
        ) -> Pin<Box<dyn Future<Output = Result<(), UpdaterBackendError>> + Send + 'a>> {
            Box::pin(async move {
                self.installs.fetch_add(1, Ordering::SeqCst);
                self.install_result
            })
        }
    }

    fn newer(version: &str) -> Result<Option<RemoteUpdate>, UpdaterBackendError> {
        Ok(Some(RemoteUpdate {
            version: version.into(),
            notes: Some("Notes\u{0007}".into()),
            published_at: Some("2026-12-22T00:00:00Z".into()),
        }))
    }

    #[test]
    fn command_names_match_ui_ipc_contract() {
        assert_eq!(COMMAND_UPDATE_CHECK, "update_check");
        assert_eq!(COMMAND_UPDATE_INSTALL, "update_install");
    }

    #[tokio::test]
    async fn command_helpers_map_check_and_install_results_safely() {
        let backend = FakeBackend::new(newer("1.1.0"), Ok(()));
        let info = check_for_update_with_backend(&backend, "1.0.0")
            .await
            .unwrap()
            .expect("available update");
        assert_eq!(info.version, "1.1.0");
        assert_eq!(info.notes.as_deref(), Some("Notes"));
        assert_eq!(backend.installs.load(Ordering::SeqCst), 0);

        let result = install_update_with_backend(&backend, "1.0.0", "1.1.0")
            .await
            .unwrap();
        assert_eq!(result.version, "1.1.0");
        assert!(result.installed);
        assert!(result.restart_required);
        assert_eq!(backend.checks.load(Ordering::SeqCst), 2);
        assert_eq!(backend.installs.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn command_helpers_reject_mismatched_and_invalid_versions_without_installing() {
        let backend = FakeBackend::new(newer("1.2.0"), Ok(()));
        let error = install_update_with_backend(&backend, "1.0.0", "1.1.0")
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some("expectedVersion: does not match the available update")
        );
        assert_eq!(backend.installs.load(Ordering::SeqCst), 0);

        let backend = FakeBackend::new(newer("1.1.0"), Ok(()));
        let error = install_update_with_backend(&backend, "1.0.0", "1.1.0\n")
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some("expectedVersion: invalid version")
        );
        assert!(backend.checks.load(Ordering::SeqCst) == 0);
        assert_eq!(backend.installs.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn command_helpers_map_network_and_backend_errors_without_raw_details() {
        let backend = FakeBackend::new(Err(UpdaterBackendError::Network), Ok(()));
        let error = check_for_update_with_backend(&backend, "1.0.0")
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::Network);
        assert_eq!(error.details, None);
        let serialized = serde_json::to_string(&error).unwrap();
        assert!(!serialized.contains("http"));
        assert!(!serialized.contains("github"));
        assert!(!serialized.contains("stderr"));

        let backend = FakeBackend::new(newer("1.1.0"), Err(UpdaterBackendError::Signature));
        let error = install_update_with_backend(&backend, "1.0.0", "1.1.0")
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::Internal);
        assert_eq!(error.details, None);
        let serialized = serde_json::to_string(&error).unwrap();
        assert!(!serialized.contains("signature"));
        assert!(!serialized.contains("minisign"));
        assert!(!serialized.contains("1.1.0"));
    }

    #[test]
    fn updater_error_mapping_uses_safe_static_details_only() {
        let cases = [
            (UpdaterError::InvalidVersion, ErrorCode::InvalidInput),
            (UpdaterError::VersionMismatch, ErrorCode::InvalidInput),
            (UpdaterError::NoUpdateAvailable, ErrorCode::InvalidInput),
            (UpdaterError::Network, ErrorCode::Network),
            (UpdaterError::InvalidRemoteData, ErrorCode::Internal),
            (UpdaterError::Backend, ErrorCode::Internal),
        ];
        for (error, expected_code) in cases {
            let mapped = map_updater_error(error);
            assert_eq!(mapped.code, expected_code);
            if let Some(details) = mapped.details.as_deref() {
                assert!(details.starts_with("expectedVersion: "));
                assert!(!details.contains('\n'));
                assert!(!details.contains('/'));
            }
            let serialized = serde_json::to_string(&mapped).unwrap();
            assert!(!serialized.contains("http"));
            assert!(!serialized.contains("/home"));
        }
    }
}
