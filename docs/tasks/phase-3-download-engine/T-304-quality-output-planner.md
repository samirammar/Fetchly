# T-304 — Quality Presets & Safe Output Path Planning

| Field | Value |
|---|---|
| Phase | 3 — Download Engine & Queue |
| Status | ⬜ Not started |
| Estimate | 3–4 hours |
| Dependencies | T-102, T-104 |
| Priority | Important |
| Owner | — |

## Goal
Define quality options and safe output path planning: clean file/folder names, never overwrite user files, detect duplicates, and guarantee every path stays inside the download directory.

## Scope
- **In scope:**
  - Unified `QualityPreset` enum: `best`, `1080p`, `720p`, `480p`, `360p`, `audio_m4a` with display labels.
  - Filename/folder sanitization: strip control characters and Windows-forbidden characters, reserved device names, trailing dots/spaces, with safe length limits and a short hash suffix on truncation.
  - Preserve Arabic/Unicode letters and generate alternate names on conflict.
  - Path guard: reject `..` and verify the final path (after mux/verification) stays inside the download root.
  - Duplicate rules: block a video already active/completed (while allowing re-download if the file is missing); playlist entries named `001 - <Title> [<id>]`.
  - Thorough unit tests (Arabic titles, symbols, malicious paths, Windows reserved names).
- **Out of scope:**
  - Building yt-dlp arguments (T-302).
  - Full playlist planning (T-401).
  - Knowing the final file extension before download (provided by the engine on completion).

## Implementation Steps
1. Implement the quality enum and availability helpers based on `VideoInfo`.
2. Implement the safe name generator with edge-case tests.
3. Implement the path guard and conflict/duplicate checks.
4. Document the rules in short comments and test with the fake engine/temp folders.

## Deliverables
- `src-tauri/src/domain/quality.rs`.
- `src-tauri/src/services/output_planner.rs`.
- Unit tests.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] No generated path can escape the download directory, even with hostile titles.
- [ ] Names are valid on Windows and Linux while preserving readable titles.
- [ ] Conflict and duplicate rules are clear and testable.

## Testing & Verification
- Unit tests for reserved/long/Arabic/symbol-heavy names.
- Path traversal tests (`../`, absolute paths, leading dashes).
- Duplicate detection tests.

## Expected Files
- `src-tauri/src/domain/quality.rs`
- `src-tauri/src/services/output_planner.rs`

## Notes & Risks
- Allow Arabic and emoji where the filesystem supports them, enforcing byte length limits rather than only character counts.
- The final extension may change after muxing; final conflict checks use the path returned by the engine.
- Never let the UI pass absolute paths or raw naming templates.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
