# T-205 — Embedded YouTube Player Bridge Component

| Field | Value |
|---|---|
| Phase | 2 — YouTube Data & Playback |
| Status | ⬜ Not started |
| Estimate | 4–6 hours |
| Dependencies | T-106 + T-003 findings |
| Priority | Critical |
| Owner | — |

## Goal
Build a Leptos component that manages the official embedded YouTube player (iframe) with playback controls (play/pause/seek/volume/mute) and state/time/error events, following the technical decision from T-003.

## Scope
- **In scope:**
  - Create the iframe with the official URL `https://www.youtube.com/embed/<id>?enablejsapi=1&playsinline=1&rel=0&origin=...`.
  - Implement the bridge chosen in T-003 (postMessage or iframe_api) with origin and source validation.
  - Commands: `play`, `pause`, `seekTo`, `mute`, `unMute`, `setVolume`, and video switching when `video_id` changes.
  - Signals/events: ready, playing, paused, ended, buffering, current time, duration, and embed errors (unavailable/embed-disabled/player error).
  - Clean up listeners and the iframe on unmount or video change.
- **Out of scope:**
  - Watch page layout and video info (T-206).
  - The playlist panel (T-207).
  - Local file playback (T-504).

## Implementation Steps
1. Factor message encoding/decoding into a pure, testable module.
2. Create the `YouTubePlayer` component with a `video_id` prop and state signals.
3. Validate `event.origin` and `event.source` before accepting any message.
4. Expose control commands and clean up resources on unmount.
5. Unit test bridge logic and manually test play/seek/switch/embed-disabled inside Tauri.

## Deliverables
- `src/features/player/` with the component and bridge logic.
- Unit tests for bridge message handling.
- Component API documentation (props/signals) for T-206.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] If T-003 selected postMessage, no external script is loaded in the app context.
- [ ] Messages are verified by origin and source.
- [ ] Switching videos and unmounting leave no orphan listeners or iframes.
- [ ] Embed errors surface as understandable states rather than a silent black screen.

## Testing & Verification
- Unit tests for message parsing and command generation.
- Manual test: play/pause/seek/mute/video switch/embed-disabled video.

## Expected Files
- `src/features/player/mod.rs`
- `src/features/player/bridge.rs`
- `src/features/player/component.rs`

## Notes & Risks
- The page origin differs between dev and production (`http://localhost:1420`, `tauri://localhost`, `http://tauri.localhost`); pass the correct `origin`.
- CSP should allow `frame-src` for YouTube only, avoiding a remote `script-src` if possible.
- On embed error, show “Open on YouTube” and “Download” actions.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
