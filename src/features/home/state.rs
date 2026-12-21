//! Pure home/search state and helpers (T-208).
//!
//! Everything here is free of DOM/async dependencies so input classification,
//! search request generations, stale-response rejection, cancellation, and
//! user-facing error copy can be unit-tested on the host toolchain.

#![allow(dead_code)]

use fetchly_shared::media::is_valid_video_id;
use fetchly_shared::{ApiError, ErrorCode, Language, SearchResult};

use crate::i18n::{MessageKey, t};

/// Dictionary key for the visible message when the unified input is submitted
/// with only whitespace.
pub const EMPTY_INPUT_KEY: MessageKey = MessageKey::HomeEmptyInputError;

/// Dictionary key for the visible message when a URL-like input is rejected by
/// the authoritative parser.
pub const INVALID_URL_KEY: MessageKey = MessageKey::HomeInvalidUrlError;

/// Detected intent of the unified home input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputKind {
    /// Nothing but whitespace.
    Empty,
    /// URL-like candidate that must be validated by the core parser.
    Url(String),
    /// Search query text (already trimmed, internal whitespace preserved).
    Search(String),
}

/// Returns `true` when trimmed input looks like a URL candidate rather than a
/// search phrase.
///
/// This is only a routing hint: URL-looking input is always validated by the
/// authoritative `parse_youtube_url` command before navigating, and rejected
/// links show a clear message instead of falling back to a search.
pub fn looks_like_url(trimmed: &str) -> bool {
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("://") || lower.starts_with("www.") {
        return true;
    }
    const HOST_PREFIXES: [&str; 5] = [
        "youtube.com",
        "www.youtube.com",
        "m.youtube.com",
        "music.youtube.com",
        "youtu.be",
    ];
    HOST_PREFIXES.iter().any(|host| {
        lower.strip_prefix(host).is_some_and(|rest| {
            rest.is_empty()
                || rest.starts_with('/')
                || rest.starts_with('?')
                || rest.starts_with('#')
                || rest.starts_with(':')
        })
    })
}

/// Classifies the unified input into empty, URL candidate, or search query.
pub fn classify_input(raw: &str) -> InputKind {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        InputKind::Empty
    } else if looks_like_url(trimmed) {
        InputKind::Url(trimmed.to_string())
    } else {
        InputKind::Search(trimmed.to_string())
    }
}

/// Dictionary key for the submit-button label of the detected input mode.
pub const fn submit_label_key(kind: &InputKind, checking_url: bool) -> MessageKey {
    if checking_url {
        MessageKey::HomeSubmitChecking
    } else {
        match kind {
            InputKind::Empty => MessageKey::HomeSubmitGo,
            InputKind::Url(_) => MessageKey::HomeSubmitOpen,
            InputKind::Search(_) => MessageKey::HomeSubmitSearch,
        }
    }
}

/// Localized submit-button label for the detected input mode.
pub fn submit_label_in(kind: &InputKind, checking_url: bool, language: Language) -> &'static str {
    t(language, submit_label_key(kind, checking_url))
}

/// English submit-button label wrapper.
pub fn submit_label(kind: &InputKind, checking_url: bool) -> &'static str {
    submit_label_in(kind, checking_url, Language::En)
}

/// A search request with its monotonic race-tracking ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchRequest {
    /// Trimmed query sent to the core search adapter.
    pub query: String,
    /// Monotonic generation ID used to discard stale responses.
    pub request_id: u64,
}

/// State of the home page's YouTube search.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SearchLoadState {
    /// No search started yet (initial page state or after cancel).
    #[default]
    Idle,
    /// Search request in flight for `query`.
    Searching {
        /// Trimmed query sent to the core.
        query: String,
        /// Generation ID of the in-flight request.
        request_id: u64,
    },
    /// Search completed with at least one valid result.
    Results {
        /// Trimmed query that produced these results.
        query: String,
        /// Generation ID that produced this data.
        request_id: u64,
        /// Validated search results in engine order.
        results: Vec<SearchResult>,
    },
    /// Search completed successfully with no usable results.
    NoResults {
        /// Trimmed query that returned nothing.
        query: String,
        /// Generation ID that produced this outcome.
        request_id: u64,
    },
    /// Search failed with a safe API error.
    Error {
        /// Trimmed query that failed.
        query: String,
        /// Generation ID that produced this error.
        request_id: u64,
        /// UI-safe error from the core or IPC wrapper.
        error: ApiError,
    },
}

impl SearchLoadState {
    /// Query associated with the current state, if any.
    pub fn query(&self) -> Option<&str> {
        match self {
            Self::Idle => None,
            Self::Searching { query, .. }
            | Self::Results { query, .. }
            | Self::NoResults { query, .. }
            | Self::Error { query, .. } => Some(query),
        }
    }

    /// Whether a search request is currently in flight.
    pub fn is_searching(&self) -> bool {
        matches!(self, Self::Searching { .. })
    }
}

/// Pure state machine for YouTube search, query supersession, cancellation,
/// and retries.
///
/// Every new search, retry, or cancellation increments a monotonic request ID
/// so late responses from superseded or canceled requests are ignored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchStateMachine {
    next_request_id: u64,
    state: SearchLoadState,
}

impl Default for SearchStateMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl SearchStateMachine {
    /// Creates an idle state machine.
    pub fn new() -> Self {
        Self {
            next_request_id: 0,
            state: SearchLoadState::Idle,
        }
    }

    /// Current search state.
    pub fn state(&self) -> &SearchLoadState {
        &self.state
    }

    /// Starts a search for `raw_query`.
    ///
    /// Trims the query and rejects empty input without starting a request.
    /// Starting a new search always supersedes any in-flight request or
    /// previous results.
    pub fn start(&mut self, raw_query: &str) -> Result<SearchRequest, MessageKey> {
        let query = raw_query.trim();
        if query.is_empty() {
            return Err(EMPTY_INPUT_KEY);
        }
        let query = query.to_string();
        self.next_request_id = self.next_request_id.saturating_add(1);
        let request_id = self.next_request_id;
        self.state = SearchLoadState::Searching {
            query: query.clone(),
            request_id,
        };
        Ok(SearchRequest { query, request_id })
    }

    /// Retries the query associated with the current state with a new
    /// generation ID.
    pub fn retry(&mut self) -> Option<SearchRequest> {
        let query = self.state.query()?.to_string();
        self.start(&query).ok()
    }

    /// Cancels an in-flight search and invalidates its response. Returns
    /// `false` when no search is in flight.
    pub fn cancel(&mut self) -> bool {
        if !self.state.is_searching() {
            return false;
        }
        self.next_request_id = self.next_request_id.saturating_add(1);
        self.state = SearchLoadState::Idle;
        true
    }

    /// Applies a search completion. Returns `true` only when the completion
    /// belongs to the active in-flight request; stale or canceled completions
    /// leave the state untouched and return `false`.
    ///
    /// Entries with invalid video IDs are dropped defensively before deciding
    /// whether any usable results remain.
    pub fn complete(
        &mut self,
        request_id: u64,
        result: Result<Vec<SearchResult>, ApiError>,
    ) -> bool {
        let query = match &self.state {
            SearchLoadState::Searching {
                query,
                request_id: active,
            } if *active == request_id => query.clone(),
            _ => return false,
        };
        match result {
            Ok(results) => {
                let results: Vec<SearchResult> = results
                    .into_iter()
                    .filter(|result| is_valid_video_id(&result.video_id))
                    .collect();
                if results.is_empty() {
                    self.state = SearchLoadState::NoResults { query, request_id };
                } else {
                    self.state = SearchLoadState::Results {
                        query,
                        request_id,
                        results,
                    };
                }
            }
            Err(error) => {
                self.state = SearchLoadState::Error {
                    query,
                    request_id,
                    error,
                };
            }
        }
        true
    }
}

/// Human-readable title for a search result with a localized fallback for
/// empty metadata.
pub fn display_result_title_in(result: &SearchResult, language: Language) -> &str {
    let trimmed = result.title.trim();
    if trimmed.is_empty() {
        t(language, MessageKey::UntitledVideo)
    } else {
        trimmed
    }
}

/// English title wrapper.
pub fn display_result_title(result: &SearchResult) -> &str {
    display_result_title_in(result, Language::En)
}

/// Human-readable channel name for a search result with a localized fallback.
pub fn display_result_channel_in(result: &SearchResult, language: Language) -> &str {
    result
        .channel
        .as_deref()
        .map(str::trim)
        .filter(|channel| !channel.is_empty())
        .unwrap_or(t(language, MessageKey::UnknownChannel))
}

/// English channel wrapper.
pub fn display_result_channel(result: &SearchResult) -> &str {
    display_result_channel_in(result, Language::En)
}

/// Localized heading describing how many results were returned for a query.
pub fn results_heading_in(query: &str, count: usize, language: Language) -> String {
    crate::i18n::results_heading(language, query, count)
}

/// English results heading wrapper.
pub fn results_heading(query: &str, count: usize) -> String {
    results_heading_in(query, count, Language::En)
}

/// Dictionary key for a search-specific error title, so an invalid query is
/// never described as an invalid link.
pub const fn search_error_title_key(code: ErrorCode) -> MessageKey {
    match code {
        ErrorCode::InvalidInput => MessageKey::SearchErrorTitleInvalidInput,
        ErrorCode::InvalidUrl => MessageKey::SearchErrorTitleInvalidUrl,
        ErrorCode::Network => MessageKey::SearchErrorTitleNetwork,
        ErrorCode::EngineTimeout => MessageKey::SearchErrorTitleTimeout,
        ErrorCode::Canceled => MessageKey::SearchErrorTitleCanceled,
        ErrorCode::EngineNotInstalled => MessageKey::SearchErrorTitleEngineNotInstalled,
        ErrorCode::EngineNotExecutable => MessageKey::SearchErrorTitleEngineNotExecutable,
        ErrorCode::EngineProcessFailed => MessageKey::SearchErrorTitleEngineProcessFailed,
        ErrorCode::EngineParseError => MessageKey::SearchErrorTitleEngineParseError,
        ErrorCode::EngineIoError => MessageKey::SearchErrorTitleEngineIoError,
        ErrorCode::YoutubeSignInRequired => MessageKey::SearchErrorTitleSignIn,
        ErrorCode::Internal => MessageKey::SearchErrorTitleInternal,
        _ => MessageKey::SearchErrorTitleGeneric,
    }
}

/// Localized search error title.
pub const fn search_error_title_in(code: ErrorCode, language: Language) -> &'static str {
    t(language, search_error_title_key(code))
}

/// English search error title wrapper.
pub const fn search_error_title(code: ErrorCode) -> &'static str {
    search_error_title_in(code, Language::En)
}

/// Dictionary key for a search error guidance line.
pub const fn search_error_guidance_key(code: ErrorCode) -> MessageKey {
    match code {
        ErrorCode::InvalidInput => MessageKey::SearchErrorGuidanceInvalidInput,
        ErrorCode::InvalidUrl => MessageKey::SearchErrorGuidanceInvalidUrl,
        ErrorCode::Network => MessageKey::SearchErrorGuidanceNetwork,
        ErrorCode::EngineTimeout
        | ErrorCode::Canceled
        | ErrorCode::EngineProcessFailed
        | ErrorCode::EngineParseError
        | ErrorCode::EngineIoError => MessageKey::SearchErrorGuidanceRetry,
        ErrorCode::EngineNotInstalled => MessageKey::SearchErrorGuidanceEngineNotInstalled,
        ErrorCode::EngineNotExecutable => MessageKey::SearchErrorGuidanceEngineNotExecutable,
        ErrorCode::YoutubeSignInRequired => MessageKey::SearchErrorGuidanceSignIn,
        _ => MessageKey::SearchErrorGuidanceRetry,
    }
}

/// Localized guidance line for a search error.
pub const fn search_error_guidance_in(code: ErrorCode, language: Language) -> &'static str {
    t(language, search_error_guidance_key(code))
}

/// English search error guidance wrapper.
pub const fn search_error_guidance(code: ErrorCode) -> &'static str {
    search_error_guidance_in(code, Language::En)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(id: &str, title: &str) -> SearchResult {
        SearchResult {
            video_id: id.to_string(),
            title: title.to_string(),
            channel: Some("Example channel".to_string()),
            duration_seconds: Some(125),
            thumbnail_url: Some(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg")),
        }
    }

    #[test]
    fn classify_input_separates_links_queries_and_empty_input() {
        assert_eq!(classify_input("   \t\n "), InputKind::Empty);
        assert_eq!(
            classify_input("  https://www.youtube.com/watch?v=dQw4w9WgXcQ  "),
            InputKind::Url("https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string())
        );
        assert_eq!(
            classify_input("https://youtu.be/dQw4w9WgXcQ"),
            InputKind::Url("https://youtu.be/dQw4w9WgXcQ".to_string())
        );
        assert_eq!(
            classify_input("www.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz"),
            InputKind::Url(
                "www.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz".to_string()
            )
        );
        assert_eq!(
            classify_input("youtube.com/watch?v=dQw4w9WgXcQ"),
            InputKind::Url("youtube.com/watch?v=dQw4w9WgXcQ".to_string())
        );
        assert_eq!(
            classify_input("https://example.com/not-youtube"),
            InputKind::Url("https://example.com/not-youtube".to_string())
        );
        assert_eq!(
            classify_input("  lofi hip hop radio  "),
            InputKind::Search("lofi hip hop radio".to_string())
        );
        assert_eq!(
            classify_input("how to use youtube.com safely"),
            InputKind::Search("how to use youtube.com safely".to_string())
        );
    }

    #[test]
    fn submit_label_reflects_input_kind_and_checking_state() {
        assert_eq!(submit_label(&InputKind::Empty, false), "Go");
        assert_eq!(
            submit_label(&InputKind::Url("https://youtu.be/x".to_string()), false),
            "Open"
        );
        assert_eq!(
            submit_label(&InputKind::Search("cats".to_string()), false),
            "Search"
        );
        assert_eq!(submit_label(&InputKind::Empty, true), "Checking...");
        assert_eq!(
            submit_label(&InputKind::Search("cats".to_string()), true),
            "Checking..."
        );
    }

    #[test]
    fn start_trims_rejects_empty_and_supersedes_previous_requests() {
        let mut machine = SearchStateMachine::new();
        assert_eq!(machine.state(), &SearchLoadState::Idle);
        assert_eq!(machine.start("  \t "), Err(EMPTY_INPUT_KEY));
        assert_eq!(machine.state(), &SearchLoadState::Idle);
        assert!(!machine.cancel());

        let first = machine.start("  cats  ").unwrap();
        assert_eq!(first.query, "cats");
        assert_eq!(first.request_id, 1);
        assert_eq!(
            machine.state(),
            &SearchLoadState::Searching {
                query: "cats".to_string(),
                request_id: 1,
            }
        );
        assert!(machine.state().is_searching());
        assert_eq!(machine.state().query(), Some("cats"));

        let second = machine.start("dogs").unwrap();
        assert_eq!(second.request_id, 2);
        assert_eq!(machine.state().query(), Some("dogs"));
    }

    #[test]
    fn stale_results_never_overwrite_a_newer_search() {
        let mut machine = SearchStateMachine::new();
        let first = machine.start("cats").unwrap();
        let second = machine.start("dogs").unwrap();

        assert!(!machine.complete(
            first.request_id,
            Ok(vec![result("dQw4w9WgXcQ", "Old result")])
        ));
        assert_eq!(
            machine.state(),
            &SearchLoadState::Searching {
                query: "dogs".to_string(),
                request_id: second.request_id,
            }
        );

        assert!(machine.complete(
            second.request_id,
            Ok(vec![result("_OBlgSz8sSM", "New result")])
        ));
        match machine.state() {
            SearchLoadState::Results {
                query,
                request_id,
                results,
            } => {
                assert_eq!(query, "dogs");
                assert_eq!(*request_id, second.request_id);
                assert_eq!(results.len(), 1);
                assert_eq!(results[0].title, "New result");
            }
            other => panic!("expected results, got {other:?}"),
        }

        // Late completions after results are also ignored, including errors.
        assert!(!machine.complete(first.request_id, Err(ApiError::new(ErrorCode::Network))));
        assert!(matches!(machine.state(), SearchLoadState::Results { .. }));
    }

    #[test]
    fn empty_or_invalid_only_results_become_no_results() {
        let mut machine = SearchStateMachine::new();
        let request = machine.start("nothing").unwrap();
        assert!(machine.complete(request.request_id, Ok(Vec::new())));
        assert_eq!(
            machine.state(),
            &SearchLoadState::NoResults {
                query: "nothing".to_string(),
                request_id: request.request_id,
            }
        );

        let first_id = request.request_id;
        let retry = machine.retry().unwrap();
        assert_eq!(retry.request_id, first_id + 1);
        assert!(machine.complete(
            retry.request_id,
            Ok(vec![
                result("short", "Invalid ID"),
                result("bad id", "Bad ID")
            ])
        ));
        assert!(matches!(machine.state(), SearchLoadState::NoResults { .. }));
    }

    #[test]
    fn invalid_video_ids_are_dropped_before_rendering_results() {
        let mut machine = SearchStateMachine::new();
        let request = machine.start("mix").unwrap();
        assert!(machine.complete(
            request.request_id,
            Ok(vec![
                result("dQw4w9WgXcQ", "Valid one"),
                result("short", "Invalid one"),
                result("_OBlgSz8sSM", "Valid two"),
            ])
        ));
        match machine.state() {
            SearchLoadState::Results { results, .. } => {
                let ids: Vec<&str> = results.iter().map(|r| r.video_id.as_str()).collect();
                assert_eq!(ids, vec!["dQw4w9WgXcQ", "_OBlgSz8sSM"]);
            }
            other => panic!("expected results, got {other:?}"),
        }
    }

    #[test]
    fn error_then_retry_uses_a_new_generation_and_ignores_old_responses() {
        let mut machine = SearchStateMachine::new();
        let first = machine.start("cats").unwrap();
        assert!(machine.complete(first.request_id, Err(ApiError::new(ErrorCode::Network))));
        match machine.state() {
            SearchLoadState::Error {
                query,
                request_id,
                error,
            } => {
                assert_eq!(query, "cats");
                assert_eq!(*request_id, first.request_id);
                assert_eq!(error.code, ErrorCode::Network);
            }
            other => panic!("expected error, got {other:?}"),
        }
        assert!(!machine.state().is_searching());

        let retry = machine.retry().unwrap();
        assert_eq!(retry.query, "cats");
        assert_eq!(retry.request_id, first.request_id + 1);
        assert!(machine.state().is_searching());
        assert!(!machine.complete(first.request_id, Ok(vec![result("dQw4w9WgXcQ", "Stale")])));
        assert!(machine.complete(retry.request_id, Ok(vec![result("dQw4w9WgXcQ", "Fresh")])));
        assert!(matches!(machine.state(), SearchLoadState::Results { .. }));
    }

    #[test]
    fn cancel_invalidates_the_in_flight_request_and_ignores_late_results() {
        let mut machine = SearchStateMachine::new();
        let request = machine.start("cats").unwrap();
        assert!(machine.cancel());
        assert_eq!(machine.state(), &SearchLoadState::Idle);
        assert!(!machine.cancel());
        assert!(!machine.complete(request.request_id, Ok(vec![result("dQw4w9WgXcQ", "Late")])));
        assert_eq!(machine.state(), &SearchLoadState::Idle);
        assert_eq!(machine.retry(), None);

        let next = machine.start("fresh").unwrap();
        assert!(next.request_id > request.request_id);
        assert!(machine.state().is_searching());
    }

    #[test]
    fn search_error_copy_is_search_specific() {
        assert_eq!(
            search_error_title(ErrorCode::InvalidInput),
            "That search couldn't be used."
        );
        assert!(search_error_guidance(ErrorCode::InvalidInput).contains("200"));
        assert!(search_error_title(ErrorCode::Network).contains("reach"));
        assert!(search_error_guidance(ErrorCode::Network).contains("connection"));
        assert!(search_error_title(ErrorCode::EngineNotInstalled).contains("yt-dlp"));
        assert!(search_error_title(ErrorCode::YoutubeSignInRequired).contains("sign-in"));
        assert_eq!(
            search_error_title(ErrorCode::Internal),
            "Something went wrong."
        );
        assert_eq!(search_error_guidance(ErrorCode::Internal), "Try again.");
        assert_eq!(
            search_error_title_in(ErrorCode::InvalidInput, Language::Ar),
            t(Language::Ar, MessageKey::SearchErrorTitleInvalidInput)
        );
        assert_eq!(
            search_error_guidance_in(ErrorCode::Network, Language::Ar),
            t(Language::Ar, MessageKey::SearchErrorGuidanceNetwork)
        );
        assert_eq!(
            submit_label_in(&InputKind::Empty, true, Language::Ar),
            t(Language::Ar, MessageKey::HomeSubmitChecking)
        );
    }

    #[test]
    fn display_helpers_fall_back_for_missing_metadata() {
        let full = result("dQw4w9WgXcQ", "  A title  ");
        assert_eq!(display_result_title(&full), "A title");
        assert_eq!(display_result_channel(&full), "Example channel");

        let sparse = SearchResult {
            video_id: "dQw4w9WgXcQ".to_string(),
            title: "   ".to_string(),
            channel: Some("  ".to_string()),
            duration_seconds: None,
            thumbnail_url: None,
        };
        assert_eq!(display_result_title(&sparse), "Untitled video");
        assert_eq!(display_result_channel(&sparse), "Unknown channel");

        let no_channel = SearchResult {
            channel: None,
            ..full
        };
        assert_eq!(display_result_channel(&no_channel), "Unknown channel");

        assert_eq!(results_heading("cats", 1), "1 result for \"cats\"");
        assert_eq!(results_heading("cats", 2), "2 results for \"cats\"");
    }
}
