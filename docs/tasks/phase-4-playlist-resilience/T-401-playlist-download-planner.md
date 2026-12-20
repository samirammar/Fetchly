# T-401 — Playlist Download Planner

| Field | Value |
|---|---|
| Phase | 4 — Playlist Downloads & Resilience |
| Status | ⬜ Not started |
| Estimate | 4–5 hours |
| Dependencies | T-203, T-303, T-304 |
| Priority | Critical |
| Owner | — |

## Goal
Turn a playlist selection (or the whole playlist) into a download plan: safe playlist folder, entry numbering, skipping existing/duplicate items, and excluding unavailable entries with recorded reasons.

## Scope
- **In scope:**
  - Pure planner function: `PlaylistInfo` + selected entries + `QualityPreset` + download root + current library/jobs → planned items + skipped items with reasons.
  - Sanitized playlist folder `<playlist title> [<playlist_id>]`, numbering entries by their original index `001 - <Title> [<id>]`.
  - Skip unavailable, live, duplicate-within-plan, already-in-library (available), or active/completed-job entries.
  - Support partial selections while preserving original index numbering (gaps allowed).
  - Thorough unit tests (Arabic titles, deleted entries, duplicates, already downloaded, long names).
- **Out of scope:**
  - Creating or running job rows (T-402).
  - Preview/start UI (T-403).
  - Fetching per-entry metadata.

## Implementation Steps
1. Define plan types (`PlaylistPlan`, `PlannedItem`, `SkippedItem` with reason).
2. Implement planning as a pure function over read-only data passed in for testability.
3. Add a dry-run command returning the plan to the UI without creating jobs.
4. Write extensive unit tests and document skipping rules.

## Deliverables
- `src-tauri/src/services/playlist_planner.rs`.
- `playlist_plan` preview command.
- Unit tests.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Original ordering is preserved and no path escapes the download root.
- [ ] Every skipped item has a clear reason (unavailable/duplicate/existing).
- [ ] Planning does not modify the database or start any process.

## Testing & Verification
- Unit tests for skipping, partial selection, and naming.
- Test that preview does not touch the database.

## Expected Files
- `src-tauri/src/services/playlist_planner.rs`
- `crates/shared/src/download.rs` (plan types)

## Notes & Risks
- Do not assume flat metadata is complete; the actual download resolves the final title.
- Including the playlist ID in the folder name prevents collisions between same-titled playlists.
- Duplicate within the same playlist: keep the first occurrence and record the rest as duplicates.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
