# T-301 — External Engine Manager & Safe Process Runner

| Field | Value |
|---|---|
| Phase | 3 — Download Engine & Queue |
| Status | ⬜ Not started |
| Estimate | 4–5 hours |
| Dependencies | T-104, T-107 |
| Priority | Critical |
| Owner | — |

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
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] No command is built via shell string concatenation; arguments are always arrays.
- [ ] Cancellation and timeout terminate the process and its children with no orphans.
- [ ] An invalid custom path is rejected with a clear message.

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
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
