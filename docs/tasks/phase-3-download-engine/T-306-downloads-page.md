# T-306 — Downloads Page & Job Actions

| Field | Value |
|---|---|
| Phase | 3 — Download Engine & Queue |
| Status | ⬜ Not started |
| Estimate | 5–6 hours |
| Dependencies | T-305, T-106 |
| Priority | Important |
| Owner | — |

## Goal
Build the Downloads page: show active, completed, and failed jobs with progress, speed, and ETA, plus pause/resume/cancel/retry actions.

## Scope
- **In scope:**
  - Load an initial snapshot via `downloads_list` and subscribe to `download://progress` and `download://state`.
  - A pure state reducer that updates jobs incrementally by `jobId`.
  - Filters/tabs: active, all, completed, failed.
  - Job card: title, quality, progress bar (indeterminate when unknown), speed, ETA, status, and concise error message.
  - Status-dependent action buttons with cancel confirmation, and an empty state.
  - Testable formatting helpers (size/speed/duration).
- **Out of scope:**
  - Playlist group rendering (T-403).
  - The Library page (T-503) and final i18n (T-602).
  - Refetching the full list on every progress event.

## Implementation Steps
1. Create the jobs store and test it with sequences of events.
2. Build the page, cards, and filters and wire actions to commands.
3. Add formatting helpers and loading/empty states.
4. Link completed jobs to the Library once T-503 exists (temporary state before then).
5. Manually test with the fake/real engine and failure/cancel scenarios.

## Deliverables
- `src/features/downloads/` (page, store, formatting).
- Unit tests for the store and formatters.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Incremental updates work without full list refetches.
- [ ] Actions appear only when valid for the job state.
- [ ] Empty/loading/error states are clear.

## Testing & Verification
- Unit tests for the reducer (update/state change/order) and formatters.
- Manual tests for active/completed/failed/canceled jobs.

## Expected Files
- `src/features/downloads/mod.rs`
- `src/features/downloads/page.rs`
- `src/features/downloads/store.rs`
- `src/features/downloads/format.rs`

## Notes & Risks
- Show “Muxing/Processing” when stage events are available.
- Hide speed/ETA when unknown.
- Keep a clear order: active, queued, then most recently finished.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
