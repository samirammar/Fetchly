# T-805 — Subtitle Download & Sidecar Files

| Field | Value |
|---|---|
| Phase | 8 — Optional Backlog (Post-MVP) |
| Status | ⏸️ Postponed (optional) |
| Estimate | 3–5 hours |
| Dependencies | T-706 |
| Priority | Optional |
| Owner | — |

## Goal
Add an option to download available subtitles (manual/auto-generated) alongside the video and optionally enable it via preferred languages in settings.

## Scope
- **In scope:**
  - Read available subtitle languages from `VideoInfo` and show download options in the quality dialog.
  - Download `.vtt`/`.srt` files via yt-dlp and rename them safely next to the video.
  - Settings option to auto-download subtitles and pick preferred languages.
- **Out of scope:**
  - Muxing subtitles into the container or translating them.
  - Rendering subtitles inside the embedded YouTube player (YouTube handles that).
  - Subtitle display in the local player (requires extra pipeline).

## Implementation Steps
1. Add language data to `VideoInfo` and the appropriate engine arguments.
2. Save subtitle files next to the video without overwriting user files.
3. Add settings/UI options and test with a video that has subtitles.

## Deliverables
- Subtitle download support and settings.
- Tests and documentation.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Subtitles are saved with clear names next to the video.
- [ ] Missing subtitles never fail the video download.

## Testing & Verification
- Test with a video that has subtitles and one without.
- Safe filename test.

## Expected Files
- `crates/shared/src/media.rs`
- `src-tauri/src/adapters/download_engine.rs`
- `src/components/download_dialog.rs`

## Notes & Risks
- Keep subtitles as sidecar files to avoid muxing complexity.
- Some videos have no subtitles; treat this as an optional, non-blocking feature.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
