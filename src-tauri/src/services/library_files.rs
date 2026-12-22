//! Safe local library file operations (T-505): reveal in folder, open in the
//! system default player, and delete.
//!
//! [`LibraryFiles`] performs OS-facing library actions behind strict path
//! containment and explicit user intent:
//!
//! - **Open in system player** (`open_with_default_player`): fetches the
//!   library record by ID, verifies that its recorded path is lexically and
//!   canonically contained inside the effective download root and resolves to
//!   a regular non-symlink file, then delegates to a [`FileOpener`]. Production
//!   uses the opener plugin's Rust API ([`OpenerFileOpener`] ->
//!   `tauri_plugin_opener::open_path`) directly in the core, so the UI never
//!   needs opener path capabilities and paths never leave the core.
//! - **Reveal** (`reveal`): fetches the library record by ID, verifies that its
//!   recorded path is lexically and canonically contained inside the effective
//!   download root and resolves to a regular non-symlink file, then delegates
//!   to a [`FileRevealer`]. Production uses the opener plugin's Rust API
//!   ([`OpenerRevealer`] -> `tauri_plugin_opener::reveal_item_in_dir`) directly
//!   in the core, so the UI never needs opener path/reveal capabilities. A
//!   missing file returns [`LibraryFilesError::NotFound`] rather than revealing
//!   a containing folder.
//! - **Delete** (`delete`): `delete_file == false` removes only the database
//!   record (the file is kept, matching T-501). `delete_file == true` verifies
//!   the same containment rules before deleting; an already-missing file only
//!   removes the record, permission/IO failures keep both file and record, and
//!   a database-only removal removes the record without touching the file.
//!   After the physical file is removed, the record is deleted; if that database
//!   delete fails, the record is marked `missing` as a best effort so no
//!   `available` record points at a deleted file, and a safe database error is
//!   returned.
//!
//! # Safety boundaries
//!
//! - The UI sends only a library record ID and a `delete_file` boolean; paths
//!   are never accepted from the UI.
//! - Relative paths, control characters, `..`, lexical outside-root paths,
//!   canonical/symlink escapes, symlinks, directories, and other non-regular
//!   files are rejected without reading, revealing, or deleting anything.
//! - Errors and logs carry only static categories/reasons; raw paths, SQL,
//!   item IDs, and opener error text are never included.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use fetchly_shared::LibraryItemStatus;
use sqlx::SqlitePool;

use super::library_service::MAX_LIBRARY_ID_BYTES;
use crate::database::DatabaseError;
use crate::repositories::{LibraryRepository, SqliteLibraryRepository};

/// Safe failure categories reported by a [`FileRevealer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RevealError {
    /// The OS denied access to the file manager/reveal action.
    #[error("permission denied")]
    PermissionDenied,
    /// The file disappeared before it could be revealed.
    #[error("file not found")]
    NotFound,
    /// Revealing is not supported on this platform.
    #[error("not supported on this platform")]
    Unsupported,
    /// Any other revealer failure (never includes paths or system text).
    #[error("reveal failed")]
    Failed,
}

impl RevealError {
    /// Stable, non-sensitive category for sanitized logs.
    pub const fn category(self) -> &'static str {
        match self {
            Self::PermissionDenied => "permission_denied",
            Self::NotFound => "not_found",
            Self::Unsupported => "unsupported",
            Self::Failed => "failed",
        }
    }
}

/// Safe failure categories reported when opening a file in the system's
/// default media player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum OpenError {
    /// The OS denied access to launch the default player for the file.
    #[error("permission denied")]
    PermissionDenied,
    /// The file disappeared before it could be opened.
    #[error("file not found")]
    NotFound,
    /// Opening with the system default player is not supported here.
    #[error("not supported on this platform")]
    Unsupported,
    /// Any other opener failure (never includes paths or system text).
    #[error("open failed")]
    Failed,
}

impl OpenError {
    /// Stable, non-sensitive category for sanitized logs.
    pub const fn category(self) -> &'static str {
        match self {
            Self::PermissionDenied => "permission_denied",
            Self::NotFound => "not_found",
            Self::Unsupported => "unsupported",
            Self::Failed => "failed",
        }
    }
}

/// Abstraction over launching the OS default application for a local file.
///
/// Production uses [`OpenerFileOpener`]; tests inject a recorder/failure double
/// so no test launches a real external player.
pub trait FileOpener: Send + Sync {
    /// Opens the validated canonical file path with the system default player.
    fn open_with_default_player(&self, path: &Path) -> Result<(), OpenError>;
}

/// Production file opener backed by the opener plugin's Rust API.
///
/// Calling the plugin API directly from the core keeps the Tauri capability set
/// at least privilege: the WebView has no `opener:allow-open-path` permission
/// for arbitrary files.
#[derive(Debug, Clone, Copy, Default)]
pub struct OpenerFileOpener;

impl FileOpener for OpenerFileOpener {
    fn open_with_default_player(&self, path: &Path) -> Result<(), OpenError> {
        match tauri_plugin_opener::open_path(path, None::<&str>) {
            Ok(()) => Ok(()),
            Err(error) => Err(classify_open_opener_error(&error)),
        }
    }
}

fn classify_open_opener_error(error: &tauri_plugin_opener::Error) -> OpenError {
    match classify_opener_error(error) {
        RevealError::PermissionDenied => OpenError::PermissionDenied,
        RevealError::NotFound => OpenError::NotFound,
        RevealError::Unsupported => OpenError::Unsupported,
        RevealError::Failed => OpenError::Failed,
    }
}

/// Abstraction over the OS "reveal in folder" action.
///
/// Production uses [`OpenerRevealer`]; tests inject a recorder/failure double
/// so no test launches a real file manager.
pub trait FileRevealer: Send + Sync {
    /// Reveals the validated canonical file path in its containing folder.
    fn reveal(&self, path: &Path) -> Result<(), RevealError>;
}

/// Production revealer backed by the opener plugin's Rust API.
///
/// Calling the plugin API directly from the core keeps the Tauri capability
/// set at least privilege: the WebView has no `opener:allow-open-path` or
/// `opener:allow-reveal-item-in-dir` permission.
#[derive(Debug, Clone, Copy, Default)]
pub struct OpenerRevealer;

impl FileRevealer for OpenerRevealer {
    fn reveal(&self, path: &Path) -> Result<(), RevealError> {
        match tauri_plugin_opener::reveal_item_in_dir(path) {
            Ok(()) => Ok(()),
            Err(error) => Err(classify_opener_error(&error)),
        }
    }
}

fn classify_opener_error(error: &tauri_plugin_opener::Error) -> RevealError {
    match error {
        tauri_plugin_opener::Error::Io(io_error) => match io_error.kind() {
            io::ErrorKind::NotFound => RevealError::NotFound,
            io::ErrorKind::PermissionDenied => RevealError::PermissionDenied,
            _ => RevealError::Failed,
        },
        tauri_plugin_opener::Error::UnsupportedPlatform => RevealError::Unsupported,
        // The opener error enum is non-exhaustive and includes platform
        // variants; its message can contain paths, so never inspect/log it.
        _ => RevealError::Failed,
    }
}

/// Safe errors returned by [`LibraryFiles`] operations.
///
/// Variants carry only static categories/reasons or delegate to the sanitized
/// [`DatabaseError`]; raw paths, SQL, item IDs, and opener text are never
/// included. Errors map to UI-safe [`fetchly_shared::ApiError`] values in
/// `app/error.rs`.
#[derive(Debug, thiserror::Error)]
pub enum LibraryFilesError {
    /// The library record or its file does not exist.
    #[error("library item not found")]
    NotFound,
    /// A library record ID failed validation.
    #[error("invalid library input ({field}): {reason}")]
    InvalidInput {
        /// Stable field category for safe details.
        field: &'static str,
        /// Static reason (never echoes user input).
        reason: &'static str,
    },
    /// The recorded path failed containment or regular-file safety checks.
    #[error("recorded file path is unsafe or outside the download root")]
    PathOutsideRoot,
    /// The filesystem denied access to the recorded file or folder.
    #[error("filesystem permission denied")]
    PermissionDenied,
    /// The OS reveal action failed with a safe category.
    #[error("file reveal failed: {0}")]
    RevealFailed(RevealError),
    /// The OS default-player launch failed with a safe category.
    #[error("file open failed: {0}")]
    OpenFailed(OpenError),
    /// An unexpected filesystem operation failed (no raw path included).
    #[error("library file operation failed")]
    FileIo,
    /// SQLite persistence failed.
    #[error(transparent)]
    Database(#[from] DatabaseError),
}

impl LibraryFilesError {
    /// Stable, non-sensitive error category for sanitized logs.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::InvalidInput { .. } => "invalid_input",
            Self::PathOutsideRoot => "path_outside_root",
            Self::PermissionDenied => "permission_denied",
            Self::RevealFailed(_) => "reveal_failed",
            Self::OpenFailed(_) => "open_failed",
            Self::FileIo => "file_io",
            Self::Database(_) => "database",
        }
    }
}

/// Safe local library file operations backed by SQLite and an explicit download
/// root.
#[derive(Clone)]
pub struct LibraryFiles {
    repo: SqliteLibraryRepository,
    root: PathBuf,
    revealer: Arc<dyn FileRevealer>,
    opener: Arc<dyn FileOpener>,
}

impl std::fmt::Debug for LibraryFiles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LibraryFiles")
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

impl LibraryFiles {
    /// Creates a service for `pool` and an explicit download `root` using the
    /// production [`OpenerRevealer`].
    ///
    /// Production resolves `root` from the effective settings via
    /// `AppPaths::resolve_download_dir` before constructing the service; tests
    /// may pass any temporary root.
    pub fn new(pool: SqlitePool, root: impl Into<PathBuf>) -> Self {
        Self::with_revealer_and_opener(
            pool,
            root,
            Arc::new(OpenerRevealer),
            Arc::new(OpenerFileOpener),
        )
    }

    /// Creates a service with an injected revealer implementation.
    pub fn with_revealer(
        pool: SqlitePool,
        root: impl Into<PathBuf>,
        revealer: Arc<dyn FileRevealer>,
    ) -> Self {
        Self::with_revealer_and_opener(pool, root, revealer, Arc::new(OpenerFileOpener))
    }

    /// Creates a service with an injected system-player opener implementation.
    pub fn with_opener(
        pool: SqlitePool,
        root: impl Into<PathBuf>,
        opener: Arc<dyn FileOpener>,
    ) -> Self {
        Self::with_revealer_and_opener(pool, root, Arc::new(OpenerRevealer), opener)
    }

    /// Creates a service with injected revealer and opener implementations.
    pub fn with_revealer_and_opener(
        pool: SqlitePool,
        root: impl Into<PathBuf>,
        revealer: Arc<dyn FileRevealer>,
        opener: Arc<dyn FileOpener>,
    ) -> Self {
        Self {
            repo: SqliteLibraryRepository::new(pool),
            root: root.into(),
            revealer,
            opener,
        }
    }

    /// Creates a service around an existing repository and revealer.
    pub fn from_repository(
        repo: SqliteLibraryRepository,
        root: impl Into<PathBuf>,
        revealer: Arc<dyn FileRevealer>,
    ) -> Self {
        Self {
            repo,
            root: root.into(),
            revealer,
            opener: Arc::new(OpenerFileOpener),
        }
    }

    /// Returns the underlying library repository.
    pub fn repository(&self) -> &SqliteLibraryRepository {
        &self.repo
    }

    /// Returns the download root used for path containment.
    pub fn download_root(&self) -> &Path {
        &self.root
    }

    /// Reveals a library item's verified file in the OS file manager.
    ///
    /// The record must exist and its recorded path must pass lexical +
    /// canonical containment inside the configured root and resolve to an
    /// existing regular non-symlink file. Missing files return
    /// [`LibraryFilesError::NotFound`].
    pub async fn reveal(&self, item_id: &str) -> Result<(), LibraryFilesError> {
        validate_item_id(item_id)?;
        let item = self
            .repo
            .get(item_id)
            .await?
            .ok_or(LibraryFilesError::NotFound)?;

        let canonical_path = match verify_contained_file(&self.root, &item.file_path) {
            Ok(path) => path,
            Err(error) => return Err(log_and_map_path_error(error, "library_reveal")),
        };

        match self.revealer.reveal(&canonical_path) {
            Ok(()) => {
                tracing::info!(
                    operation = "library_reveal",
                    outcome = "revealed",
                    "library file revealed in folder"
                );
                Ok(())
            }
            Err(reveal_error) => {
                tracing::warn!(
                    operation = "library_reveal",
                    reason = reveal_error.category(),
                    "library file reveal failed"
                );
                Err(LibraryFilesError::RevealFailed(reveal_error))
            }
        }
    }

    /// Opens a library item's verified file in the OS default media player.
    ///
    /// The record must exist and its recorded path must pass lexical +
    /// canonical containment inside the configured root and resolve to an
    /// existing regular non-symlink file. Missing files return
    /// [`LibraryFilesError::NotFound`].
    pub async fn open_with_default_player(&self, item_id: &str) -> Result<(), LibraryFilesError> {
        validate_item_id(item_id)?;
        let item = self
            .repo
            .get(item_id)
            .await?
            .ok_or(LibraryFilesError::NotFound)?;

        let canonical_path = match verify_contained_file(&self.root, &item.file_path) {
            Ok(path) => path,
            Err(error) => return Err(log_and_map_path_error(error, "library_play")),
        };

        match self.opener.open_with_default_player(&canonical_path) {
            Ok(()) => {
                tracing::info!(
                    operation = "library_play",
                    outcome = "opened",
                    "library file opened in system player"
                );
                Ok(())
            }
            Err(open_error) => {
                tracing::warn!(
                    operation = "library_play",
                    reason = open_error.category(),
                    "library file system-player open failed"
                );
                Err(LibraryFilesError::OpenFailed(open_error))
            }
        }
    }

    /// Deletes a library item's record, and optionally its physical file.
    ///
    /// - `delete_file == false`: removes only the database record; the file is
    ///   never touched, even if its stored path would fail containment checks.
    /// - `delete_file == true`: verifies containment/regular-file safety before
    ///   deleting. A missing file removes only the record and succeeds.
    ///   Permission or IO failures keep both file and record. After a
    ///   successful physical deletion the record is removed; if that database
    ///   delete fails, the record is marked `missing` best-effort and a safe
    ///   database error is returned.
    pub async fn delete(&self, item_id: &str, delete_file: bool) -> Result<(), LibraryFilesError> {
        validate_item_id(item_id)?;
        let item = self
            .repo
            .get(item_id)
            .await?
            .ok_or(LibraryFilesError::NotFound)?;

        if !delete_file {
            return self.remove_record_only(item_id).await;
        }

        let canonical_path = match verify_contained_file(&self.root, &item.file_path) {
            Ok(path) => path,
            Err(ContainedPathError::Missing) => {
                // Already absent on disk (or the whole root folder is gone):
                // remove only the stale library record.
                return self
                    .remove_record_after_file_gone(item_id, "missing_file")
                    .await;
            }
            Err(error) => return Err(log_and_map_path_error(error, "library_delete")),
        };

        match fs::remove_file(&canonical_path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                // The file vanished between validation and deletion; treat it
                // exactly like an already-missing file.
                return self
                    .remove_record_after_file_gone(item_id, "file_vanished_before_delete")
                    .await;
            }
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                tracing::warn!(
                    operation = "library_delete",
                    reason = "permission_denied",
                    "library file deletion denied"
                );
                return Err(LibraryFilesError::PermissionDenied);
            }
            Err(_) => {
                tracing::warn!(
                    operation = "library_delete",
                    reason = "file_io",
                    "library file deletion failed"
                );
                return Err(LibraryFilesError::FileIo);
            }
        }

        self.remove_record_after_file_gone(item_id, "file_deleted")
            .await?;
        tracing::info!(
            operation = "library_delete",
            outcome = "file_and_record",
            "library file and record deleted"
        );
        Ok(())
    }

    async fn remove_record_only(&self, item_id: &str) -> Result<(), LibraryFilesError> {
        if self.repo.delete(item_id).await? {
            tracing::info!(
                operation = "library_delete",
                outcome = "record_only",
                "library record removed without touching the file"
            );
            Ok(())
        } else {
            Err(LibraryFilesError::NotFound)
        }
    }

    /// Removes the library record after the physical file is already gone
    /// (deleted now, missing before, or vanished in a race).
    ///
    /// If the database delete fails, a best-effort status update marks the
    /// record `missing` so no `available` record points at a deleted file, then
    /// a safe database error is returned. Logs contain only static categories.
    async fn remove_record_after_file_gone(
        &self,
        item_id: &str,
        outcome: &'static str,
    ) -> Result<(), LibraryFilesError> {
        match self.repo.delete(item_id).await {
            Ok(deleted) => {
                tracing::info!(
                    operation = "library_delete",
                    outcome,
                    record_removed = deleted,
                    "library record finalized after file removal"
                );
                Ok(())
            }
            Err(db_error) => {
                tracing::error!(
                    operation = "library_delete",
                    stage = "record_delete",
                    reason = "database",
                    "library record deletion failed after file removal"
                );
                match self
                    .repo
                    .update_status(item_id, LibraryItemStatus::Missing)
                    .await
                {
                    Ok(true) => {
                        tracing::warn!(
                            operation = "library_delete",
                            stage = "mark_missing",
                            outcome = "updated",
                            "library record marked missing after file removal"
                        );
                    }
                    Ok(false) => {
                        tracing::warn!(
                            operation = "library_delete",
                            stage = "mark_missing",
                            outcome = "record_absent",
                            "library record absent while marking missing"
                        );
                    }
                    Err(_) => {
                        tracing::error!(
                            operation = "library_delete",
                            stage = "mark_missing",
                            reason = "database",
                            "library record could not be marked missing after file removal"
                        );
                    }
                }
                Err(LibraryFilesError::Database(db_error))
            }
        }
    }
}

fn validate_item_id(item_id: &str) -> Result<(), LibraryFilesError> {
    if item_id.is_empty()
        || item_id.len() > MAX_LIBRARY_ID_BYTES
        || item_id.trim() != item_id
        || item_id.chars().any(char::is_control)
    {
        return Err(LibraryFilesError::InvalidInput {
            field: "item_id",
            reason: "invalid library item ID",
        });
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ContainedPathError {
    InvalidRoot,
    Outside,
    Missing,
    PermissionDenied,
    Io,
}

fn log_and_map_path_error(error: ContainedPathError, operation: &'static str) -> LibraryFilesError {
    match error {
        ContainedPathError::InvalidRoot => {
            tracing::warn!(
                operation,
                reason = "invalid_root",
                "library download root rejected"
            );
            LibraryFilesError::PathOutsideRoot
        }
        ContainedPathError::Outside => {
            tracing::warn!(
                operation,
                reason = "path_outside_root",
                "library file path rejected"
            );
            LibraryFilesError::PathOutsideRoot
        }
        ContainedPathError::Missing => {
            tracing::warn!(operation, reason = "file_missing", "library file missing");
            LibraryFilesError::NotFound
        }
        ContainedPathError::PermissionDenied => {
            tracing::warn!(
                operation,
                reason = "permission_denied",
                "library file access denied"
            );
            LibraryFilesError::PermissionDenied
        }
        ContainedPathError::Io => {
            tracing::warn!(operation, reason = "file_io", "library file check failed");
            LibraryFilesError::FileIo
        }
    }
}

/// Verifies that `stored_path` is a safe existing regular file inside `root`
/// and returns its canonical path.
///
/// Rejects invalid/relative roots, relative paths, control characters, `..`,
/// lexical outside-root paths (including sibling prefixes and the root itself),
/// final-component symlinks, directories/non-regular entries, canonical escapes
/// through symlinked parent directories, and canonical paths equal to or
/// outside the canonical root.
fn verify_contained_file(root: &Path, stored_path: &str) -> Result<PathBuf, ContainedPathError> {
    let normalized_root = normalize_lexical_root(root).ok_or(ContainedPathError::InvalidRoot)?;
    let candidate = normalize_contained_candidate(&normalized_root, stored_path)
        .ok_or(ContainedPathError::Outside)?;

    let canonical_root = fs::canonicalize(&normalized_root).map_err(classify_lookup_error)?;
    let root_metadata = fs::metadata(&canonical_root).map_err(classify_lookup_error)?;
    if !root_metadata.is_dir() {
        return Err(ContainedPathError::InvalidRoot);
    }

    // Inspect the stored candidate itself without following a final symlink;
    // directories, FIFOs, devices, and symlinks are never revealed or deleted.
    let metadata = fs::symlink_metadata(&candidate).map_err(classify_lookup_error)?;
    if metadata.file_type().is_symlink() || !metadata.file_type().is_file() {
        return Err(ContainedPathError::Outside);
    }

    let canonical_candidate = fs::canonicalize(&candidate).map_err(classify_lookup_error)?;
    if canonical_candidate == canonical_root || !canonical_candidate.starts_with(&canonical_root) {
        return Err(ContainedPathError::Outside);
    }
    let final_metadata = fs::metadata(&canonical_candidate).map_err(classify_lookup_error)?;
    if !final_metadata.is_file() {
        return Err(ContainedPathError::Outside);
    }
    Ok(canonical_candidate)
}

fn classify_lookup_error(error: io::Error) -> ContainedPathError {
    match error.kind() {
        io::ErrorKind::NotFound => ContainedPathError::Missing,
        io::ErrorKind::PermissionDenied => ContainedPathError::PermissionDenied,
        _ => ContainedPathError::Io,
    }
}

fn normalize_lexical_root(root: &Path) -> Option<PathBuf> {
    let root_text = root.as_os_str().to_string_lossy();
    if root_text.is_empty() || root_text.chars().any(char::is_control) || !root.is_absolute() {
        return None;
    }
    let mut normalized = PathBuf::new();
    for component in root.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => return None,
            Component::Normal(part) => normalized.push(part),
        }
    }
    // Reject filesystem roots as download roots; library files must live
    // strictly beneath a non-root directory.
    normalized.parent()?;
    Some(normalized)
}

fn normalize_contained_candidate(root: &Path, stored_path: &str) -> Option<PathBuf> {
    if stored_path.is_empty() || stored_path.chars().any(char::is_control) {
        return None;
    }
    let candidate = Path::new(stored_path);
    if !candidate.is_absolute() {
        return None;
    }
    let mut normalized = PathBuf::new();
    for component in candidate.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => return None,
            Component::Normal(part) => normalized.push(part),
        }
    }
    if normalized == root || !normalized.starts_with(root) {
        return None;
    }
    Some(normalized)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use fetchly_shared::LibraryItem;
    use uuid::Uuid;

    use super::*;
    use crate::database::initialize_in_memory;

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("fetchly-t505-unit-{label}-{}", Uuid::new_v4()));
            fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[derive(Default)]
    struct RecordingRevealer {
        revealed: Mutex<Vec<PathBuf>>,
        error: Option<RevealError>,
    }

    impl RecordingRevealer {
        fn new() -> Arc<Self> {
            Arc::new(Self::default())
        }

        fn failing(error: RevealError) -> Arc<Self> {
            Arc::new(Self {
                revealed: Mutex::new(Vec::new()),
                error: Some(error),
            })
        }

        fn revealed_paths(&self) -> Vec<PathBuf> {
            self.revealed.lock().expect("revealed lock").clone()
        }
    }

    impl FileRevealer for RecordingRevealer {
        fn reveal(&self, path: &Path) -> Result<(), RevealError> {
            if let Some(error) = self.error {
                return Err(error);
            }
            self.revealed
                .lock()
                .expect("revealed lock")
                .push(path.to_path_buf());
            Ok(())
        }
    }

    #[derive(Default)]
    struct RecordingOpener {
        opened: Mutex<Vec<PathBuf>>,
        error: Option<OpenError>,
    }

    impl RecordingOpener {
        fn new() -> Arc<Self> {
            Arc::new(Self::default())
        }

        fn failing(error: OpenError) -> Arc<Self> {
            Arc::new(Self {
                opened: Mutex::new(Vec::new()),
                error: Some(error),
            })
        }

        fn opened_paths(&self) -> Vec<PathBuf> {
            self.opened.lock().expect("opened lock").clone()
        }
    }

    impl FileOpener for RecordingOpener {
        fn open_with_default_player(&self, path: &Path) -> Result<(), OpenError> {
            if let Some(error) = self.error {
                return Err(error);
            }
            self.opened
                .lock()
                .expect("opened lock")
                .push(path.to_path_buf());
            Ok(())
        }
    }

    fn sample_item(id: &str, file_path: &Path) -> LibraryItem {
        LibraryItem {
            id: id.to_owned(),
            download_id: None,
            video_id: "dQw4w9WgXcQ".to_owned(),
            playlist_id: None,
            playlist_title: None,
            playlist_index: None,
            title: "Example video".to_owned(),
            channel: Some("Example channel".to_owned()),
            duration_seconds: Some(213),
            file_path: file_path.to_string_lossy().into_owned(),
            file_size_bytes: 0,
            status: LibraryItemStatus::Available,
            quality: Some("720p".to_owned()),
            format: Some("mp4".to_owned()),
            downloaded_at: "2026-12-21T00:00:00Z".to_owned(),
        }
    }

    #[test]
    fn item_id_validation_rejects_unsafe_values() {
        assert!(validate_item_id("11111111-1111-4111-8111-111111111111").is_ok());
        assert!(validate_item_id("lib-1").is_ok());
        for invalid in [
            String::new(),
            " padded ".to_owned(),
            "line\nbreak".to_owned(),
            "x".repeat(MAX_LIBRARY_ID_BYTES + 1),
        ] {
            let error = validate_item_id(&invalid).unwrap_err();
            assert!(matches!(
                error,
                LibraryFilesError::InvalidInput {
                    field: "item_id",
                    reason: "invalid library item ID"
                }
            ));
            assert_eq!(error.kind(), "invalid_input");
            if !invalid.is_empty() {
                assert!(!error.to_string().contains(&invalid));
            }
        }
    }

    #[test]
    fn lexical_path_rules_reject_roots_outside_paths_and_traversal() {
        let temp = TempDir::new("lexical");
        let root = temp.path().join("downloads");
        fs::create_dir_all(&root).expect("create root");
        let normalized_root = normalize_lexical_root(&root).expect("valid root");

        let inside = root.join("a.mp4");
        assert_eq!(
            normalize_contained_candidate(&normalized_root, inside.to_string_lossy().as_ref()),
            Some(inside.clone())
        );
        let nested = root.join("sub").join("b.mp4");
        assert_eq!(
            normalize_contained_candidate(&normalized_root, nested.to_string_lossy().as_ref()),
            Some(nested)
        );

        let sibling = temp.path().join("downloads-evil").join("a.mp4");
        for rejected in [
            "relative/a.mp4".to_owned(),
            format!("{}/../outside/secret.mp4", root.display()),
            sibling.to_string_lossy().into_owned(),
            temp.path()
                .join("outside.mp4")
                .to_string_lossy()
                .into_owned(),
            root.to_string_lossy().into_owned(),
            format!("{}/bad\nname.mp4", root.display()),
            String::new(),
        ] {
            assert!(
                normalize_contained_candidate(&normalized_root, &rejected).is_none(),
                "expected rejected candidate {rejected:?}"
            );
        }

        assert!(normalize_lexical_root(Path::new("relative/root")).is_none());
        assert!(normalize_lexical_root(Path::new("/")).is_none());
        assert!(
            normalize_lexical_root(&temp.path().join("root").join("..").join("escape")).is_none()
        );
        assert!(normalize_lexical_root(Path::new("/tmp/bad\nroot")).is_none());
    }

    #[test]
    fn contained_file_verification_handles_files_missing_entries_directories_and_symlinks() {
        let temp = TempDir::new("verify");
        let root = temp.path().join("downloads");
        let nested = root.join("nested");
        fs::create_dir_all(&nested).expect("create nested root");
        let file = nested.join("video.mp4");
        fs::write(&file, b"data").expect("write file");

        let canonical_root = fs::canonicalize(&root).expect("canonical root");
        let canonical_file = fs::canonicalize(&file).expect("canonical file");
        assert_eq!(
            verify_contained_file(&root, &file.to_string_lossy()).unwrap(),
            canonical_file
        );
        assert_eq!(
            verify_contained_file(&root, &nested.to_string_lossy()),
            Err(ContainedPathError::Outside)
        );
        assert_eq!(
            verify_contained_file(&root, &root.to_string_lossy()),
            Err(ContainedPathError::Outside)
        );
        assert_eq!(
            verify_contained_file(&root, &root.join("absent.mp4").to_string_lossy()),
            Err(ContainedPathError::Missing)
        );
        assert_eq!(
            verify_contained_file(&root, "relative/video.mp4"),
            Err(ContainedPathError::Outside)
        );
        assert_eq!(
            verify_contained_file(&root, &format!("{}/../outside.mp4", root.display()),),
            Err(ContainedPathError::Outside)
        );
        assert_eq!(
            verify_contained_file(Path::new("relative/root"), &file.to_string_lossy()),
            Err(ContainedPathError::InvalidRoot)
        );

        // A missing root behaves like a missing file (lexically contained
        // candidates cannot exist there), never probing an old root.
        let missing_root = temp.path().join("deleted-root");
        assert_eq!(
            verify_contained_file(
                &missing_root,
                &missing_root.join("video.mp4").to_string_lossy(),
            ),
            Err(ContainedPathError::Missing)
        );

        // A file used as the configured root is rejected as an invalid root.
        assert_eq!(
            verify_contained_file(&file, &file.join("child.mp4").to_string_lossy()),
            Err(ContainedPathError::InvalidRoot)
        );

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;

            let outside_dir = temp.path().join("outside");
            fs::create_dir_all(&outside_dir).expect("create outside dir");
            let outside_file = outside_dir.join("secret.mp4");
            fs::write(&outside_file, b"secret").expect("write outside file");

            let escape_link = root.join("escape.mp4");
            symlink(&outside_file, &escape_link).expect("create escape symlink");
            assert_eq!(
                verify_contained_file(&root, &escape_link.to_string_lossy()),
                Err(ContainedPathError::Outside)
            );

            let internal_link = root.join("internal.mp4");
            symlink(&file, &internal_link).expect("create internal symlink");
            assert_eq!(
                verify_contained_file(&root, &internal_link.to_string_lossy()),
                Err(ContainedPathError::Outside),
                "a symlink final component is never revealed or deleted"
            );

            let dir_link = root.join("escape-dir");
            symlink(&outside_dir, &dir_link).expect("create escape dir symlink");
            assert_eq!(
                verify_contained_file(&root, &dir_link.join("secret.mp4").to_string_lossy(),),
                Err(ContainedPathError::Outside)
            );
        }

        assert_ne!(canonical_root, canonical_file);
    }

    #[tokio::test]
    async fn service_reveals_only_verified_contained_files_and_maps_failures() {
        let pool = initialize_in_memory().await.expect("in-memory db");
        let repo = SqliteLibraryRepository::new(pool.clone());
        let temp = TempDir::new("service");
        let root = temp.path().join("downloads");
        fs::create_dir_all(&root).expect("create root");
        let file = root.join("Example [dQw4w9WgXcQ].mp4");
        fs::write(&file, b"media").expect("write file");
        let canonical_file = fs::canonicalize(&file).expect("canonical file");

        let id = Uuid::new_v4().to_string();
        repo.insert(&sample_item(&id, &file))
            .await
            .expect("insert item");

        let revealer = RecordingRevealer::new();
        let service = LibraryFiles::with_revealer(pool.clone(), root.clone(), revealer.clone());
        service.reveal(&id).await.expect("reveal valid file");
        assert_eq!(revealer.revealed_paths(), vec![canonical_file.clone()]);

        // Unknown record, missing file, and unsafe paths never reach the revealer.
        let missing_id = Uuid::new_v4().to_string();
        assert!(matches!(
            service.reveal(&missing_id).await,
            Err(LibraryFilesError::NotFound)
        ));
        let missing_file_id = Uuid::new_v4().to_string();
        repo.insert(&sample_item(&missing_file_id, &root.join("absent.mp4")))
            .await
            .expect("insert missing item");
        assert!(matches!(
            service.reveal(&missing_file_id).await,
            Err(LibraryFilesError::NotFound)
        ));
        let outside_dir = temp.path().join("outside");
        fs::create_dir_all(&outside_dir).expect("create outside");
        let outside_file = outside_dir.join("secret.mp4");
        fs::write(&outside_file, b"secret").expect("write outside");
        let outside_id = Uuid::new_v4().to_string();
        repo.insert(&sample_item(&outside_id, &outside_file))
            .await
            .expect("insert outside item");
        assert!(matches!(
            service.reveal(&outside_id).await,
            Err(LibraryFilesError::PathOutsideRoot)
        ));
        assert_eq!(
            revealer.revealed_paths(),
            vec![canonical_file],
            "rejected items must not call the revealer"
        );

        // Revealer failures surface only as safe categories.
        for (failure, expected_kind, expected_code) in [
            (
                RevealError::PermissionDenied,
                "reveal_failed",
                "permission_denied",
            ),
            (RevealError::NotFound, "reveal_failed", "not_found"),
            (RevealError::Unsupported, "reveal_failed", "unsupported"),
            (RevealError::Failed, "reveal_failed", "failed"),
        ] {
            let failing = LibraryFiles::with_revealer(
                pool.clone(),
                root.clone(),
                RecordingRevealer::failing(failure),
            );
            let error = failing.reveal(&id).await.unwrap_err();
            assert_eq!(error.kind(), expected_kind);
            assert_eq!(failure.category(), expected_code);
            let serialized = error.to_string();
            assert!(!serialized.contains(root.to_string_lossy().as_ref()));
            assert!(!serialized.contains(&id));
        }

        pool.close().await;
    }

    #[tokio::test]
    async fn service_opens_only_verified_contained_files_in_system_player() {
        let pool = initialize_in_memory().await.expect("in-memory db");
        let repo = SqliteLibraryRepository::new(pool.clone());
        let temp = TempDir::new("play");
        let root = temp.path().join("downloads");
        fs::create_dir_all(&root).expect("create root");
        let file = root.join("Example [dQw4w9WgXcQ].mp4");
        fs::write(&file, b"media").expect("write file");
        let canonical_file = fs::canonicalize(&file).expect("canonical file");

        let id = Uuid::new_v4().to_string();
        repo.insert(&sample_item(&id, &file))
            .await
            .expect("insert item");

        let opener = RecordingOpener::new();
        let service = LibraryFiles::with_opener(pool.clone(), root.clone(), opener.clone());
        service
            .open_with_default_player(&id)
            .await
            .expect("open valid file");
        assert_eq!(opener.opened_paths(), vec![canonical_file]);

        // Unknown record, missing file, and outside-root paths never reach the opener.
        let missing_id = Uuid::new_v4().to_string();
        assert!(matches!(
            service.open_with_default_player(&missing_id).await,
            Err(LibraryFilesError::NotFound)
        ));
        let missing_file_id = Uuid::new_v4().to_string();
        repo.insert(&sample_item(&missing_file_id, &root.join("absent.mp4")))
            .await
            .expect("insert missing item");
        assert!(matches!(
            service.open_with_default_player(&missing_file_id).await,
            Err(LibraryFilesError::NotFound)
        ));
        let outside_dir = temp.path().join("outside");
        fs::create_dir_all(&outside_dir).expect("create outside");
        let outside_file = outside_dir.join("secret.mp4");
        fs::write(&outside_file, b"secret").expect("write outside");
        let outside_id = Uuid::new_v4().to_string();
        repo.insert(&sample_item(&outside_id, &outside_file))
            .await
            .expect("insert outside item");
        assert!(matches!(
            service.open_with_default_player(&outside_id).await,
            Err(LibraryFilesError::PathOutsideRoot)
        ));
        assert_eq!(
            opener.opened_paths().len(),
            1,
            "rejected items must not call the opener"
        );

        // Opener failures surface only as safe categories.
        for (failure, expected_code) in [
            (OpenError::PermissionDenied, "permission_denied"),
            (OpenError::NotFound, "not_found"),
            (OpenError::Unsupported, "unsupported"),
            (OpenError::Failed, "failed"),
        ] {
            let failing = LibraryFiles::with_opener(
                pool.clone(),
                root.clone(),
                RecordingOpener::failing(failure),
            );
            let error = failing.open_with_default_player(&id).await.unwrap_err();
            assert_eq!(error.kind(), "open_failed");
            assert_eq!(failure.category(), expected_code);
            let serialized = error.to_string();
            assert!(!serialized.contains(root.to_string_lossy().as_ref()));
            assert!(!serialized.contains(&id));
        }

        pool.close().await;
    }
}
