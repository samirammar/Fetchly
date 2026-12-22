//! Isolated `yt-dlp` playlist metadata adapter (T-203).
//!
//! The adapter validates input through the authoritative T-201 parser, runs
//! `yt-dlp --flat-playlist` through the shell-free [`ProcessRunner`], and maps
//! the flat JSON into the shared [`PlaylistInfo`]/[`PlaylistEntry`] DTOs. Raw
//! `yt-dlp` entries and stderr never leave this module.
//!
//! # Derivation rules
//!
//! - **Playlist ID**: `id` must be a non-empty string accepted by
//!   [`fetchly_shared::media::is_valid_playlist_id`]. A response that describes
//!   a different playlist than the one requested is rejected.
//! - **Title / channel**: `title` string (or `""`); channel is the first
//!   non-empty of `channel`, then `uploader`.
//! - **Item count**: `playlist_count` when it is a non-negative number, never
//!   smaller than the number of emitted entries; otherwise the number of
//!   emitted entries. When the source reports more entries than
//!   [`MAX_PLAYLIST_ENTRIES`], the list is capped and `item_count` stays the
//!   original total (`item_count > entries.len()` means "truncated"), matching
//!   the shared DTO contract.
//! - **Entry order**: the engine's `entries` array order is preserved. Each
//!   entry's 1-based `index` uses the engine's positive `playlist_index` when
//!   present, otherwise its position in the array.
//! - **Entry availability**: an entry is `available = true` only when it has a
//!   structurally valid 11-character video ID and no unavailable marker. The
//!   markers are evaluated in this order:
//!   1. Title containing `[Deleted video]` -> reason `deleted`.
//!   2. Title containing `[Private video]` -> reason `private`.
//!   3. Title containing `[Unavailable video]` -> reason `unavailable`.
//!   4. `availability` in `private`, `premium`, `subscriber_only`, or
//!      `needs_auth` -> reason `private`; `availability == "unavailable"` ->
//!      reason `unavailable`. When the playlist metadata was fetched with the
//!      app's authorized session cookies, `subscriber_only` and `premium`
//!      entries are available (the signed-in account is entitled to access).
//!   5. No valid video ID -> reason `missing_id`.
//!
//!   Unavailable entries never fail the whole playlist: they stay in order with
//!   `available = false` and a short stable reason.
//! - **Duration / channel per entry**: optional, tolerant of missing or
//!   non-numeric values; durations are rounded to whole `u32` seconds.
//!
//! A successful engine exit with zero usable entries is reported as
//! `EmptyPlaylist` (shared `ErrorCode::PlaylistEmpty`). Private, missing, and
//! unreadable playlists are classified from sanitized stderr patterns into
//! `PlaylistUnavailable`; raw stderr is never stored or shown.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use fetchly_shared::media::{is_valid_playlist_id, is_valid_video_id};
use fetchly_shared::{ErrorCode, PlaylistEntry, PlaylistInfo};
use serde_json::Value;

use crate::adapters::process_runner::{
    CancellationToken, ProcessError, ProcessRequest, ProcessRunner, TokioProcessRunner,
};
use crate::adapters::youtube_metadata::DEFAULT_YTDLP_BINARY;
use crate::domain::youtube_url::{YouTubeUrlError, parse_youtube_url};
use crate::errors::classify::{
    StderrContext, classify_engine_failure, classify_stderr, log_classified_failure,
};
use crate::services::youtube_session::{
    SESSION_ENGINE_ARGS, SessionFileError, validate_cookie_file_path,
};

/// Default timeout for flat playlist metadata extraction. Playlists are larger
/// and slower than single-video metadata (T-202 uses 30 s).
pub const DEFAULT_PLAYLIST_METADATA_TIMEOUT: Duration = Duration::from_secs(45);
/// Additional timeout for authenticated playlist metadata extraction.
pub const AUTHENTICATED_PLAYLIST_METADATA_TIMEOUT: Duration = Duration::from_secs(90);
/// Maximum captured playlist metadata JSON size (32 MiB), allowing large
/// membership/channel playlists before the app caps entries at 1,000.
pub const MAX_PLAYLIST_METADATA_STDOUT_BYTES: usize = 32 * 1024 * 1024;

/// Exact fixed flags passed before `-- <canonical_playlist_url>`.
pub const PLAYLIST_METADATA_FLAGS: [&str; 4] = [
    "--ignore-config",
    "--flat-playlist",
    "--dump-single-json",
    "--no-warnings",
];

/// Maximum number of entries returned to the UI. Larger playlists are fetched
/// with flat metadata (no per-video calls) but the entry list is capped to keep
/// the IPC payload and UI list bounded.
pub const MAX_PLAYLIST_ENTRIES: usize = 1000;

/// Errors returned by the playlist metadata adapter.
///
/// Raw stderr is never stored here; classification produces a stable
/// [`ErrorCode`] only.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlaylistMetadataError {
    /// The input URL failed T-201 parsing/validation.
    #[error(transparent)]
    InvalidUrl(#[from] YouTubeUrlError),
    /// The input is a valid YouTube URL without a playlist ID.
    #[error("the URL does not reference a playlist")]
    NotAPlaylist,
    /// The process runner failed before producing a usable exit status.
    #[error(transparent)]
    Process(#[from] ProcessError),
    /// The engine exited unsuccessfully; `code` is the stable classification.
    #[error("the playlist metadata engine reported an error")]
    EngineFailed {
        /// Stable UI-safe error code derived from sanitized stderr patterns.
        code: ErrorCode,
        /// Exit code for sanitized diagnostics.
        exit_code: Option<i32>,
    },
    /// Engine stdout was not valid playlist metadata (or had an invalid ID).
    #[error("the playlist metadata output could not be parsed")]
    Parse,
    /// Engine metadata was valid but described a different playlist ID.
    #[error("the playlist metadata output described a different playlist")]
    PlaylistIdMismatch,
    /// The playlist contains no entries.
    #[error("the playlist is empty")]
    EmptyPlaylist,
    /// A core-supplied temporary session cookie file path was invalid.
    #[error(transparent)]
    SessionFile(#[from] SessionFileError),
}

/// Builds the exact playlist metadata argument array for a canonical URL.
///
/// Callers must pass a T-201 canonical playlist URL; `--` always terminates
/// options so the URL can never be interpreted as an engine flag.
pub fn playlist_metadata_args(canonical_url: &str) -> Vec<OsString> {
    PLAYLIST_METADATA_FLAGS
        .into_iter()
        .chain(["--", canonical_url])
        .map(OsString::from)
        .collect()
}

/// Builds playlist metadata arguments with an optional validated temporary
/// cookie jar for authorized authenticated private playlists.
pub fn playlist_metadata_args_with_session(
    canonical_url: &str,
    cookies_file: Option<&Path>,
) -> Result<Vec<OsString>, SessionFileError> {
    let Some(cookies_file) = cookies_file else {
        return Ok(playlist_metadata_args(canonical_url));
    };
    let validated = validate_cookie_file_path(cookies_file)?;
    let mut args: Vec<OsString> = PLAYLIST_METADATA_FLAGS
        .into_iter()
        .map(OsString::from)
        .collect();
    args.push(OsString::from("--cookies"));
    args.push(validated.into_os_string());
    args.extend(SESSION_ENGINE_ARGS.into_iter().map(OsString::from));
    args.push(OsString::from("--"));
    args.push(OsString::from(canonical_url));
    Ok(args)
}

/// Playlist metadata adapter with an injectable process runner.
#[derive(Clone)]
pub struct PlaylistMetadataAdapter {
    runner: Arc<dyn ProcessRunner>,
    binary: PathBuf,
    timeout: Duration,
}

impl PlaylistMetadataAdapter {
    /// Creates an adapter with the default `yt-dlp` binary name and timeout.
    pub fn new(runner: Arc<dyn ProcessRunner>) -> Self {
        Self {
            runner,
            binary: PathBuf::from(DEFAULT_YTDLP_BINARY),
            timeout: DEFAULT_PLAYLIST_METADATA_TIMEOUT,
        }
    }

    /// Creates an adapter using the production [`TokioProcessRunner`].
    pub fn production() -> Self {
        Self::new(Arc::new(TokioProcessRunner::new()))
    }

    /// Overrides the engine executable path (used by tests and later by the
    /// T-301 engine manager).
    pub fn with_binary(mut self, binary: impl Into<PathBuf>) -> Self {
        self.binary = binary.into();
        self
    }

    /// Overrides the playlist metadata timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Returns the executable path/name used for engine invocations.
    pub fn binary(&self) -> &Path {
        &self.binary
    }

    /// Returns the configured playlist metadata timeout.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Fetches flat metadata for a YouTube playlist URL.
    ///
    /// Accepts both `/playlist?list=<id>` URLs and `watch?v=<id>&list=<id>`
    /// URLs, always invoking the engine with the canonical
    /// `/playlist?list=<id>` form.
    pub async fn fetch_playlist_info(
        &self,
        raw_url: &str,
    ) -> Result<PlaylistInfo, PlaylistMetadataError> {
        self.fetch_playlist_info_cancellable(raw_url, None).await
    }

    /// Fetches playlist metadata with cooperative cancellation.
    pub async fn fetch_playlist_info_cancellable(
        &self,
        raw_url: &str,
        cancel: Option<CancellationToken>,
    ) -> Result<PlaylistInfo, PlaylistMetadataError> {
        self.fetch_playlist_info_with_session(raw_url, cancel, None)
            .await
    }

    /// Fetches playlist metadata with cooperative cancellation and an optional
    /// core-created temporary session cookie file for authorized private
    /// playlists.
    pub async fn fetch_playlist_info_with_session(
        &self,
        raw_url: &str,
        cancel: Option<CancellationToken>,
        cookies_file: Option<&Path>,
    ) -> Result<PlaylistInfo, PlaylistMetadataError> {
        let parsed = parse_youtube_url(raw_url)?;
        let expected_id = parsed
            .playlist_id
            .clone()
            .ok_or(PlaylistMetadataError::NotAPlaylist)?;
        let canonical_url = parsed
            .canonical_playlist_url
            .clone()
            .ok_or(PlaylistMetadataError::NotAPlaylist)?;
        let args = playlist_metadata_args_with_session(&canonical_url, cookies_file)?;
        let authenticated = cookies_file.is_some();
        let timeout = if authenticated {
            self.timeout.max(AUTHENTICATED_PLAYLIST_METADATA_TIMEOUT)
        } else {
            self.timeout
        };

        let mut request = ProcessRequest::new(&self.binary)
            .args(args)
            .timeout(timeout)
            .max_stdout_bytes(MAX_PLAYLIST_METADATA_STDOUT_BYTES);
        if let Some(token) = cancel {
            request = request.cancel_token(token);
        }

        let output = self.runner.run(request).await?;
        if !output.status.success {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let code =
                classify_engine_failure(&stderr, output.status.code, StderrContext::Playlist);
            log_classified_failure(StderrContext::Playlist, code, output.status.code);
            return Err(PlaylistMetadataError::EngineFailed {
                code,
                exit_code: output.status.code,
            });
        }

        let info = parse_playlist_info_with_access(&output.stdout, authenticated)?;
        if info.id != expected_id {
            return Err(PlaylistMetadataError::PlaylistIdMismatch);
        }
        if info.entries.len() < info.item_count as usize {
            tracing::warn!(
                returned = info.entries.len(),
                total = info.item_count,
                "playlist metadata truncated at the entry cap"
            );
        }
        Ok(info)
    }
}

/// Parses `yt-dlp --flat-playlist --dump-single-json` output into the shared
/// [`PlaylistInfo`].
///
/// See the module documentation for the exact index, availability, and cap
/// rules. Returns [`PlaylistMetadataError::EmptyPlaylist`] when the response has
/// no entries.
pub fn parse_playlist_info(raw: &[u8]) -> Result<PlaylistInfo, PlaylistMetadataError> {
    parse_playlist_info_with_access(raw, false)
}

/// Parses playlist metadata with an explicit authenticated-session flag.
///
/// Only when `authenticated` is true (the engine ran with the app's own
/// session cookie jar) are `subscriber_only` and `premium` entries accepted as
/// available; `private`, `needs_auth`, and `unavailable` entries stay
/// unavailable.
pub fn parse_playlist_info_with_access(
    raw: &[u8],
    authenticated: bool,
) -> Result<PlaylistInfo, PlaylistMetadataError> {
    let value: Value = serde_json::from_slice(raw).map_err(|_| PlaylistMetadataError::Parse)?;
    if !value.is_object() {
        return Err(PlaylistMetadataError::Parse);
    }

    let id = string_field(&value, "id")
        .filter(|id| is_valid_playlist_id(id))
        .ok_or(PlaylistMetadataError::Parse)?;
    let title = value
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let channel = string_field(&value, "channel").or_else(|| string_field(&value, "uploader"));

    let raw_entries: &[Value] = match value.get("entries") {
        Some(Value::Array(entries)) => entries,
        Some(Value::Null) | None => &[],
        Some(_) => return Err(PlaylistMetadataError::Parse),
    };
    if raw_entries.is_empty() {
        return Err(PlaylistMetadataError::EmptyPlaylist);
    }

    let reported_count = value.get("playlist_count").and_then(number_as_u32);
    let raw_count = u32::try_from(raw_entries.len()).unwrap_or(u32::MAX);
    let item_count = reported_count.map_or(raw_count, |count| count.max(raw_count));

    let entries = raw_entries
        .iter()
        .take(MAX_PLAYLIST_ENTRIES)
        .enumerate()
        .map(|(offset, entry)| parse_entry(entry, offset, authenticated))
        .collect();

    Ok(PlaylistInfo {
        id,
        title,
        channel,
        item_count,
        entries,
    })
}

/// Maps sanitized `yt-dlp` stderr fragments to a stable shared [`ErrorCode`].
///
/// Delegates to the unified T-405 classifier in playlist context; matching
/// order and sanitization rules live in [`crate::errors::classify`].
pub fn classify_playlist_stderr(stderr: &str) -> ErrorCode {
    classify_stderr(stderr, StderrContext::Playlist)
}

fn parse_entry(value: &Value, offset: usize, authenticated: bool) -> PlaylistEntry {
    let position = u32::try_from(offset.saturating_add(1)).unwrap_or(u32::MAX);
    let index = value
        .get("playlist_index")
        .and_then(number_as_u32)
        .filter(|index| *index > 0)
        .unwrap_or(position);

    let title = value
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let video_id = string_field(value, "id").filter(|id| is_valid_video_id(id));
    let channel = string_field(value, "channel").or_else(|| string_field(value, "uploader"));
    let duration_seconds = value.get("duration").and_then(number_as_u32);
    let availability = value
        .get("availability")
        .and_then(Value::as_str)
        .map(str::to_ascii_lowercase);

    let unavailable_reason = unavailable_reason(
        &title,
        availability.as_deref(),
        video_id.is_some(),
        authenticated,
    );
    let available = video_id.is_some() && unavailable_reason.is_none();

    PlaylistEntry {
        video_id,
        index,
        title,
        channel,
        duration_seconds,
        available,
        unavailable_reason,
    }
}

fn unavailable_reason(
    title: &str,
    availability: Option<&str>,
    has_valid_id: bool,
    authenticated: bool,
) -> Option<String> {
    let lower_title = title.to_ascii_lowercase();
    if lower_title.contains("deleted video") {
        return Some("deleted".to_owned());
    }
    if lower_title.contains("private video") {
        return Some("private".to_owned());
    }
    if lower_title.contains("unavailable video") {
        return Some("unavailable".to_owned());
    }

    match availability {
        Some("subscriber_only" | "premium") if authenticated => {}
        Some("private" | "premium" | "subscriber_only" | "needs_auth") => {
            return Some("private".to_owned());
        }
        Some("unavailable") => return Some("unavailable".to_owned()),
        _ => {}
    }

    if !has_valid_id {
        return Some("missing_id".to_owned());
    }

    None
}

fn string_field(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn number_as_u32(value: &Value) -> Option<u32> {
    if let Some(integer) = value.as_u64() {
        return u32::try_from(integer).ok();
    }
    let float = value
        .as_f64()
        .filter(|number| number.is_finite() && *number >= 0.0)?;
    let rounded = float.round();
    if rounded > f64::from(u32::MAX) {
        return None;
    }
    Some(rounded as u32)
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::Mutex;

    use serde_json::json;

    use super::*;
    use crate::adapters::process_runner::{ProcessOutput, ProcessStatus, ProcessStream};
    use crate::services::youtube_session::{SessionCookie, TemporaryCookieFile};

    const SMALL_FIXTURE: &[u8] =
        include_bytes!("../../../test-assets/fixtures/playlist-small.json");
    const UNAVAILABLE_FIXTURE: &[u8] =
        include_bytes!("../../../test-assets/fixtures/playlist-with-unavailable.json");
    const EMPTY_FIXTURE: &[u8] =
        include_bytes!("../../../test-assets/fixtures/playlist-empty.json");
    const LARGE_FIXTURE: &[u8] =
        include_bytes!("../../../test-assets/fixtures/playlist-large.json");
    const FULL_FIXTURE: &[u8] = include_bytes!("../../../test-assets/fixtures/playlist.json");

    const PRIVATE_PLAYLIST_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/playlist-private.stderr.txt");
    const NOT_FOUND_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/playlist-not-found.stderr.txt");
    const EMPTY_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/playlist-empty.stderr.txt");
    const SIGN_IN_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/sign-in-required.stderr.txt");
    const NETWORK_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/network-error.stderr.txt");
    const INVALID_URL_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/invalid-url.stderr.txt");
    const GENERIC_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/generic-failure.stderr.txt");
    const UNAVAILABLE_VIDEO_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/video-unavailable.stderr.txt");

    struct MockProcessRunner {
        requests: Mutex<Vec<ProcessRequest>>,
        responses: Mutex<VecDeque<Result<ProcessOutput, ProcessError>>>,
    }

    impl MockProcessRunner {
        fn new(responses: Vec<Result<ProcessOutput, ProcessError>>) -> Arc<Self> {
            Arc::new(Self {
                requests: Mutex::new(Vec::new()),
                responses: Mutex::new(responses.into()),
            })
        }

        fn requests(&self) -> Vec<ProcessRequest> {
            self.requests.lock().expect("requests lock").clone()
        }
    }

    impl ProcessRunner for MockProcessRunner {
        fn run(
            &self,
            request: ProcessRequest,
        ) -> Pin<Box<dyn Future<Output = Result<ProcessOutput, ProcessError>> + Send + '_>>
        {
            self.requests.lock().expect("requests lock").push(request);
            let response = self
                .responses
                .lock()
                .expect("responses lock")
                .pop_front()
                .unwrap_or_else(|| Ok(failure_output(GENERIC_STDERR.as_bytes(), 1)));
            Box::pin(async move { response })
        }
    }

    fn success_output(stdout: &[u8]) -> Result<ProcessOutput, ProcessError> {
        Ok(ProcessOutput {
            status: ProcessStatus {
                success: true,
                code: Some(0),
            },
            stdout: stdout.to_vec(),
            stderr: Vec::new(),
            stderr_truncated: false,
        })
    }

    fn failure_output(stderr: &[u8], code: i32) -> ProcessOutput {
        ProcessOutput {
            status: ProcessStatus {
                success: false,
                code: Some(code),
            },
            stdout: Vec::new(),
            stderr: stderr.to_vec(),
            stderr_truncated: false,
        }
    }

    fn parse_json(value: Value) -> Result<PlaylistInfo, PlaylistMetadataError> {
        parse_playlist_info(value.to_string().as_bytes())
    }

    #[test]
    fn parses_normal_playlist_in_original_order() {
        let info = parse_playlist_info(SMALL_FIXTURE).expect("small fixture parses");
        assert_eq!(info.id, "PLfetchlyTestSmall01");
        assert_eq!(info.title, "Public Domain Short Films (Sample)");
        assert_eq!(info.channel.as_deref(), Some("Public Domain Stuff"));
        assert_eq!(info.item_count, 4);
        assert_eq!(info.entries.len(), 4);

        let ids: Vec<&str> = info
            .entries
            .iter()
            .map(|entry| entry.video_id.as_deref().unwrap_or_default())
            .collect();
        assert_eq!(
            ids,
            vec!["B-yqjttO1_Q", "ygp-OQY8ruM", "Xf7gMgah3W0", "S_LaSgiS5lA"]
        );
        assert_eq!(
            info.entries
                .iter()
                .map(|entry| entry.index)
                .collect::<Vec<_>>(),
            vec![1, 2, 3, 4]
        );
        assert_eq!(info.entries[0].title, "The Private Life of a Cat (1947)");
        assert_eq!(info.entries[0].duration_seconds, Some(1322));
        assert!(info.entries.iter().all(|entry| entry.available));
        assert!(
            info.entries
                .iter()
                .all(|entry| entry.unavailable_reason.is_none())
        );
    }

    #[test]
    fn parses_full_fixture_without_per_video_metadata() {
        let info = parse_playlist_info(FULL_FIXTURE).expect("full fixture parses");
        assert_eq!(info.id, "PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz");
        assert_eq!(info.item_count, 367);
        assert_eq!(info.entries.len(), 367);
        assert_eq!(info.entries[0].video_id.as_deref(), Some("B-yqjttO1_Q"));
        assert_eq!(info.entries[366].video_id.as_deref(), Some("K46CeHKGYRQ"));
        assert!(info.entries.iter().all(|entry| entry.available));
    }

    #[test]
    fn flags_private_deleted_and_missing_entries_without_failing_the_playlist() {
        let info = parse_playlist_info(UNAVAILABLE_FIXTURE).expect("unavailable fixture parses");
        assert_eq!(info.id, "PLfetchlyTestUnavail");
        assert_eq!(info.item_count, 5);
        assert_eq!(info.entries.len(), 5);
        assert_eq!(
            info.entries
                .iter()
                .map(|entry| entry.index)
                .collect::<Vec<_>>(),
            vec![1, 2, 3, 4, 5]
        );

        assert!(info.entries[0].available);
        assert_eq!(info.entries[0].unavailable_reason, None);

        assert!(!info.entries[1].available);
        assert_eq!(
            info.entries[1].unavailable_reason.as_deref(),
            Some("private")
        );
        assert_eq!(info.entries[1].video_id.as_deref(), Some("ygp-OQY8ruM"));

        assert!(!info.entries[2].available);
        assert_eq!(
            info.entries[2].unavailable_reason.as_deref(),
            Some("deleted")
        );
        assert_eq!(info.entries[2].video_id, None);

        assert!(info.entries[3].available);
        assert_eq!(info.entries[3].video_id.as_deref(), Some("Xf7gMgah3W0"));

        assert!(!info.entries[4].available);
        assert_eq!(
            info.entries[4].unavailable_reason.as_deref(),
            Some("missing_id")
        );
        assert_eq!(info.entries[4].video_id, None);
    }

    #[test]
    fn empty_playlist_is_a_stable_empty_error() {
        assert_eq!(
            parse_playlist_info(EMPTY_FIXTURE),
            Err(PlaylistMetadataError::EmptyPlaylist)
        );
        assert_eq!(
            parse_json(json!({"id": "PL1234567890", "entries": []})),
            Err(PlaylistMetadataError::EmptyPlaylist)
        );
        assert_eq!(
            parse_json(json!({"id": "PL1234567890", "entries": null})),
            Err(PlaylistMetadataError::EmptyPlaylist)
        );
    }

    #[test]
    fn large_playlists_are_capped_and_keep_source_order() {
        let info = parse_playlist_info(LARGE_FIXTURE).expect("large fixture parses");
        assert_eq!(info.id, "PLfetchlyTestLarge01");
        assert_eq!(info.item_count, 1005);
        assert_eq!(info.entries.len(), MAX_PLAYLIST_ENTRIES);
        assert_eq!(info.entries[0].index, 1);
        assert_eq!(info.entries[0].video_id.as_deref(), Some("entry000001"));
        assert_eq!(
            info.entries[MAX_PLAYLIST_ENTRIES - 1].index,
            MAX_PLAYLIST_ENTRIES as u32
        );
        assert_eq!(
            info.entries[MAX_PLAYLIST_ENTRIES - 1].video_id.as_deref(),
            Some("entry001000")
        );
        assert!(info.entries.iter().all(|entry| entry.available));
    }

    #[test]
    fn parses_tolerantly_with_partial_fields_and_non_object_entries() {
        let info = parse_json(json!({
            "id": "PL1234567890",
            "title": null,
            "channel": "",
            "uploader": "Fallback uploader",
            "playlist_count": "not a number",
            "entries": [
                {"id": "jNQXAC9IVRw", "duration": 19.6, "playlist_index": 7},
                {"id": "short", "title": "Bad id"},
                null,
                {"title": "No id at all", "availability": "public"}
            ],
            "unknownField": {"nested": true}
        }))
        .expect("partial playlist parses");

        assert_eq!(info.id, "PL1234567890");
        assert_eq!(info.title, "");
        assert_eq!(info.channel.as_deref(), Some("Fallback uploader"));
        assert_eq!(info.item_count, 4);
        assert_eq!(info.entries.len(), 4);

        assert_eq!(info.entries[0].index, 7);
        assert_eq!(info.entries[0].duration_seconds, Some(20));
        assert!(info.entries[0].available);

        assert_eq!(info.entries[1].index, 2);
        assert_eq!(info.entries[1].video_id, None);
        assert!(!info.entries[1].available);
        assert_eq!(
            info.entries[1].unavailable_reason.as_deref(),
            Some("missing_id")
        );

        assert_eq!(info.entries[2].index, 3);
        assert!(!info.entries[2].available);
        assert_eq!(
            info.entries[2].unavailable_reason.as_deref(),
            Some("missing_id")
        );

        assert_eq!(info.entries[3].index, 4);
        assert!(!info.entries[3].available);
        assert_eq!(
            info.entries[3].unavailable_reason.as_deref(),
            Some("missing_id")
        );
    }

    #[test]
    fn derives_availability_reasons_from_metadata_fields() {
        let cases = [
            (
                json!({"id": "jNQXAC9IVRw", "availability": "private"}),
                "private",
            ),
            (
                json!({"id": "jNQXAC9IVRw", "availability": "premium"}),
                "private",
            ),
            (
                json!({"id": "jNQXAC9IVRw", "availability": "unavailable"}),
                "unavailable",
            ),
            (
                json!({"id": "jNQXAC9IVRw", "title": "[Deleted video]"}),
                "deleted",
            ),
            (
                json!({"id": "jNQXAC9IVRw", "title": "[Private video]"}),
                "private",
            ),
            (
                json!({"id": "jNQXAC9IVRw", "title": "[Unavailable video]"}),
                "unavailable",
            ),
        ];
        for (entry, expected_reason) in cases {
            let info = parse_json(json!({"id": "PL1234567890", "entries": [entry]})).unwrap();
            assert!(!info.entries[0].available);
            assert_eq!(
                info.entries[0].unavailable_reason.as_deref(),
                Some(expected_reason)
            );
        }
    }

    #[test]
    fn rejects_malformed_or_unidentifiable_output() {
        for raw in [
            br#"{"title":"No id","entries":[]}"#.as_slice(),
            br#"{"id":"","entries":[]}"#.as_slice(),
            br#"{"id":"has space","entries":[]}"#.as_slice(),
            br#"{"id":123,"entries":[]}"#.as_slice(),
            br#"{"id":"PL1234567890","entries":{}}"#.as_slice(),
            b"not json",
            b"[]",
            b"null",
            b"",
        ] {
            assert_eq!(
                parse_playlist_info(raw),
                Err(PlaylistMetadataError::Parse),
                "raw: {:?}",
                String::from_utf8_lossy(raw)
            );
        }
    }

    #[tokio::test]
    async fn adapter_passes_exact_arguments_and_canonical_playlist_url() {
        let runner = MockProcessRunner::new(vec![success_output(SMALL_FIXTURE)]);
        let adapter = PlaylistMetadataAdapter::new(runner.clone())
            .with_binary("/opt/fetchly-test/yt-dlp")
            .with_timeout(Duration::from_secs(12));

        assert_eq!(adapter.binary(), Path::new("/opt/fetchly-test/yt-dlp"));
        assert_eq!(adapter.timeout(), Duration::from_secs(12));

        let info = adapter
            .fetch_playlist_info(
                "https://www.youtube.com/watch?v=jNQXAC9IVRw&list=PLfetchlyTestSmall01&si=tracking&index=4",
            )
            .await
            .expect("adapter parses small fixture");
        assert_eq!(info.id, "PLfetchlyTestSmall01");

        let requests = runner.requests();
        assert_eq!(requests.len(), 1);
        let request = &requests[0];
        assert_eq!(request.program, PathBuf::from("/opt/fetchly-test/yt-dlp"));
        let args: Vec<String> = request
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            vec![
                "--ignore-config",
                "--flat-playlist",
                "--dump-single-json",
                "--no-warnings",
                "--",
                "https://www.youtube.com/playlist?list=PLfetchlyTestSmall01",
            ]
        );
        assert_eq!(request.timeout, Duration::from_secs(12));
        assert_eq!(
            request.max_stdout_bytes,
            crate::adapters::playlist_metadata::MAX_PLAYLIST_METADATA_STDOUT_BYTES
        );
        assert!(request.cancel.is_none());

        assert_eq!(
            playlist_metadata_args("https://www.youtube.com/playlist?list=PL1234567890")
                .into_iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>(),
            vec![
                "--ignore-config",
                "--flat-playlist",
                "--dump-single-json",
                "--no-warnings",
                "--",
                "https://www.youtube.com/playlist?list=PL1234567890",
            ]
        );
    }

    #[tokio::test]
    async fn adapter_forwards_cancellation_and_rejects_non_playlist_urls_first() {
        let runner = MockProcessRunner::new(vec![success_output(SMALL_FIXTURE)]);
        let adapter = PlaylistMetadataAdapter::new(runner.clone());
        let token = CancellationToken::new();
        adapter
            .fetch_playlist_info_cancellable(
                "https://music.youtube.com/playlist?list=PLfetchlyTestSmall01&si=x",
                Some(token.clone()),
            )
            .await
            .expect("cancellable fetch succeeds");
        let requests = runner.requests();
        assert_eq!(requests.len(), 1);
        let request_token = requests[0].cancel.clone().expect("cancel token forwarded");
        token.cancel();
        assert!(request_token.is_cancelled());

        let runner = MockProcessRunner::new(Vec::new());
        let adapter = PlaylistMetadataAdapter::new(runner.clone());
        let error = adapter
            .fetch_playlist_info("https://www.youtube.com/watch?v=jNQXAC9IVRw")
            .await
            .unwrap_err();
        assert_eq!(error, PlaylistMetadataError::NotAPlaylist);

        let error = adapter
            .fetch_playlist_info("https://youtube.com.evil.com/playlist?list=PLfetchlyTestSmall01")
            .await
            .unwrap_err();
        assert_eq!(
            error,
            PlaylistMetadataError::InvalidUrl(YouTubeUrlError::UnsupportedHost)
        );
        assert!(runner.requests().is_empty());
    }

    #[tokio::test]
    async fn adapter_maps_process_errors_and_classified_failures() {
        let cases = [
            (
                ProcessError::NotInstalled,
                PlaylistMetadataError::Process(ProcessError::NotInstalled),
            ),
            (
                ProcessError::NotExecutable,
                PlaylistMetadataError::Process(ProcessError::NotExecutable),
            ),
            (
                ProcessError::Timeout,
                PlaylistMetadataError::Process(ProcessError::Timeout),
            ),
            (
                ProcessError::Canceled,
                PlaylistMetadataError::Process(ProcessError::Canceled),
            ),
            (
                ProcessError::Io { stage: "spawn" },
                PlaylistMetadataError::Process(ProcessError::Io { stage: "spawn" }),
            ),
            (
                ProcessError::OutputLimitExceeded {
                    stream: ProcessStream::Stdout,
                },
                PlaylistMetadataError::Process(ProcessError::OutputLimitExceeded {
                    stream: ProcessStream::Stdout,
                }),
            ),
        ];
        for (process_error, expected) in cases {
            let runner = MockProcessRunner::new(vec![Err(process_error.clone())]);
            let adapter = PlaylistMetadataAdapter::new(runner);
            let error = adapter
                .fetch_playlist_info("https://www.youtube.com/playlist?list=PLfetchlyTestSmall01")
                .await
                .unwrap_err();
            assert_eq!(error, expected);
        }

        let runner = MockProcessRunner::new(vec![Ok(failure_output(
            PRIVATE_PLAYLIST_STDERR.as_bytes(),
            1,
        ))]);
        let adapter = PlaylistMetadataAdapter::new(runner);
        let error = adapter
            .fetch_playlist_info("https://www.youtube.com/playlist?list=PLfetchlyTestSmall01")
            .await
            .unwrap_err();
        assert_eq!(
            error,
            PlaylistMetadataError::EngineFailed {
                code: ErrorCode::PlaylistUnavailable,
                exit_code: Some(1),
            }
        );

        let runner = MockProcessRunner::new(vec![success_output(b"not json")]);
        let adapter = PlaylistMetadataAdapter::new(runner);
        let error = adapter
            .fetch_playlist_info("https://www.youtube.com/playlist?list=PLfetchlyTestSmall01")
            .await
            .unwrap_err();
        assert_eq!(error, PlaylistMetadataError::Parse);

        let runner = MockProcessRunner::new(vec![success_output(EMPTY_FIXTURE)]);
        let adapter = PlaylistMetadataAdapter::new(runner);
        let error = adapter
            .fetch_playlist_info("https://www.youtube.com/playlist?list=PLfetchlyTestEmpty01")
            .await
            .unwrap_err();
        assert_eq!(error, PlaylistMetadataError::EmptyPlaylist);

        let runner = MockProcessRunner::new(vec![success_output(FULL_FIXTURE)]);
        let adapter = PlaylistMetadataAdapter::new(runner);
        let error = adapter
            .fetch_playlist_info("https://www.youtube.com/playlist?list=PLfetchlyTestLarge01")
            .await
            .unwrap_err();
        assert_eq!(error, PlaylistMetadataError::PlaylistIdMismatch);
    }

    #[test]
    fn playlist_metadata_args_with_session_add_cookie_and_solver_flags_only_when_requested() {
        let url = "https://www.youtube.com/playlist?list=PLfetchlyTestSmall01";
        let default_args: Vec<String> = playlist_metadata_args(url)
            .into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            playlist_metadata_args_with_session(url, None).unwrap(),
            playlist_metadata_args(url),
            "no-session playlist args stay identical"
        );
        assert!(!default_args.iter().any(|arg| arg == "--cookies"));
        assert!(
            !default_args
                .iter()
                .any(|arg| arg == "--js-runtimes" || arg == "--remote-components")
        );

        let cookie_file = TemporaryCookieFile::create(&[SessionCookie {
            name: "SID".to_owned(),
            value: "secret-value".to_owned(),
            domain: ".youtube.com".to_owned(),
            include_subdomains: true,
            path: "/".to_owned(),
            secure: true,
            http_only: true,
            expires_unix: 0,
        }])
        .unwrap();
        let args: Vec<String> = playlist_metadata_args_with_session(url, Some(cookie_file.path()))
            .unwrap()
            .into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"--cookies".to_owned()));
        assert!(args.contains(&cookie_file.path().to_string_lossy().into_owned()));
        for (flag, value) in [
            ("--js-runtimes", "node"),
            ("--js-runtimes", "bun"),
            ("--js-runtimes", "deno"),
            ("--js-runtimes", "quickjs"),
            ("--remote-components", "ejs:github"),
        ] {
            assert!(
                args.windows(2)
                    .any(|w| w[0].as_str() == flag && w[1].as_str() == value)
            );
        }
        assert_eq!(args.last().map(String::as_str), Some(url));
        assert!(!args.iter().any(|arg| arg.contains("secret-value")));
    }

    #[test]
    fn authenticated_playlist_metadata_allows_authorized_membership_entries() {
        for availability in ["subscriber_only", "premium"] {
            let raw = json!({
                "id": "PL1234567890",
                "title": "Members-only videos",
                "entries": [
                    {"id": "jNQXAC9IVRw", "title": "Members video", "availability": availability}
                ]
            })
            .to_string();
            let unauthenticated = parse_playlist_info(raw.as_bytes()).unwrap();
            assert!(!unauthenticated.entries[0].available, "{availability}");
            assert_eq!(
                unauthenticated.entries[0].unavailable_reason.as_deref(),
                Some("private")
            );
            let authenticated = parse_playlist_info_with_access(raw.as_bytes(), true).unwrap();
            assert!(authenticated.entries[0].available, "{availability}");
            assert!(authenticated.entries[0].unavailable_reason.is_none());
        }
        let raw = json!({
            "id": "PL1234567890",
            "entries": [
                {"id": "jNQXAC9IVRw", "availability": "private"},
                {"id": "jNQXAC9IVRw", "availability": "unavailable"}
            ]
        })
        .to_string();
        let info = parse_playlist_info_with_access(raw.as_bytes(), true).unwrap();
        assert!(!info.entries[0].available);
        assert!(!info.entries[1].available);
    }

    #[test]
    fn classifies_playlist_stderr_samples_to_stable_error_codes() {
        let cases = [
            (PRIVATE_PLAYLIST_STDERR, ErrorCode::PlaylistUnavailable),
            (NOT_FOUND_STDERR, ErrorCode::PlaylistUnavailable),
            (EMPTY_STDERR, ErrorCode::PlaylistEmpty),
            (SIGN_IN_STDERR, ErrorCode::YoutubeSignInRequired),
            (NETWORK_STDERR, ErrorCode::Network),
            (INVALID_URL_STDERR, ErrorCode::InvalidUrl),
            (GENERIC_STDERR, ErrorCode::EngineProcessFailed),
            (UNAVAILABLE_VIDEO_STDERR, ErrorCode::PlaylistUnavailable),
        ];
        for (stderr, expected) in cases {
            assert_eq!(
                classify_playlist_stderr(stderr),
                expected,
                "stderr: {stderr}"
            );
        }

        let inline_cases = [
            (
                "ERROR: [youtube:tab] PL123: This playlist is private",
                ErrorCode::PlaylistUnavailable,
            ),
            (
                "ERROR: [youtube:tab] PL123: The playlist does not exist",
                ErrorCode::PlaylistUnavailable,
            ),
            (
                "ERROR: [youtube:tab] PL123: This playlist is empty",
                ErrorCode::PlaylistEmpty,
            ),
            (
                "ERROR: [youtube:tab] PL123: Something unexpected happened",
                ErrorCode::EngineProcessFailed,
            ),
        ];
        for (stderr, expected) in inline_cases {
            assert_eq!(
                classify_playlist_stderr(stderr),
                expected,
                "stderr: {stderr}"
            );
        }
    }
}
