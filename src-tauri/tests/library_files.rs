//! Offline integration tests for T-505 safe library file operations
//! (reveal in folder and delete with or without the physical file).
//!
//! Tests use temporary folders and SQLite databases only; no test touches the
//! network, launches a real file manager, or invokes real `yt-dlp`/`FFmpeg`.
//! The production revealer is injected through the testable helper, so reveal
//! calls are recorded without any OS side effect.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use fetchly_lib::app::AppState;
use fetchly_lib::app::commands::library::{
    COMMAND_LIBRARY_DELETE, COMMAND_LIBRARY_LIST, COMMAND_LIBRARY_REMOVE_RECORD,
    COMMAND_LIBRARY_REVEAL, COMMAND_LIBRARY_VERIFY, delete_library_item, reveal_library_item_with,
};
use fetchly_lib::app::events::NoopEventEmitter;
use fetchly_lib::app::paths::AppPaths;
use fetchly_lib::database::initialize_in_memory;
use fetchly_lib::repositories::{LibraryRepository, SqliteLibraryRepository};
use fetchly_lib::services::{FileRevealer, LibraryFiles, RevealError};
use fetchly_shared::{ApiError, AppInfo, ErrorCode, LibraryItem, LibraryItemStatus, SettingsPatch};
use uuid::Uuid;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("fetchly-t505-{label}-{}", Uuid::new_v4()));
        fs::create_dir_all(&path).expect("create temporary test directory");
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

fn app_info() -> AppInfo {
    AppInfo {
        name: "Fetchly".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        identifier: "com.samirammar.fetchly".to_owned(),
    }
}

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent directories");
    }
    fs::write(path, bytes).expect("write test file");
}

async fn configured_state(temp: &TempDir, root: &Path) -> AppState {
    let paths = AppPaths::from_base_dirs(
        temp.path().join("app-data"),
        temp.path().join("logs"),
        temp.path().join("downloads"),
    );
    let state = AppState::initialize_with(paths, Arc::new(NoopEventEmitter), app_info())
        .await
        .expect("initialize app state");
    state
        .settings()
        .update(&SettingsPatch {
            download_dir: Some(Some(root.to_string_lossy().into_owned())),
            ..SettingsPatch::default()
        })
        .await
        .expect("configure download root");
    state
}

async fn shutdown(state: AppState) {
    state.downloads().shutdown().await;
    state.pool().close().await;
}

fn sample_item(id: &str, file_path: &str) -> LibraryItem {
    LibraryItem {
        id: id.to_owned(),
        download_id: None,
        video_id: "dQw4w9WgXcQ".to_owned(),
        playlist_id: None,
        playlist_title: None,
        playlist_index: None,
        title: "Example video".to_owned(),
        channel: Some("Example channel".to_owned()),
        duration_seconds: Some(19),
        file_path: file_path.to_owned(),
        file_size_bytes: 0,
        status: LibraryItemStatus::Available,
        quality: Some("720p".to_owned()),
        format: Some("mp4".to_owned()),
        downloaded_at: "2026-12-21T00:00:00Z".to_owned(),
    }
}

async fn insert_item_at(
    state: &AppState,
    file_path: &str,
    status: LibraryItemStatus,
) -> LibraryItem {
    let item = sample_item(&Uuid::new_v4().to_string(), file_path);
    let mut item = item;
    item.status = status;
    SqliteLibraryRepository::new(state.pool().clone())
        .insert(&item)
        .await
        .expect("insert library item");
    item
}

async fn insert_item(state: &AppState, file: &Path) -> LibraryItem {
    insert_item_at(state, &file.to_string_lossy(), LibraryItemStatus::Available).await
}

fn assert_no_leak<S: AsRef<str>>(error: &ApiError, sensitive: &[S]) {
    let serialized = serde_json::to_string(error).expect("serialize error");
    for value in sensitive {
        let value = value.as_ref();
        assert!(
            !serialized.contains(value),
            "serialized error must not leak {value:?}: {serialized}"
        );
    }
}

#[derive(Default)]
struct RecordingRevealer {
    revealed: Mutex<Vec<PathBuf>>,
    failure: Option<RevealError>,
}

impl RecordingRevealer {
    fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn failing(failure: RevealError) -> Arc<Self> {
        Arc::new(Self {
            revealed: Mutex::new(Vec::new()),
            failure: Some(failure),
        })
    }

    fn revealed_paths(&self) -> Vec<PathBuf> {
        self.revealed.lock().expect("revealed lock").clone()
    }
}

impl FileRevealer for RecordingRevealer {
    fn reveal(&self, path: &Path) -> Result<(), RevealError> {
        if let Some(failure) = self.failure {
            return Err(failure);
        }
        self.revealed
            .lock()
            .expect("revealed lock")
            .push(path.to_path_buf());
        Ok(())
    }
}

fn captured_roots(state: &AppState, temp: &TempDir, root: &Path) -> Vec<String> {
    vec![
        root.to_string_lossy().into_owned(),
        temp.path().to_string_lossy().into_owned(),
        state
            .paths()
            .default_download_dir()
            .to_string_lossy()
            .into_owned(),
    ]
}

#[test]
fn command_names_match_the_ui_ipc_contract() {
    assert_eq!(COMMAND_LIBRARY_LIST, "library_list");
    assert_eq!(COMMAND_LIBRARY_VERIFY, "library_verify");
    assert_eq!(COMMAND_LIBRARY_REMOVE_RECORD, "library_remove_record");
    assert_eq!(COMMAND_LIBRARY_REVEAL, "library_reveal");
    assert_eq!(COMMAND_LIBRARY_DELETE, "library_delete");
}

#[tokio::test]
async fn reveal_succeeds_for_verified_file_inside_root_and_uses_injected_revealer() {
    let temp = TempDir::new("reveal-ok");
    let root = temp.path().join("downloads");
    fs::create_dir_all(&root).expect("create download root");
    let file = root.join("Example [dQw4w9WgXcQ].mp4");
    write_file(&file, b"media-bytes");
    let state = configured_state(&temp, &root).await;
    let item = insert_item(&state, &file).await;

    let revealer = RecordingRevealer::new();
    reveal_library_item_with(&state, &item.id, revealer.clone())
        .await
        .expect("reveal valid file");
    assert_eq!(
        revealer.revealed_paths(),
        vec![fs::canonicalize(&file).expect("canonical file path")]
    );

    // The production helper path is validated through the same service; the
    // injected revealer keeps the test OS-free.
    let files = LibraryFiles::with_revealer(state.pool().clone(), root.clone(), revealer.clone());
    files.reveal(&item.id).await.expect("service reveal");
    assert_eq!(revealer.revealed_paths().len(), 2);
    assert!(file.is_file());

    shutdown(state).await;
}

#[tokio::test]
async fn reveal_rejects_invalid_unknown_missing_and_unsafe_records_without_revealing() {
    let temp = TempDir::new("reveal-reject");
    let root = temp.path().join("downloads");
    let outside_dir = temp.path().join("outside");
    let sibling_dir = temp.path().join("downloads-evil");
    fs::create_dir_all(&root).expect("create root");
    fs::create_dir_all(&outside_dir).expect("create outside dir");
    fs::create_dir_all(&sibling_dir).expect("create sibling dir");
    let inside_file = root.join("inside.mp4");
    write_file(&inside_file, b"inside");
    let outside_file = outside_dir.join("secret.mp4");
    write_file(&outside_file, b"secret");
    let sibling_file = sibling_dir.join("secret.mp4");
    write_file(&sibling_file, b"secret");
    let inside_dir = root.join("subdir");
    fs::create_dir_all(&inside_dir).expect("create directory inside root");

    let state = configured_state(&temp, &root).await;
    let revealer = RecordingRevealer::new();

    // Valid item reveals exactly once.
    let good = insert_item(&state, &inside_file).await;
    reveal_library_item_with(&state, &good.id, revealer.clone())
        .await
        .expect("reveal good item");
    assert_eq!(
        revealer.revealed_paths(),
        vec![fs::canonicalize(&inside_file).unwrap()]
    );

    // Invalid input never reaches the service.
    for invalid in ["", "not-a-uuid", "11111111-1111-4111-8111-11111111111\n"] {
        let error = reveal_library_item_with(&state, invalid, revealer.clone())
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some("item_id: invalid library item ID")
        );
        if !invalid.is_empty() {
            assert_no_leak(&error, &[invalid]);
        }
    }

    // Unknown record and missing file both return NotFound.
    let unknown_id = Uuid::new_v4().to_string();
    let error = reveal_library_item_with(&state, &unknown_id, revealer.clone())
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    assert_eq!(error.details, None);

    let missing = insert_item(&state, &root.join("absent.mp4")).await;
    let error = reveal_library_item_with(&state, &missing.id, revealer.clone())
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    assert_eq!(error.details, None);

    let mut unsafe_items = Vec::new();
    unsafe_items.push(insert_item(&state, &outside_file).await);
    unsafe_items
        .push(insert_item_at(&state, "relative/inside.mp4", LibraryItemStatus::Available).await);
    unsafe_items.push(
        insert_item_at(
            &state,
            &format!("{}/../outside/secret.mp4", root.display()),
            LibraryItemStatus::Available,
        )
        .await,
    );
    unsafe_items.push(insert_item(&state, &sibling_file).await);
    unsafe_items.push(
        insert_item_at(
            &state,
            &format!("{}/bad\nname.mp4", root.display()),
            LibraryItemStatus::Available,
        )
        .await,
    );
    unsafe_items.push(insert_item(&state, &inside_dir).await);
    unsafe_items.push(insert_item(&state, &root).await);

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;

        let escape_link = root.join("escape.mp4");
        symlink(&outside_file, &escape_link).expect("create symlink escaping root");
        unsafe_items.push(insert_item(&state, &escape_link).await);

        let internal_link = root.join("internal-link.mp4");
        symlink(&inside_file, &internal_link).expect("create symlink inside root");
        unsafe_items.push(insert_item(&state, &internal_link).await);
    }

    let sensitive = captured_roots(&state, &temp, &root);
    for item in &unsafe_items {
        let error = reveal_library_item_with(&state, &item.id, revealer.clone())
            .await
            .unwrap_err();
        assert_eq!(
            error.code,
            ErrorCode::PathOutsideRoot,
            "unsafe path must be rejected: {:?}",
            item.file_path
        );
        assert_eq!(error.details, None);
        assert_no_leak(&error, &sensitive);
    }
    assert_eq!(
        revealer.revealed_paths().len(),
        1,
        "rejected paths must never reach the revealer"
    );
    assert!(outside_file.is_file());
    assert!(sibling_file.is_file());

    // Revealer failures map to safe categories and never leak paths.
    for (failure, expected_code) in [
        (RevealError::PermissionDenied, ErrorCode::PermissionDenied),
        (RevealError::NotFound, ErrorCode::NotFound),
        (RevealError::Unsupported, ErrorCode::Internal),
        (RevealError::Failed, ErrorCode::Internal),
    ] {
        let error = reveal_library_item_with(&state, &good.id, RecordingRevealer::failing(failure))
            .await
            .unwrap_err();
        assert_eq!(error.code, expected_code);
        assert_eq!(error.details, None);
        assert_no_leak(&error, &sensitive);
    }

    shutdown(state).await;
}

#[tokio::test]
async fn service_reveals_and_deletes_with_explicit_root_and_injected_revealer() {
    let pool = initialize_in_memory().await.expect("in-memory db");
    let repo = SqliteLibraryRepository::new(pool.clone());
    let temp = TempDir::new("service");
    let root = temp.path().join("downloads");
    fs::create_dir_all(&root).expect("create root");
    let file_one = root.join("one.mp4");
    let file_two = root.join("two.mp4");
    write_file(&file_one, b"one");
    write_file(&file_two, b"two");

    let item_one = sample_item(&Uuid::new_v4().to_string(), &file_one.to_string_lossy());
    let item_two = sample_item(&Uuid::new_v4().to_string(), &file_two.to_string_lossy());
    repo.insert(&item_one).await.expect("insert item one");
    repo.insert(&item_two).await.expect("insert item two");

    let revealer = RecordingRevealer::new();
    let service = LibraryFiles::with_revealer(pool.clone(), root.clone(), revealer.clone());
    assert_eq!(service.download_root(), root.as_path());
    service.reveal(&item_one.id).await.expect("service reveal");
    assert_eq!(
        revealer.revealed_paths(),
        vec![fs::canonicalize(&file_one).unwrap()]
    );

    service
        .delete(&item_one.id, false)
        .await
        .expect("record-only delete");
    assert!(file_one.is_file());
    assert!(repo.get(&item_one.id).await.unwrap().is_none());

    service
        .delete(&item_two.id, true)
        .await
        .expect("file and record delete");
    assert!(!file_two.exists());
    assert!(repo.get(&item_two.id).await.unwrap().is_none());

    let unknown = Uuid::new_v4().to_string();
    assert!(service.reveal(&unknown).await.is_err());
    assert!(service.delete(&unknown, false).await.is_err());

    pool.close().await;
}

#[tokio::test]
async fn delete_without_file_removes_only_record_and_keeps_file() {
    let temp = TempDir::new("delete-record");
    let root = temp.path().join("downloads");
    fs::create_dir_all(&root).expect("create root");
    let file = root.join("keep-me.mp4");
    write_file(&file, b"keep");
    let state = configured_state(&temp, &root).await;
    let item = insert_item(&state, &file).await;

    // UI cancellation / record-only path: the file must never be touched.
    assert!(file.is_file());
    delete_library_item(&state, &item.id, false)
        .await
        .expect("remove record only");
    assert!(file.is_file(), "record-only delete must keep the file");
    assert_eq!(fs::read(&file).unwrap(), b"keep");
    assert!(
        SqliteLibraryRepository::new(state.pool().clone())
            .get(&item.id)
            .await
            .unwrap()
            .is_none()
    );

    // Repeated delete is NotFound and still leaves the file intact.
    let error = delete_library_item(&state, &item.id, false)
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    assert_eq!(error.details, None);
    assert!(file.is_file());

    // Invalid input is rejected before any file or database work.
    let error = delete_library_item(&state, "bad-id\nsecret", false)
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert_eq!(
        error.details.as_deref(),
        Some("item_id: invalid library item ID")
    );
    assert_no_leak(&error, &["secret"]);

    // Record-only deletion does not require path containment; the file stays.
    let outside_file = temp.path().join("outside-keep.mp4");
    write_file(&outside_file, b"outside");
    let outside_item = insert_item(&state, &outside_file).await;
    delete_library_item(&state, &outside_item.id, false)
        .await
        .expect("record-only delete for outside path");
    assert!(outside_file.is_file());
    assert!(
        SqliteLibraryRepository::new(state.pool().clone())
            .get(&outside_item.id)
            .await
            .unwrap()
            .is_none()
    );

    shutdown(state).await;
}

#[tokio::test]
async fn delete_with_file_removes_only_verified_file_and_record() {
    let temp = TempDir::new("delete-file");
    let root = temp.path().join("downloads");
    fs::create_dir_all(&root).expect("create root");
    let file = root.join("nested").join("target.mp4");
    write_file(&file, b"target");
    let sibling = root.join("nested").join("unrelated.mp4");
    write_file(&sibling, b"unrelated");
    let other_file = root.join("other.mp4");
    write_file(&other_file, b"other");

    let state = configured_state(&temp, &root).await;
    let item = insert_item(&state, &file).await;
    let sibling_item = insert_item(&state, &sibling).await;
    let other_item = insert_item(&state, &other_file).await;

    delete_library_item(&state, &item.id, true)
        .await
        .expect("delete file and record");
    assert!(!file.exists());
    assert!(sibling.is_file(), "unrelated sibling file must remain");
    assert!(other_file.is_file(), "other library file must remain");
    assert!(
        file.parent().expect("parent").is_dir(),
        "deleting a file must not remove its folder"
    );

    let repo = SqliteLibraryRepository::new(state.pool().clone());
    assert!(repo.get(&item.id).await.unwrap().is_none());
    assert!(repo.get(&sibling_item.id).await.unwrap().is_some());
    assert!(repo.get(&other_item.id).await.unwrap().is_some());

    // Idempotent second call returns NotFound; other records stay valid.
    let error = delete_library_item(&state, &item.id, true)
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    assert_eq!(error.details, None);
    assert!(sibling.is_file());
    assert!(other_file.is_file());

    shutdown(state).await;
}

#[tokio::test]
async fn delete_missing_file_or_missing_root_removes_record_and_succeeds() {
    let temp = TempDir::new("delete-missing");
    let root = temp.path().join("downloads");
    fs::create_dir_all(&root).expect("create root");
    let state = configured_state(&temp, &root).await;

    // Record points to a file that no longer exists inside the root: remove
    // the record only and report success so no dangling record remains.
    let missing_item = insert_item_at(
        &state,
        &root.join("absent.mp4").to_string_lossy(),
        LibraryItemStatus::Available,
    )
    .await;
    delete_library_item(&state, &missing_item.id, true)
        .await
        .expect("delete missing file record");
    assert!(
        SqliteLibraryRepository::new(state.pool().clone())
            .get(&missing_item.id)
            .await
            .unwrap()
            .is_none()
    );

    // The whole configured download root is gone: a lexically contained
    // record is treated as missing (record removed), never deleted elsewhere.
    let deleted_root = temp.path().join("deleted-root");
    state
        .settings()
        .update(&SettingsPatch {
            download_dir: Some(Some(deleted_root.to_string_lossy().into_owned())),
            ..SettingsPatch::default()
        })
        .await
        .expect("configure missing root");
    let missing_root_item = insert_item_at(
        &state,
        &deleted_root.join("video.mp4").to_string_lossy(),
        LibraryItemStatus::Available,
    )
    .await;
    delete_library_item(&state, &missing_root_item.id, true)
        .await
        .expect("delete record when root is missing");
    assert!(
        SqliteLibraryRepository::new(state.pool().clone())
            .get(&missing_root_item.id)
            .await
            .unwrap()
            .is_none()
    );

    // A record outside the missing root is still rejected, not removed.
    let outside = insert_item_at(
        &state,
        &root.join("old-root.mp4").to_string_lossy(),
        LibraryItemStatus::Available,
    )
    .await;
    let error = delete_library_item(&state, &outside.id, true)
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PathOutsideRoot);
    assert!(
        SqliteLibraryRepository::new(state.pool().clone())
            .get(&outside.id)
            .await
            .unwrap()
            .is_some()
    );

    shutdown(state).await;
}

#[tokio::test]
async fn delete_rejects_outside_tampered_and_symlink_paths_keeping_targets_and_records() {
    let temp = TempDir::new("delete-unsafe");
    let root = temp.path().join("downloads");
    let outside_dir = temp.path().join("outside");
    let sibling_dir = temp.path().join("downloads-evil");
    fs::create_dir_all(&root).expect("create root");
    fs::create_dir_all(&outside_dir).expect("create outside dir");
    fs::create_dir_all(&sibling_dir).expect("create sibling dir");
    let inside_dir = root.join("subdir");
    fs::create_dir_all(&inside_dir).expect("create inside dir");
    let inside_file = root.join("inside.mp4");
    write_file(&inside_file, b"inside");
    let outside_file = outside_dir.join("secret.mp4");
    write_file(&outside_file, b"secret");
    let sibling_file = sibling_dir.join("secret.mp4");
    write_file(&sibling_file, b"secret");

    let state = configured_state(&temp, &root).await;
    let mut unsafe_items = Vec::new();
    unsafe_items.push(insert_item(&state, &outside_file).await);
    unsafe_items
        .push(insert_item_at(&state, "relative/inside.mp4", LibraryItemStatus::Available).await);
    unsafe_items.push(
        insert_item_at(
            &state,
            &format!("{}/../outside/secret.mp4", root.display()),
            LibraryItemStatus::Available,
        )
        .await,
    );
    unsafe_items.push(insert_item(&state, &sibling_file).await);
    unsafe_items.push(
        insert_item_at(
            &state,
            &format!("{}/bad\nname.mp4", root.display()),
            LibraryItemStatus::Available,
        )
        .await,
    );
    unsafe_items.push(insert_item(&state, &inside_dir).await);
    unsafe_items.push(insert_item(&state, &root).await);
    unsafe_items.push(insert_item(&state, &root.join("absent.mp4")).await);

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;

        let escape_link = root.join("escape.mp4");
        symlink(&outside_file, &escape_link).expect("create symlink escaping root");
        unsafe_items.push(insert_item(&state, &escape_link).await);

        let internal_link = root.join("internal-link.mp4");
        symlink(&inside_file, &internal_link).expect("create symlink inside root");
        unsafe_items.push(insert_item(&state, &internal_link).await);
    }

    let repo = SqliteLibraryRepository::new(state.pool().clone());
    let sensitive = captured_roots(&state, &temp, &root);
    for item in &unsafe_items {
        // The missing file is a valid record path and removes the record only;
        // every other unsafe path must be rejected without touching anything.
        if item.file_path.ends_with("absent.mp4") {
            delete_library_item(&state, &item.id, true)
                .await
                .expect("absent contained file removes record only");
            assert!(repo.get(&item.id).await.unwrap().is_none());
            continue;
        }
        let error = delete_library_item(&state, &item.id, true)
            .await
            .unwrap_err();
        assert_eq!(
            error.code,
            ErrorCode::PathOutsideRoot,
            "unsafe path must be rejected: {:?}",
            item.file_path
        );
        assert_eq!(error.details, None);
        assert_no_leak(&error, &sensitive);
        assert!(
            repo.get(&item.id).await.unwrap().is_some(),
            "rejected delete must keep the record"
        );
    }

    assert!(outside_file.is_file());
    assert!(sibling_file.is_file());
    assert!(inside_file.is_file());
    assert!(inside_dir.is_dir());
    assert!(root.is_dir());
    #[cfg(unix)]
    {
        assert!(
            fs::symlink_metadata(root.join("escape.mp4")).is_ok(),
            "symlink must not be deleted"
        );
        assert!(fs::symlink_metadata(root.join("internal-link.mp4")).is_ok());
    }

    // Changing the configured root moves the allowed boundary: a record
    // pointing to the previous root is rejected and its file is preserved.
    let new_root = temp.path().join("new-downloads");
    fs::create_dir_all(&new_root).expect("create new root");
    state
        .settings()
        .update(&SettingsPatch {
            download_dir: Some(Some(new_root.to_string_lossy().into_owned())),
            ..SettingsPatch::default()
        })
        .await
        .expect("move download root");
    let old_root_item = insert_item(&state, &inside_file).await;
    let error = delete_library_item(&state, &old_root_item.id, true)
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PathOutsideRoot);
    assert!(inside_file.is_file());
    assert!(repo.get(&old_root_item.id).await.unwrap().is_some());

    let revealer = RecordingRevealer::new();
    let error = reveal_library_item_with(&state, &old_root_item.id, revealer.clone())
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PathOutsideRoot);
    assert!(revealer.revealed_paths().is_empty());

    shutdown(state).await;
}

#[cfg(unix)]
#[tokio::test]
async fn delete_permission_denied_keeps_file_and_record() {
    use std::os::unix::fs::PermissionsExt;

    // Permission-based failure cannot be simulated when tests run as root
    // (root bypasses directory write restrictions); skip in that case.
    // SAFETY: `geteuid` is a pure libc query without preconditions.
    if unsafe { libc::geteuid() } == 0 {
        eprintln!("skipping delete_permission_denied_keeps_file_and_record as root");
        return;
    }

    let temp = TempDir::new("delete-perm");
    let root = temp.path().join("downloads");
    let locked_dir = root.join("locked");
    fs::create_dir_all(&locked_dir).expect("create locked dir");
    let file = locked_dir.join("target.mp4");
    write_file(&file, b"protected");
    let state = configured_state(&temp, &root).await;
    let item = insert_item(&state, &file).await;

    fs::set_permissions(&locked_dir, fs::Permissions::from_mode(0o555))
        .expect("remove directory write permission");
    let result = delete_library_item(&state, &item.id, true).await;
    fs::set_permissions(&locked_dir, fs::Permissions::from_mode(0o755))
        .expect("restore directory permissions");

    let error = result.expect_err("permission failure must reject deletion");
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    assert_eq!(error.details, None);
    assert_no_leak(&error, &captured_roots(&state, &temp, &root));
    assert!(file.is_file(), "failed deletion must keep the file");
    let record = SqliteLibraryRepository::new(state.pool().clone())
        .get(&item.id)
        .await
        .expect("get record")
        .expect("record must be kept after permission failure");
    assert_eq!(record.status, LibraryItemStatus::Available);

    shutdown(state).await;
}

#[tokio::test]
async fn delete_database_failure_after_file_removal_marks_record_missing() {
    let temp = TempDir::new("delete-db-fail");
    let root = temp.path().join("downloads");
    fs::create_dir_all(&root).expect("create root");
    let file = root.join("target.mp4");
    write_file(&file, b"target");
    let state = configured_state(&temp, &root).await;
    let item = insert_item(&state, &file).await;

    // Deterministic database failure: only DELETE on library_items fails, so
    // record lookup and best-effort status update still work.
    sqlx::query(
        "CREATE TRIGGER fail_library_delete BEFORE DELETE ON library_items \
         BEGIN SELECT RAISE(ABORT, 'forced library delete failure'); END",
    )
    .execute(state.pool())
    .await
    .expect("create failing delete trigger");

    let error = delete_library_item(&state, &item.id, true)
        .await
        .expect_err("database delete failure must be reported");
    assert_eq!(error.code, ErrorCode::DatabaseError);
    assert_eq!(error.details, None);
    assert_no_leak(
        &error,
        &[
            root.to_string_lossy().into_owned(),
            "forced library delete failure".to_owned(),
            "sqlite".to_owned(),
            "trigger".to_owned(),
        ],
    );

    assert!(!file.exists(), "physical file was already removed");
    let record = SqliteLibraryRepository::new(state.pool().clone())
        .get(&item.id)
        .await
        .expect("get record")
        .expect("record kept on database failure");
    assert_eq!(
        record.status,
        LibraryItemStatus::Missing,
        "no available record may point at a deleted file"
    );
    assert_eq!(
        SqliteLibraryRepository::new(state.pool().clone())
            .list()
            .await
            .unwrap()
            .len(),
        1
    );

    shutdown(state).await;
}
