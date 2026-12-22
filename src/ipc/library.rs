//! Typed Tauri `invoke` wrappers for local library operations (T-501/T-505).
//!
//! Command names and camelCase argument shapes match
//! `src-tauri/src/app/commands/library.rs`:
//!
//! - `library_list` with optional `query` and `playlistId` keys (omitted when
//!   not set)
//! - `library_verify` with no arguments
//! - `library_remove_record` with `{ "itemId": "<uuid>" }`
//! - `library_reveal` with `{ "itemId": "<uuid>" }`
//! - `library_play` with `{ "itemId": "<uuid>" }` opening the verified file in
//!   the operating system's default video player
//! - `library_delete` with `{ "itemId": "<uuid>", "deleteFile": true|false }`
//! - `library_media_url` with `{ "itemId": "<uuid>" }` returning the core-owned
//!   playback URL (Linux loopback HTTP or the platform-mapped local protocol)
//!
//! The UI sends only record IDs, an optional search query/playlist ID, and the
//! `deleteFile` boolean; it never sends filesystem paths. Native builds keep a
//! failing stub and test the pure argument shapes.

#![allow(dead_code)]

use fetchly_shared::{ApiError, LibraryItem};

use super::{invoke_json, invoke_unit};

/// Tauri command name: list/search/filter library records (`library_list`).
pub const COMMAND_LIBRARY_LIST: &str = "library_list";
/// Tauri command name: verify all library files (`library_verify`).
pub const COMMAND_LIBRARY_VERIFY: &str = "library_verify";
/// Tauri command name: remove a library record only (`library_remove_record`).
pub const COMMAND_LIBRARY_REMOVE_RECORD: &str = "library_remove_record";
/// Tauri command name: reveal a library file in the OS file manager
/// (`library_reveal`).
pub const COMMAND_LIBRARY_REVEAL: &str = "library_reveal";
/// Tauri command name: open a library file in the OS default video player
/// (`library_play`).
pub const COMMAND_LIBRARY_PLAY: &str = "library_play";
/// Tauri command name: delete a library record and optionally its file
/// (`library_delete`).
pub const COMMAND_LIBRARY_DELETE: &str = "library_delete";
/// Tauri command name: resolve the validated playback URL for a library record
/// ID (`library_media_url`).
pub const COMMAND_LIBRARY_MEDIA_URL: &str = "library_media_url";

/// Builds the argument object for `library_list`.
///
/// Tauri exposes Rust's `playlist_id` parameter as the camelCase key
/// `playlistId`; both filters are omitted when `None` so the core applies its
/// defaults (no search query, no playlist filter).
pub fn library_list_args(query: Option<&str>, playlist_id: Option<&str>) -> serde_json::Value {
    let mut args = serde_json::Map::new();
    if let Some(query) = query {
        args.insert(
            "query".to_owned(),
            serde_json::Value::String(query.to_owned()),
        );
    }
    if let Some(playlist_id) = playlist_id {
        args.insert(
            "playlistId".to_owned(),
            serde_json::Value::String(playlist_id.to_owned()),
        );
    }
    serde_json::Value::Object(args)
}

/// Builds the argument object for `library_remove_record`.
///
/// Tauri exposes Rust's `item_id` parameter as the camelCase key `itemId`.
pub fn library_remove_record_args(item_id: &str) -> serde_json::Value {
    serde_json::json!({ "itemId": item_id })
}

/// Builds the argument object for `library_reveal`.
///
/// Only the record ID is sent; the core resolves and validates the stored
/// file path itself.
pub fn library_reveal_args(item_id: &str) -> serde_json::Value {
    serde_json::json!({ "itemId": item_id })
}

/// Builds the argument object for `library_play`.
///
/// Only the record ID is sent; the core resolves the stored path, validates it
/// inside the download root, and launches the system default video player.
pub fn library_play_args(item_id: &str) -> serde_json::Value {
    serde_json::json!({ "itemId": item_id })
}

/// Builds the argument object for `library_delete`.
///
/// Tauri exposes Rust's `item_id` as `itemId` and `delete_file` as
/// `deleteFile`. Only the record ID and the delete-file choice are sent —
/// never a filesystem path.
pub fn library_delete_args(item_id: &str, delete_file: bool) -> serde_json::Value {
    serde_json::json!({
        "itemId": item_id,
        "deleteFile": delete_file,
    })
}

/// Builds the argument object for `library_media_url`. Only the record ID is
/// sent; the core resolves the playback URL and validates it.
pub fn library_media_url_args(item_id: &str) -> serde_json::Value {
    serde_json::json!({ "itemId": item_id })
}

/// Invokes `library_list` with optional title/channel search and playlist
/// filtering, returning verified library records newest first.
pub async fn library_list(
    query: Option<&str>,
    playlist_id: Option<&str>,
) -> Result<Vec<LibraryItem>, ApiError> {
    invoke_json(
        COMMAND_LIBRARY_LIST,
        Some(library_list_args(query, playlist_id)),
    )
    .await
}

/// Invokes `library_verify` to probe every library file and return updated
/// records without deleting rows or touching files.
pub async fn library_verify() -> Result<Vec<LibraryItem>, ApiError> {
    invoke_json(COMMAND_LIBRARY_VERIFY, None).await
}

/// Invokes `library_remove_record` to remove only the database row; the file
/// on disk is preserved.
pub async fn library_remove_record(item_id: &str) -> Result<(), ApiError> {
    invoke_unit(
        COMMAND_LIBRARY_REMOVE_RECORD,
        Some(library_remove_record_args(item_id)),
    )
    .await
}

/// Invokes `library_play` to open the verified library file in the operating
/// system's default video player. Only the library record ID is sent.
pub async fn library_play(item_id: &str) -> Result<(), ApiError> {
    invoke_unit(COMMAND_LIBRARY_PLAY, Some(library_play_args(item_id))).await
}

/// Invokes `library_reveal` to reveal the record's verified file in the OS
/// file manager (path validation and OS reveal happen in the core).
pub async fn library_reveal(item_id: &str) -> Result<(), ApiError> {
    invoke_unit(COMMAND_LIBRARY_REVEAL, Some(library_reveal_args(item_id))).await
}

/// Invokes `library_media_url` to resolve the validated local playback URL
/// for a library record ID. The UI only receives the URL; media requests are
/// authorized by the core on every request.
pub async fn library_media_url(item_id: &str) -> Result<String, ApiError> {
    invoke_json(
        COMMAND_LIBRARY_MEDIA_URL,
        Some(library_media_url_args(item_id)),
    )
    .await
}

/// Invokes `library_delete`. `delete_file == true` deletes the verified
/// physical file and its record; `false` removes only the record. Deletion is
/// permanent in v1, so callers must confirm with the user first.
pub async fn library_delete(item_id: &str, delete_file: bool) -> Result<(), ApiError> {
    invoke_unit(
        COMMAND_LIBRARY_DELETE,
        Some(library_delete_args(item_id, delete_file)),
    )
    .await
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::task::{Context, Poll};

    use fetchly_shared::ErrorCode;

    use super::*;

    #[test]
    fn command_names_match_the_core_contract() {
        assert_eq!(COMMAND_LIBRARY_LIST, "library_list");
        assert_eq!(COMMAND_LIBRARY_VERIFY, "library_verify");
        assert_eq!(COMMAND_LIBRARY_REMOVE_RECORD, "library_remove_record");
        assert_eq!(COMMAND_LIBRARY_REVEAL, "library_reveal");
        assert_eq!(COMMAND_LIBRARY_PLAY, "library_play");
        assert_eq!(COMMAND_LIBRARY_DELETE, "library_delete");
        assert_eq!(COMMAND_LIBRARY_MEDIA_URL, "library_media_url");
    }

    #[test]
    fn library_list_args_use_camel_case_and_omit_unset_filters() {
        let empty = library_list_args(None, None);
        assert_eq!(empty, serde_json::json!({}));
        let object = empty.as_object().expect("args object");
        assert!(object.is_empty());

        let query_only = library_list_args(Some("cats"), None);
        assert_eq!(query_only, serde_json::json!({ "query": "cats" }));
        assert_eq!(query_only.as_object().unwrap().len(), 1);

        let playlist_only = library_list_args(None, Some("PLfetchlyTestSmall01"));
        assert_eq!(
            playlist_only,
            serde_json::json!({ "playlistId": "PLfetchlyTestSmall01" })
        );

        let both = library_list_args(Some("فيديو"), Some("PLfetchlyTestSmall01"));
        assert_eq!(
            both,
            serde_json::json!({
                "query": "فيديو",
                "playlistId": "PLfetchlyTestSmall01"
            })
        );
        let object = both.as_object().expect("args object");
        assert_eq!(object.len(), 2);
        assert!(!object.contains_key("playlist_id"));
        assert!(!object.contains_key("filePath"));
        assert!(!object.contains_key("path"));
    }

    #[test]
    fn item_id_args_send_only_the_camel_case_item_id() {
        let id = "11111111-1111-4111-8111-111111111111";
        for args in [
            library_remove_record_args(id),
            library_play_args(id),
            library_reveal_args(id),
            library_media_url_args(id),
        ] {
            assert_eq!(args, serde_json::json!({ "itemId": id }));
            let object = args.as_object().unwrap();
            assert_eq!(object.len(), 1);
            assert!(!object.contains_key("item_id"));
            assert!(!object.contains_key("filePath"));
            assert!(!object.contains_key("path"));
        }
    }

    #[test]
    fn library_delete_args_send_item_id_and_delete_file_boolean_only() {
        let id = "11111111-1111-4111-8111-111111111111";
        let keep = library_delete_args(id, false);
        assert_eq!(
            keep,
            serde_json::json!({ "itemId": id, "deleteFile": false })
        );
        let remove = library_delete_args(id, true);
        assert_eq!(
            remove,
            serde_json::json!({ "itemId": id, "deleteFile": true })
        );
        let object = remove.as_object().unwrap();
        assert_eq!(object.len(), 2);
        assert!(!object.contains_key("item_id"));
        assert!(!object.contains_key("delete_file"));
        for forbidden in ["filePath", "path", "downloadDir", "file"] {
            assert!(!object.contains_key(forbidden));
        }
    }

    #[test]
    fn native_wrappers_fail_safely_with_internal_error() {
        let waker = std::task::Waker::noop();
        let mut context = Context::from_waker(waker);

        let mut list = std::pin::pin!(library_list(None, None));
        match list.as_mut().poll(&mut context) {
            Poll::Ready(Err(error)) => assert_eq!(error.code, ErrorCode::Internal),
            _ => panic!("native library_list stub must fail immediately"),
        }

        let mut verify = std::pin::pin!(library_verify());
        match verify.as_mut().poll(&mut context) {
            Poll::Ready(Err(error)) => assert_eq!(error.code, ErrorCode::Internal),
            _ => panic!("native library_verify stub must fail immediately"),
        }

        let id = "11111111-1111-4111-8111-111111111111";
        let mut remove = std::pin::pin!(library_remove_record(id));
        match remove.as_mut().poll(&mut context) {
            Poll::Ready(Err(error)) => assert_eq!(error.code, ErrorCode::Internal),
            _ => panic!("native library_remove_record stub must fail immediately"),
        }

        let mut reveal = std::pin::pin!(library_reveal(id));
        match reveal.as_mut().poll(&mut context) {
            Poll::Ready(Err(error)) => assert_eq!(error.code, ErrorCode::Internal),
            _ => panic!("native library_reveal stub must fail immediately"),
        }

        let mut play = std::pin::pin!(library_play(id));
        match play.as_mut().poll(&mut context) {
            Poll::Ready(Err(error)) => assert_eq!(error.code, ErrorCode::Internal),
            _ => panic!("native library_play stub must fail immediately"),
        }

        let mut delete = std::pin::pin!(library_delete(id, true));
        match delete.as_mut().poll(&mut context) {
            Poll::Ready(Err(error)) => assert_eq!(error.code, ErrorCode::Internal),
            _ => panic!("native library_delete stub must fail immediately"),
        }

        let mut media_url = std::pin::pin!(library_media_url(id));
        match media_url.as_mut().poll(&mut context) {
            Poll::Ready(Err(error)) => assert_eq!(error.code, ErrorCode::Internal),
            _ => panic!("native library_media_url stub must fail immediately"),
        }
    }
}
