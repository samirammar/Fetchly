# T-307 — Quality Picker Dialog & Start Download

| Field | Value |
|---|---|
| Phase | 3 — Download Engine & Queue |
| Status | ⬜ Not started |
| Estimate | 3–4 hours |
| Dependencies | T-305, T-206, T-304 |
| Priority | Important |
| Owner | — |

## Goal
Build the quality dialog shown before downloading from the watch page: list only actually available qualities plus audio-only, explain the destination and possible conflicts, and start or cancel the download.

## Scope
- **In scope:**
  - Accessible modal dialog (focus trap, Esc close, focus restoration).
  - Quality list from `VideoInfo` with unavailable options disabled and briefly explained; default from settings if available, otherwise the best available.
  - “Audio only (M4A)” option and notes explaining that muxed video requires FFmpeg and quality means “up to this height”.
  - Preview of the destination folder/expected filename and a warning if the video is already downloading or exists.
  - A “Download” button calling `download_start_single`, handling errors inline (e.g., missing engine) with a link to Settings, then confirming job start.
- **Out of scope:**
  - Quality selection for a full playlist (T-403).
  - The Settings page (T-601).
  - Starting downloads without explicit user action.

## Implementation Steps
1. Factor quality option/disable logic into a pure, testable function.
2. Build the accessible dialog component (reused later for playlists).
3. Wire confirmation to the command and surface success/errors inside the dialog.
4. Connect the watch page download button to open the dialog.

## Deliverables
- Reusable `src/components/download_dialog.rs` or `src/features/watch/download_dialog.rs`.
- Unit tests for option logic.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] No unavailable quality is shown without a clear disabled explanation.
- [ ] The user sees the destination and can cancel without creating a job.
- [ ] Start failures are rendered as understandable errors inside the dialog.

## Testing & Verification
- Unit tests for default selection and disabling logic.
- Manual tests: full quality video, limited video, missing FFmpeg, already-downloaded video.

## Expected Files
- `src/features/watch/download_dialog.rs`
- `src/features/watch/page.rs`

## Notes & Risks
- Reuse this dialog in Phase 4 instead of duplicating UI.
- Do not show full system paths in the UI; a folder name/description is enough.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
