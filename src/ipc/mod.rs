//! Typed Tauri `invoke` wrappers and UI-safe error decoding for the Leptos UI
//! (T-105).
//!
//! Command names match `src-tauri/src/app/commands/system.rs`. Tauri 2 exposes
//! command argument names as camelCase JSON keys; `settings_update` is called
//! with `{ "patch": { ... } }` where the patch uses `SettingsPatch`'s camelCase
//! fields. Every failure is decoded into the shared `ApiError`; unexpected or
//! transport failures become a generic `internal` error so raw JS/engine
//! strings never reach the UI.
//!
//! The typed wrappers are consumed by the UI shell and feature screens
//! starting in T-106, so they stay compiled ahead of their callers.

#![allow(dead_code)]

use serde::de::DeserializeOwned;

use fetchly_shared::media::{is_valid_playlist_id, is_valid_video_id};
use fetchly_shared::{
    ApiError, AppInfo, AppSettings, EngineStatus, ErrorCode, ParsedYouTubeUrl, PlaylistInfo,
    SearchResult, SettingsPatch, VideoInfo,
};

pub mod downloads;
pub mod library;
#[allow(unused_imports)]
pub use downloads::*;
#[allow(unused_imports)]
pub use library::*;

/// Tauri command name for `app_info`.
pub const COMMAND_APP_INFO: &str = "app_info";
/// Tauri command name for `settings_get`.
pub const COMMAND_SETTINGS_GET: &str = "settings_get";
/// Tauri command name for `settings_update`.
pub const COMMAND_SETTINGS_UPDATE: &str = "settings_update";
/// Tauri command name for `engine_status`.
pub const COMMAND_ENGINE_STATUS: &str = "engine_status";
/// Tauri command name for `engine_refresh`.
pub const COMMAND_ENGINE_REFRESH: &str = "engine_refresh";
/// Tauri command name for `parse_youtube_url`.
pub const COMMAND_PARSE_YOUTUBE_URL: &str = "parse_youtube_url";
/// Tauri command name for `youtube_video_info`.
pub const COMMAND_YOUTUBE_VIDEO_INFO: &str = "youtube_video_info";
/// Tauri command name for `youtube_playlist_info`.
pub const COMMAND_YOUTUBE_PLAYLIST_INFO: &str = "youtube_playlist_info";
/// Tauri command name for `youtube_search`.
pub const COMMAND_YOUTUBE_SEARCH: &str = "youtube_search";
/// Tauri plugin command name for the scoped opener plugin (`open_url`).
pub const COMMAND_OPENER_OPEN_URL: &str = "plugin:opener|open_url";
/// Tauri plugin command name for the dialog plugin `open` command (T-601).
pub const COMMAND_DIALOG_OPEN: &str = "plugin:dialog|open";
/// Canonical YouTube watch URL prefix used for opener requests.
pub const YOUTUBE_WATCH_URL_PREFIX: &str = "https://www.youtube.com/watch?v=";
/// Canonical YouTube playlist URL prefix used for playlist metadata requests.
pub const YOUTUBE_PLAYLIST_URL_PREFIX: &str = "https://www.youtube.com/playlist?list=";

/// Builds the argument object for `settings_update`.
pub fn settings_update_args(patch: &SettingsPatch) -> serde_json::Value {
    serde_json::json!({ "patch": patch })
}

/// Builds the argument object for `parse_youtube_url`.
pub fn parse_youtube_url_args(url: &str) -> serde_json::Value {
    serde_json::json!({ "url": url })
}

/// Builds the argument object for `youtube_video_info`.
pub fn youtube_video_info_args(url: &str) -> serde_json::Value {
    serde_json::json!({ "url": url })
}

/// Builds the argument object for `youtube_playlist_info`.
pub fn youtube_playlist_info_args(url: &str) -> serde_json::Value {
    serde_json::json!({ "url": url })
}

/// Builds the argument object for `youtube_search`.
///
/// An omitted limit relies on the core default (10 results).
pub fn youtube_search_args(query: &str, limit: Option<u32>) -> serde_json::Value {
    match limit {
        Some(limit) => serde_json::json!({ "query": query, "limit": limit }),
        None => serde_json::json!({ "query": query }),
    }
}

/// Builds the canonical YouTube watch URL for a validated 11-character video
/// ID. Returns `None` for any other input so arbitrary strings never reach the
/// scoped opener.
pub fn youtube_watch_url(video_id: &str) -> Option<String> {
    if is_valid_video_id(video_id) {
        Some(format!("{YOUTUBE_WATCH_URL_PREFIX}{video_id}"))
    } else {
        None
    }
}

/// Builds the canonical YouTube playlist URL for a playlist ID accepted by the
/// T-201 parser (10–64 `[A-Za-z0-9_-]`). Returns `None` for any other input so
/// arbitrary strings never reach the playlist metadata command.
pub fn youtube_playlist_url(playlist_id: &str) -> Option<String> {
    let valid = (crate::app::router::MIN_PLAYLIST_ID_LENGTH
        ..=crate::app::router::MAX_PLAYLIST_ID_LENGTH)
        .contains(&playlist_id.len())
        && is_valid_playlist_id(playlist_id);
    if valid {
        Some(format!("{YOUTUBE_PLAYLIST_URL_PREFIX}{playlist_id}"))
    } else {
        None
    }
}

/// Builds the argument object for the scoped opener plugin `open_url` command.
pub fn opener_open_url_args(url: &str) -> serde_json::Value {
    serde_json::json!({ "url": url })
}

/// Builds the minimal argument object for the dialog plugin `open` command
/// (T-601 folder/file pickers).
///
/// Only single-item selection and the directory flag are sent; no filters,
/// default paths, or arbitrary options are accepted from the UI.
pub fn dialog_open_args(directory: bool) -> serde_json::Value {
    serde_json::json!({
        "options": {
            "directory": directory,
            "multiple": false
        }
    })
}

/// Decodes the dialog plugin `open` response into at most one path string.
///
/// Single picks return a path string or `null`; an array (multiple selection
/// or a tolerant future response) yields the first non-empty string entry.
/// Non-string shapes and empty strings are ignored so arbitrary JS values
/// never reach the settings draft.
pub fn decode_dialog_open_path(value: serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::String(path) => (!path.is_empty()).then_some(path),
        serde_json::Value::Array(items) => items.into_iter().find_map(|item| match item {
            serde_json::Value::String(path) if !path.is_empty() => Some(path),
            _ => None,
        }),
        _ => None,
    }
}

/// Decodes an `ApiError` JSON value, rebuilding the message/action keys from
/// the code so malformed or unexpected rejection values become `internal`.
pub fn decode_api_error_value(value: serde_json::Value) -> ApiError {
    match serde_json::from_value::<ApiError>(value) {
        Ok(parsed) => {
            let mut error = ApiError::new(parsed.code);
            error.details = parsed.details;
            error
        }
        Err(_) => ApiError::new(ErrorCode::Internal),
    }
}

/// Decodes the JSON text of a rejected Tauri invoke call.
pub fn decode_error_json(raw: &str) -> ApiError {
    match serde_json::from_str::<serde_json::Value>(raw) {
        Ok(value) => decode_api_error_value(value),
        Err(_) => ApiError::new(ErrorCode::Internal),
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm_invoke {
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;

    use super::{ApiError, ErrorCode, decode_error_json};

    pub(super) fn internal_error() -> ApiError {
        ApiError::new(ErrorCode::Internal)
    }

    fn invoke_function() -> Result<js_sys::Function, ApiError> {
        let window = web_sys::window().ok_or_else(internal_error)?;
        let tauri = js_sys::Reflect::get(&window, &JsValue::from_str("__TAURI__"))
            .map_err(|_| internal_error())?;
        let core = js_sys::Reflect::get(&tauri, &JsValue::from_str("core"))
            .map_err(|_| internal_error())?;
        let invoke = js_sys::Reflect::get(&core, &JsValue::from_str("invoke"))
            .map_err(|_| internal_error())?;
        invoke
            .dyn_into::<js_sys::Function>()
            .map_err(|_| internal_error())
    }

    fn to_js_payload(args: Option<serde_json::Value>) -> Result<JsValue, ApiError> {
        match args {
            Some(value) => {
                let text = serde_json::to_string(&value).map_err(|_| internal_error())?;
                js_sys::JSON::parse(&text).map_err(|_| internal_error())
            }
            None => Ok(JsValue::UNDEFINED),
        }
    }

    fn rejection_to_error(value: JsValue) -> ApiError {
        let raw = js_sys::JSON::stringify(&value)
            .ok()
            .and_then(|text| text.as_string());
        match raw {
            Some(raw) => decode_error_json(&raw),
            None => internal_error(),
        }
    }

    pub(super) async fn invoke_raw(
        command: &str,
        args: Option<serde_json::Value>,
    ) -> Result<JsValue, ApiError> {
        let invoke = invoke_function()?;
        let payload = to_js_payload(args)?;
        let result = invoke
            .call2(&JsValue::UNDEFINED, &JsValue::from_str(command), &payload)
            .map_err(rejection_to_error)?;
        let promise = result
            .dyn_into::<js_sys::Promise>()
            .map_err(|_| internal_error())?;
        JsFuture::from(promise).await.map_err(rejection_to_error)
    }

    pub(super) async fn invoke_json<T: serde::de::DeserializeOwned>(
        command: &str,
        args: Option<serde_json::Value>,
    ) -> Result<T, ApiError> {
        let value = invoke_raw(command, args).await?;
        let raw = js_sys::JSON::stringify(&value)
            .map_err(|_| internal_error())?
            .as_string()
            .ok_or_else(internal_error)?;
        serde_json::from_str(&raw).map_err(|_| internal_error())
    }

    pub(super) async fn invoke_unit(
        command: &str,
        args: Option<serde_json::Value>,
    ) -> Result<(), ApiError> {
        let _ = invoke_raw(command, args).await?;
        Ok(())
    }

    pub(super) fn decode_dialog_open_value(value: JsValue) -> Result<Option<String>, ApiError> {
        if value.is_null() || value.is_undefined() {
            return Ok(None);
        }
        let raw = js_sys::JSON::stringify(&value)
            .map_err(|_| internal_error())?
            .as_string()
            .ok_or_else(internal_error)?;
        let parsed: serde_json::Value =
            serde_json::from_str(&raw).map_err(|_| internal_error())?;
        Ok(super::decode_dialog_open_path(parsed))
    }
}

#[cfg(target_arch = "wasm32")]
async fn invoke_json<T: DeserializeOwned>(
    command: &str,
    args: Option<serde_json::Value>,
) -> Result<T, ApiError> {
    wasm_invoke::invoke_json(command, args).await
}

#[cfg(target_arch = "wasm32")]
async fn invoke_unit(command: &str, args: Option<serde_json::Value>) -> Result<(), ApiError> {
    wasm_invoke::invoke_unit(command, args).await
}

#[cfg(not(target_arch = "wasm32"))]
async fn invoke_json<T: DeserializeOwned>(
    _command: &str,
    _args: Option<serde_json::Value>,
) -> Result<T, ApiError> {
    Err(ApiError::new(ErrorCode::Internal))
}

#[cfg(not(target_arch = "wasm32"))]
async fn invoke_unit(_command: &str, _args: Option<serde_json::Value>) -> Result<(), ApiError> {
    Err(ApiError::new(ErrorCode::Internal))
}

#[cfg(target_arch = "wasm32")]
async fn invoke_dialog_open(directory: bool) -> Result<Option<String>, ApiError> {
    let value = wasm_invoke::invoke_raw(
        COMMAND_DIALOG_OPEN,
        Some(dialog_open_args(directory)),
    )
    .await?;
    wasm_invoke::decode_dialog_open_value(value)
}

#[cfg(not(target_arch = "wasm32"))]
async fn invoke_dialog_open(_directory: bool) -> Result<Option<String>, ApiError> {
    Err(ApiError::new(ErrorCode::Internal))
}

/// Opens a native single-folder picker through the least-privilege dialog
/// plugin (`plugin:dialog|open` with `directory: true`, `multiple: false`).
///
/// Returns `Ok(None)` when the user cancels. The selected path is only placed
/// into the settings draft; validation and persistence stay in the core.
pub async fn pick_folder() -> Result<Option<String>, ApiError> {
    invoke_dialog_open(true).await
}

/// Opens a native single-file picker through the least-privilege dialog plugin
/// (`plugin:dialog|open` with `directory: false`, `multiple: false`).
///
/// Returns `Ok(None)` when the user cancels.
pub async fn pick_file() -> Result<Option<String>, ApiError> {
    invoke_dialog_open(false).await
}

/// Invokes `app_info` and returns basic application metadata.
pub async fn app_info() -> Result<AppInfo, ApiError> {
    invoke_json(COMMAND_APP_INFO, None).await
}

/// Invokes `settings_get` and returns the effective settings.
pub async fn settings_get() -> Result<AppSettings, ApiError> {
    invoke_json(COMMAND_SETTINGS_GET, None).await
}

/// Invokes `settings_update` with a partial patch and returns the merged,
/// persisted settings.
pub async fn settings_update(patch: SettingsPatch) -> Result<AppSettings, ApiError> {
    invoke_json(COMMAND_SETTINGS_UPDATE, Some(settings_update_args(&patch))).await
}

/// Invokes `engine_status` and returns the cached engine status shape.
pub async fn engine_status() -> Result<EngineStatus, ApiError> {
    invoke_json(COMMAND_ENGINE_STATUS, None).await
}

/// Invokes `engine_refresh` to force a fresh discovery/version probe and
/// returns the updated engine status shape.
pub async fn engine_refresh() -> Result<EngineStatus, ApiError> {
    invoke_json(COMMAND_ENGINE_REFRESH, None).await
}

/// Invokes `parse_youtube_url` to classify and normalize a pasted YouTube URL.
pub async fn parse_youtube_url(url: &str) -> Result<ParsedYouTubeUrl, ApiError> {
    invoke_json(COMMAND_PARSE_YOUTUBE_URL, Some(parse_youtube_url_args(url))).await
}

/// Invokes `youtube_video_info` to fetch normalized video metadata.
pub async fn youtube_video_info(url: &str) -> Result<VideoInfo, ApiError> {
    invoke_json(
        COMMAND_YOUTUBE_VIDEO_INFO,
        Some(youtube_video_info_args(url)),
    )
    .await
}

/// Invokes `youtube_playlist_info` to fetch flat playlist metadata.
pub async fn youtube_playlist_info(url: &str) -> Result<PlaylistInfo, ApiError> {
    invoke_json(
        COMMAND_YOUTUBE_PLAYLIST_INFO,
        Some(youtube_playlist_info_args(url)),
    )
    .await
}

/// Invokes `youtube_search` to search YouTube and return compact results.
pub async fn youtube_search(
    query: &str,
    limit: Option<u32>,
) -> Result<Vec<SearchResult>, ApiError> {
    invoke_json(
        COMMAND_YOUTUBE_SEARCH,
        Some(youtube_search_args(query, limit)),
    )
    .await
}

/// Opens a validated video's canonical YouTube watch URL in the default
/// browser through the least-privilege opener plugin. Invalid IDs are rejected
/// in the UI and never reach the plugin command; the Tauri capability scope
/// additionally restricts URLs to `https://www.youtube.com/watch?v=*`.
pub async fn open_youtube_video(video_id: &str) -> Result<(), ApiError> {
    let Some(url) = youtube_watch_url(video_id) else {
        return Err(ApiError::from(ErrorCode::InvalidInput)
            .with_details("videoId: invalid YouTube video ID"));
    };
    invoke_unit(COMMAND_OPENER_OPEN_URL, Some(opener_open_url_args(&url))).await
}

#[cfg(test)]
mod tests {
    use fetchly_shared::{EVENT_DOWNLOAD_PROGRESS, Theme};

    use super::*;

    #[test]
    fn command_names_match_the_core_contract() {
        assert_eq!(COMMAND_APP_INFO, "app_info");
        assert_eq!(COMMAND_SETTINGS_GET, "settings_get");
        assert_eq!(COMMAND_SETTINGS_UPDATE, "settings_update");
        assert_eq!(COMMAND_ENGINE_STATUS, "engine_status");
        assert_eq!(COMMAND_ENGINE_REFRESH, "engine_refresh");
        assert_eq!(COMMAND_PARSE_YOUTUBE_URL, "parse_youtube_url");
        assert_eq!(COMMAND_YOUTUBE_VIDEO_INFO, "youtube_video_info");
        assert_eq!(COMMAND_YOUTUBE_PLAYLIST_INFO, "youtube_playlist_info");
        assert_eq!(COMMAND_YOUTUBE_SEARCH, "youtube_search");
        assert_eq!(EVENT_DOWNLOAD_PROGRESS, "download://progress");
    }

    #[test]
    fn parse_youtube_url_args_send_the_url_field() {
        assert_eq!(
            parse_youtube_url_args("https://youtu.be/dQw4w9WgXcQ"),
            serde_json::json!({ "url": "https://youtu.be/dQw4w9WgXcQ" })
        );
    }

    #[test]
    fn youtube_video_info_args_send_the_url_field() {
        assert_eq!(
            youtube_video_info_args("https://www.youtube.com/watch?v=jNQXAC9IVRw"),
            serde_json::json!({ "url": "https://www.youtube.com/watch?v=jNQXAC9IVRw" })
        );
    }

    #[test]
    fn dialog_open_args_are_minimal_and_typed_by_directory_flag() {
        assert_eq!(COMMAND_DIALOG_OPEN, "plugin:dialog|open");
        let folder = dialog_open_args(true);
        assert_eq!(
            folder,
            serde_json::json!({
                "options": {
                    "directory": true,
                    "multiple": false
                }
            })
        );
        let file = dialog_open_args(false);
        assert_eq!(
            file,
            serde_json::json!({
                "options": {
                    "directory": false,
                    "multiple": false
                }
            })
        );
        for args in [folder, file] {
            let options = args["options"].as_object().expect("options object");
            assert_eq!(options.len(), 2, "only directory and multiple may be sent");
            assert!(options.contains_key("directory"));
            assert!(options.contains_key("multiple"));
            assert_eq!(options["multiple"], serde_json::Value::Bool(false));
        }
    }

    #[test]
    fn dialog_open_path_decoding_is_tolerant_and_none_on_cancel() {
        assert_eq!(decode_dialog_open_path(serde_json::Value::Null), None);
        assert_eq!(
            decode_dialog_open_path(serde_json::json!("")),
            None
        );
        assert_eq!(
            decode_dialog_open_path(serde_json::json!("/home/user/Videos/Fetchly")),
            Some("/home/user/Videos/Fetchly".to_owned())
        );
        assert_eq!(
            decode_dialog_open_path(serde_json::json!([
                "C:\\Tools\\yt-dlp.exe",
                "/other/tool"
            ])),
            Some("C:\\Tools\\yt-dlp.exe".to_owned())
        );
        assert_eq!(decode_dialog_open_path(serde_json::json!([])), None);
        assert_eq!(
            decode_dialog_open_path(serde_json::json!({ "path": "/tmp/x" })),
            None
        );
        assert_eq!(decode_dialog_open_path(serde_json::json!(42)), None);
    }

    #[test]
    fn opener_helpers_only_build_validated_youtube_watch_urls() {
        assert_eq!(
            youtube_watch_url("dQw4w9WgXcQ").as_deref(),
            Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ")
        );
        for invalid in [
            "",
            "short",
            "dQw4w9WgXcQ!",
            "https://evil.com/watch?v=dQw4w9WgXcQ",
        ] {
            assert_eq!(youtube_watch_url(invalid), None, "input: {invalid:?}");
        }
        assert_eq!(
            opener_open_url_args("https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
            serde_json::json!({ "url": "https://www.youtube.com/watch?v=dQw4w9WgXcQ" })
        );
        assert_eq!(COMMAND_OPENER_OPEN_URL, "plugin:opener|open_url");
    }

    #[test]
    fn youtube_playlist_info_args_send_the_url_field() {
        assert_eq!(
            youtube_playlist_info_args(
                "https://www.youtube.com/playlist?list=PLfetchlyTestSmall01"
            ),
            serde_json::json!({ "url": "https://www.youtube.com/playlist?list=PLfetchlyTestSmall01" })
        );
    }

    #[test]
    fn youtube_playlist_url_validates_ids_and_builds_canonical_url() {
        assert_eq!(
            youtube_playlist_url("PLfetchlyTestSmall01").as_deref(),
            Some("https://www.youtube.com/playlist?list=PLfetchlyTestSmall01")
        );
        for invalid in [
            "",
            "short",
            "PL1234567890!",
            "https://evil.com/playlist?list=PLfetchlyTestSmall01",
        ] {
            assert_eq!(youtube_playlist_url(invalid), None, "input: {invalid:?}");
        }
    }

    #[test]
    fn youtube_search_args_send_query_and_optional_limit() {
        assert_eq!(
            youtube_search_args("public domain films", None),
            serde_json::json!({ "query": "public domain films" })
        );
        assert_eq!(
            youtube_search_args("public domain films", Some(5)),
            serde_json::json!({ "query": "public domain films", "limit": 5 })
        );
    }

    #[test]
    fn decode_error_json_handles_search_error_codes_and_static_details() {
        let decoded = decode_error_json(
            r#"{"code":"invalidInput","messageKey":"tampered","suggestedActionKey":"x","details":"query: search query must not be empty"}"#,
        );
        assert_eq!(decoded.code, ErrorCode::InvalidInput);
        assert_eq!(decoded.message_key, "invalid_input");
        assert_eq!(decoded.suggested_action_key, "action_fix_input");
        assert_eq!(
            decoded.details.as_deref(),
            Some("query: search query must not be empty")
        );

        let decoded =
            decode_error_json(r#"{"code":"network","messageKey":"x","suggestedActionKey":"y"}"#);
        assert_eq!(decoded.code, ErrorCode::Network);
        assert_eq!(decoded.message_key, "network_error");
        assert_eq!(decoded.details, None);
    }

    #[test]
    fn decode_error_json_handles_playlist_metadata_error_codes() {
        for (wire, expected) in [
            ("playlistUnavailable", ErrorCode::PlaylistUnavailable),
            ("playlistEmpty", ErrorCode::PlaylistEmpty),
        ] {
            let decoded = decode_error_json(&format!(
                r#"{{"code":"{wire}","messageKey":"x","suggestedActionKey":"y"}}"#
            ));
            assert_eq!(decoded.code, expected);
            assert_eq!(decoded.message_key, expected.message_key());
            assert_eq!(
                decoded.suggested_action_key,
                expected.suggested_action_key()
            );
            assert_eq!(decoded.details, None);
        }
    }

    #[test]
    fn settings_update_args_use_camel_case_and_omit_unset_fields() {
        let patch = SettingsPatch {
            download_dir: Some(None),
            default_quality: Some(fetchly_shared::FormatPreset::P720),
            theme: Some(Theme::Dark),
            ..SettingsPatch::default()
        };
        let args = settings_update_args(&patch);
        assert_eq!(
            args,
            serde_json::json!({
                "patch": {
                    "downloadDir": null,
                    "defaultQuality": "720p",
                    "theme": "dark"
                }
            })
        );

        let args = settings_update_args(&SettingsPatch {
            concurrency: Some(3),
            ..SettingsPatch::default()
        });
        assert_eq!(args, serde_json::json!({"patch": {"concurrency": 3}}));
    }

    #[test]
    fn decode_error_json_parses_api_errors_and_rebuilds_stable_keys() {
        let decoded = decode_error_json(
            r#"{"code":"settingsInvalid","messageKey":"tampered","suggestedActionKey":"x","details":"concurrency: must be between 1 and 3"}"#,
        );
        assert_eq!(decoded.code, ErrorCode::SettingsInvalid);
        assert_eq!(decoded.message_key, "settings_invalid");
        assert_eq!(decoded.suggested_action_key, "action_fix_input");
        assert_eq!(
            decoded.details.as_deref(),
            Some("concurrency: must be between 1 and 3")
        );

        let decoded = decode_error_json(
            r#"{"code":"databaseError","messageKey":"database_error","suggestedActionKey":"action_retry"}"#,
        );
        assert_eq!(decoded.code, ErrorCode::DatabaseError);
        assert_eq!(decoded.details, None);
    }

    #[test]
    fn decode_error_json_handles_video_metadata_error_codes() {
        let decoded = decode_error_json(
            r#"{"code":"videoPrivate","messageKey":"tampered","suggestedActionKey":"x"}"#,
        );
        assert_eq!(decoded.code, ErrorCode::VideoPrivate);
        assert_eq!(decoded.message_key, "video_private");
        assert_eq!(decoded.suggested_action_key, "action_try_another_video");
        assert_eq!(decoded.details, None);

        for (wire, expected) in [
            ("geoBlocked", ErrorCode::GeoBlocked),
            ("liveUnsupported", ErrorCode::LiveUnsupported),
            ("engineTimeout", ErrorCode::EngineTimeout),
            ("engineNotInstalled", ErrorCode::EngineNotInstalled),
            ("youtubeSignInRequired", ErrorCode::YoutubeSignInRequired),
        ] {
            let decoded = decode_error_json(&format!(
                r#"{{"code":"{wire}","messageKey":"x","suggestedActionKey":"y"}}"#
            ));
            assert_eq!(decoded.code, expected);
            assert_eq!(decoded.details, None);
        }
    }

    #[test]
    fn decode_error_json_never_leaks_transport_or_unknown_error_text() {
        for raw in [
            "\"TypeError: raw transport failure\"",
            "{\"message\":\"raw failure\"}",
            "{\"code\":\"notARealCode\",\"messageKey\":\"x\",\"suggestedActionKey\":\"y\"}",
            "not json at all",
            "null",
            "",
        ] {
            let error = decode_error_json(raw);
            assert_eq!(error.code, ErrorCode::Internal, "raw input: {raw:?}");
            assert_eq!(error.message_key, "internal_error");
            assert_eq!(error.details, None);
            let serialized = serde_json::to_string(&error).unwrap();
            assert!(!serialized.contains("raw"));
            assert!(!serialized.contains("TypeError"));
            assert!(!serialized.contains("notARealCode"));
        }
    }
}
