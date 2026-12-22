//! Unified error classification (T-405).
//!
//! This module is the single source of truth for mapping sanitized engine
//! stderr, process exit codes, OS I/O errors, and process-runner failures to
//! stable shared [`ErrorCode`] values. Adapters keep their context-specific
//! error enums and behavior, but delegate keyword matching here so rules stay
//! consistent across metadata, playlist, search, and download flows.
//!
//! # Safety and sanitization
//!
//! - Classification is pure and deterministic: it returns a stable code only.
//!   Raw stderr is never stored, returned, or logged.
//! - [`log_classified_failure`] writes only a safe summary (context, stable
//!   message/action keys, retryability, and exit code) to the local tracing
//!   log through [`failure_summary`]. `failure_summary` does not even accept
//!   raw stderr, so it cannot leak engine output, paths, or secrets.
//! - Keyword matching is ASCII case-insensitive and normalizes whitespace
//!   runs/newlines to single spaces so multi-line engine output and version
//!   formatting differences still match. Localized human text is never relied
//!   on: unmatched lines fall through to the context's unknown fallback
//!   (`EngineProcessFailed` for engine failures, `EngineIoError` for OS I/O).
//!
//! # Contexts
//!
//! [`StderrContext`] encodes the intentional differences from the original
//! per-adapter classifiers:
//!
//! - `Metadata` / `Download`: video-specific classification order is
//!   geo-blocked → private → deleted → sign-in/bot/age → live/scheduled →
//!   network → invalid URL → unavailable, after the shared operational rules
//!   (canceled, missing engine, missing FFmpeg, disk full, permissions, file
//!   exists, explicit timeout).
//! - `Playlist`: playlist-specific rules come first (`PlaylistUnavailable`,
//!   `PlaylistEmpty`), then sign-in, network, invalid URL, and generic
//!   unavailable/does-not-exist mapped to `PlaylistUnavailable`. Video-specific
//!   geo/private/deleted/live markers are not interpreted as video failures in
//!   playlist context (a playlist command failure stays a playlist failure).
//! - `Search`: sign-in/bot/age, network, and invalid URL are the only
//!   engine-specific categories; anything else is `EngineProcessFailed`.
//!   In particular the private-video fixture's "Sign in if allowed" suffix maps
//!   to `YoutubeSignInRequired` in search context (preserved T-204 behavior).
//!
//! Exit code `130` (engine self-interruption / Ctrl-C, used by the fake engine
//! and yt-dlp) maps to `Canceled` before keyword rules in every context.
//!
//! # Most-specific-first ordering
//!
//! Rules are intentionally ordered from most-specific to most-general; for
//! example a geo-blocked message often also contains "Video unavailable", a
//! private fixture contains "Sign in if allowed", a playlist-private message
//! contains "private playlist", and an explicit "operation timed out" must not
//! be mistaken for a generic network timeout.

use std::io;

use fetchly_shared::{ErrorCode, ErrorMetadata};

use crate::adapters::process_runner::ProcessError;

/// Engine flow context used to apply the right classification rule set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StderrContext {
    /// Single-video metadata extraction (`yt-dlp --dump-single-json`).
    Metadata,
    /// Flat playlist metadata extraction (`yt-dlp --flat-playlist`).
    Playlist,
    /// YouTube search (`yt-dlp ytsearchN:`).
    Search,
    /// Video/audio download (`yt-dlp` download mode).
    Download,
}

impl StderrContext {
    /// Stable lowercase label used in sanitized logs/summaries.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Metadata => "metadata",
            Self::Playlist => "playlist",
            Self::Search => "search",
            Self::Download => "download",
        }
    }
}

/// Context for classifying an OS I/O error (T-405).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IoErrorContext {
    /// Ordinary filesystem access: `NotFound` stays `NotFound` for callers to
    /// interpret relative to their operation.
    FileSystem,
    /// Spawning an external engine binary: `NotFound` is `EngineNotInstalled`
    /// and permission/exec errors are `EngineNotExecutable`.
    EngineSpawn,
}

// ---------------------------------------------------------------------------
// Keyword tables (ASCII lowercase, whitespace-normalized)
// ---------------------------------------------------------------------------

const CANCELED_KEYWORDS: &[&str] = &[
    "interrupted by user",
    "interrupted by signal",
    "download cancelled",
    "download canceled",
    "canceled by user",
    "cancelled by user",
    "operation cancelled",
    "operation canceled",
    "operation was canceled",
    "operation was cancelled",
];

const ENGINE_MISSING_KEYWORDS: &[&str] = &[
    "yt-dlp: command not found",
    "yt-dlp: not found",
    "yt-dlp is not installed",
    "yt-dlp was not found",
    "yt-dlp not found",
];

const FFMPEG_MISSING_KEYWORDS: &[&str] = &[
    "ffmpeg is not installed",
    "ffmpeg not found",
    "ffmpeg: command not found",
    "ffmpeg: not found",
    "ffmpeg was not found",
    "ffprobe and ffmpeg not found",
    "ffprobe not found",
    "ffmpeg is required",
];

const DISK_FULL_KEYWORDS: &[&str] = &[
    "no space left on device",
    "not enough space",
    "insufficient disk space",
    "disk full",
    "disk quota exceeded",
];

const PERMISSION_DENIED_KEYWORDS: &[&str] = &[
    "permission denied",
    "access is denied",
    "access denied",
    "operation not permitted",
    "read-only file system",
    "read only file system",
];

const FILE_EXISTS_KEYWORDS: &[&str] = &["already exists", "file exists"];

const TIMEOUT_KEYWORDS: &[&str] = &[
    "operation timed out",
    "engine timed out",
    "execution timed out",
    "process timed out",
    "deadline exceeded",
];

const GEO_BLOCKED_KEYWORDS: &[&str] = &[
    "not available in your country",
    "not available in your region",
    "not available in your location",
    "has not made this video available in your country",
    "has not made this video available in your region",
    "geo-restricted",
    "geo restricted",
    "blocked it in your country",
    "blocked it in your region",
];

const PRIVATE_VIDEO_KEYWORDS: &[&str] = &[
    "private video",
    "video is private",
    "this video is private",
    "members-only",
    "members only",
    "join this channel to get access",
    "channel's members",
    "channel members",
    "membership",
];

const DELETED_VIDEO_KEYWORDS: &[&str] = &[
    "has been removed by the uploader",
    "video has been deleted",
    "this video has been removed",
    "video has been removed",
    "video has been deleted",
    "video does not exist",
    "video not found",
    "account associated with this video has been terminated",
];

const SIGN_IN_KEYWORDS: &[&str] = &[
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
];

const LIVE_KEYWORDS: &[&str] = &[
    "live event will begin",
    "this live event",
    "this live stream",
    "live stream",
    "is currently live",
    "this video is live",
    "premieres in",
    "premieres on",
    "will begin in",
    "upcoming live",
    "scheduled to start",
];

const NETWORK_KEYWORDS: &[&str] = &[
    "unable to download webpage",
    "unable to connect",
    "getaddrinfo",
    "temporary failure in name resolution",
    "network is unreachable",
    "connection refused",
    "connection reset",
    "connection timed out",
    "timed out",
    "http error",
    "urlopen error",
    "no route to host",
    "name or service not known",
    "failed to resolve",
    "certificate verify failed",
    "remote end closed connection",
];

const INVALID_URL_KEYWORDS: &[&str] = &["is not a valid url", "unsupported url", "invalid url"];

const VIDEO_UNAVAILABLE_KEYWORDS: &[&str] = &[
    "video unavailable",
    "video is unavailable",
    "this video is not available",
    "this video is unavailable",
    "video isn't available",
    "video not available",
    "content isn't available",
    "content is not available",
    "no longer available",
];

const PLAYLIST_UNAVAILABLE_KEYWORDS: &[&str] = &[
    "playlist is private",
    "private playlist",
    "playlist is no longer available",
    "playlist has been removed",
    "playlist was deleted",
    "playlist does not exist",
    "playlist not found",
    "playlist is unavailable",
    "playlist unavailable",
    "unable to find playlist",
];

const PLAYLIST_EMPTY_KEYWORDS: &[&str] = &[
    "playlist is empty",
    "empty playlist",
    "playlist has no videos",
    "playlist does not have any videos",
    "no videos in this playlist",
    "this playlist is empty",
];

const PLAYLIST_GENERIC_UNAVAILABLE_KEYWORDS: &[&str] = &[
    "video unavailable",
    "playlist is unavailable",
    "content isn't available",
    "content is not available",
    "no longer available",
    "does not exist",
];

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
}

/// ASCII-lowercases stderr and collapses whitespace runs (including newlines
/// and tabs) to a single space so multi-line/wrapped engine diagnostics match
/// the same keyword rules across yt-dlp versions.
fn normalize_for_matching(stderr: &str) -> String {
    let lower = stderr.to_ascii_lowercase();
    let mut normalized = String::with_capacity(lower.len());
    let mut pending_space = false;
    for ch in lower.chars() {
        if ch.is_whitespace() {
            if !normalized.is_empty() {
                pending_space = true;
            }
        } else {
            if pending_space {
                normalized.push(' ');
                pending_space = false;
            }
            normalized.push(ch);
        }
    }
    normalized
}

fn classify_shared_operational(lower: &str) -> Option<ErrorCode> {
    if contains_any(lower, CANCELED_KEYWORDS) {
        return Some(ErrorCode::Canceled);
    }
    if contains_any(lower, ENGINE_MISSING_KEYWORDS) {
        return Some(ErrorCode::EngineNotInstalled);
    }
    if contains_any(lower, FFMPEG_MISSING_KEYWORDS) {
        return Some(ErrorCode::FfmpegNotInstalled);
    }
    if contains_any(lower, DISK_FULL_KEYWORDS) {
        return Some(ErrorCode::DiskFull);
    }
    if contains_any(lower, PERMISSION_DENIED_KEYWORDS) {
        return Some(ErrorCode::PermissionDenied);
    }
    if contains_any(lower, FILE_EXISTS_KEYWORDS) {
        return Some(ErrorCode::FileExists);
    }
    if contains_any(lower, TIMEOUT_KEYWORDS) {
        return Some(ErrorCode::EngineTimeout);
    }
    None
}

/// Classifies sanitized engine stderr into a stable shared [`ErrorCode`].
///
/// Pure, deterministic, and context-aware; see the module documentation for
/// rule ordering. Never returns or logs the raw stderr text.
pub fn classify_stderr(stderr: &str, context: StderrContext) -> ErrorCode {
    let lower = normalize_for_matching(stderr);

    if let Some(code) = classify_shared_operational(&lower) {
        return code;
    }

    match context {
        StderrContext::Metadata | StderrContext::Download => {
            if contains_any(&lower, GEO_BLOCKED_KEYWORDS) {
                return ErrorCode::GeoBlocked;
            }
            if contains_any(&lower, PRIVATE_VIDEO_KEYWORDS) {
                return ErrorCode::VideoPrivate;
            }
            if contains_any(&lower, DELETED_VIDEO_KEYWORDS) {
                return ErrorCode::VideoDeleted;
            }
            if contains_any(&lower, SIGN_IN_KEYWORDS) {
                return ErrorCode::YoutubeSignInRequired;
            }
            if contains_any(&lower, LIVE_KEYWORDS) {
                return ErrorCode::LiveUnsupported;
            }
            if contains_any(&lower, NETWORK_KEYWORDS) {
                return ErrorCode::Network;
            }
            if contains_any(&lower, INVALID_URL_KEYWORDS) {
                return ErrorCode::InvalidUrl;
            }
            if contains_any(&lower, VIDEO_UNAVAILABLE_KEYWORDS) {
                return ErrorCode::VideoUnavailable;
            }
            ErrorCode::EngineProcessFailed
        }
        StderrContext::Playlist => {
            if contains_any(&lower, PLAYLIST_UNAVAILABLE_KEYWORDS) {
                return ErrorCode::PlaylistUnavailable;
            }
            if contains_any(&lower, PLAYLIST_EMPTY_KEYWORDS) {
                return ErrorCode::PlaylistEmpty;
            }
            if contains_any(&lower, SIGN_IN_KEYWORDS) {
                return ErrorCode::YoutubeSignInRequired;
            }
            if contains_any(&lower, NETWORK_KEYWORDS) {
                return ErrorCode::Network;
            }
            if contains_any(&lower, INVALID_URL_KEYWORDS) {
                return ErrorCode::InvalidUrl;
            }
            if contains_any(&lower, PLAYLIST_GENERIC_UNAVAILABLE_KEYWORDS) {
                return ErrorCode::PlaylistUnavailable;
            }
            ErrorCode::EngineProcessFailed
        }
        StderrContext::Search => {
            if contains_any(&lower, SIGN_IN_KEYWORDS) {
                return ErrorCode::YoutubeSignInRequired;
            }
            if contains_any(&lower, NETWORK_KEYWORDS) {
                return ErrorCode::Network;
            }
            if contains_any(&lower, INVALID_URL_KEYWORDS) {
                return ErrorCode::InvalidUrl;
            }
            ErrorCode::EngineProcessFailed
        }
    }
}

/// Classifies an engine failure from stderr and its exit code.
///
/// Exit code `130` (self-interrupted/interrupted process) maps to `Canceled`
/// before keyword classification in every context; otherwise delegates to
/// [`classify_stderr`].
pub fn classify_engine_failure(
    stderr: &str,
    exit_code: Option<i32>,
    context: StderrContext,
) -> ErrorCode {
    if exit_code == Some(130) {
        return ErrorCode::Canceled;
    }
    classify_stderr(stderr, context)
}

/// Classifies an OS I/O error into a stable shared [`ErrorCode`].
///
/// Used by filesystem helpers and fallbacks. Unknown OS failures map to
/// `EngineIoError` (the I/O category) instead of hiding the problem or
/// crashing. Engine-spawn callers should use [`classify_io_error_in`] so
/// `NotFound`/`PermissionDenied` become engine-specific codes.
pub fn classify_io_error(error: &io::Error) -> ErrorCode {
    classify_io_error_in(error, IoErrorContext::FileSystem)
}

/// Context-aware OS I/O error classification (see [`IoErrorContext`]).
pub fn classify_io_error_in(error: &io::Error, context: IoErrorContext) -> ErrorCode {
    use io::ErrorKind;
    match error.kind() {
        ErrorKind::NotFound => match context {
            IoErrorContext::EngineSpawn => ErrorCode::EngineNotInstalled,
            IoErrorContext::FileSystem => ErrorCode::NotFound,
        },
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => match context {
            IoErrorContext::EngineSpawn => ErrorCode::EngineNotExecutable,
            IoErrorContext::FileSystem => ErrorCode::PermissionDenied,
        },
        ErrorKind::AlreadyExists => ErrorCode::FileExists,
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded | ErrorKind::FileTooLarge => {
            ErrorCode::DiskFull
        }
        ErrorKind::TimedOut => ErrorCode::EngineTimeout,
        ErrorKind::Interrupted => ErrorCode::Canceled,
        ErrorKind::ConnectionRefused
        | ErrorKind::ConnectionReset
        | ErrorKind::ConnectionAborted
        | ErrorKind::HostUnreachable
        | ErrorKind::NetworkUnreachable
        | ErrorKind::NetworkDown
        | ErrorKind::NotConnected => ErrorCode::Network,
        _ => {
            // Platform-specific storage/path codes that may not have a stable
            // `ErrorKind` mapping on every target (ENOSPC/EDQUOT/EROFS on
            // Unix; disk-full/write-protect on Windows).
            #[cfg(unix)]
            match error.raw_os_error() {
                Some(28 | 122) => return ErrorCode::DiskFull, // ENOSPC, EDQUOT
                Some(30) => {
                    return match context {
                        IoErrorContext::EngineSpawn => ErrorCode::EngineNotExecutable,
                        IoErrorContext::FileSystem => ErrorCode::PermissionDenied,
                    };
                }
                Some(1 | 13) => {
                    return match context {
                        IoErrorContext::EngineSpawn => ErrorCode::EngineNotExecutable,
                        IoErrorContext::FileSystem => ErrorCode::PermissionDenied,
                    };
                }
                Some(2) => {
                    return match context {
                        IoErrorContext::EngineSpawn => ErrorCode::EngineNotInstalled,
                        IoErrorContext::FileSystem => ErrorCode::NotFound,
                    };
                }
                Some(17) => return ErrorCode::FileExists, // EEXIST
                Some(104 | 111) => return ErrorCode::Network, // ECONNRESET, ECONNREFUSED
                Some(110) => return ErrorCode::EngineTimeout, // ETIMEDOUT
                _ => {}
            }
            #[cfg(windows)]
            match error.raw_os_error() {
                Some(39 | 112) => return ErrorCode::DiskFull,
                Some(19) => {
                    return match context {
                        IoErrorContext::EngineSpawn => ErrorCode::EngineNotExecutable,
                        IoErrorContext::FileSystem => ErrorCode::PermissionDenied,
                    };
                }
                Some(2 | 3) => {
                    return match context {
                        IoErrorContext::EngineSpawn => ErrorCode::EngineNotInstalled,
                        IoErrorContext::FileSystem => ErrorCode::NotFound,
                    };
                }
                Some(183) => return ErrorCode::FileExists,
                _ => {}
            }
            ErrorCode::EngineIoError
        }
    }
}

/// Classifies a sanitized process-runner failure into a stable [`ErrorCode`].
///
/// Shared by IPC error mapping (`app::error`) so process failures use one
/// classification table.
pub fn classify_process_error(error: &ProcessError) -> ErrorCode {
    match error {
        ProcessError::NotInstalled => ErrorCode::EngineNotInstalled,
        ProcessError::NotExecutable => ErrorCode::EngineNotExecutable,
        ProcessError::Timeout => ErrorCode::EngineTimeout,
        ProcessError::Canceled => ErrorCode::Canceled,
        ProcessError::OutputLimitExceeded { .. } => ErrorCode::EngineParseError,
        ProcessError::Io { .. } => ErrorCode::EngineIoError,
    }
}

/// Stable metadata (keys + retryability) for a code.
pub const fn metadata(code: ErrorCode) -> ErrorMetadata {
    code.metadata()
}

/// Safe, sanitized summary for local logs.
///
/// Includes only classification metadata and the exit code; raw stderr is not
/// accepted by this function, so it can never leak engine output, paths, or
/// secrets.
pub fn failure_summary(context: StderrContext, code: ErrorCode, exit_code: Option<i32>) -> String {
    format!(
        "context={} message_key={} suggested_action_key={} retryable={} exit_code={}",
        context.as_str(),
        code.message_key(),
        code.suggested_action_key(),
        code.is_retryable(),
        exit_code.map_or_else(|| "none".to_owned(), |value| value.to_string()),
    )
}

/// Logs a safe classified-engine-failure summary through `tracing`.
///
/// Never logs raw stderr. Called by adapters after classifying a non-zero
/// engine exit so local logs retain an actionable summary without exposing
/// engine output.
pub fn log_classified_failure(context: StderrContext, code: ErrorCode, exit_code: Option<i32>) {
    tracing::warn!(
        summary = %failure_summary(context, code, exit_code),
        context = context.as_str(),
        message_key = code.message_key(),
        suggested_action_key = code.suggested_action_key(),
        retryable = code.is_retryable(),
        exit_code = ?exit_code,
        "engine failure classified"
    );
}

#[cfg(test)]
mod tests {
    use std::io;

    use fetchly_shared::{ErrorCode, ErrorMetadata};

    use super::*;

    const PRIVATE_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/private-video.stderr.txt");
    const UNAVAILABLE_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/video-unavailable.stderr.txt");
    const DELETED_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/deleted-video.stderr.txt");
    const SIGN_IN_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/sign-in-required.stderr.txt");
    const NETWORK_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/network-error.stderr.txt");
    const INVALID_URL_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/invalid-url.stderr.txt");
    const FORMAT_UNAVAILABLE_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/format-unavailable.stderr.txt");
    const GENERIC_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/generic-failure.stderr.txt");
    const GEO_BLOCKED_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/geo-blocked.stderr.txt");
    const LIVE_EVENT_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/live-event.stderr.txt");
    const PLAYLIST_PRIVATE_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/playlist-private.stderr.txt");
    const PLAYLIST_NOT_FOUND_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/playlist-not-found.stderr.txt");
    const PLAYLIST_EMPTY_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/playlist-empty.stderr.txt");
    const ENGINE_MISSING_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/engine-missing.stderr.txt");
    const FFMPEG_MISSING_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/ffmpeg-missing.stderr.txt");
    const DISK_FULL_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/disk-full.stderr.txt");
    const PERMISSION_DENIED_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/permission-denied.stderr.txt");
    const FILE_EXISTS_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/file-exists.stderr.txt");
    const CANCELED_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/canceled.stderr.txt");
    const TIMEOUT_STDERR: &str =
        include_str!("../../../test-assets/fixtures/errors/timeout.stderr.txt");

    #[test]
    fn metadata_and_download_classify_shared_fixtures_consistently() {
        let cases = [
            (PRIVATE_STDERR, ErrorCode::VideoPrivate),
            (UNAVAILABLE_STDERR, ErrorCode::VideoUnavailable),
            (DELETED_STDERR, ErrorCode::VideoDeleted),
            (SIGN_IN_STDERR, ErrorCode::YoutubeSignInRequired),
            (NETWORK_STDERR, ErrorCode::Network),
            (INVALID_URL_STDERR, ErrorCode::InvalidUrl),
            (FORMAT_UNAVAILABLE_STDERR, ErrorCode::EngineProcessFailed),
            (GENERIC_STDERR, ErrorCode::EngineProcessFailed),
            (GEO_BLOCKED_STDERR, ErrorCode::GeoBlocked),
            (LIVE_EVENT_STDERR, ErrorCode::LiveUnsupported),
            // Playlist-specific stderr is not a playlist command error in
            // download/metadata context; it stays an unknown engine failure.
            (PLAYLIST_PRIVATE_STDERR, ErrorCode::EngineProcessFailed),
            (PLAYLIST_NOT_FOUND_STDERR, ErrorCode::EngineProcessFailed),
            (PLAYLIST_EMPTY_STDERR, ErrorCode::EngineProcessFailed),
            (ENGINE_MISSING_STDERR, ErrorCode::EngineNotInstalled),
            (FFMPEG_MISSING_STDERR, ErrorCode::FfmpegNotInstalled),
            (DISK_FULL_STDERR, ErrorCode::DiskFull),
            (PERMISSION_DENIED_STDERR, ErrorCode::PermissionDenied),
            (FILE_EXISTS_STDERR, ErrorCode::FileExists),
            (CANCELED_STDERR, ErrorCode::Canceled),
            (TIMEOUT_STDERR, ErrorCode::EngineTimeout),
        ];
        for context in [StderrContext::Metadata, StderrContext::Download] {
            for (stderr, expected) in cases {
                assert_eq!(
                    classify_stderr(stderr, context),
                    expected,
                    "context={context:?} stderr={stderr:?}"
                );
            }
        }
    }

    #[test]
    fn playlist_context_preserves_playlist_rules_and_fixtures() {
        let cases = [
            (PLAYLIST_PRIVATE_STDERR, ErrorCode::PlaylistUnavailable),
            (PLAYLIST_NOT_FOUND_STDERR, ErrorCode::PlaylistUnavailable),
            (PLAYLIST_EMPTY_STDERR, ErrorCode::PlaylistEmpty),
            (SIGN_IN_STDERR, ErrorCode::YoutubeSignInRequired),
            (NETWORK_STDERR, ErrorCode::Network),
            (INVALID_URL_STDERR, ErrorCode::InvalidUrl),
            (GENERIC_STDERR, ErrorCode::EngineProcessFailed),
            // Generic video unavailability in playlist context maps to the
            // playlist-level code (T-203 contract).
            (UNAVAILABLE_STDERR, ErrorCode::PlaylistUnavailable),
            (PRIVATE_STDERR, ErrorCode::YoutubeSignInRequired),
            (ENGINE_MISSING_STDERR, ErrorCode::EngineNotInstalled),
            (FFMPEG_MISSING_STDERR, ErrorCode::FfmpegNotInstalled),
            (DISK_FULL_STDERR, ErrorCode::DiskFull),
            (PERMISSION_DENIED_STDERR, ErrorCode::PermissionDenied),
            (CANCELED_STDERR, ErrorCode::Canceled),
        ];
        for (stderr, expected) in cases {
            assert_eq!(
                classify_stderr(stderr, StderrContext::Playlist),
                expected,
                "stderr={stderr:?}"
            );
        }

        for (stderr, expected) in [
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
                "ERROR: [youtube:tab] PL123: This playlist is private. Sign in if allowed",
                ErrorCode::PlaylistUnavailable,
            ),
            (
                "ERROR: [youtube:tab] PL123: Something unexpected happened",
                ErrorCode::EngineProcessFailed,
            ),
        ] {
            assert_eq!(
                classify_stderr(stderr, StderrContext::Playlist),
                expected,
                "stderr={stderr:?}"
            );
        }
    }

    #[test]
    fn search_context_preserves_search_rules_and_sign_in_priority() {
        let cases = [
            (NETWORK_STDERR, ErrorCode::Network),
            (SIGN_IN_STDERR, ErrorCode::YoutubeSignInRequired),
            (INVALID_URL_STDERR, ErrorCode::InvalidUrl),
            // The private fixture's "Sign in if allowed" suffix maps to
            // sign-in in search context (T-204 contract).
            (PRIVATE_STDERR, ErrorCode::YoutubeSignInRequired),
            (GENERIC_STDERR, ErrorCode::EngineProcessFailed),
            (GEO_BLOCKED_STDERR, ErrorCode::EngineProcessFailed),
            (PLAYLIST_PRIVATE_STDERR, ErrorCode::EngineProcessFailed),
            (ENGINE_MISSING_STDERR, ErrorCode::EngineNotInstalled),
            (FFMPEG_MISSING_STDERR, ErrorCode::FfmpegNotInstalled),
            (DISK_FULL_STDERR, ErrorCode::DiskFull),
            (PERMISSION_DENIED_STDERR, ErrorCode::PermissionDenied),
            (CANCELED_STDERR, ErrorCode::Canceled),
        ];
        for (stderr, expected) in cases {
            assert_eq!(
                classify_stderr(stderr, StderrContext::Search),
                expected,
                "stderr={stderr:?}"
            );
        }
        for (stderr, expected) in [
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
        ] {
            assert_eq!(
                classify_stderr(stderr, StderrContext::Search),
                expected,
                "stderr={stderr:?}"
            );
        }
    }

    #[test]
    fn rule_specificity_case_whitespace_and_version_variants() {
        let cases = [
            // Geo-blocked often includes "Video unavailable"; geo wins.
            (
                "ERROR: [youtube] x: Video unavailable. This video is not available in your region",
                StderrContext::Metadata,
                ErrorCode::GeoBlocked,
            ),
            (
                "ERROR: [youtube] x: THE UPLOADER HAS NOT MADE THIS VIDEO AVAILABLE IN YOUR COUNTRY",
                StderrContext::Download,
                ErrorCode::GeoBlocked,
            ),
            // Private fixture also mentions sign-in; private wins in
            // metadata/download contexts.
            (
                "ERROR: Private video. Sign in if allowed",
                StderrContext::Download,
                ErrorCode::VideoPrivate,
            ),
            // Members-only is restricted/private and never bypassed.
            (
                "ERROR: [youtube] x: Join this channel to get access to members-only content",
                StderrContext::Metadata,
                ErrorCode::VideoPrivate,
            ),
            // Wrapped/multi-line stderr still matches after whitespace
            // normalization (newer/older yt-dlp formatting differs).
            (
                "ERROR: [youtube] x: This video is not available\nin your country",
                StderrContext::Metadata,
                ErrorCode::GeoBlocked,
            ),
            (
                "ERROR:\t[youtube]\tot\tVideo   unavailable",
                StderrContext::Metadata,
                ErrorCode::VideoUnavailable,
            ),
            (
                "ERROR: [youtube] x: Video has been removed\r\n",
                StderrContext::Download,
                ErrorCode::VideoDeleted,
            ),
            (
                "ERROR: [youtube] x: This video has been removed by the uploader",
                StderrContext::Download,
                ErrorCode::VideoDeleted,
            ),
            (
                "ERROR: [youtube] x: Sign in to confirm your age",
                StderrContext::Metadata,
                ErrorCode::YoutubeSignInRequired,
            ),
            (
                "ERROR: [youtube] x: Age-restricted content",
                StderrContext::Download,
                ErrorCode::YoutubeSignInRequired,
            ),
            (
                "ERROR: [youtube] x: This live event will begin in 2 hours",
                StderrContext::Metadata,
                ErrorCode::LiveUnsupported,
            ),
            (
                "ERROR: [youtube] x: Requested format is not available. Use --list-formats",
                StderrContext::Download,
                ErrorCode::EngineProcessFailed,
            ),
            (
                "ERROR: [youtube] x: Something unexpected happened",
                StderrContext::Download,
                ErrorCode::EngineProcessFailed,
            ),
            (
                "ERROR: [Errno 28] No space left on device",
                StderrContext::Download,
                ErrorCode::DiskFull,
            ),
            (
                "ERROR: Disk quota exceeded while writing chunk",
                StderrContext::Download,
                ErrorCode::DiskFull,
            ),
            (
                "ERROR: unable to open for writing: Permission denied",
                StderrContext::Download,
                ErrorCode::PermissionDenied,
            ),
            (
                "ERROR: [download] Read-only file system",
                StderrContext::Download,
                ErrorCode::PermissionDenied,
            ),
            (
                "ERROR: The output file already exists",
                StderrContext::Download,
                ErrorCode::FileExists,
            ),
            (
                "ERROR: ffmpeg is not installed. Please install it",
                StderrContext::Download,
                ErrorCode::FfmpegNotInstalled,
            ),
            (
                "ERROR: ffprobe and ffmpeg not found. Please install them",
                StderrContext::Download,
                ErrorCode::FfmpegNotInstalled,
            ),
            (
                "ERROR: yt-dlp: command not found",
                StderrContext::Metadata,
                ErrorCode::EngineNotInstalled,
            ),
            (
                "ERROR: Operation timed out after 30 seconds",
                StderrContext::Download,
                ErrorCode::EngineTimeout,
            ),
            (
                "ERROR: Connection timed out while contacting host",
                StderrContext::Metadata,
                ErrorCode::Network,
            ),
            (
                "ERROR: HTTP Error 403: Forbidden",
                StderrContext::Search,
                ErrorCode::Network,
            ),
            (
                "ERROR: [Errno 111] Connection refused",
                StderrContext::Playlist,
                ErrorCode::Network,
            ),
            (
                "ERROR: Interrupted by user",
                StderrContext::Download,
                ErrorCode::Canceled,
            ),
            (
                "ERROR: Download canceled by user",
                StderrContext::Download,
                ErrorCode::Canceled,
            ),
            // Unknown engine-specific messages fall back safely.
            (
                "ERROR: [youtube] x: Brand new extraction failure nobody has seen",
                StderrContext::Download,
                ErrorCode::EngineProcessFailed,
            ),
            (
                "ERROR: [youtube] x: Brand new extraction failure nobody has seen",
                StderrContext::Search,
                ErrorCode::EngineProcessFailed,
            ),
        ];
        for (stderr, context, expected) in cases {
            assert_eq!(
                classify_stderr(stderr, context),
                expected,
                "context={context:?} stderr={stderr:?}"
            );
        }
    }

    #[test]
    fn exit_code_130_maps_to_canceled_in_every_context() {
        for context in [
            StderrContext::Metadata,
            StderrContext::Playlist,
            StderrContext::Search,
            StderrContext::Download,
        ] {
            assert_eq!(
                classify_engine_failure("ERROR: Interrupted by user", Some(130), context),
                ErrorCode::Canceled
            );
            // Exit 130 wins even if stderr also contained another category.
            assert_eq!(
                classify_engine_failure(PRIVATE_STDERR, Some(130), context),
                ErrorCode::Canceled
            );
            assert_eq!(
                classify_engine_failure("", Some(130), context),
                ErrorCode::Canceled
            );
            assert_eq!(
                classify_engine_failure(GENERIC_STDERR, Some(1), context),
                ErrorCode::EngineProcessFailed
            );
        }
    }

    #[test]
    fn empty_garbage_and_localized_lines_fall_back_without_panicking() {
        for context in [
            StderrContext::Metadata,
            StderrContext::Playlist,
            StderrContext::Search,
            StderrContext::Download,
        ] {
            for stderr in [
                "",
                "   \n\t\r\n",
                "not an error at all",
                "\u{0000}\u{0007}",
                "ERROR: [youtube] x: حدث خطأ غير معروف",
                "ERROR: [youtube] x: خطأ في الشبكة",
                "ERROR: [youtube] x: 不明なエラー",
                &"x".repeat(10_000),
            ] {
                assert_eq!(
                    classify_stderr(stderr, context),
                    ErrorCode::EngineProcessFailed,
                    "context={context:?} stderr={stderr:?}"
                );
            }
        }
    }

    #[test]
    fn os_io_errors_map_to_stable_codes_and_contexts() {
        assert_eq!(
            classify_io_error(&io::Error::from(io::ErrorKind::PermissionDenied)),
            ErrorCode::PermissionDenied
        );
        assert_eq!(
            classify_io_error(&io::Error::from(io::ErrorKind::AlreadyExists)),
            ErrorCode::FileExists
        );
        assert_eq!(
            classify_io_error(&io::Error::from(io::ErrorKind::NotFound)),
            ErrorCode::NotFound
        );
        assert_eq!(
            classify_io_error(&io::Error::from(io::ErrorKind::TimedOut)),
            ErrorCode::EngineTimeout
        );
        assert_eq!(
            classify_io_error(&io::Error::from(io::ErrorKind::Interrupted)),
            ErrorCode::Canceled
        );
        assert_eq!(
            classify_io_error(&io::Error::from(io::ErrorKind::ConnectionRefused)),
            ErrorCode::Network
        );
        assert_eq!(
            classify_io_error(&io::Error::from(io::ErrorKind::NetworkUnreachable)),
            ErrorCode::Network
        );
        assert_eq!(
            classify_io_error(&io::Error::from(io::ErrorKind::StorageFull)),
            ErrorCode::DiskFull
        );
        assert_eq!(
            classify_io_error(&io::Error::from(io::ErrorKind::ReadOnlyFilesystem)),
            ErrorCode::PermissionDenied
        );
        assert_eq!(
            classify_io_error(&io::Error::other("unknown failure")),
            ErrorCode::EngineIoError
        );

        // Engine-spawn context maps missing/non-executable binaries.
        assert_eq!(
            classify_io_error_in(
                &io::Error::from(io::ErrorKind::NotFound),
                IoErrorContext::EngineSpawn
            ),
            ErrorCode::EngineNotInstalled
        );
        assert_eq!(
            classify_io_error_in(
                &io::Error::from(io::ErrorKind::PermissionDenied),
                IoErrorContext::EngineSpawn
            ),
            ErrorCode::EngineNotExecutable
        );
        assert_eq!(
            classify_io_error_in(
                &io::Error::from(io::ErrorKind::ReadOnlyFilesystem),
                IoErrorContext::EngineSpawn
            ),
            ErrorCode::EngineNotExecutable
        );

        #[cfg(unix)]
        {
            assert_eq!(
                classify_io_error(&io::Error::from_raw_os_error(28)),
                ErrorCode::DiskFull
            );
            assert_eq!(
                classify_io_error(&io::Error::from_raw_os_error(122)),
                ErrorCode::DiskFull
            );
            assert_eq!(
                classify_io_error(&io::Error::from_raw_os_error(30)),
                ErrorCode::PermissionDenied
            );
            assert_eq!(
                classify_io_error(&io::Error::from_raw_os_error(111)),
                ErrorCode::Network
            );
            assert_eq!(
                classify_io_error(&io::Error::from_raw_os_error(110)),
                ErrorCode::EngineTimeout
            );
        }
    }

    #[test]
    fn process_runner_errors_map_to_stable_codes() {
        let cases = [
            (ProcessError::NotInstalled, ErrorCode::EngineNotInstalled),
            (ProcessError::NotExecutable, ErrorCode::EngineNotExecutable),
            (ProcessError::Timeout, ErrorCode::EngineTimeout),
            (ProcessError::Canceled, ErrorCode::Canceled),
            (
                ProcessError::OutputLimitExceeded {
                    stream: crate::adapters::process_runner::ProcessStream::Stdout,
                },
                ErrorCode::EngineParseError,
            ),
            (
                ProcessError::Io { stage: "spawn" },
                ErrorCode::EngineIoError,
            ),
        ];
        for (error, expected) in cases {
            assert_eq!(classify_process_error(&error), expected);
        }
    }

    #[test]
    fn failure_summary_is_sanitized_and_never_contains_raw_stderr() {
        let summary = failure_summary(StderrContext::Download, ErrorCode::DiskFull, Some(1));
        assert!(summary.contains("context=download"));
        assert!(summary.contains("message_key=disk_full"));
        assert!(summary.contains("suggested_action_key=action_free_space"));
        assert!(summary.contains("retryable=false"));
        assert!(summary.contains("exit_code=1"));
        assert!(!summary.contains("ERROR:"));
        assert!(!summary.contains("No space"));
        assert!(!summary.contains('/'));

        let summary = failure_summary(StderrContext::Metadata, ErrorCode::Internal, None);
        assert!(summary.contains("exit_code=none"));
        assert!(!summary.contains('\n'));

        // Metadata helper agrees with shared error metadata.
        let metadata: ErrorMetadata = metadata(ErrorCode::Network);
        assert_eq!(metadata, ErrorCode::Network.metadata());
        assert_eq!(metadata.message_key, "network_error");
        assert!(metadata.retryable);
    }
}
