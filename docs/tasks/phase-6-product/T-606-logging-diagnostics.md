# T-606 — Logging & Diagnostics

| Field | Value |
|---|---|
| Phase | 6 — Product & Polish |
| Status | 🔄 In progress |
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
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] The app writes rolling local log files without crashing if file creation fails.
- [ ] No sensitive data or unnecessary full paths are logged by default.
- [ ] Critical errors can be traced from error code to log event.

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
- **Completed:** —
- **Notes/Deviations:** —
