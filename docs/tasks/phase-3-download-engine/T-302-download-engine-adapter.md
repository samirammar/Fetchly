# T-302 — Download Engine Adapter: Arguments & Progress Parsing

| Field | Value |
|---|---|
| Phase | 3 — Download Engine & Queue |
| Status | ⬜ Not started |
| Estimate | 5–7 hours |
| Dependencies | T-301, T-107 |
| Priority | Critical |
| Owner | — |

## Goal
Implement the yt-dlp download adapter: build download arguments per quality/audio-only, direct output to a safe folder, parse numeric progress and events, return the final path, and classify errors initially.

## Scope
- **In scope:**
  - Pure, testable argument builder: `--ignore-config`, `--newline`, numeric `--progress-template`, `--no-playlist` for single videos, `--continue`, `--ffmpeg-location` when needed, `--print after_move:filepath`, and `--` before the URL.
  - Format selectors per quality: best / 1080p / 720p / 480p / 360p (height cap with fallback to lower) and audio-only M4A, with `--merge-output-format mp4`.
  - Fixed output templates that respect the safe destination path from the output planner (`-o` or `-P`).
  - Parse numeric progress lines (downloaded/total/estimated bytes, speed, ETA), tolerating missing values or `NA`, and detect muxing/post-processing where possible.
  - Extract the final path from `--print` and verify it lies inside the download root; initial stderr error classification.
  - Unit tests for arguments/parsing and integration tests with the fake engine.
- **Out of scope:**
  - Queue management and concurrency (T-303).
  - File naming and conflict handling (T-304).
  - Detailed user-facing error mapping (T-405).

## Implementation Steps
1. Define `DownloadRequest` and the adapter result/event types.
2. Implement argument building for every quality and ensure no dangerous or user-controlled options exist.
3. Implement progress/stage parsing and test it with real fixtures and malformed lines.
4. Run the engine through T-301, forward events, and validate the final output path.
5. Add initial error classification and integration tests (success/failure/cancel/missing quality).

## Deliverables
- `src-tauri/src/adapters/download_engine.rs` with argument builder and progress parser.
- Unit and integration tests.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Parsing does not depend on system language or fragile human-readable text.
- [ ] No shell is involved and no exec/extra options are user-controllable.
- [ ] The final path is verified to be inside the job's download directory.

## Testing & Verification
- Unit tests for argument building per quality and progress parsing edge cases.
- Integration tests with the fake engine: success, failure, cancellation, slow progress.

## Expected Files
- `src-tauri/src/adapters/download_engine.rs`
- `src-tauri/src/domain/quality.rs` (shared with T-304)
- `test-assets/fixtures/progress-lines.txt`

## Notes & Risks
- The selected quality means “up to this height”; falling back to a lower available height is acceptable and must be explained in the UI.
- v1 requires FFmpeg for video+audio muxing; if missing, reject muxed video qualities with a clear error.
- If progress values are unavailable, report indeterminate progress instead of wrong numbers.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
