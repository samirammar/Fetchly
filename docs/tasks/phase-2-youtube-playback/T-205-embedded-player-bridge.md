# T-205 — Embedded YouTube Player Bridge Component

| Field | Value |
|---|---|
| Phase | 2 — YouTube Data & Playback |
| Status | ✅ Completed |
| Estimate | 4–6 hours |
| Dependencies | T-106 + T-003 findings |
| Priority | Critical |
| Owner | OpenCode subagent |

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
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] If T-003 selected postMessage, no external script is loaded in the app context.
- [x] Messages are verified by origin and source.
- [x] Switching videos and unmounting leave no orphan listeners or iframes.
- [x] Embed errors surface as understandable states rather than a silent black screen.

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
- **Started:** 2026-12-21 — owner: OpenCode subagent
- **Completed:** 2026-12-21 — owner: OpenCode subagent
- **What changed:**
  - Promoted the T-003 PoC player into the production `src/features/player/` feature and removed the PoC-only `protocol.rs`, `view.rs`, and `native_stub.rs`.
  - `src/features/player/bridge.rs` (pure, native-testable): `OriginPolicy` (passes `origin` only for HTTP(S) page origins: dev `http://localhost:1420`, Windows production `http://tauri.localhost`; Linux `tauri://localhost` omitted with no spoofing), `embed_url` for `https://www.youtube.com/embed/<id>?enablejsapi=1&playsinline=1&rel=0&widgetid=fetchly-player[&origin=...]` from shared-validated 11-char video IDs, widget handshake/command envelopes (`playVideo`, `pauseVideo`, `seekTo`, `mute`, `unMute`, `setVolume`, plus Stop/info/subscribe helpers), clamped seek/volume helpers, event parsing (`onReady`, `onStateChange` -1/0/1/2/3/5, `infoDelivery`/`initialDelivery`/`apiInfoDelivery`, `onError`, `readyToListen`, `alreadyInitialized`, tolerant unknown/malformed), strict origin/source/player-id validation via `decode_incoming_message` (origin must equal `https://www.youtube.com`; source must be the iframe content window; payload must be a string with the expected player id), error mapping to `PlayerErrorKind`/stable keys/English placeholder message+guidance for codes 2/5/100/101/150/153 plus internal invalid-video-ID, handshake-timeout, and bridge-unavailable states, and a pure `PlayerSession` state machine (Idle→Loading→Listening→Connected/TimedOut; ready/playing/paused/ended/buffering/time/duration/muted/volume/title/error; controls gated on connected + no error + active valid video; errors persist through late events until a new valid video loads; invalid IDs unload active video and surface an error; events ignored without an active video).
  - `src/features/player/runtime.rs` (WASM-only) implements the postMessage-only iframe bridge: official embed iframe with local SVG/no external scripts, exact target origin `https://www.youtube.com` for every outgoing message, 250 ms `listening` handshake (max 120 attempts) with `addEventListener` subscription for `onReady`/`onStateChange`/`onError`, inbound validation through `decode_incoming_message` using `event.source === iframe.contentWindow`, single iframe reused across `video_id` changes (reset handshake/subscriptions and ignore stale messages until the new iframe load event), `about:blank` unload for invalid IDs, and `Drop` cleanup (clear interval, remove window `message` and iframe `load` listeners, navigate to `about:blank`, remove iframe from DOM). `runtime_stub.rs` keeps native host tests compiling.
  - `src/features/player/component.rs` exports `PlayerStateStore` and the `YouTubePlayer` Leptos component. **API for T-206:** props `video_id: Signal<String>` (reactive video switching), optional `state: PlayerStateStore`, callbacks `on_ready: UnsyncCallback<()>`, `on_state_change: UnsyncCallback<PlayerState>`, `on_error_change: UnsyncCallback<Option<PlayerError>>`, fallback actions `on_open_youtube: UnsyncCallback<String>` and `on_download: UnsyncCallback<String>` (receive the active validated video ID), optional `class`. `PlayerStateStore` signals: `session()`, `connection()`, `ready()`, `playback_state()`, `current_time()`, `duration()`, `muted()`, `volume()`, `title()`, `error()`, `active_video_id()`. UI: 16:9 official iframe frame, Play/Pause/Mute/Unmute controls, seek slider, volume slider, time/volume readouts, loading/connecting status (`role=status`), and an error panel (`role=alert`, `data-message-key`, user message/guidance, YouTube code) with “Open on YouTube” and “Download” actions (disabled when handlers are absent; hidden for invalid IDs). Listeners/interval/iframe cleaned up on unmount via `on_cleanup`; video switches reuse the single iframe and reset session state.
  - `src/features/player/mod.rs` exports the bridge types, `PlayerStateStore`, and `YouTubePlayer` (not mounted in placeholder pages; T-206 wires it into the Watch page). Added production player styles in `styles.css` using design tokens, logical properties for RTL, no inline styles, and existing reduced-motion support. No new dependencies, capability permissions, or CSP changes (existing strict `frame-src https://www.youtube.com` and no YouTube `script-src` remain; `src-tauri/tests/csp_config.rs` still passes).
  - Tests: 21 native unit tests in `bridge.rs` (up from 15 PoC tests; UI total 52) covering dev/Windows/Linux/missing origin URL construction and no spoofing, invalid ID rejection, listening/command envelopes for required commands, seek/volume clamping, event parsing (`onReady`/states/info/partial/malformed/unknown), strict origin/source/player-id decode rejection, error kind/key/message/guidance mapping, and `PlayerSession` load/reset/invalid/timeout/error/control-gating transitions.
- **Decisions/Deviations:** Recorded as **D-025** in `docs/PROGRESS.md`. Chosen contract: T-003 postMessage-only widget bridge (no `iframe_api` script), pure `bridge.rs` protocol/session plus WASM-only `runtime.rs`; single iframe reused for video switches; `rel=0` added to the official embed URL; error panel actions are callback-driven (T-206 supplies validated-YouTube opener and T-307 download hooks) and disabled when no handler is provided; T-205 surfaces error 153 with guidance but does **not** implement the loopback-HTTP production origin strategy (no origin spoofing/bypass) — Open Decision #6 remains open for a packaging/follow-up change. No scope creep into T-206 watch page, T-207 playlist panel, or T-504 local playback.
- **Files changed:** `src/features/player/bridge.rs` (rewritten), `src/features/player/component.rs` (new), `src/features/player/runtime.rs` (new), `src/features/player/runtime_stub.rs` (new), `src/features/player/mod.rs`, deleted `src/features/player/protocol.rs`, `src/features/player/view.rs`, `src/features/player/native_stub.rs`, `styles.css`, docs (`docs/tasks/phase-2-youtube-playback/T-205-embedded-player-bridge.md`, `docs/PROGRESS.md`, `AGENTS.md`, `docs/implementation_plan.md`).
- **Verification (offline; no internet):**
  - `cargo fmt --check` → pass.
  - `cargo clippy --workspace --all-targets -- -D warnings` → pass (0 warnings).
  - `cargo test -p fetchly-ui` → pass: 52 tests (21 player bridge tests), 0 failed.
  - `cargo test -p fetchly` → pass: 124 lib + 41 integration (3 csp + 7 database + 2 offline_fixtures + 7 playlist_metadata + 3 poc_fixtures + 8 search + 4 settings_service + 7 youtube_metadata), 0 failed.
  - `cargo test -p fetchly-shared` → pass: 31 tests, 0 failed.
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown` and `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` → pass.
  - `trunk build` → pass.
  - Headless Chrome CDP smoke against the real WASM component (temporary harness reverted afterward; no network) with CDP `Fetch` fulfilling `https://www.youtube.com/embed/*` with a mock widget protocol page — **38/38 checks passed**: exact official embed URL + dev origin param + accessible title, single message listener/interval/iframe, listening handshake + `onReady`/state/duration/title signals, controls enabled after handshake, Play/Pause/Seek/Mute/Unmute/Volume command round-trips updating signals, spoofed parent-origin message ignored, same-YouTube-origin wrong-source iframe message ignored, error 150 → `player_error_embedding_disabled` panel with guidance + enabled Open on YouTube/Download callbacks receiving the validated ID, controls disabled, recovery on valid switch, invalid ID → `player_error_invalid_video_id` + `about:blank` + no actions, video switch retains exactly one iframe/listener/interval, unmount removes iframe + message listener + interval, remount creates exactly one.
- **Technical debt / follow-ups:** Real YouTube playback in the Tauri WebView (Linux WebKitGTK and Windows WebView2) was not manually repeated in this headless environment; the component behavior was verified with the offline CDP mock widget smoke above, and real embed playback remains covered by T-003 dev findings and T-206/T-703 manual verification. Production Linux origin error 153 is still tracked as Open Decision #6/D-012 (T-205 intentionally does not spoof origins or add an origin bypass; the loopback-HTTP/localhost strategy remains a follow-up). `PlayerError` user messages/guidance and control labels are English placeholders until T-602. T-206 must pass `on_open_youtube` (validated YouTube opener scope) and `on_download` (T-307 quality dialog) to enable the fallback actions, and must not show non-functional download buttons.
