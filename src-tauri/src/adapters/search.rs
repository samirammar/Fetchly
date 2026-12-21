//! Isolated `yt-dlp` YouTube search adapter (T-204).
//!
//! The adapter sanitizes and validates the query, runs `yt-dlp` through the
//! shell-free [`ProcessRunner`] with the exact `ytsearchN` argument shape, and
//! maps the flat JSON into shared [`SearchResult`] DTOs. Raw `yt-dlp` entries
//! and stderr never leave this module.
//!
//! # Derivation rules
//!
//! - **Query**: control characters are stripped and leading/trailing
//!   whitespace is trimmed. Empty/whitespace-only queries and queries longer
//!   than [`MAX_SEARCH_QUERY_CHARS`] are rejected before spawning any process.
//!   The query is never logged or echoed in errors.
//! - **Limit**: [`MIN_SEARCH_LIMIT`]..=[`MAX_SEARCH_LIMIT`] (default
//!   [`DEFAULT_SEARCH_LIMIT`] = 10, maximum 20). Invalid limits are rejected
//!   before spawning any process.
//! - **Command shape**: `--ignore-config --flat-playlist --dump-single-json
//!   --no-warnings -- ytsearch<limit>:<sanitized_query>`. The search pseudo-URL
//!   is a single argv element placed after `--`; no shell is ever involved.
//! - **Results**: entries keep the engine's array order. Entries without a
//!   structurally valid 11-character video ID are dropped. The output never
//!   contains more than the requested `limit` items, even when the engine
//!   returns more. A valid response with no usable entries returns an empty
//!   list (never fabricated results).
//! - **Fields**: `title` falls back to `""`; `channel` is the first non-empty
//!   of `channel`, then `uploader`; `duration` is rounded to whole `u32`
//!   seconds when numeric/non-negative/in range, otherwise `None`; the
//!   thumbnail URL is always derived from the validated video ID as
//!   `https://i.ytimg.com/vi/<id>/hqdefault.jpg` and any engine-provided
//!   thumbnail URLs are ignored.
//!
//! Engine failures are classified from sanitized stderr patterns into stable
//! [`ErrorCode`] values (`YoutubeSignInRequired`, `Network`, `InvalidUrl`, or
//! `EngineProcessFailed`) with no raw stderr in errors.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use fetchly_shared::media::is_valid_video_id;
use fetchly_shared::{ErrorCode, SearchResult};
use serde_json::Value;

use crate::adapters::process_runner::{
    CancellationToken, ProcessError, ProcessRequest, ProcessRunner, TokioProcessRunner,
};
use crate::adapters::youtube_metadata::{DEFAULT_YTDLP_BINARY, thumbnail_url};

/// Default timeout for a search request.
pub const DEFAULT_SEARCH_TIMEOUT: Duration = Duration::from_secs(30);

/// Default number of search results requested when the caller omits a limit.
pub const DEFAULT_SEARCH_LIMIT: u32 = 10;

/// Minimum accepted number of search results.
pub const MIN_SEARCH_LIMIT: u32 = 1;

/// Maximum accepted number of search results.
pub const MAX_SEARCH_LIMIT: u32 = 20;

/// Maximum accepted search query length in Unicode scalar values.
pub const MAX_SEARCH_QUERY_CHARS: usize = 200;

/// Exact fixed flags passed before `-- <ytsearch...>`.
pub const SEARCH_FLAGS: [&str; 4] = [
    "--ignore-config",
    "--flat-playlist",
    "--dump-single-json",
    "--no-warnings",
];

/// Errors returned by the YouTube search adapter.
///
/// Raw stderr and the echoed query are never stored here.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SearchError {
    /// The sanitized query is empty.
    #[error("search query must not be empty")]
    EmptyQuery,
    /// The sanitized query exceeds [`MAX_SEARCH_QUERY_CHARS`].
    #[error("search query must be at most {max_chars} characters")]
    QueryTooLong {
        /// Maximum accepted length in characters.
        max_chars: usize,
    },
    /// The requested result limit is outside [`MIN_SEARCH_LIMIT`]..=[`MAX_SEARCH_LIMIT`].
    #[error("search limit must be between {min} and {max}")]
    InvalidLimit {
        /// Minimum accepted limit.
        min: u32,
        /// Maximum accepted limit.
        max: u32,
    },
    /// The process runner failed before producing a usable exit status.
    #[error(transparent)]
    Process(#[from] ProcessError),
    /// The engine exited unsuccessfully; `code` is the stable classification.
    #[error("the search engine reported an error")]
    EngineFailed {
        /// Stable UI-safe error code derived from sanitized stderr patterns.
        code: ErrorCode,
        /// Exit code for sanitized diagnostics.
        exit_code: Option<i32>,
    },
    /// Engine stdout was not valid search result JSON.
    #[error("the search output could not be parsed")]
    Parse,
}

/// Strips control characters, trims whitespace, and enforces the length bound.
///
/// Returns [`SearchError::EmptyQuery`] when nothing remains and
/// [`SearchError::QueryTooLong`] when the sanitized query exceeds
/// [`MAX_SEARCH_QUERY_CHARS`]. The original query is never included in errors.
pub fn sanitize_search_query(raw: &str) -> Result<String, SearchError> {
    let cleaned: String = raw.chars().filter(|ch| !ch.is_control()).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return Err(SearchError::EmptyQuery);
    }
    if trimmed.chars().count() > MAX_SEARCH_QUERY_CHARS {
        return Err(SearchError::QueryTooLong {
            max_chars: MAX_SEARCH_QUERY_CHARS,
        });
    }
    Ok(trimmed.to_owned())
}

/// Validates a requested result limit against the accepted range.
pub fn validate_search_limit(limit: u32) -> Result<u32, SearchError> {
    if !(MIN_SEARCH_LIMIT..=MAX_SEARCH_LIMIT).contains(&limit) {
        return Err(SearchError::InvalidLimit {
            min: MIN_SEARCH_LIMIT,
            max: MAX_SEARCH_LIMIT,
        });
    }
    Ok(limit)
}

/// Builds the exact search argument array for a sanitized query and limit.
///
/// Callers must pass a sanitized query and validated limit; `--` always
/// terminates options so the `ytsearch` pseudo-URL is one positional argument
/// and can never be interpreted as an engine flag.
pub fn search_args(limit: u32, sanitized_query: &str) -> Vec<OsString> {
    let search_target = format!("ytsearch{limit}:{sanitized_query}");
    SEARCH_FLAGS
        .into_iter()
        .chain(["--", search_target.as_str()])
        .map(OsString::from)
        .collect()
}

/// Parses `yt-dlp --flat-playlist --dump-single-json` search output into
/// shared [`SearchResult`] values.
///
/// Entries without a valid 11-character video ID are dropped; the returned
/// list never exceeds `limit`. See the module docs for the field rules.
pub fn parse_search_results(raw: &[u8], limit: u32) -> Result<Vec<SearchResult>, SearchError> {
    let limit = validate_search_limit(limit)? as usize;
    let value: Value = serde_json::from_slice(raw).map_err(|_| SearchError::Parse)?;
    if !value.is_object() {
        return Err(SearchError::Parse);
    }

    let entries: &[Value] = match value.get("entries") {
        Some(Value::Array(entries)) => entries,
        Some(Value::Null) | None => return Ok(Vec::new()),
        Some(_) => return Err(SearchError::Parse),
    };

    let mut results = Vec::new();
    for entry in entries {
        if results.len() >= limit {
            break;
        }
        let Some(video_id) = string_field(entry, "id").filter(|id| is_valid_video_id(id)) else {
            continue;
        };
        let Some(thumbnail_url) = thumbnail_url(&video_id) else {
            continue;
        };
        let title = string_field(entry, "title").unwrap_or_default();
        let channel = string_field(entry, "channel").or_else(|| string_field(entry, "uploader"));
        let duration_seconds = entry.get("duration").and_then(number_as_u32);
        results.push(SearchResult {
            video_id,
            title,
            channel,
            duration_seconds,
            thumbnail_url: Some(thumbnail_url),
        });
    }
    Ok(results)
}

/// Maps sanitized `yt-dlp` stderr fragments to a stable shared [`ErrorCode`].
pub fn classify_search_stderr(stderr: &str) -> ErrorCode {
    let lower = stderr.to_ascii_lowercase();

    if contains_any(
        &lower,
        &[
            "sign in to confirm",
            "not a bot",
            "cookies-from-browser",
            "cookies for the authentication",
            "sign in if allowed",
            "please sign in",
            "login required",
            "confirm your age",
            "age-restricted",
            "age restricted",
        ],
    ) {
        return ErrorCode::YoutubeSignInRequired;
    }

    if contains_any(
        &lower,
        &[
            "unable to download webpage",
            "getaddrinfo",
            "temporary failure in name resolution",
            "network is unreachable",
            "connection refused",
            "connection reset",
            "timed out",
            "http error",
            "urlopen error",
            "no route to host",
            "name or service not known",
            "failed to resolve",
            "certificate verify failed",
            "remote end closed connection",
        ],
    ) {
        return ErrorCode::Network;
    }

    if contains_any(
        &lower,
        &["is not a valid url", "unsupported url", "invalid url"],
    ) {
        return ErrorCode::InvalidUrl;
    }

    ErrorCode::EngineProcessFailed
}

/// YouTube search adapter with an injectable process runner.
#[derive(Clone)]
pub struct YoutubeSearchAdapter {
    runner: Arc<dyn ProcessRunner>,
    binary: PathBuf,
    timeout: Duration,
}

impl YoutubeSearchAdapter {
    /// Creates an adapter with the default `yt-dlp` binary name and timeout.
    pub fn new(runner: Arc<dyn ProcessRunner>) -> Self {
        Self {
            runner,
            binary: PathBuf::from(DEFAULT_YTDLP_BINARY),
            timeout: DEFAULT_SEARCH_TIMEOUT,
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

    /// Overrides the search timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Returns the executable path/name used for engine invocations.
    pub fn binary(&self) -> &Path {
        &self.binary
    }

    /// Returns the configured search timeout.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Searches YouTube via `yt-dlp` and returns at most `limit` results.
    pub async fn search(
        &self,
        raw_query: &str,
        limit: u32,
    ) -> Result<Vec<SearchResult>, SearchError> {
        self.search_cancellable(raw_query, limit, None).await
    }

    /// Searches YouTube with cooperative cancellation.
    pub async fn search_cancellable(
        &self,
        raw_query: &str,
        limit: u32,
        cancel: Option<CancellationToken>,
    ) -> Result<Vec<SearchResult>, SearchError> {
        let query = sanitize_search_query(raw_query)?;
        let limit = validate_search_limit(limit)?;

        let mut request = ProcessRequest::new(&self.binary)
            .args(search_args(limit, &query))
            .timeout(self.timeout);
        if let Some(token) = cancel {
            request = request.cancel_token(token);
        }

        let output = self.runner.run(request).await?;
        if !output.status.success {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(SearchError::EngineFailed {
                code: classify_search_stderr(&stderr),
                exit_code: output.status.code,
            });
        }

        parse_search_results(&output.stdout, limit)
    }
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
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

    const RESULTS_FIXTURE: &[u8] =
        include_bytes!("../../../test-assets/fixtures/search-results.json");
    const MIXED_FIXTURE: &[u8] =
        include_bytes!("../../../test-assets/fixtures/search-results-mixed.json");

    const PRIVATE_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/private-video.stderr.txt");
    const SIGN_IN_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/sign-in-required.stderr.txt");
    const NETWORK_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/network-error.stderr.txt");
    const INVALID_URL_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/invalid-url.stderr.txt");
    const GENERIC_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/generic-failure.stderr.txt");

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

    fn parse_json(value: Value, limit: u32) -> Result<Vec<SearchResult>, SearchError> {
        parse_search_results(value.to_string().as_bytes(), limit)
    }

    #[test]
    fn parses_search_results_fixture_with_derived_thumbnails() {
        let results = parse_search_results(RESULTS_FIXTURE, 10).expect("fixture parses");
        assert_eq!(results.len(), 5);

        let ids: Vec<&str> = results
            .iter()
            .map(|result| result.video_id.as_str())
            .collect();
        assert_eq!(
            ids,
            vec![
                "jNQXAC9IVRw",
                "_OBlgSz8sSM",
                "B-yqjttO1_Q",
                "OfflineDemo",
                "NoChannel01"
            ]
        );

        assert_eq!(results[0].title, "Me at the zoo");
        assert_eq!(results[0].channel.as_deref(), Some("jawed"));
        assert_eq!(results[0].duration_seconds, Some(19));
        assert_eq!(
            results[0].thumbnail_url.as_deref(),
            Some("https://i.ytimg.com/vi/jNQXAC9IVRw/hqdefault.jpg")
        );

        assert_eq!(results[2].duration_seconds, Some(1322));
        assert_eq!(results[3].duration_seconds, None);
        assert_eq!(results[3].channel.as_deref(), Some("Fixture Channel"));
        assert_eq!(results[4].channel, None);
        assert_eq!(results[4].duration_seconds, Some(42));
        for result in &results {
            assert_eq!(
                result.thumbnail_url.as_deref(),
                Some(
                    crate::adapters::youtube_metadata::thumbnail_url(&result.video_id)
                        .unwrap()
                        .as_str()
                )
            );
        }
    }

    #[test]
    fn drops_entries_without_valid_ids_and_never_zero_pads_results() {
        let results = parse_search_results(MIXED_FIXTURE, 10).expect("mixed fixture parses");
        let ids: Vec<&str> = results
            .iter()
            .map(|result| result.video_id.as_str())
            .collect();
        assert_eq!(ids, vec!["jNQXAC9IVRw", "_OBlgSz8sSM"]);

        // Invalid entries do not consume the requested limit.
        let limited = parse_search_results(MIXED_FIXTURE, 1).expect("limited parse succeeds");
        assert_eq!(limited.len(), 1);
        assert_eq!(limited[0].video_id, "jNQXAC9IVRw");

        for raw in [
            json!({"entries": [{"id": "short", "title": "Bad"}, null, 7, "bad"]}),
            json!({"entries": [{"id": 123, "title": "Wrong type"}]}),
            json!({"entries": [{"title": "Missing id"}]}),
        ] {
            assert!(
                parse_json(raw, 10).unwrap().is_empty(),
                "no invalid entry may become a result"
            );
        }
    }

    #[test]
    fn results_never_exceed_the_requested_limit() {
        let limited = parse_search_results(RESULTS_FIXTURE, 2).expect("limited fixture parses");
        assert_eq!(limited.len(), 2);
        assert_eq!(limited[0].video_id, "jNQXAC9IVRw");
        assert_eq!(limited[1].video_id, "_OBlgSz8sSM");

        let limited = parse_search_results(RESULTS_FIXTURE, MAX_SEARCH_LIMIT)
            .expect("max limit fixture parses");
        assert_eq!(limited.len(), 5);
    }

    #[test]
    fn sanitizes_queries_and_rejects_empty_or_overlong_input() {
        assert_eq!(
            sanitize_search_query("  public domain  ").unwrap(),
            "public domain"
        );
        assert_eq!(
            sanitize_search_query("\t cats\n\rdogs\u{0007} ").unwrap(),
            "catsdogs"
        );
        assert_eq!(
            sanitize_search_query("خط عربي 1960").unwrap(),
            "خط عربي 1960"
        );

        for raw in ["", "   ", "\n\t\r", "\u{0000}\u{0007}"] {
            assert_eq!(
                sanitize_search_query(raw),
                Err(SearchError::EmptyQuery),
                "raw: {raw:?}"
            );
        }

        let max = "a".repeat(MAX_SEARCH_QUERY_CHARS);
        assert_eq!(sanitize_search_query(&max).unwrap(), max);
        let max_arabic = "ب".repeat(MAX_SEARCH_QUERY_CHARS);
        assert_eq!(sanitize_search_query(&max_arabic).unwrap(), max_arabic);
        let too_long = "a".repeat(MAX_SEARCH_QUERY_CHARS + 1);
        assert_eq!(
            sanitize_search_query(&too_long),
            Err(SearchError::QueryTooLong {
                max_chars: MAX_SEARCH_QUERY_CHARS
            })
        );
        // Surrounding whitespace and control characters do not count.
        let padded = format!("  {max}\n");
        assert_eq!(sanitize_search_query(&padded).unwrap(), max);
    }

    #[test]
    fn validates_limits_against_the_accepted_range() {
        for limit in MIN_SEARCH_LIMIT..=MAX_SEARCH_LIMIT {
            assert_eq!(validate_search_limit(limit), Ok(limit));
        }
        for limit in [0, MAX_SEARCH_LIMIT + 1, u32::MAX] {
            assert_eq!(
                validate_search_limit(limit),
                Err(SearchError::InvalidLimit {
                    min: MIN_SEARCH_LIMIT,
                    max: MAX_SEARCH_LIMIT
                })
            );
        }
        assert_eq!(DEFAULT_SEARCH_LIMIT, 10);
        assert!(validate_search_limit(DEFAULT_SEARCH_LIMIT).is_ok());
    }

    #[test]
    fn parses_partial_entries_tolerantly_and_ignores_engine_thumbnails() {
        let results = parse_json(
            json!({
                "id": "ytsearch10:override",
                "entries": [
                    {
                        "id": "jNQXAC9IVRw",
                        "title": "Override",
                        "channel": "",
                        "uploader": "Fallback channel",
                        "duration": 19.6,
                        "thumbnail": "https://evil.example/vi/jNQXAC9IVRw/hqdefault.jpg",
                        "thumbnails": [{"url": "http://127.0.0.1/private.jpg"}]
                    },
                    {
                        "id": "_OBlgSz8sSM",
                        "title": 42,
                        "channel": "Channel",
                        "uploader": "Other",
                        "duration": -5
                    },
                    {
                        "id": "B-yqjttO1_Q",
                        "duration": "1322"
                    },
                    {
                        "id": "OfflineDemo",
                        "duration": 5_000_000_000_u64
                    }
                ],
                "unknownField": {"nested": true}
            }),
            10,
        )
        .expect("partial search output parses");

        assert_eq!(results.len(), 4);
        assert_eq!(results[0].channel.as_deref(), Some("Fallback channel"));
        assert_eq!(results[0].duration_seconds, Some(20));
        assert_eq!(
            results[0].thumbnail_url.as_deref(),
            Some("https://i.ytimg.com/vi/jNQXAC9IVRw/hqdefault.jpg")
        );
        assert_eq!(results[1].title, "");
        assert_eq!(results[1].channel.as_deref(), Some("Channel"));
        assert_eq!(results[1].duration_seconds, None);
        assert_eq!(results[2].title, "");
        assert_eq!(results[2].duration_seconds, None);
        assert_eq!(results[3].duration_seconds, None);

        let serialized = serde_json::to_string(&results).unwrap();
        assert!(!serialized.contains("evil.example"));
        assert!(!serialized.contains("127.0.0.1"));
        assert!(serialized.contains("i.ytimg.com"));
    }

    #[test]
    fn empty_results_are_returned_as_empty_list_and_malformed_output_is_rejected() {
        assert_eq!(
            parse_json(json!({"id": "ytsearch10:empty", "entries": []}), 10).unwrap(),
            Vec::new()
        );
        assert_eq!(
            parse_json(json!({"entries": null}), 10).unwrap(),
            Vec::new()
        );
        assert_eq!(parse_json(json!({}), 10).unwrap(), Vec::new());

        for raw in [
            br#"{"entries":{}}"#.as_slice(),
            b"not json",
            b"[]",
            b"null",
            b"",
        ] {
            assert_eq!(
                parse_search_results(raw, 10),
                Err(SearchError::Parse),
                "raw: {:?}",
                String::from_utf8_lossy(raw)
            );
        }
        assert_eq!(
            parse_search_results(RESULTS_FIXTURE, 0),
            Err(SearchError::InvalidLimit {
                min: MIN_SEARCH_LIMIT,
                max: MAX_SEARCH_LIMIT
            })
        );
    }

    #[tokio::test]
    async fn adapter_passes_exact_arguments_and_sanitized_search_target() {
        let runner = MockProcessRunner::new(vec![success_output(RESULTS_FIXTURE)]);
        let adapter = YoutubeSearchAdapter::new(runner.clone())
            .with_binary("/opt/fetchly-test/yt-dlp")
            .with_timeout(Duration::from_secs(7));

        assert_eq!(adapter.binary(), Path::new("/opt/fetchly-test/yt-dlp"));
        assert_eq!(adapter.timeout(), Duration::from_secs(7));

        let results = adapter
            .search("  public\t domain: films\n  ", 3)
            .await
            .expect("adapter parses fixture");
        assert_eq!(results.len(), 3);
        assert_eq!(results[2].video_id, "B-yqjttO1_Q");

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
                "ytsearch3:public domain: films",
            ]
        );
        assert_eq!(request.timeout, Duration::from_secs(7));
        assert!(request.cancel.is_none());

        assert_eq!(
            search_args(5, "public domain")
                .into_iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>(),
            vec![
                "--ignore-config",
                "--flat-playlist",
                "--dump-single-json",
                "--no-warnings",
                "--",
                "ytsearch5:public domain",
            ]
        );
    }

    #[tokio::test]
    async fn adapter_rejects_empty_long_and_invalid_limit_inputs_before_spawning() {
        let runner = MockProcessRunner::new(Vec::new());
        let adapter = YoutubeSearchAdapter::new(runner.clone());

        assert_eq!(
            adapter.search(" \t\n ", 10).await.unwrap_err(),
            SearchError::EmptyQuery
        );
        let too_long = "x".repeat(MAX_SEARCH_QUERY_CHARS + 1);
        assert_eq!(
            adapter.search(&too_long, 10).await.unwrap_err(),
            SearchError::QueryTooLong {
                max_chars: MAX_SEARCH_QUERY_CHARS
            }
        );
        assert_eq!(
            adapter.search("cats", 0).await.unwrap_err(),
            SearchError::InvalidLimit {
                min: MIN_SEARCH_LIMIT,
                max: MAX_SEARCH_LIMIT
            }
        );
        assert_eq!(
            adapter
                .search("cats", MAX_SEARCH_LIMIT + 1)
                .await
                .unwrap_err(),
            SearchError::InvalidLimit {
                min: MIN_SEARCH_LIMIT,
                max: MAX_SEARCH_LIMIT
            }
        );
        assert!(runner.requests().is_empty());
    }

    #[tokio::test]
    async fn adapter_forwards_cancellation_token_and_caps_engine_output() {
        let runner = MockProcessRunner::new(vec![success_output(RESULTS_FIXTURE)]);
        let adapter = YoutubeSearchAdapter::new(runner.clone());
        let token = CancellationToken::new();
        let results = adapter
            .search_cancellable("cats", 2, Some(token.clone()))
            .await
            .expect("cancellable search succeeds");
        assert_eq!(results.len(), 2);

        let requests = runner.requests();
        assert_eq!(requests.len(), 1);
        let request_token = requests[0].cancel.clone().expect("cancel token forwarded");
        token.cancel();
        assert!(request_token.is_cancelled());
    }

    #[tokio::test]
    async fn adapter_maps_process_errors_and_classified_failures() {
        let cases = [
            (
                ProcessError::NotInstalled,
                SearchError::Process(ProcessError::NotInstalled),
            ),
            (
                ProcessError::NotExecutable,
                SearchError::Process(ProcessError::NotExecutable),
            ),
            (
                ProcessError::Timeout,
                SearchError::Process(ProcessError::Timeout),
            ),
            (
                ProcessError::Canceled,
                SearchError::Process(ProcessError::Canceled),
            ),
            (
                ProcessError::Io { stage: "spawn" },
                SearchError::Process(ProcessError::Io { stage: "spawn" }),
            ),
            (
                ProcessError::OutputLimitExceeded {
                    stream: ProcessStream::Stdout,
                },
                SearchError::Process(ProcessError::OutputLimitExceeded {
                    stream: ProcessStream::Stdout,
                }),
            ),
        ];
        for (process_error, expected) in cases {
            let runner = MockProcessRunner::new(vec![Err(process_error.clone())]);
            let adapter = YoutubeSearchAdapter::new(runner);
            let error = adapter.search("cats", 10).await.unwrap_err();
            assert_eq!(error, expected);
        }

        for (stderr, expected_code) in [
            (NETWORK_STDERR, ErrorCode::Network),
            (SIGN_IN_STDERR, ErrorCode::YoutubeSignInRequired),
            (INVALID_URL_STDERR, ErrorCode::InvalidUrl),
            (PRIVATE_STDERR, ErrorCode::YoutubeSignInRequired),
            (GENERIC_STDERR, ErrorCode::EngineProcessFailed),
        ] {
            let runner = MockProcessRunner::new(vec![Ok(failure_output(stderr.as_bytes(), 1))]);
            let adapter = YoutubeSearchAdapter::new(runner);
            let error = adapter.search("cats", 10).await.unwrap_err();
            assert_eq!(
                error,
                SearchError::EngineFailed {
                    code: expected_code,
                    exit_code: Some(1),
                }
            );
        }

        let runner = MockProcessRunner::new(vec![success_output(b"not json")]);
        let adapter = YoutubeSearchAdapter::new(runner);
        assert_eq!(
            adapter.search("cats", 10).await.unwrap_err(),
            SearchError::Parse
        );
    }

    #[test]
    fn classifies_search_stderr_samples_to_stable_error_codes() {
        let cases = [
            (NETWORK_STDERR, ErrorCode::Network),
            (SIGN_IN_STDERR, ErrorCode::YoutubeSignInRequired),
            (INVALID_URL_STDERR, ErrorCode::InvalidUrl),
            (PRIVATE_STDERR, ErrorCode::YoutubeSignInRequired),
            (GENERIC_STDERR, ErrorCode::EngineProcessFailed),
        ];
        for (stderr, expected) in cases {
            assert_eq!(classify_search_stderr(stderr), expected, "stderr: {stderr}");
        }

        let inline_cases = [
            (
                "ERROR: [youtube:search] cats: Unable to download webpage: getaddrinfo failed",
                ErrorCode::Network,
            ),
            (
                "ERROR: [youtube:search] cats: Sign in to confirm you're not a bot",
                ErrorCode::YoutubeSignInRequired,
            ),
            (
                "ERROR: [youtube] ytsearch10:cats: is not a valid URL",
                ErrorCode::InvalidUrl,
            ),
            (
                "ERROR: [youtube:search] cats: Something unexpected happened",
                ErrorCode::EngineProcessFailed,
            ),
        ];
        for (stderr, expected) in inline_cases {
            assert_eq!(classify_search_stderr(stderr), expected, "stderr: {stderr}");
        }
    }
}
