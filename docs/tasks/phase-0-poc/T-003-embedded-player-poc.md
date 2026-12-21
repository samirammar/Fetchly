# T-003 — In-App YouTube Playback Proof of Concept

| Field | Value |
|---|---|
| Phase | 0 — Technical Proof of Concept (PoC) |
| Status | ✅ Completed |
| Estimate | 4–5 hours |
| Dependencies | T-001 |
| Priority | Critical |
| Owner | OpenCode agent |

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
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] The video plays inside the app in `cargo tauri dev`.
- [x] Play, pause, and seek work from the UI.
- [x] Embed-disabled behavior is documented with a handling plan.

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
- **Started:** 2026-12-21 (owner: OpenCode agent)
- **Completed:** 2026-12-21 (owner: OpenCode agent)
- **What changed:**
  - Added the PoC player feature in `src/features/player/`: `protocol.rs` (pure postMessage protocol helpers + 15 unit tests), `bridge.rs` (WASM iframe lifecycle, origin/source-validated message handling, listening handshake, command dispatch), `view.rs` (Leptos PoC page with controls, status/time, diagnostics, event log, error banners/plan), `mod.rs`, and `native_stub.rs` (host-test stub).
  - Replaced the starter `src/app.rs` page with the player PoC; kept the starter `greet` command in a collapsed WASM + IPC check on the page; updated `src/main.rs`, `index.html`, and `styles.css` (local design tokens, light/dark themes, logical properties, focus-visible, reduced-motion, responsive layout).
  - Tightened `src-tauri/tauri.conf.json` CSP (`csp` and `devCsp`) to allow only `frame-src https://www.youtube.com`, keep WASM (`'wasm-unsafe-eval'`), and keep Tauri IPC; capabilities remain `core:default` + `opener:default`.
  - Added `src-tauri/tests/csp_config.rs` with 3 offline configuration tests (production CSP, dev CSP, least-privilege capabilities).
  - Added `serde_json` and the required `web-sys` features to the root `Cargo.toml`.
  - Completed `docs/poc_report.md` section 2 and updated `docs/PROGRESS.md` decision/open-decision/log entries and `docs/implementation_plan.md` D-002 row.
- **Decisions/Deviations:**
  - Chosen bridge: **postMessage-only widget bridge** (no `iframe_api` script load) because it proved reliable and keeps CSP free of an external script origin. Official `www-widgetapi.js` was read only as protocol reference (`widgetid`, `addEventListener`, `readyToListen`, `initialDelivery`); comparison and iframe_api fallback trade-off are documented in the report.
  - `enablejsapi=1&playsinline=1&widgetid=fetchly-player` is used; `origin` is passed only for HTTP(S) origins and percent-encoded.
  - No public embed-disabled video was found after yt-dlp metadata searches (~300 candidates, `playable_in_embed == false`); the unavailable ID `aaaaaaaaaaa` exercised the live embed error path and produced `onError` **150** in dev. Codes 2/5/100/101 are mapped and unit-tested; code 153 was observed live in the Linux production debug build.
  - Production Linux `tauri://localhost` has no acceptable HTTP(S) origin for YouTube and returns error 153. Not bypassed; recorded as D-012 and Open Decision #6 for T-205/T-101 (loopback HTTP / localhost plugin strategy; Windows production to verify). `devCsp` is not applied by Trunk's external dev server; production CSP was verified with the built binary.
- **Files:** `Cargo.toml`, `index.html`, `styles.css`, `src/main.rs`, `src/app.rs`, `src/features/mod.rs`, `src/features/player/{mod,protocol,bridge,view,native_stub}.rs`, `src-tauri/tauri.conf.json`, `src-tauri/tests/csp_config.rs`, `docs/poc_report.md`, `docs/PROGRESS.md`, `docs/implementation_plan.md`, `docs/tasks/phase-0-poc/T-003-embedded-player-poc.md`.
- **Verification:**
  - `cargo fmt --check` — passed.
  - `cargo clippy -p fetchly --all-targets -- -D warnings` — passed.
  - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` — passed.
  - `cargo clippy -p fetchly-ui --all-targets -- -D warnings` — passed.
  - `cargo test -p fetchly` — 10 yt-dlp unit tests + 3 CSP config tests passed.
  - `cargo test -p fetchly-ui` — 15 protocol tests passed.
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown` — passed.
  - `trunk build` — passed.
  - `cargo tauri build --debug --no-bundle` — passed; production binary smoke-tested (WASM/UI/CSP loaded, iframe handshake completed, YouTube returned error 153 for `tauri://localhost`).
  - `cargo tauri dev` manual run (Fedora 44, WebKitGTK 4.1, AT-SPI): `jNQXAC9IVRw` and `dQw4w9WgXcQ` played; Play/Pause/Stop/Seek/Mute/Unmute verified; unavailable `aaaaaaaaaaa` produced error 150 with banner/disabled controls; loading a public preset recovered. Dev processes cleaned up; `toolkit-accessibility` restored to `false`.
- **Technical debt / follow-ups:** Linux/Windows production origin verification and loopback-HTTP strategy (T-205/T-101, D-012/Open Decision #6); promote PoC modules into the production bridge component (T-205); map keys to localized messages (T-602); Windows WebView2 playback/CSP verification (T-205/T-703); GStreamer plugin requirements per distro (T-704).
