# T-301 — External Engine Manager & Safe Process Runner

| Field | Value |
|---|---|
| Phase | 3 — Download Engine & Queue |
| Status | ✅ Completed |
| Estimate | 4–5 hours |
| Dependencies | T-104, T-107 |
| Priority | Critical |
| Owner | OpenCode subagent |

## Goal
Discover yt-dlp and FFmpeg and verify their versions and executability (from PATH or a configured path), and provide a unified process runner with explicit argument arrays, timeouts, cancellation, and process-tree termination.

## Scope
- **In scope:**
  - Discover `yt-dlp` and `ffmpeg`: custom path from settings first, then PATH, verifying executability.
  - Probe versions via `--version` / `-version` and cache `EngineStatus` (available/missing/not executable/version).
  - Unified runner: `tokio::process::Command` with argument arrays, `stdin(null)`, line-by-line stdout/stderr streaming, timeout, and cancellation via `CancellationToken`.
  - Terminate the process tree on cancel/timeout (Unix process group / Windows Job Object or equivalent) without any shell.
  - Expose `engine_status` / `engine_refresh` Tauri commands wired to settings paths.
- **Out of scope:**
  - Building yt-dlp metadata/download arguments (T-202/T-302).
  - Automatically installing or updating engines (Backlog T-803).
  - Bundling engines with the app (out of v1 scope).

## Implementation Steps
1. Define `EngineStatus`, engine error types, and binary name constants (`yt-dlp`, `ffmpeg`).
2. Implement path discovery with clear errors for missing/non-executable binaries.
3. Implement the process runner that streams lines, returns exit status, and honors cancellation and timeout.
4. Test process-tree killing with the fake engine and a scenario that spawns a child process.
5. Add the commands, update settings handling if needed, and write tests.

## Deliverables
- `src-tauri/src/services/engine_manager.rs` or `adapters/process_runner.rs`.
- Engine status commands.
- Discovery/timeout/cancellation tests.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] No command is built via shell string concatenation; arguments are always arrays.
- [x] Cancellation and timeout terminate the process and its children with no orphans.
- [x] An invalid custom path is rejected with a clear message.

## Testing & Verification
- Unit tests for discovery and path validation.
- Integration tests with the fake engine: success, failure, timeout, cancellation.

## Expected Files
- `src-tauri/src/services/engine_manager.rs`
- `src-tauri/src/adapters/process_runner.rs`
- `src-tauri/src/app/commands/system.rs`
- `crates/shared/src/engine.rs` or `settings.rs`

## Notes & Risks
- yt-dlp and FFmpeg are not bundled in v1 (D-004); error messages must explain how to install them.
- Pass `--ignore-config` in every yt-dlp invocation from adapters, not here.
- Avoid a strict minimum yt-dlp version; record the version and warn if it is very old.

## Execution Log
- **Started:** 2026-12-21 (owner: OpenCode subagent)
- **Completed:** 2026-12-21 (owner: OpenCode subagent; reviewed & committed by main agent)
- **What changed:**
  - `src-tauri/src/services/engine_manager.rs` (new): `EngineKind` (`yt-dlp`/`ffmpeg`), path validation (non-empty, no control chars, no surrounding whitespace, absolute, not root), discovery (configured custom path from settings wins exclusively; otherwise absolute `PATH` entries in order, skipping relative/empty and preferring later executables over earlier non-executables), version probing via the shell-free `ProcessRunner` (`yt-dlp --version`, `ffmpeg -version`, 64 KiB stdout cap, 5 s timeout, no `--ignore-config`), version parsing (ASCII printable ≤64 chars), caching in `EngineManager` keyed by configured custom paths, lazy `status()` and forced `refresh()`, and safe `EngineError` variants (`InvalidCustomPath`, `NotInstalled`, `NotExecutable`, `ProbeFailed`, `ProbeExited`, `ProbeUnrecognized`) with field-specific safe messages and no raw stderr/paths in errors/logs.
  - `src-tauri/src/adapters/process_runner.rs`: kept T-202 `ProcessRunner::run(ProcessRequest) -> ProcessOutput` unchanged; added additive `ProcessLine`/`ProcessStream`/`ProcessObserver` and `StreamingProcessRunner::run_streaming` with explicit argument arrays (`tokio::process::Command`, never a shell string), `stdin(null)`, line-by-line stdout/stderr streaming (CRLF stripped, blank lines skipped, partial final line emitted, 8 KiB per-line cap, lossy UTF-8), bounded overall output, deadlock-safe reader draining, timeout, `CancellationToken` cancellation, and process-tree termination. Unix: `process_group(0)` + `kill(-pid, SIGKILL)`. Windows: shell-free `taskkill /PID <pid> /T /F` as an equivalent plus `start_kill` fallback.
  - `src-tauri/src/app/commands/system.rs`: real async `engine_status` (cached/lazy probe) and new `engine_refresh` (forced re-probe), both thin commands reading settings through `SettingsService` and delegating to `AppState`'s `EngineManager`; `AppState` owns the manager (`src-tauri/src/app/state.rs`), `From<EngineError> for ApiError` mapping (`src-tauri/src/app/error.rs`), and `src-tauri/src/lib.rs` registers `engine_refresh`.
  - `src/ipc/mod.rs`: `COMMAND_ENGINE_REFRESH` + `engine_refresh()` wrapper (no UI caller yet).
  - `test-support/fake-engine/src/main.rs` + `test-support/README.md`: added `spawn-child` / `sleep-child` scenarios and `--pid-file` option to verify no-orphan tree termination.
  - Tests: `src-tauri/tests/engine_manager.rs` (7 fake-engine integration tests covering discovery/probe/refresh/invalid custom path/timeout/cancellation parent+child kill with no orphans), plus unit tests in `engine_manager` (11), `process_runner` (4), `system.rs` (1), and `error.rs` (1).
- **Decisions/Deviations:**
  - Added a separate additive `StreamingProcessRunner` API instead of changing `ProcessRunner::run`, preserving T-202/T-203/T-204 adapter contracts.
  - Shared `EngineState` only has `Available`/`Missing`/`NotExecutable`; probe failures/exits/unrecognized output map to `NotExecutable` with safe warning keys (`version_probe_failed`, `version_unrecognized`, `invalid_custom_path`) instead of adding a shared state.
  - Invalid custom paths are rejected by settings validation (`settingsInvalid` with safe field-specific details); `engine_manager` validates defensively and degrades `status()` to `NotExecutable` + `invalid_custom_path` warning when invoked directly.
  - Cache keyed by configured custom path strings; same-path binary replacement requires `engine_refresh`.
  - No hard minimum yt-dlp version (versions older than `2024.01.01` remain `Available` with `yt_dlp_version_old` warning).
  - Windows tree termination uses shell-free `taskkill /PID <pid> /T /F` rather than a native Job Object (no Windows toolchain here); best-effort and tracked for Windows manual QA.
  - Path validation duplicated from private T-104 `settings_service::validate_optional_path` rules to avoid widening settings API (technical debt).
  - Recorded as D-029 in `docs/PROGRESS.md`.
- **Files:** `src-tauri/src/services/engine_manager.rs`, `src-tauri/src/services/mod.rs`, `src-tauri/src/adapters/process_runner.rs`, `src-tauri/src/app/commands/system.rs`, `src-tauri/src/app/state.rs`, `src-tauri/src/app/error.rs`, `src-tauri/src/lib.rs`, `src/ipc/mod.rs`, `src-tauri/tests/engine_manager.rs`, `test-support/fake-engine/src/main.rs`, `test-support/README.md`.
- **Verification:** `cargo fmt --check` pass; `cargo clippy --workspace --all-targets -- -D warnings` pass; `cargo test -p fetchly` 190 passed (141 lib + 49 integration, incl. 7 new engine_manager tests); `cargo test -p fetchly-shared` 31 passed; `cargo test -p fetchly-ui` 93 passed; `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` pass; `cargo check -p fetchly-ui --target wasm32-unknown-unknown` pass; `cargo test -p fetchly-fake-engine` 36 passed; `pgrep -af fetchly-fake-engine` shows no lingering processes after tree-kill tests.
- **Technical debt / follow-ups:** Windows Job Object / Windows QA for tree termination; shared path validator refactor; cache invalidation only via `engine_refresh`; UI wiring for engine refresh/status deferred to T-601/T-605.
