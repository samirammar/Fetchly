# T-403 — Playlist Download Preview & Progress UI

| Field | Value |
|---|---|
| Phase | 4 — Playlist Downloads & Resilience |
| Status | ⬜ Not started |
| Estimate | 4–5 hours |
| Dependencies | T-402, T-306, T-207 |
| Priority | Important |
| Owner | — |

## Goal
Provide UI to start and monitor playlist downloads: preview what will be downloaded/skipped, choose quality, and view an expandable group summary with bulk actions.

## Scope
- **In scope:**
  - From the playlist panel: “Download all” and “Download selected” open the quality dialog (reusing T-307) with a `playlist_plan` preview (will download / will skip count and short reasons).
  - Playlist group card on Downloads: title, aggregate progress bar, counters (running/queued/failed/skipped), expandable entry list.
  - Group actions: pause/resume/cancel (with confirmation)/retry failed, plus retry for individual failed entries.
  - Empty/loading/error states and performance-friendly defaults for long lists (collapsed by default).
- **Out of scope:**
  - Queue/planning logic in the core (T-401/T-402).
  - Local library (Phase 5).
  - Final localization (T-602) and deep performance work (T-607).

## Implementation Steps
1. Add UI state for preview/start wired to `playlist_plan`.
2. Extend the quality dialog for playlists and show the preview summary.
3. Build the expandable group card wired to summary events and bulk commands.
4. Add cancel confirmation and success/error messages.
5. Manually test full playlist, partial selection, skipped items, and partial failure.

## Deliverables
- Playlist group components in `src/features/downloads/`.
- Quality dialog extension for playlists.
- Unit tests for summary/selection logic.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Before starting, the user sees how many items will download/skip and why.
- [ ] Summary and bulk actions reflect actual job state.
- [ ] Long playlists stay responsive and are not rendered all at once.

## Testing & Verification
- Unit tests for summary calculation and status formatting.
- Manual test: start full/partial playlist, observe partial failure and retry.

## Expected Files
- `src/features/downloads/playlist_group.rs`
- `src/features/watch/playlist_start_dialog.rs`
- `src/features/watch/download_dialog.rs`
- `src/ipc/downloads.rs`

## Notes & Risks
- Reuse the quality dialog instead of duplicating UI.
- Clarify that quality means “up to this height” and existing items will be skipped.
- Cancel stale preview requests when the selection changes quickly.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
