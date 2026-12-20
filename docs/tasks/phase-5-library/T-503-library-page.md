# T-503 — Library Page

| Field | Value |
|---|---|
| Phase | 5 — Library & Local Playback |
| Status | ⬜ Not started |
| Estimate | 4–6 hours |
| Dependencies | T-501, T-505, T-106 |
| Priority | Important |
| Owner | — |

## Goal
Build the Library page: show downloaded videos with search and playlist filtering, in-app local playback, reveal-in-folder, and delete with confirmation.

## Scope
- **In scope:**
  - Grid/list of library items: title, channel, duration, quality/format, size, download date, and a “Missing” badge when needed.
  - Quick search by title/channel and filter by playlist.
  - Play button opens the local player (T-504); “Open folder” (T-505); delete with a confirmation explaining the file is removed from disk and the library.
  - Empty/loading/error states and refresh when a new download completes.
  - Unit tests for filtering/search logic and manual scenario tests.
- **Out of scope:**
  - Local playback itself (T-504).
  - Re-downloading from the library (can navigate to Watch instead).
  - Multiple folders or external indexing.

## Implementation Steps
1. Create page state (list, query, filter, pending delete/play) with pure filtering logic.
2. Build the grid/list UI with all states.
3. Wire Play/Open folder/Delete to library and file commands.
4. Add delete confirmation and success/error feedback.
5. Manually test single items, full playlists, and a missing item.

## Deliverables
- `src/features/library/` (page, components, logic).
- Unit tests for search/filtering.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] The library shows only completed downloads with correct states.
- [ ] Search and filtering work without reloading the page.
- [ ] Deletion never happens without explicit confirmation.

## Testing & Verification
- Unit tests for search/filtering.
- Manual test: play, open folder, delete, missing item, empty library.

## Expected Files
- `src/features/library/mod.rs`
- `src/features/library/page.rs`
- `src/features/library/filter.rs`
- `src/ipc/library.rs`

## Notes & Risks
- Keep record removal and file deletion separate in the service with clear confirmation.
- For large libraries, optimize later in T-607.
- Do not show full file paths by default; folder name/title is enough.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
