//! Secure application updater service (T-801).
//!
//! The updater is intentionally split into pure, host-testable rules and a
//! thin plugin-backed [`UpdaterBackend`]:
//!
//! - [`parse_semver`] / [`is_newer_version`] validate versions and decide
//!   whether a remote release is newer than the running app. Equal or older
//!   releases are ignored.
//! - [`map_update_info`] builds the safe shared [`UpdateInfo`] DTO. Release
//!   notes are stripped of control/bidi characters and bounded to
//!   [`MAX_UPDATE_NOTES_CHARS`]; the advertised download URL, signature, raw
//!   manifest, and plugin errors are never exposed.
//! - [`check_for_update`] maps a backend check result to either `None`
//!   (up to date) or a sanitized [`UpdateInfo`]. It never installs anything.
//! - [`install_update`] validates the expected version, re-checks availability,
//!   requires the available version to exactly match the version the user
//!   approved, and only then calls the backend install path. Signature
//!   verification is enforced inside `tauri-plugin-updater` using the
//!   configured public key and `requireSignedVersion` before any install
//!   action; invalid signatures are rejected without installing.
//! - [`TauriUpdaterBackend`] calls the updater plugin through its Rust API
//!   (`UpdaterExt`), so no JavaScript updater capability/permission is needed
//!   and no built-in updater dialog is used. The UI owns the confirmation UI.

use std::cmp::Ordering;
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use fetchly_shared::{MAX_UPDATE_NOTES_CHARS, UpdateInfo, UpdateInstallResult};
use tauri::AppHandle;
use tauri_plugin_updater::{Error as PluginError, UpdaterExt};

/// Timeout for an update metadata check request.
pub const UPDATE_CHECK_TIMEOUT: Duration = Duration::from_secs(30);
/// Timeout for downloading and installing an approved update artifact.
pub const UPDATE_INSTALL_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// Maximum accepted version string length in Unicode scalar values.
pub const MAX_VERSION_CHARS: usize = 64;
/// Maximum accepted publication date string length in Unicode scalar values.
pub const MAX_PUBLISHED_AT_CHARS: usize = 64;

/// Errors produced by the pure updater rules or the updater service.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UpdaterError {
    /// The expected version submitted by the UI is not a valid version.
    #[error("invalid expected version")]
    InvalidVersion,
    /// The update endpoint or backend returned invalid/sanitized-invalid data.
    #[error("invalid remote update data")]
    InvalidRemoteData,
    /// No newer update is available to install.
    #[error("no update is available")]
    NoUpdateAvailable,
    /// The available update no longer matches the version the user approved.
    #[error("update version mismatch")]
    VersionMismatch,
    /// A network request failed.
    #[error("update network error")]
    Network,
    /// Any other backend, signature, configuration, or installation failure.
    #[error("update backend error")]
    Backend,
}

impl UpdaterError {
    /// Safe non-sensitive log category (never includes raw error text/URLs).
    pub const fn category(&self) -> &'static str {
        match self {
            Self::InvalidVersion => "invalid_version",
            Self::InvalidRemoteData => "invalid_remote_data",
            Self::NoUpdateAvailable => "no_update",
            Self::VersionMismatch => "version_mismatch",
            Self::Network => "network",
            Self::Backend => "backend",
        }
    }

    fn from_backend(error: UpdaterBackendError) -> Self {
        match error {
            UpdaterBackendError::Network => Self::Network,
            UpdaterBackendError::InvalidVersion => Self::InvalidRemoteData,
            UpdaterBackendError::VersionMismatch => Self::VersionMismatch,
            UpdaterBackendError::NoUpdateAvailable => Self::NoUpdateAvailable,
            UpdaterBackendError::Signature | UpdaterBackendError::Other => Self::Backend,
        }
    }
}

/// Safe backend error category returned by [`UpdaterBackend`]
/// implementations. Raw plugin/network errors are logged only as categories
/// and never forwarded to the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdaterBackendError {
    /// Network/endpoint request failed or no valid release could be fetched.
    Network,
    /// A version string was invalid.
    InvalidVersion,
    /// The backend's own re-check found a different version than approved.
    VersionMismatch,
    /// The backend's own re-check found no available update.
    NoUpdateAvailable,
    /// Signature verification (or signed-version binding) failed.
    Signature,
    /// Any other backend/configuration/install failure.
    Other,
}

impl UpdaterBackendError {
    /// Safe non-sensitive log category.
    pub const fn category(self) -> &'static str {
        match self {
            Self::Network => "network",
            Self::InvalidVersion => "version",
            Self::VersionMismatch => "version_mismatch",
            Self::NoUpdateAvailable => "no_update",
            Self::Signature => "signature",
            Self::Other => "other",
        }
    }

    fn from_plugin(error: &PluginError) -> Self {
        match error {
            PluginError::Reqwest(_) | PluginError::Network(_) | PluginError::ReleaseNotFound => {
                Self::Network
            }
            PluginError::Semver(_) => Self::InvalidVersion,
            PluginError::Minisign(_)
            | PluginError::Base64(_)
            | PluginError::SignatureUtf8(_)
            | PluginError::SignedVersionMismatch { .. }
            | PluginError::MissingSignedVersion => Self::Signature,
            _ => Self::Other,
        }
    }
}

/// Safe remote update metadata supplied by an [`UpdaterBackend`].
///
/// This is an internal type: download URLs, signatures, and raw manifest JSON
/// stay inside the backend and are never part of this structure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteUpdate {
    /// Remote version announced by the update endpoint.
    pub version: String,
    /// Raw release notes from the manifest (sanitized by [`map_update_info`]).
    pub notes: Option<String>,
    /// Raw publication date string from the manifest (sanitized by
    /// [`map_update_info`]).
    pub published_at: Option<String>,
}

/// Injectable updater backend used by the service and unit tests.
pub trait UpdaterBackend: Send + Sync {
    /// Checks the configured update endpoint. Returns `Ok(None)` when the
    /// endpoint reports that no newer release is available.
    fn check(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<Option<RemoteUpdate>, UpdaterBackendError>> + Send + '_>>;

    /// Re-checks the endpoint and downloads, verifies, and installs the update
    /// whose version exactly matches `expected_version`.
    fn install<'a>(
        &'a self,
        expected_version: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<(), UpdaterBackendError>> + Send + 'a>>;
}

/// Production updater backend backed by `tauri-plugin-updater`'s Rust API.
///
/// The plugin reads `plugins.updater` from `tauri.conf.json` (HTTPS endpoint,
/// public key, `requireSignedVersion`). `Update::download` verifies the
/// artifact signature with that embedded public key and the signed-version
/// binding before `install` runs, so tampered artifacts/signatures are
/// rejected without touching the installed application.
pub struct TauriUpdaterBackend {
    app: AppHandle,
}

impl TauriUpdaterBackend {
    /// Creates a backend bound to the running Tauri app handle.
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }

    fn build_updater(
        &self,
        operation: &'static str,
        timeout: Duration,
    ) -> Result<tauri_plugin_updater::Updater, UpdaterBackendError> {
        self.app
            .updater_builder()
            .timeout(timeout)
            .build()
            .map_err(|error| map_plugin_error(operation, &error))
    }
}

fn map_plugin_error(operation: &'static str, error: &PluginError) -> UpdaterBackendError {
    let mapped = UpdaterBackendError::from_plugin(error);
    // Never log raw plugin errors: reqwest/url errors can contain URLs or
    // paths. Only the operation and stable category are recorded.
    tracing::warn!(
        operation,
        category = mapped.category(),
        "updater plugin operation failed"
    );
    mapped
}

impl UpdaterBackend for TauriUpdaterBackend {
    fn check(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<Option<RemoteUpdate>, UpdaterBackendError>> + Send + '_>>
    {
        Box::pin(async move {
            let updater = self.build_updater("check", UPDATE_CHECK_TIMEOUT)?;
            let update = updater
                .check()
                .await
                .map_err(|error| map_plugin_error("check", &error))?;
            Ok(update.map(|update| RemoteUpdate {
                version: update.version.clone(),
                notes: update.body.clone(),
                published_at: update
                    .raw_json
                    .get("pub_date")
                    .and_then(|value| value.as_str())
                    .map(str::to_owned),
            }))
        })
    }

    fn install<'a>(
        &'a self,
        expected_version: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<(), UpdaterBackendError>> + Send + 'a>> {
        Box::pin(async move {
            let expected = validate_version(expected_version)
                .map_err(|_| UpdaterBackendError::InvalidVersion)?;
            let updater = self.build_updater("install", UPDATE_INSTALL_TIMEOUT)?;
            let update = updater
                .check()
                .await
                .map_err(|error| map_plugin_error("install-check", &error))?
                .ok_or(UpdaterBackendError::NoUpdateAvailable)?;
            let remote_version = validate_version(&update.version)
                .map_err(|_| UpdaterBackendError::InvalidVersion)?;
            if remote_version != expected {
                return Err(UpdaterBackendError::VersionMismatch);
            }
            // Signature verification and signed-version binding happen inside
            // the plugin before any install step is executed.
            update
                .download_and_install(|_chunk_len, _content_len| {}, || {})
                .await
                .map_err(|error| map_plugin_error("download-install", &error))?;
            Ok(())
        })
    }
}

/// Strict semantic version with optional prerelease and build metadata.
///
/// Numeric core parts follow SemVer 2.0.0 (no leading zeros), prerelease
/// identifiers are dot-separated and numeric identifiers may not have leading
/// zeros; build metadata is preserved for exact version confirmation but
/// ignored for precedence comparisons.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SemVer {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: Vec<PrereleaseIdentifier>,
    build: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PrereleaseIdentifier {
    Numeric(u64),
    Alphanumeric(String),
}

impl SemVer {
    fn parse(raw: &str) -> Option<Self> {
        if raw.is_empty()
            || raw.chars().count() > MAX_VERSION_CHARS
            || raw.chars().any(char::is_whitespace)
            || raw.chars().any(char::is_control)
        {
            return None;
        }
        // Build metadata starts at the first '+'; at most one '+' is allowed.
        let (without_build, build_part) = match raw.split_once('+') {
            Some((version, build)) => {
                if build.contains('+') {
                    return None;
                }
                (version, Some(build))
            }
            None => (raw, None),
        };
        // Prerelease starts at the first '-' after the numeric core.
        let (core, prerelease_part) = match without_build.split_once('-') {
            Some((core, prerelease)) => (core, Some(prerelease)),
            None => (without_build, None),
        };
        let mut core_parts = core.split('.');
        let major = parse_core_number(core_parts.next()?)?;
        let minor = parse_core_number(core_parts.next()?)?;
        let patch = parse_core_number(core_parts.next()?)?;
        if core_parts.next().is_some() {
            return None;
        }
        let prerelease = match prerelease_part {
            Some(prerelease) => parse_prerelease(prerelease)?,
            None => Vec::new(),
        };
        let build = match build_part {
            Some(build) => parse_build(build)?,
            None => Vec::new(),
        };
        Some(Self {
            major,
            minor,
            patch,
            prerelease,
            build,
        })
    }

    fn precedence(&self, other: &Self) -> Ordering {
        self.major
            .cmp(&other.major)
            .then_with(|| self.minor.cmp(&other.minor))
            .then_with(|| self.patch.cmp(&other.patch))
            .then_with(|| compare_prerelease(&self.prerelease, &other.prerelease))
    }

    fn canonical(&self) -> String {
        let mut result = format!("{}.{}.{}", self.major, self.minor, self.patch);
        if !self.prerelease.is_empty() {
            result.push('-');
            let joined = self
                .prerelease
                .iter()
                .map(PrereleaseIdentifier::as_str)
                .collect::<Vec<_>>()
                .join(".");
            result.push_str(&joined);
        }
        if !self.build.is_empty() {
            result.push('+');
            result.push_str(&self.build.join("."));
        }
        result
    }
}

impl PrereleaseIdentifier {
    fn as_str(&self) -> String {
        match self {
            Self::Numeric(value) => value.to_string(),
            Self::Alphanumeric(value) => value.clone(),
        }
    }
}

fn parse_core_number(raw: &str) -> Option<u64> {
    if raw.is_empty()
        || !raw.bytes().all(|byte| byte.is_ascii_digit())
        || (raw.len() > 1 && raw.starts_with('0'))
    {
        return None;
    }
    raw.parse().ok()
}

fn is_valid_identifier_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '-'
}

fn parse_prerelease(raw: &str) -> Option<Vec<PrereleaseIdentifier>> {
    if raw.is_empty() {
        return None;
    }
    let mut identifiers = Vec::new();
    for part in raw.split('.') {
        if part.is_empty() || !part.chars().all(is_valid_identifier_char) {
            return None;
        }
        if part.bytes().all(|byte| byte.is_ascii_digit()) {
            if part.len() > 1 && part.starts_with('0') {
                return None;
            }
            identifiers.push(PrereleaseIdentifier::Numeric(part.parse().ok()?));
        } else {
            identifiers.push(PrereleaseIdentifier::Alphanumeric(part.to_owned()));
        }
    }
    Some(identifiers)
}

fn parse_build(raw: &str) -> Option<Vec<String>> {
    if raw.is_empty() {
        return None;
    }
    let mut identifiers = Vec::new();
    for part in raw.split('.') {
        if part.is_empty() || !part.chars().all(is_valid_identifier_char) {
            return None;
        }
        identifiers.push(part.to_owned());
    }
    Some(identifiers)
}

fn compare_prerelease(left: &[PrereleaseIdentifier], right: &[PrereleaseIdentifier]) -> Ordering {
    match (left.is_empty(), right.is_empty()) {
        (true, true) => return Ordering::Equal,
        // A version without prerelease has higher precedence.
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        (false, false) => {}
    }
    for (left_part, right_part) in left.iter().zip(right.iter()) {
        let ordering = match (left_part, right_part) {
            (
                PrereleaseIdentifier::Numeric(left_value),
                PrereleaseIdentifier::Numeric(right_value),
            ) => left_value.cmp(right_value),
            (
                PrereleaseIdentifier::Alphanumeric(left_value),
                PrereleaseIdentifier::Alphanumeric(right_value),
            ) => left_value.cmp(right_value),
            (PrereleaseIdentifier::Numeric(_), PrereleaseIdentifier::Alphanumeric(_)) => {
                Ordering::Less
            }
            (PrereleaseIdentifier::Alphanumeric(_), PrereleaseIdentifier::Numeric(_)) => {
                Ordering::Greater
            }
        };
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
    left.len().cmp(&right.len())
}

/// Validates a version string and returns its canonical representation.
///
/// Surrounding whitespace, a leading `v`, missing core components, invalid
/// identifiers, or oversized input are rejected. Used for the
/// `expected_version` supplied by the UI.
pub fn validate_version(raw: &str) -> Result<String, UpdaterError> {
    SemVer::parse(raw)
        .map(|version| version.canonical())
        .ok_or(UpdaterError::InvalidVersion)
}

/// Returns `true` when `remote` is strictly newer than `current`.
///
/// Equal versions (including build-metadata differences with identical
/// precedence) and older versions return `false`. Malformed versions return
/// [`UpdaterError::InvalidRemoteData`].
pub fn is_newer_version(current: &str, remote: &str) -> Result<bool, UpdaterError> {
    let current = SemVer::parse(current).ok_or(UpdaterError::InvalidRemoteData)?;
    let remote = SemVer::parse(remote).ok_or(UpdaterError::InvalidRemoteData)?;
    Ok(remote.precedence(&current) == Ordering::Greater)
}

/// Sanitizes bounded release notes for safe text display.
///
/// Strips control and bidi override characters, normalizes CRLF/CR to LF,
/// preserves LF and TAB, trims leading/trailing whitespace, caps the result at
/// [`MAX_UPDATE_NOTES_CHARS`] Unicode scalar values, and returns `None` when
/// nothing remains. Notes are rendered as text only (never HTML).
pub fn sanitize_release_notes(notes: Option<&str>) -> Option<String> {
    let raw = notes?;
    let mut normalized = String::new();
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                normalized.push('\n');
            }
            '\n' | '\t' => normalized.push(ch),
            ch if ch.is_control() || is_bidi_control(ch) => {}
            ch => normalized.push(ch),
        }
    }
    let trimmed = normalized.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bounded: String = trimmed.chars().take(MAX_UPDATE_NOTES_CHARS).collect();
    if bounded.trim().is_empty() {
        None
    } else {
        Some(bounded.trim_end().to_owned())
    }
}

fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{061C}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
    )
}

/// Sanitizes the manifest `pub_date` string for display.
///
/// Accepts only a bounded ASCII date/time-like token (digits, letters, `-`,
/// `:`, `.`, `+`, and spaces); anything else is dropped so arbitrary manifest
/// content cannot be reflected into the About page.
pub fn sanitize_published_at(value: Option<&str>) -> Option<String> {
    let raw = value?.trim();
    if raw.is_empty() || raw.chars().count() > MAX_PUBLISHED_AT_CHARS {
        return None;
    }
    if raw
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | ':' | '.' | '+' | ' '))
    {
        Some(raw.to_owned())
    } else {
        None
    }
}

/// Maps remote update metadata to a safe [`UpdateInfo`] or `None` when the
/// remote version is not newer than the current version.
pub fn map_update_info(
    current_version: &str,
    remote_version: &str,
    notes: Option<&str>,
    published_at: Option<&str>,
) -> Result<Option<UpdateInfo>, UpdaterError> {
    let current = SemVer::parse(current_version).ok_or(UpdaterError::InvalidRemoteData)?;
    let remote = SemVer::parse(remote_version).ok_or(UpdaterError::InvalidRemoteData)?;
    if remote.precedence(&current) != Ordering::Greater {
        return Ok(None);
    }
    Ok(Some(UpdateInfo {
        current_version: current.canonical(),
        version: remote.canonical(),
        notes: sanitize_release_notes(notes),
        published_at: sanitize_published_at(published_at),
    }))
}

/// Checks for an available update using the supplied backend.
///
/// Never downloads or installs anything. Invalid remote data or backend
/// failures map to safe categories without raw details.
pub async fn check_for_update<B: UpdaterBackend + ?Sized>(
    backend: &B,
    current_version: &str,
) -> Result<Option<UpdateInfo>, UpdaterError> {
    SemVer::parse(current_version).ok_or(UpdaterError::InvalidRemoteData)?;
    let Some(remote) = backend.check().await.map_err(UpdaterError::from_backend)? else {
        return Ok(None);
    };
    map_update_info(
        current_version,
        &remote.version,
        remote.notes.as_deref(),
        remote.published_at.as_deref(),
    )
}

/// Installs an update only after validating and re-confirming approval.
///
/// The caller (UI confirmation flow) supplies the version the user approved.
/// This function validates it, re-checks the endpoint, requires the available
/// version to equal the approved version exactly, and only then asks the
/// backend to download/verify/install. Any mismatch or check failure prevents
/// the install call.
pub async fn install_update<B: UpdaterBackend + ?Sized>(
    backend: &B,
    current_version: &str,
    expected_version: &str,
) -> Result<UpdateInstallResult, UpdaterError> {
    let expected = validate_version(expected_version)?;
    SemVer::parse(current_version).ok_or(UpdaterError::InvalidRemoteData)?;
    let remote = backend
        .check()
        .await
        .map_err(UpdaterError::from_backend)?
        .ok_or(UpdaterError::NoUpdateAvailable)?;
    let Some(info) = map_update_info(
        current_version,
        &remote.version,
        remote.notes.as_deref(),
        remote.published_at.as_deref(),
    )?
    else {
        return Err(UpdaterError::NoUpdateAvailable);
    };
    if info.version != expected {
        return Err(UpdaterError::VersionMismatch);
    }
    backend
        .install(&expected)
        .await
        .map_err(UpdaterError::from_backend)?;
    Ok(UpdateInstallResult {
        version: expected,
        installed: true,
        restart_required: true,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};

    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Call {
        Check,
        Install(String),
    }

    struct FakeBackend {
        check_results: Mutex<Vec<Result<Option<RemoteUpdate>, UpdaterBackendError>>>,
        install_result: Mutex<Result<(), UpdaterBackendError>>,
        calls: Mutex<Vec<Call>>,
        checks: AtomicUsize,
        installs: AtomicUsize,
    }

    impl FakeBackend {
        fn new(
            check_results: Vec<Result<Option<RemoteUpdate>, UpdaterBackendError>>,
            install_result: Result<(), UpdaterBackendError>,
        ) -> Self {
            Self {
                check_results: Mutex::new(check_results),
                install_result: Mutex::new(install_result),
                calls: Mutex::new(Vec::new()),
                checks: AtomicUsize::new(0),
                installs: AtomicUsize::new(0),
            }
        }

        fn calls(&self) -> Vec<Call> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl UpdaterBackend for FakeBackend {
        fn check(
            &self,
        ) -> Pin<
            Box<dyn Future<Output = Result<Option<RemoteUpdate>, UpdaterBackendError>> + Send + '_>,
        > {
            Box::pin(async move {
                self.calls.lock().unwrap().push(Call::Check);
                self.checks.fetch_add(1, AtomicOrdering::SeqCst);
                let mut results = self.check_results.lock().unwrap();
                if results.is_empty() {
                    Ok(None)
                } else {
                    results.remove(0)
                }
            })
        }

        fn install<'a>(
            &'a self,
            expected_version: &'a str,
        ) -> Pin<Box<dyn Future<Output = Result<(), UpdaterBackendError>> + Send + 'a>> {
            Box::pin(async move {
                self.calls
                    .lock()
                    .unwrap()
                    .push(Call::Install(expected_version.to_owned()));
                self.installs.fetch_add(1, AtomicOrdering::SeqCst);
                *self.install_result.lock().unwrap()
            })
        }
    }

    fn remote(version: &str) -> RemoteUpdate {
        RemoteUpdate {
            version: version.into(),
            notes: Some("  Release notes\u{0007}\r\nLine 2 \u{202E} ".into()),
            published_at: Some("2026-12-22T04:00:00.000Z".into()),
        }
    }

    #[test]
    fn semver_parser_accepts_core_prerelease_and_build_metadata() {
        assert_eq!(validate_version("0.1.0").unwrap(), "0.1.0");
        assert_eq!(validate_version("1.0.0").unwrap(), "1.0.0");
        assert_eq!(validate_version("1.0.0-alpha.1").unwrap(), "1.0.0-alpha.1");
        assert_eq!(
            validate_version("1.0.0-rc.1+build.7").unwrap(),
            "1.0.0-rc.1+build.7"
        );
        assert_eq!(
            validate_version("2.3.4+build-5.sha").unwrap(),
            "2.3.4+build-5.sha"
        );
        let parsed = SemVer::parse("1.0.0-0.3.7+build").unwrap();
        assert_eq!(parsed.major, 1);
        assert_eq!(parsed.minor, 0);
        assert_eq!(parsed.patch, 0);
        assert_eq!(parsed.prerelease.len(), 3);
        assert_eq!(parsed.build, vec!["build".to_string()]);
    }

    #[test]
    fn semver_parser_rejects_malformed_versions() {
        let too_long = format!("1.0.0-{}", "a".repeat(MAX_VERSION_CHARS));
        for invalid in [
            "",
            " ",
            "1",
            "1.2",
            "1.2.3.4",
            "v1.2.3",
            "1.2.x",
            "01.2.3",
            "1.02.3",
            "1.2.03",
            "1.2.3-",
            "1.2.3+",
            "1.2.3-01",
            "1.2.3-alpha..1",
            "1.2.3+build..1",
            "1.2.3+build+two",
            "1.2.3-alpha_beta",
            " 1.2.3",
            "1.2.3 ",
            "1.2.3\n",
            "1.2.3\u{0000}",
            "-1.2.3",
            "+1.2.3",
            too_long.as_str(),
        ] {
            assert!(
                SemVer::parse(invalid).is_none(),
                "must reject malformed version {invalid:?}"
            );
            assert_eq!(
                validate_version(invalid),
                Err(UpdaterError::InvalidVersion),
                "validation error for {invalid:?}"
            );
        }
    }

    #[test]
    fn semver_precedence_orders_core_prerelease_and_ignores_build() {
        assert!(is_newer_version("1.0.0", "1.0.1").unwrap());
        assert!(is_newer_version("1.0.0", "1.1.0").unwrap());
        assert!(is_newer_version("1.0.9", "1.1.0").unwrap());
        assert!(is_newer_version("1.99.99", "2.0.0").unwrap());
        assert!(!is_newer_version("1.0.0", "1.0.0-alpha").unwrap());
        assert!(is_newer_version("1.0.0-alpha", "1.0.0").unwrap());
        assert!(!is_newer_version("1.0.0", "1.0.0").unwrap());
        assert!(!is_newer_version("1.0.1", "1.0.0").unwrap());
        assert!(!is_newer_version("2.0.0", "1.99.99").unwrap());
        assert!(!is_newer_version("1.0.0-beta", "1.0.0-alpha").unwrap());
        assert!(!is_newer_version("1.0.0+build.1", "1.0.0+build.2").unwrap());
        assert!(!is_newer_version("1.0.0", "1.0.0-rc.1").unwrap());

        // SemVer 2.0.0 prerelease chain.
        let ordered = [
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
        ];
        for pair in ordered.windows(2) {
            assert!(
                is_newer_version(pair[0], pair[1]).unwrap(),
                "{} must be newer than {}",
                pair[1],
                pair[0]
            );
        }
        assert_eq!(
            is_newer_version("1.0.0", "not-a-version"),
            Err(UpdaterError::InvalidRemoteData)
        );
        assert_eq!(
            is_newer_version("bad", "1.0.0"),
            Err(UpdaterError::InvalidRemoteData)
        );
    }

    #[test]
    fn release_notes_are_sanitized_and_bounded() {
        assert_eq!(sanitize_release_notes(None), None);
        assert_eq!(sanitize_release_notes(Some("")), None);
        assert_eq!(sanitize_release_notes(Some("  \r\n\t ")), None);

        let sanitized = sanitize_release_notes(Some(
            "  Fixes\u{0007} and \u{202E}mirroring\r\nLine 2\rLine 3\tTabbed\u{0000}  ",
        ))
        .unwrap();
        assert_eq!(sanitized, "Fixes and mirroring\nLine 2\nLine 3\tTabbed");
        assert!(!sanitized.chars().any(char::is_control) || sanitized.contains('\n'));
        assert!(!sanitized.contains('\u{202E}'));
        assert!(!sanitized.contains('\u{0007}'));

        let long = format!("  {}  ", "é".repeat(MAX_UPDATE_NOTES_CHARS + 250));
        let bounded = sanitize_release_notes(Some(&long)).unwrap();
        assert_eq!(bounded.chars().count(), MAX_UPDATE_NOTES_CHARS);
        assert!(!bounded.ends_with(' '));

        // Truncation still respects Unicode scalar values.
        let emoji = sanitize_release_notes(Some(&"😀".repeat(MAX_UPDATE_NOTES_CHARS + 5))).unwrap();
        assert_eq!(emoji.chars().count(), MAX_UPDATE_NOTES_CHARS);
    }

    #[test]
    fn published_at_only_accepts_bounded_safe_ascii() {
        assert_eq!(sanitize_published_at(None), None);
        assert_eq!(sanitize_published_at(Some("")), None);
        assert_eq!(
            sanitize_published_at(Some(" 2026-12-22T04:00:00.000Z ")).as_deref(),
            Some("2026-12-22T04:00:00.000Z")
        );
        assert_eq!(
            sanitize_published_at(Some("2026-12-22")).as_deref(),
            Some("2026-12-22")
        );
        for invalid in [
            "2026-12-22\nEvil",
            "<script>alert(1)</script>",
            "https://evil.example/date",
            "/home/user/date",
            &"a".repeat(MAX_PUBLISHED_AT_CHARS + 1),
        ] {
            assert_eq!(sanitize_published_at(Some(invalid)), None, "{invalid:?}");
        }
    }

    #[test]
    fn map_update_info_only_returns_newer_sanitized_dto() {
        let info = map_update_info(
            "1.0.0",
            "1.1.0",
            Some("Notes\u{0007}\r\nMore\u{202E}"),
            Some("2026-12-22T04:00:00.000Z"),
        )
        .unwrap()
        .unwrap();
        assert_eq!(info.current_version, "1.0.0");
        assert_eq!(info.version, "1.1.0");
        assert_eq!(info.notes.as_deref(), Some("Notes\nMore"));
        assert_eq!(
            info.published_at.as_deref(),
            Some("2026-12-22T04:00:00.000Z")
        );
        let serialized = serde_json::to_string(&info).unwrap();
        assert!(!serialized.contains("http"));
        assert!(!serialized.contains("signature"));
        assert!(!serialized.contains("downloadUrl"));
        assert!(!serialized.contains('\u{202E}'));

        assert_eq!(
            map_update_info("1.0.0", "1.0.0", Some("x"), None).unwrap(),
            None
        );
        assert_eq!(
            map_update_info("1.1.0", "1.0.0", Some("x"), None).unwrap(),
            None
        );
        assert_eq!(
            map_update_info("1.0.0", "1.1.0", None, Some("<bad>")).unwrap(),
            Some(UpdateInfo {
                current_version: "1.0.0".into(),
                version: "1.1.0".into(),
                notes: None,
                published_at: None,
            })
        );
        assert_eq!(
            map_update_info("1.0.0", "not-semver", None, None),
            Err(UpdaterError::InvalidRemoteData)
        );
        assert_eq!(
            map_update_info("1.0.0", "2.0.0", Some("   "), None)
                .unwrap()
                .unwrap()
                .notes,
            None
        );
    }

    #[tokio::test]
    async fn check_for_update_maps_available_up_to_date_and_errors_without_installing() {
        let backend = FakeBackend::new(
            vec![
                Ok(Some(remote("1.1.0"))),
                Ok(None),
                Ok(Some(remote("1.0.0"))),
                Ok(Some(remote("0.9.0"))),
                Err(UpdaterBackendError::Network),
                Err(UpdaterBackendError::Signature),
            ],
            Ok(()),
        );
        let info = check_for_update(&backend, "1.0.0").await.unwrap().unwrap();
        assert_eq!(info.version, "1.1.0");
        assert_eq!(info.notes.as_deref(), Some("Release notes\nLine 2"));
        assert_eq!(check_for_update(&backend, "1.0.0").await.unwrap(), None);
        assert_eq!(check_for_update(&backend, "1.0.0").await.unwrap(), None);
        assert_eq!(check_for_update(&backend, "1.0.0").await.unwrap(), None);
        assert_eq!(
            check_for_update(&backend, "1.0.0").await,
            Err(UpdaterError::Network)
        );
        assert_eq!(
            check_for_update(&backend, "1.0.0").await,
            Err(UpdaterError::Backend)
        );
        assert_eq!(
            check_for_update(&backend, "bad-version").await,
            Err(UpdaterError::InvalidRemoteData)
        );
        assert_eq!(
            backend.installs.load(AtomicOrdering::SeqCst),
            0,
            "check must never call install or download"
        );
        assert_eq!(backend.checks.load(AtomicOrdering::SeqCst), 6);
        assert!(
            backend
                .calls()
                .iter()
                .all(|call| matches!(call, Call::Check))
        );
    }

    #[tokio::test]
    async fn install_requires_matching_approved_version_and_rechecks_before_installing() {
        let backend = FakeBackend::new(vec![Ok(Some(remote("1.1.0")))], Ok(()));
        let result = install_update(&backend, "1.0.0", "1.1.0").await.unwrap();
        assert_eq!(
            result,
            UpdateInstallResult {
                version: "1.1.0".into(),
                installed: true,
                restart_required: true,
            }
        );
        assert_eq!(
            backend.calls(),
            vec![Call::Check, Call::Install("1.1.0".into())]
        );
    }

    #[tokio::test]
    async fn install_rejects_invalid_mismatched_or_missing_updates_before_backend_install() {
        // Invalid expected version never touches the backend.
        let backend = FakeBackend::new(vec![], Ok(()));
        assert_eq!(
            install_update(&backend, "1.0.0", "not-a-version").await,
            Err(UpdaterError::InvalidVersion)
        );
        assert!(backend.calls().is_empty());
        assert_eq!(backend.installs.load(AtomicOrdering::SeqCst), 0);

        // Version mismatch: checked once, never installed.
        let backend = FakeBackend::new(vec![Ok(Some(remote("1.2.0")))], Ok(()));
        assert_eq!(
            install_update(&backend, "1.0.0", "1.1.0").await,
            Err(UpdaterError::VersionMismatch)
        );
        assert_eq!(backend.calls(), vec![Call::Check]);
        assert_eq!(backend.installs.load(AtomicOrdering::SeqCst), 0);

        // No update available.
        let backend = FakeBackend::new(vec![Ok(None)], Ok(()));
        assert_eq!(
            install_update(&backend, "1.0.0", "1.1.0").await,
            Err(UpdaterError::NoUpdateAvailable)
        );
        assert_eq!(backend.calls(), vec![Call::Check]);
        assert_eq!(backend.installs.load(AtomicOrdering::SeqCst), 0);

        // Equal/older remote versions are not installable.
        let backend = FakeBackend::new(vec![Ok(Some(remote("1.0.0")))], Ok(()));
        assert_eq!(
            install_update(&backend, "1.0.0", "1.0.0").await,
            Err(UpdaterError::NoUpdateAvailable)
        );
        assert_eq!(backend.installs.load(AtomicOrdering::SeqCst), 0);

        // Check failure prevents install.
        let backend = FakeBackend::new(vec![Err(UpdaterBackendError::Network)], Ok(()));
        assert_eq!(
            install_update(&backend, "1.0.0", "1.1.0").await,
            Err(UpdaterError::Network)
        );
        assert_eq!(backend.calls(), vec![Call::Check]);
        assert_eq!(backend.installs.load(AtomicOrdering::SeqCst), 0);

        // Invalid remote data prevents install.
        let backend = FakeBackend::new(vec![Ok(Some(remote("invalid")))], Ok(()));
        assert_eq!(
            install_update(&backend, "1.0.0", "1.1.0").await,
            Err(UpdaterError::InvalidRemoteData)
        );
        assert_eq!(backend.installs.load(AtomicOrdering::SeqCst), 0);
    }

    #[tokio::test]
    async fn install_maps_backend_errors_safely_without_returning_raw_messages() {
        for (backend_error, expected) in [
            (UpdaterBackendError::Network, UpdaterError::Network),
            (UpdaterBackendError::Signature, UpdaterError::Backend),
            (UpdaterBackendError::Other, UpdaterError::Backend),
            (
                UpdaterBackendError::VersionMismatch,
                UpdaterError::VersionMismatch,
            ),
            (
                UpdaterBackendError::NoUpdateAvailable,
                UpdaterError::NoUpdateAvailable,
            ),
        ] {
            let backend = FakeBackend::new(vec![Ok(Some(remote("1.1.0")))], Err(backend_error));
            let error = install_update(&backend, "1.0.0", "1.1.0")
                .await
                .unwrap_err();
            assert_eq!(error, expected);
            let text = error.to_string();
            assert!(!text.contains("http"));
            assert!(!text.contains('/'));
            assert_eq!(backend.installs.load(AtomicOrdering::SeqCst), 1);
        }
    }

    #[test]
    fn signed_version_validation_accepts_build_metadata_and_exact_expected_strings() {
        // Semver equality includes build metadata for exact version confirmation.
        let expected = validate_version("1.1.0+build.1").unwrap();
        assert_eq!(expected, "1.1.0+build.1");
        assert!(
            validate_version("1.1.0+build.2").unwrap() != expected,
            "different build metadata must not be accepted as the approved version"
        );
        // Precedence still treats build metadata as equal.
        assert!(!is_newer_version("1.1.0+build.1", "1.1.0+build.2").unwrap());
    }
}
