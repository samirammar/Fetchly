# Logging & Diagnostics Policy

Fetchly writes **local-only** structured logs through `tracing`/`tracing-subscriber`.
There is no telemetry, no remote logging, no crash reporting, and no automatic
upload of logs or diagnostics (D-009). Logs exist to help users and developers
diagnose problems on their own machine and to correlate a UI error code with a
local event.

## Location and files

Logs are stored under the app logs directory resolved by Tauri
`PathResolver::app_log_dir()` (`AppPaths::logs_dir()` in T-104/T-606). The
directory is created lazily at startup by the logging module; startup does not
create the default download folder.

- **Linux/Windows:** `<local data dir>/<bundle identifier>/logs`
  (for Fetchly: `~/.local/share/com.samirammar.fetchly/logs` on Linux and
  `%LOCALAPPDATA%\com.samirammar.fetchly\logs` on Windows; Tauri can override
  this via `appDirectoriesOverride`).
- **macOS (backlog platform):** `~/Library/Logs/<bundle identifier>`.

File names and rotation:

| File | Meaning |
|---|---|
| `fetchly.log` | Active log file |
| `fetchly.log.1` | Most recently rotated file |
| `fetchly.log.2` | Next rotated file (oldest kept by default) |

Rotation is **size-bounded, synchronous, and local**: the default limits are
**3 files × 1 MiB** (`DEFAULT_MAX_LOG_FILES` / `DEFAULT_MAX_LOG_BYTES` in
`src-tauri/src/app/logging.rs`). Each event is formatted into a single UTF-8
line and written immediately under a mutex. When the active file would exceed
the size limit it is rotated (oldest removed, `.1`→`.2`, active→`.1`, fresh
active file). A single oversized record is truncated on a UTF-8 boundary so a
file never exceeds the configured limit. A pre-existing active file larger than
the limit is truncated on startup. `tracing-appender`'s time-based rotation is
not used because it cannot enforce a byte cap directly.

## Startup and fallback behavior

Logging is initialized at the very start of Tauri's `.setup` hook, before
`AppState::initialize`, in `src-tauri/src/lib.rs`. Initialization is non-fatal
and idempotent:

- Normal: rolling file subscriber installed under `AppPaths::logs_dir()`.
- If the logs directory/file cannot be created (unwritable path, path occupied
  by a file, permission error): a **stderr-only** subscriber is installed and a
  sanitized warning is emitted with the static reason `log_file_unavailable`
  (or `logs_dir_unavailable` when the path cannot be resolved). No filesystem
  path is included in the warning.
- If a write/rotation error happens later, the file sink is disabled for the
  process; log calls keep returning success and never panic or propagate I/O
  errors into app code.
- If a global tracing subscriber is already installed (for example repeated
  initialization), initialization is ignored (`AlreadyInitialized`).

## Levels and filter

- Default filter: `info`.
- Optional local override: standard `RUST_LOG` environment variable, read once
  at startup. The override is bounded: `trace` directives are clamped to
  `debug`, values longer than 256 characters or containing control characters
  are rejected, and invalid/empty values fall back to `info`.
- Examples: `RUST_LOG=debug`, `RUST_LOG=fetchly_lib=debug`,
  `RUST_LOG=warn,fetchly_lib=info`.

Level conventions:

| Level | Use |
|---|---|
| `error` | Failed critical operations the user should notice (database failure, library record write failure after file removal, failed startup state init). |
| `warn` | Expected/classified failures and rejected inputs (engine failures, duplicate/validation rejections, unavailable files, fallback modes), with static reasons/keys. |
| `info` | Key lifecycle events (startup reconciliation, job/library file actions, logging initialized). |
| `debug` | Verbose diagnostic detail (media protocol rejections, optional engine detail when enabled with `RUST_LOG`). Never used for secrets or raw engine output. |

Format: one readable line per event with timestamp, level, target, message, and
structured `key=value` fields; ANSI colors are disabled and file/line/thread
metadata is omitted to keep logs small and predictable.

## Standard fields

Use stable, non-sensitive field names so user reports can be correlated with
code without exposing user data:

- Identifiers: `job_id`, `video_id`, `playlist_id`, `item_id` (IDs only — never
  file paths, titles, URLs with query strings, or search queries).
- Errors: `error_code` / `message_key` and `suggested_action_key` from the
  shared `ErrorCode` contract (T-405), plus static categories such as
  `error_kind`, `reason`, `context`, `operation`, `outcome`, `stage`, `engine`,
  `field`, `retryable`, `exit_code`, `from`, `action`, `setting`.
- T-405 engine failure summaries log only
  `context`, `message_key`, `suggested_action_key`, `retryable`, and `exit_code`.
  Because `ErrorCode::message_key()` is deterministic, a UI error code can be
  traced to the corresponding local log event.

Rules for new log statements:

- Prefer static reasons/categories/keys; never echo raw user input, titles, or
  search queries.
- Minimize absolute paths: log a stable category or relative identifier, not
  full user paths. (A few startup/diagnostic APIs expose paths to the UI by
  design; they are not logged.)
- Never log cookies, tokens, API keys, session data, stored setting values,
  account email addresses, or the YouTube account display name fetched for the
  sidebar card (the optional YouTube sign-in session stays in the app WebView's
  local data store; authorized private downloads may hand it to local `yt-dlp`
  only via a temporary private cookie file that is deleted after the job and
  never logged; the display-name lookup logs only safe error categories).
- Never log raw `yt-dlp`/`FFmpeg` stderr in default/info logs. Raw stderr is
  never stored or returned; failures are classified into stable `ErrorCode`
  values and logged via the sanitized T-405 summary. If raw engine detail is
  ever added for local troubleshooting, it must be `debug`-only, bounded, and
  opt-in; none is logged today.
- Do not duplicate error logging: error-to-`ApiError` conversion logs once in
  `src-tauri/src/app/error.rs`; adapters log one sanitized classified summary;
  initialization catches all existing `tracing` events.

## Collecting diagnostics locally

1. Find the logs folder using the app logs directory above (T-605's About &
   Diagnostics page also opens the logs folder).
2. Reproduce the problem, then copy `fetchly.log` (and `fetchly.log.1` /
   `fetchly.log.2` if present).
3. Review the files for anything personal before sharing; attach them manually
   to a local bug report or issue. Fetchly never sends them automatically.

## Tests

- Unit tests in `src-tauri/src/app/logging.rs` cover append/rotation bounds,
  oversized records, single-file rotation, pre-existing oversized files,
  swallowed write errors, blocked-path fallback preparation, configuration
  normalization, filter defaults/clamping, and file naming.
- Offline integration tests in `src-tauri/tests/logging.rs` cover structured
  event capture, safe T-405 failure summaries, size rotation across events,
  unwritable-path fallback planning, and idempotent global initialization.
