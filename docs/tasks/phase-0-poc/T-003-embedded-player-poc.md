# T-003 — In-App YouTube Playback Proof of Concept

| Field | Value |
|---|---|
| Phase | 0 — Technical Proof of Concept (PoC) |
| Status | ⬜ Not started |
| Estimate | 4–5 hours |
| Dependencies | T-001 |
| Priority | Critical |
| Owner | — |

## Goal
Prove that a YouTube video can play inside the Tauri window using the official embedded IFrame player, controlled from Leptos (play/pause/seek/mute/time), and document the constraints on WebView2/WebKitGTK.

## Scope
- **In scope:**
  - A PoC page embedding the official YouTube IFrame player for a public video.
  - Configure CSP in `tauri.conf.json` to allow `frame-src` for YouTube without opening extra permissions.
  - Try a postMessage bridge for commands and state/time events, and compare it with loading the official `iframe_api` script.
  - Test the page origin in dev and production builds and pass it correctly to the player.
  - Test an embed-disabled video and record the player error codes.
- **Out of scope:**
  - The full watch page (T-206) and production player bridge (T-205).
  - Playing streams extracted via yt-dlp — online playback uses the official player only.
  - Ad blocking or bypassing any content restriction.

## Implementation Steps
1. Add a YouTube iframe using `https://www.youtube.com/embed/<id>?enablejsapi=1&playsinline=1` on a test page.
2. Configure CSP to allow `frame-src https://www.youtube.com` while keeping WASM working.
3. Try the postMessage bridge (listening handshake, infoDelivery events, playback commands) for play/pause/seek/mute.
4. If postMessage proves unreliable, try loading the official `iframe_api` script and document the differences and CSP impact.
5. Test an embed-disabled video and document the error code and proposed UX.
6. Record the findings and technical decision in `docs/poc_report.md` (player section).

## Deliverables
- A PoC page and initial event bridge in `src/`.
- CSP and configuration changes in `src-tauri/tauri.conf.json`.
- Player section in `docs/poc_report.md` naming the chosen bridge.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] The video plays inside the app in `cargo tauri dev`.
- [ ] Play, pause, and seek work from the UI.
- [ ] Embed-disabled behavior is documented with a handling plan.

## Testing & Verification
- Manual test of play/pause/seek/mute on a public video.
- Confirm WASM and UI still work after tightening CSP.
- Test an embed-disabled video if available.

## Expected Files
- `src/app.rs` or `src/features/player/` (PoC page)
- `src-tauri/tauri.conf.json`
- `docs/poc_report.md`

## Notes & Risks
- Online playback uses the official embedded player only; no extracted stream URLs.
- Ads served by YouTube are not blocked.
- Some Linux distributions need GStreamer packages for media playback inside WebKitGTK; record them if encountered.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
