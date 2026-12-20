# T-702 — Flow E2E Tests & QA Matrix

| Field | Value |
|---|---|
| Phase | 7 — Testing, Packaging & 1.0 Release |
| Status | ⬜ Not started |
| Estimate | 4–6 hours |
| Dependencies | T-308, T-403, T-504, T-607 |
| Priority | Critical |
| Owner | — |

## Goal
Verify critical flows end-to-end via E2E tests where the environment allows and a structured manual checklist in `docs/qa-matrix.md` covering playback, single/playlist downloads, library, and settings.

## Scope
- **In scope:**
  - Critical scenarios: play a video, search, single download, full/partial playlist download, partial failure + retry, cancel/resume, library + local playback, delete, settings changes, embed-disabled video, missing engine.
  - Attempt automated smoke E2E using tauri-driver/WebDriver on Linux with the fake engine if practical; otherwise document why and rely on service integration tests + manual checks.
  - Create `docs/qa-matrix.md` with each scenario's status on Windows/Linux and notes/defects.
  - Log critical defects and fix them or mark them as release blockers.
- **Out of scope:**
  - Large-scale stress testing or extended network simulations.
  - Automating every scenario in CI if flaky/heavy.
  - macOS testing (Backlog T-802).

## Implementation Steps
1. Write `docs/qa-matrix.md` with scenario/platform/result columns.
2. Implement feasible automated E2E/integration tests with the fake engine and fixtures.
3. Perform the manual check with real yt-dlp on short public video and playlist.
4. Fix discovered defects or log them clearly and update the matrix.

## Deliverables
- Completed `docs/qa-matrix.md`.
- Additional E2E/integration tests if feasible.
- Documented known/blocking issues.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Every critical scenario is tested with its result recorded.
- [ ] No unresolved blocking defects remain when closing the task.
- [ ] Automated tests do not depend on the internet.

## Testing & Verification
- Run the E2E/integration suite.
- Execute the manual checklist and record results.

## Expected Files
- `docs/qa-matrix.md`
- `src-tauri/tests/` (additional tests)
- `e2e/` or `tests/e2e/` (if WebDriver is used)

## Notes & Risks
- tauri-driver needs WebKitWebDriver on Linux and the WebView2 driver on Windows; if setup is too heavy, service integration tests + documented manual checks are acceptable.
- Use very short public videos/playlists for real checks and delete outputs afterward.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
