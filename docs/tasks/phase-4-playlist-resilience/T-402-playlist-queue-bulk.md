# T-402 — Playlist Download Queue & Bulk Controls

| Field | Value |
|---|---|
| Phase | 4 — Playlist Downloads & Resilience |
| Status | ⬜ Not started |
| Estimate | 5–7 hours |
| Dependencies | T-401, T-303, T-305 |
| Priority | Critical |
| Owner | — |

## Goal
Support playlist downloads as individual jobs grouped under a playlist, executed through the queue with continue-on-error semantics, retry of failed items, and group pause/resume/cancel.

## Scope
- **In scope:**
  - `download_start_playlist(playlist_id_or_url, optional selected_ids, preset)` that runs the planner and creates item jobs in one DB transaction.
  - Group commands: `playlist_pause`, `playlist_resume`, `playlist_cancel`, `playlist_retry_failed`, and a group summary query.
  - All item jobs run through the global queue honoring the global concurrency limit; one failure does not affect the rest.
  - Group summary events (`playlist://summary`) plus an on-demand IPC query.
  - Integration tests with the fake engine (partial failure, group cancel, retry failed, skipped items).
- **Out of scope:**
  - Detailed group UI (T-403).
  - Startup resume/reconciliation (T-404).
  - Downloading full channels or nested playlists (out of v1).

## Implementation Steps
1. Add repository queries for creating a playlist job batch and aggregating group status.
2. Implement `PlaylistDownloadService` coordinating planner, manager, and repository.
3. Add start/summary/bulk-control commands with validation.
4. Emit throttled group summary events whenever an item's state changes.
5. Write integration tests for partial failure and cancellation.

## Deliverables
- `src-tauri/src/services/playlist_download.rs`.
- Bulk download commands in `app/commands/downloads.rs`.
- Integration tests.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] One failed item never stops the remaining items.
- [ ] Group cancel cancels running and queued items (with UI confirmation later).
- [ ] No jobs are created for skipped items and the summary reflects real counts.

## Testing & Verification
- Integration test: 5-item playlist with one failure, the rest complete.
- Group pause/resume/cancel/retry-failed tests.
- Transaction integrity test when creating jobs.

## Expected Files
- `src-tauri/src/services/playlist_download.rs`
- `src-tauri/src/repositories/downloads.rs`
- `src-tauri/src/app/commands/downloads.rs`
- `src/ipc/downloads.rs`

## Notes & Risks
- Insert large batch rows (100+ entries) efficiently in one transaction without heavy per-row calls.
- Do not fetch metadata for every video up front; yt-dlp fetches it during each item download.
- Keep the global concurrency limit from settings, not per playlist.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
