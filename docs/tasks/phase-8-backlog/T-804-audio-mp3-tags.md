# T-804 — MP3 Conversion & Metadata Tags

| Field | Value |
|---|---|
| Phase | 8 — Optional Backlog (Post-MVP) |
| Status | ⏸️ Postponed (optional) |
| Estimate | 4–6 hours |
| Dependencies | T-706 |
| Priority | Optional |
| Owner | — |

## Goal
Add an MP3 audio download option with title/artist/album/cover tags via FFmpeg, extending the existing M4A audio option.

## Scope
- **In scope:**
  - Add `QualityPreset::AudioMp3` wired to the yt-dlp/FFmpeg format/extraction pipeline.
  - Embed metadata tags and cover art when available.
  - Update quality files, UI, and tests.
- **Out of scope:**
  - A manual tag editor.
  - General video conversion (container/compression/trimming).

## Implementation Steps
1. Add the option to types, output planner, and adapter.
2. Test conversion and tags on a short audio file.
3. Update the quality dialog and docs.

## Deliverables
- MP3 support with tags.
- Tests and UI/docs updates.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] The MP3 output plays and contains basic tags.
- [ ] The option only appears when FFmpeg is available.

## Testing & Verification
- Integration test with the fake engine/real FFmpeg.
- Inspect tags via ffprobe.

## Expected Files
- `src-tauri/src/domain/quality.rs`
- `src-tauri/src/adapters/download_engine.rs`
- `src/components/download_dialog.rs`

## Notes & Risks
- Requires FFmpeg with the MP3 encoder (LAME); document it.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
