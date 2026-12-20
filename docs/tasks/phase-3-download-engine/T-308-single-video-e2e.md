# T-308 — Single-Video Flow End-to-End Closure

| Field | Value |
|---|---|
| Phase | 3 — Download Engine & Queue |
| Status | ⬜ Not started |
| Estimate | 3–4 hours |
| Dependencies | T-305, T-306, T-307 |
| Priority | Important |
| Owner | — |

## Goal
Wire the pages to commands/events and close the full single-video flow (URL/search → watch → quality → queue → progress → final file) with integration tests and gap fixes.

## Scope
- **In scope:**
  - Automated integration tests through the service/command layer with the fake engine: start job, progress, completion with file on disk, failure, cancel and cleanup.
  - Manual end-to-end check with real yt-dlp on a short public video, documenting steps and results.
  - Verify duplicate prevention, partial-file cleanup, and navigation behavior.
  - Fix any wiring bugs found (DTOs, events, state).
  - Record G3 acceptance evidence in the execution log.
- **Out of scope:**
  - Playlist downloads (Phase 4).
  - Library ingestion/display (Phase 5) — file existence and completed job suffice here.
  - Full WebDriver E2E (T-702).

## Implementation Steps
1. Write an integration test starting a job and observing events until completion with the fake engine.
2. Run the manual real-engine flow and record the results.
3. Test failure, cancellation, and retry and confirm no partial files remain.
4. Fix gaps, run the full workspace tests, and update `docs/PROGRESS.md`.

## Deliverables
- Full-flow integration tests.
- Manual verification results and G3 evidence in `docs/PROGRESS.md`.
- Wiring fixes.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] The full flow works from URL to final file on disk.
- [ ] Automated integration tests pass offline.
- [ ] No orphan processes or partial files remain after cancel/failure.

## Testing & Verification
- Automated integration tests with the fake engine.
- Documented manual check with real yt-dlp on a public video.

## Expected Files
- `src-tauri/tests/single_download_flow.rs`
- `docs/PROGRESS.md`
- Fix files discovered during the task

## Notes & Risks
- Any DTO change must be updated in `crates/shared`, the UI, and the core together.
- Document any WebView/engine compatibility issues in the decision log.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
