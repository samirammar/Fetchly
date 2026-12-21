# T-606 — Logging & Diagnostics

| Field | Value |
|---|---|
| Phase | 6 — Product & Polish |
| Status | ✅ Completed |
| Estimate | 2–3 hours |
| Dependencies | T-105 |
| Priority | Important |
| Owner | logging subagent (orchestrated by main agent) |

## Goal
Set up structured local rolling logs via tracing with appropriate levels and secret/path sanitization to help users and developers diagnose issues without telemetry.

## Scope
- **In scope:**
  - Initialize `tracing`/`tracing-subscriber` with a rolling file appender under the app logs directory (size/file count limits).
  - Levels: info for key events, debug for engine detail, warn/error for failures; avoid logging full search queries when unnecessary.
  - Never log cookies/tokens/keys (none exist), minimize absolute paths, and standardize fields (job_id, video_id, error_code).
  - Connect Tauri commands/services so internal errors are logged once without duplication.
  - Test log creation/rotation and graceful behavior when the log file cannot be created.
- **Out of scope:**
  - Sending logs to any remote server.
  - An advanced in-app log viewer.
  - Raw yt-dlp output in the UI.

## Implementation Steps
1. Add tracing initialization at app startup with rolling file output.
2. Standardize logging patterns in commands/services and redact sensitive details while keeping raw stderr at debug level only.
3. Document log location/content in README/About.
4. Test unwritable-path fallback and rotation.

## Deliverables
- Logging module initialized in `src-tauri/src/`.
- Short logging policy documentation.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors (owned files; repo `cargo fmt --check` was blocked only by concurrent T-601 in-progress UI files).
- [x] Task status is updated in this file and in `docs/PROGRESS.md` (this file set to ✅ Completed by subagent; orchestrator mirrored completion + D-047 in `docs/PROGRESS.md`).
- [x] Any decision or deviation is recorded in the execution log and decision log (execution log below; D-047 in `docs/PROGRESS.md` recorded by orchestrator).
- [x] The app writes rolling local log files without crashing if file creation fails.
- [x] No sensitive data or unnecessary full paths are logged by default.
- [x] Critical errors can be traced from error code to log event (safe `message_key`/reason/context fields; integration test verifies classified failure summary).

## Testing & Verification
- Integration test creating a log file and writing to it.
- Initialization test with an unwritable path.

## Expected Files
- `src-tauri/src/logging.rs` or `app/logging.rs`
- `src-tauri/src/lib.rs`
- `Cargo.toml` (tracing dependencies)

## Notes & Risks
- Do not log full user paths by default; use paths relative to the app folder.
- Keep log files small (e.g., 3 files × 1 MB).

## Execution Log
- **Started:** 2026-12-22 (logging subagent; wave 6.1 parallel with T-601)
- **Completed:** 2026-12-22
- **Files changed/created:**
  - `src-tauri/src/app/logging.rs` (new): local rolling logging module + 10 unit tests.
  - `src-tauri/src/app/mod.rs`: added `pub mod logging;`.
  - `src-tauri/src/lib.rs`: logging initialization only, at the very start of Tauri `.setup` before `AppState::initialize`; resolves `app::paths::logs_dir(app.handle().path())` and calls `logging::init(&logs_dir)`, or `logging::init_stderr_fallback()` if the logs directory cannot be resolved; non-fatal, preserves all plugins/commands/media protocol/run loop.
  - `src-tauri/tests/logging.rs` (new): 4 offline integration tests.
  - `docs/logging.md` (new): logging policy (location, naming/rotation limits, levels, fields, privacy/sanitization, fallback behavior, local diagnostics collection, tests).
  - `README.md`: concise “Local logs” section + Documentation link to `docs/logging.md`.
  - `docs/tasks/phase-6-product/T-606-logging-diagnostics.md`: status/DoD/execution log only.
- **Implementation:**
  - `tracing`/`tracing-subscriber` initialized with a synchronous, thread-safe (`Arc<Mutex<...>>`) size-bounded rolling writer under `AppPaths::logs_dir()` (created lazily on startup; default download folder is never created). Default limits: 3 files × 1 MiB (`DEFAULT_MAX_LOG_FILES=3`, `DEFAULT_MAX_LOG_BYTES=1 MiB`; configurable via `LoggingConfig { max_bytes, max_files }`, zero normalized to 1, `max_files` capped at 32). Files: active `fetchly.log`, rotated newest-to-oldest `fetchly.log.1`, `fetchly.log.2`. Rotation triggers when the next record would exceed the byte cap: removes oldest, shifts `.1`→`.2`/active→`.1`, opens a fresh active file. Records are single UTF-8 lines; oversized single records are truncated at a UTF-8 boundary and terminated with `\n`; pre-existing active files larger than the cap are truncated on open. Writes are flushed per event. A small std-only rolling writer was implemented because `tracing-appender` 0.2.6 only offers time-based rotation (`max_log_files`) and cannot enforce a byte cap directly; the pre-added `tracing-appender` dependency remains untouched in `Cargo.toml`/`Cargo.lock` (unused).
  - Readable line format: timestamp/level/target/message/structured fields via `tracing-subscriber::fmt` with ANSI colors, file/line/thread metadata disabled. Filter: `EnvFilter`, default `info`; `RUST_LOG` override read once at startup and bounded (max 256 chars, no control chars, invalid/empty falls back to `info`, any `trace` level or bare target directive clamped to `debug`).
  - Fallback/idempotence: all failures are non-fatal. If logs dir/file cannot be created, `prepare_logging` selects a stderr-only subscriber and emits sanitized `reason = "log_file_unavailable"` (or `logs_dir_unavailable`, no path) warning after install. Later write/rotation errors disable the file sink for the process and are swallowed (`io::Write` always returns success); no panics/propagated I/O errors. `INITIALIZED` atomic guard + ignored `set_global_default` failure make repeated initialization safe (`AlreadyInitialized`). Testable API: `RollingLogWriter::open/current_path/rotated_path`, `build_file_subscriber`, `build_stderr_subscriber`, `prepare_logging(_with_filter)`, `PreparedLogging::{mode,logs_dir,install}`, `resolve_filter`, `init/init_with_config/init_stderr_fallback`, `LoggingConfig`.
- **Logging audit (existing `tracing::*` calls across `src-tauri/src/**`, 128 calls across 14 files):**
  - Audited `app/error.rs` (T-105/T-405), `errors/classify.rs` (`log_classified_failure`/`failure_summary`), `adapters/{download_engine,search,playlist_metadata,youtube_metadata}` classified-failure logging, `services/{download_manager,playlist_download,library_files,library_service,engine_manager,settings_service}`, `media_protocol.rs`, `app/{events,commands/downloads,commands/library}`. All emitted fields are static reasons/keys/categories, job/playlist/item IDs, counts, or exit codes; no raw stderr, stdout, SQL, stored setting values, search queries, titles, secrets/tokens/cookies, or filesystem paths are logged. Raw stderr is never logged even at debug (T-405 sanitized summaries only). **No raw stderr/path/secret violations found; no production files outside logging initiation/registration were modified.**
  - Error logging is emitted once at the error-mapping boundary (`app/error.rs`) with safe keys/reasons; adapters emit one sanitized classified-failure summary; no duplicate logging layer added by logging initialization.
- **Tests/results:**
  - `cargo test -p fetchly --offline --lib app::logging`: 10 passed (append/rotate bounds, oversized record UTF-8 truncation, single-file rotation, pre-existing oversized truncation, swallowed write error, blocked-dir stderr fallback planning, lazy creation, config normalization, filter defaults/clamping incl. bare target and invalid input, naming).
  - `cargo test -p fetchly --offline --test logging`: 4 passed (structured `tracing::info!/warn!` fields `job_id`/`video_id`/`error_code` with timestamp/level/target read back from temp file, debug dropped at `info`, T-405 classified failure summary traceable via `message_key` and no raw `ERROR:` stderr, rotation across 40 events bounded to 3×512 B keeping newest/dropping oldest, blocked-path fallback planning, global `init_with_config` creates lazy logs dir/writes file/idempotent second call `AlreadyInitialized`).
  - `cargo test -p fetchly --offline`: all passed — lib 275 (265 existing + 10 new), integration 140 (136 existing + 4 new `logging`); shared 34 passed (`cargo test -p fetchly-shared --offline`).
  - `cargo clippy -p fetchly -p fetchly-shared --all-targets --offline -- -D warnings`: passed. `cargo check -p fetchly -p fetchly-shared --offline`: passed. `cargo check -p fetchly-ui --target wasm32-unknown-unknown --offline`: passed (only two T-601 in-progress dead-code warnings).
  - `rustfmt --edition 2024 --check` on owned Rust files: passed. Repo-wide `cargo fmt --check` currently fails only in concurrent T-601 files (`src/features/settings/form.rs`, `src/features/settings/page.rs`, `src/ipc/mod.rs`), not in T-606 files.
  - No lingering `fetchly-fake-engine` processes; all tests offline.
- **Deviations/limits/risks:**
  - `tracing-appender` pre-added by orchestrator is unused; custom std-only size-bounded rolling writer chosen to enforce byte limits and avoid non-blocking guard lifetime issues.
  - Logs are written synchronously (one flushed write per event under a shared mutex) for crash-visibility and lifecycle simplicity.
  - Runtime write/rotation failure disables file logging for the process (drops logs) rather than switching to stderr mid-run; init-time failure already uses stderr fallback. Sanitized warnings never include paths.
  - About & Diagnostics “Open logs folder” / copyable diagnostics remain T-605 scope; log location/content is documented in README + `docs/logging.md`.
  - Real Tauri/WebView startup of `run()` was not launched in this headless environment; wiring is compile-checked and logging init/fallback/rotation are covered by unit/integration tests. Real desktop manual QA remains T-703.
  - Concurrent T-601 edits prevented repo-wide `cargo fmt --check`/workspace clippy cleanup; owned scope checks pass. One pre-existing timing-sensitive `download_manager` integration test flaked under heavy parallel build load, then passed standalone and in the final clean full run.
  - `docs/PROGRESS.md` (task table status/decision log) intentionally not edited per orchestrator ownership.
