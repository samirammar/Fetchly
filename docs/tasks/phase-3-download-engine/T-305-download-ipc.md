# T-305 — Download IPC Commands

| Field | Value |
|---|---|
| Phase | 3 — Download Engine & Queue |
| Status | ⬜ Not started |
| Estimate | 3–4 hours |
| Dependencies | T-303, T-304, T-105 |
| Priority | Critical |
| Owner | — |

## Goal
Expose Tauri commands for the UI to start a single-video download at a chosen quality, list jobs, control them (pause/resume/cancel/retry), and receive progress events.

## Scope
- **In scope:**
  - Commands: `download_start_single(video_id_or_url, preset)`, `downloads_list`, `download_pause(job_id)`, `download_resume`, `download_cancel`, `download_retry`.
  - Input validation: parsed video ID/URL, preset from the enum only, and state permitting the action.
  - Map service errors to `ApiError` without leaking raw details.
  - Rust IPC wrappers in `src/ipc/downloads.rs` for invoking Tauri commands and decoding errors.
  - Unit tests for command handlers backed by the service and fake engine.
- **Out of scope:**
  - Playlist bulk commands (T-402).
  - Downloads UI (T-306) and quality dialog (T-307).
  - Allowing the UI to pass system paths or raw yt-dlp options.

## Implementation Steps
1. Add download commands in `app/commands/downloads.rs`, delegating to the service.
2. Register them in `generate_handler!` and confirm argument name compatibility with the UI.
3. Create the UI IPC wrappers.
4. Write tests for invalid inputs and job states.

## Deliverables
- `src-tauri/src/app/commands/downloads.rs`.
- `src/ipc/downloads.rs`.
- Tests.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] The UI cannot pass paths or raw engine options.
- [ ] Invalid transitions are rejected clearly.
- [ ] Progress events reach the UI and can be subscribed to.

## Testing & Verification
- Input validation and command handler tests.
- Integration test with the service and fake engine.

## Expected Files
- `src-tauri/src/app/commands/downloads.rs`
- `src/ipc/downloads.rs`

## Notes & Risks
- Keep camelCase field naming consistent with the shared crate.
- Return an initial job snapshot when opening Downloads, then rely on events for updates.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
