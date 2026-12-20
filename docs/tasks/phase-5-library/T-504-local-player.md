# T-504 — Local Playback Player for Downloaded Files

| Field | Value |
|---|---|
| Phase | 5 — Library & Local Playback |
| Status | ⬜ Not started |
| Estimate | 3–4 hours |
| Dependencies | T-502, T-503 |
| Priority | Important |
| Owner | — |

## Goal
Play library files inside the app with a `<video>` element over the local media protocol and provide basic keyboard-accessible controls.

## Scope
- **In scope:**
  - Local player component using the `fetchly-media://` URL built from the library record ID.
  - Controls: play/pause, timeline/seek, volume/mute, fullscreen if WebView supports it, and title/channel/playlist info.
  - Handle `loadedmetadata`, `timeupdate`, `ended`, and `error` with loading/error states and a clear missing-file message.
  - Basic keyboard shortcuts (space play/pause, arrows seek) and ARIA roles.
  - Manual tests with MP4/M4A and WebM if available, plus seeking in a longer video.
- **Out of scope:**
  - The embedded YouTube player (T-205) — completely separate.
  - Automatic local playlist queueing (optional/backlog).
  - Converting formats unsupported by WebView.

## Implementation Steps
1. Build a `LocalPlayer` component that accepts a `library_item_id` and loads metadata from the library service.
2. Wire controls to the video element properties/events.
3. Add loading/error/missing states and a path back to the library.
4. Test seeking, audio, and performance and record results.

## Deliverables
- `src/features/library/player.rs`.
- Local player styles in CSS.
- Manual format support checklist.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Downloaded files play and seek successfully.
- [ ] Missing files show a clear message with a back-to-library action.
- [ ] Controls are usable via keyboard.

## Testing & Verification
- Manual test for MP4/M4A, seeking, mute, and fullscreen if available.
- Missing-file/invalid-ID state test.

## Expected Files
- `src/features/library/player.rs`
- `styles.css`
- `src/app/router.rs`

## Notes & Risks
- Format support depends on the platform WebView: MP4 (H.264/AAC) is safest; document limits instead of claiming universal support.
- Do not load the whole file into memory; rely on T-502 Range streaming.
- The local player requires no internet.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
