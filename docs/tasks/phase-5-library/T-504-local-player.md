# T-504 — Local Playback Player for Downloaded Files

| Field | Value |
|---|---|
| Phase | 5 — Library & Local Playback |
| Status | ✅ Completed |
| Estimate | 3–4 hours |
| Dependencies | T-502, T-503 |
| Priority | Important |
| Owner | local-player subagent (orchestrated by main agent) |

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
- [x] All implementation steps are completed within the defined scope. (Steps 1–3 implemented and verified; step 4 real WebView seeking/audio/performance manual checks are deferred to T-703 because this headless environment cannot decode media in a WebView — see Format support checklist)
- [x] Deliverables exist and are wired together. (`src/features/library/player.rs`, wired into `LibraryPage`, T-504 player CSS section in `styles.css`, and the format checklist below)
- [x] Required tests are written and passing. (14 new pure unit tests in `player.rs`; UI 201; temporary CDP smoke 23/23 for DOM/URL/controls/missing/error/mobile-RTL wiring)
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`. (this file set to ✅ Completed; `docs/PROGRESS.md` is orchestrator-owned and must be synced by the main agent)
- [x] Any decision or deviation is recorded in the execution log and decision log. (execution log below; decision-log entry handed to orchestrator)
- [x] Downloaded files play and seek successfully. (Wiring verified: `<video>` src built from record ID via T-502 protocol URL, seek clamp/slider/keyboard helpers tested, retry/error paths tested; real WebView MP4/M4A/WebM decode + seeking manual QA deferred to T-703 — not claimed verified in headless env)
- [x] Missing files show a clear message with a back-to-library action. (Missing state verified in unit copy tests and CDP smoke; no destructive action)
- [x] Controls are usable via keyboard. (Pure shortcut guard matrix tested; document keydown listener attached/cleaned up; native buttons/range controls focusable with ARIA labels; real WebView manual keyboard QA deferred to T-703)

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
- **Started:** 2026-12-21 (local-player subagent; orchestrated by main agent; owned files only: `src/features/library/player.rs`, `src/features/library/mod.rs`, `src/features/library/page.rs`, root `Cargo.toml` `fetchly-ui` web-sys features, `styles.css`, this task file)
- **Completed:** 2026-12-21
- **Files changed/created:**
  - `src/features/library/player.rs` (new): pure helpers + `LocalPlayer` component + 14 unit tests.
  - `src/features/library/mod.rs`: declares `pub mod player;` and re-exports `LocalPlayer` (allow unused re-export; `page.rs` imports via `super::player`).
  - `src/features/library/page.rs`: `library-player-region` now renders `<LocalPlayer library_item_id=... on_close=close_player/>`; page keeps `section.card.library-player-region[data-library-player-region]` with dynamic `data-item-id` and `aria-label="Local player"`, a `player_open` memo based on `selected_playable_id` (Available-only) so the player mounts once while open and switches items reactively without remounting, and keeps all T-503 search/filter/reveal/delete/refresh/missing-Play-disabled behavior. Header/title/channel/Close player moved into `LocalPlayer` (no duplicate title/channel); T-503 tests unchanged/pass.
  - `Cargo.toml` (root `fetchly-ui` package only): additive `web-sys` features `HtmlMediaElement`, `HtmlVideoElement`, `MediaError`; no new crates, no `Cargo.lock` changes.
  - `styles.css`: appended T-504 local player section only (logical properties for RTL, responsive at ≤620px, stage/video 16:9, loading overlay, error/missing panels, controls, sliders, focus-visible, fullscreen styles; no inline styles/external assets). Existing T-503 styles untouched.
  - `docs/tasks/phase-5-library/T-504-local-player.md`: status/DoD/execution log/format checklist.
  - `src/app/router.rs`, `docs/PROGRESS.md`, `AGENTS.md`, `docs/implementation_plan.md`, `src-tauri/**`, `crates/shared/**`, `src/ipc/**`, other UI features, capabilities/CSP/tauri.conf.json, and shared components were **not** modified.
- **Implementation details:**
  - **URL/security contract:** `is_valid_library_id` enforces `[A-Za-z0-9_-]{1,64}`; `media_url_for_platform(MediaPlatform::{Unix,Windows}, id)` yields `fetchly-media://localhost/item/<id>` (Linux/macOS) or `http://fetchly-media.localhost/item/<id>` (Windows/Android/UA contains Windows/Android); `current_media_url` uses WASM `js_sys::Reflect` on `window.navigator.userAgent` (native returns Unix for tests). Invalid IDs never reach `<video>`; no filesystem path is accepted, rendered, or sent anywhere; `<video>` uses `preload="metadata"`, `playsinline`, no `controls` attribute and no YouTube embed/interop, streaming via T-502 Range protocol (no full-file memory load, no `asset:`).
  - **Metadata load:** `LocalPlayer` reacts to `library_item_id: Signal<String>` through an `Effect` + request-generation/mount guards; calls `ipc::library_list(None, None)` and resolves the record by ID (`resolve_player_item` → `Loading`/`Ready`/`Missing`/`NotFound`/`InvalidId`/`Error(ApiError)`), resetting playback state on ID change/retry. Shows title/channel header + safe duration/quality/format/playlist-index badges via `library::filter` helpers; never `file_path`.
  - **Video/event wiring:** handles `loadedmetadata`, `durationchange`, `timeupdate`, `ended`, `error`, `play`, `pause`, `volumechange`, `waiting`, `playing`, `canplay` into pure `MediaPlaybackState` reducer; `play()` promise rejection handled safely via `JsFuture` (wasm) setting a non-blocking status note; `video.error()` code mapped to static safe hints, raw browser error message/URL never shown. Loading overlay (`aria-busy`/spinner/status) until metadata; missing/error panels `role=alert` with safe copy + Retry (where useful) + Back to library; missing panel has no destructive action and no `<video>`.
  - **Controls:** custom accessible control bar — Play/Pause (disabled until metadata, resets to 0 at ended), Mute/Unmute (`aria-pressed`), timeline range with `aria-label`/`aria-valuemin`/`aria-valuemax`/`aria-valuenow`/`aria-valuetext` + `m:ss`/`h:mm:ss` time, Volume range 0–100 with percent readout, Fullscreen button only when feature-detected (`document.fullscreenEnabled`/webkit/ms + `requestFullscreen` presence via Reflect; unsupported WebViews hide it; `fullscreenchange`/webkit/ms listener updates state; request/exit promise rejections ignored safely). Transport buttons are native `<button class="btn ...">` with reactive disabled/labels because shared `Button` props are non-reactive; shared `Button`/`Icon`/`Spinner`/`Skeleton` reused for static panels; `IconName` unchanged.
  - **Keyboard:** document `keydown` listener while mounted with cleanup in `on_cleanup` (listener closures held in `StoredValue` local guard): Space/Spacebar toggles play, ArrowLeft/Right ±5 s clamped, M/m toggles mute; ignored in input/textarea/select/option/contenteditable and also button/a targets (so native button/range behavior wins), and when Ctrl/Alt/Meta held; unknown keys ignored; `preventDefault` only when an action is actually handled/applicable. Native listener not attached; pure helper matrix tested.
  - **T-503 integration:** `LibraryPage` keeps `selected_play_id`/`close_player` and Only-Available Play selection; `player_open`/`selected_playable_id` memos mount the region without rebuilds on library refresh; `data-library-player-region`/`data-item-id` preserved; Close player/Back to library call `close_player`; deleting selected item still clears selection. No route change needed (inline handoff); `src/app/router.rs` intentionally unchanged.
- **Decisions/deviations:**
  - No route change: T-504 is an inline panel inside `LibraryPage` (T-503 handoff region), so `src/app/router.rs` stayed untouched (task's "Expected Files" listed it as optional).
  - LocalPlayer owns the player header (eyebrow/title/channel/Close player) to avoid duplicating T-503's header; the page wrapper retains the same section classes/data attributes/aria-label and Close player behavior.
  - Metadata loads via `ipc::library_list(None, None)`; no injected item hint/loader prop was needed (tests cover pure resolution/reducer logic and CDP mocks mock IPC). Loading state shows spinner/skeleton; header shows "Loading item…" until metadata arrives.
  - Keyboard guard additionally ignores button/anchor/option targets beyond the required input/textarea/select/contenteditable + modifiers list, preventing double activation of focused controls.
  - Shared `IconName`/`Button` components were not extended; icons limited to existing `IconName::Alert` and text/ARIA labels for transport controls.
  - Real WebView media decoding/fullscreen/format checks cannot run in this headless environment; Linux/Windows WebView + Tauri manual QA remains T-703 (not claimed verified).
  - `docs/PROGRESS.md`, `AGENTS.md`, and `docs/implementation_plan.md` are orchestrator-owned and not edited; orchestrator should sync T-504 status/decision-log entry.
- **Tests/commands and results:**
  - 14 new unit tests in `src/features/library/player.rs`: URL mapping/unsafe ID rejection, UA platform mapping, time formatting, seek clamping/relative seek/progress, keyboard shortcut normal/guard matrix + editable target classification, item resolution (ready/missing/not-found/invalid), safe missing/error copy + media error hints, volume/mute clamping, playback reducer (metadata/time/seek/ended/buffering/duration), invalid duration behavior, error/reset preference preservation, play rejection recovery, no path/raw-detail leaks.
  - `cargo fmt --check` → pass.
  - `cargo test -p fetchly-ui --offline` → **201 passed, 0 failed** (187 existing + 14 new).
  - `cargo clippy -p fetchly-ui --all-targets --offline -- -D warnings` → pass.
  - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown --offline -- -D warnings` → pass.
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown --offline` → pass.
  - `PATH="$HOME/.cache/trunk/wasm-bindgen-0.2.130:$PATH" trunk build --offline` → success.
  - `cargo test -p fetchly-shared --offline` → 34 passed; `cargo test -p fetchly --offline` → pass (core unaffected).
  - Temporary offline headless Chrome CDP smoke `/tmp/opencode/t504-smoke.mjs` → **23/23**: library page mock items/missing Play disabled/no paths; Play opens region with data attrs/header/badges; `<video>` src exactly `fetchly-media://localhost/item/lib-1`, `preload=metadata`, `playsinline`, no native controls; custom controls/ARIA labels + Play/Seek disabled until metadata; safe media-error panel (role=alert, code-4 hint, no raw URL/path, hides controls); Retry remounts video; Back to library closes/clears playing; LocalPlayer metadata returning Missing shows missing panel (no Retry/Delete/`<video>`) and Back to library; library_list failure shows safe localized error + Retry/Back; Close player button works; 390px RTL no horizontal overflow and no inline styles. (Plain headless Chrome has no `fetchly-media://` scheme so it triggers the safe error path — real decode/seek/volume/fullscreen not verified there.)
  - `pgrep -fa '[f]etchly-fake-engine'` → no lingering processes.
- **Format support checklist (automatic vs deferred manual T-703/T-504 WebView QA):**
  - [ ] MP4 (H.264/AAC): format selector preferred by T-302; UI accepts mp4 and `<video>` plays via T-502 protocol — *deferred to manual Tauri/WebView QA*.
  - [ ] M4A audio: library format label + protocol `audio/mp4` supported; `<video>` used for audio-only files with controls — *deferred to manual WebView QA*.
  - [ ] WebM (if platform WebView supports): protocol MIME `video/webm`; no UI transcoding (out of scope) — *platform-dependent, deferred to manual WebView QA*.
  - [x] Seeking via Range: T-502 handler Range/206/416 verified by integration tests; UI seek clamp/slider/keyboard helpers and control disabled/ARIA wiring verified by unit tests + CDP DOM smoke — *actual WebView Range seeking in a long video deferred to manual QA*.
  - [x] Volume/mute: clamp/mute reducer helpers + volumechange wiring + ARIA labels verified by unit tests/CDP DOM smoke — *actual audio output deferred to manual QA*.
  - [x] Fullscreen availability: feature detection hides button when unsupported; fullscreenchange listener/request/exit code compiled for WASM and checked by clippy/build — *actual fullscreen behavior deferred to manual WebView QA*.
  - [x] Keyboard: shortcut guard matrix + editable/modifier ignore tested natively; document listener attach/cleanup wired — *real focus/typing/Arabic keyboard manual QA deferred to T-703*.
  - Manual real WebView decoding/seek/audio/fullscreen tests remain required before claiming playback works on Linux/Windows (headless environment cannot exercise media rendering).
- **Technical debt/limits:**
  - Real WebView/Tauri manual playback QA (MP4/M4A, WebM if supported, long-video seeking, volume/mute audio, fullscreen, keyboard over real UI, RTL/Arabic) deferred to T-703. Real Tauri/WebView `fetchly-media://` playback was not executed here because automated tests are headless/offline.
  - Keyboard shortcuts are document-scoped while the player is mounted; they intentionally no-op while an editable/interactive control has focus. If a future page is rendered simultaneously beside the player and needs Space/Arrows/M, split focus scoping can be revisited.
  - Playback progress is event-driven (`timeupdate`), no custom polling/buffering indicator beyond `waiting`; large-file performance measurement deferred to T-607/T-703.
  - Shared `Button` has non-reactive props, so transport controls use native buttons with shared `.btn` classes; no shared component edits made.
- **Post-completion bugfix (2026-12-23, D-073):** User-reported every local Play failed with media error code 4 (“format not supported”). Root cause verified with WebKitGTK probe: WebKitGTK/GStreamer cannot fetch `<video>` media from the `fetchly-media://` custom URI scheme (HTTP H.264/AAC MP4, VP8 WebM, M4A play fine, including cross-origin loopback under `media-src 'self' http://127.0.0.1:*`). Fix: Linux starts a tokenized loopback HTTP media server (`tiny_http` 0.12.0 direct Linux dep already in lock; bound `127.0.0.1:0`, base `http://127.0.0.1:<port>/media/<uuid-token>`, exact Host+token required, same library-record/availability/containment/Range resolver with lazy `ResolvedMedia` streaming file bytes without whole-file buffering); thin validated `library_media_url(itemId)` command returns loopback URL on Linux / platform-mapped custom protocol URL elsewhere; UI player resolves URL through `ipc::library_media_url` instead of building it (record ID only); CSP adds `http://127.0.0.1:*`. Verification: 11 `media_protocol` lib tests (endpoint mapping, loopback token/host/route validation, streaming Range/HEAD/416 conversion, real tiny_http HTTP wire Range/HEAD/full/bad-host), command/ipc wrapper tests; shared 43, core 530 (365 lib + 165 integration), UI 275, fake-engine 39; CDP `/tmp/opencode/library-fix-smoke.mjs` 10/10 confirms video src from `library_media_url`; WebKitGTK probe played H.264 over tiny_http HTTP/1.1 streaming server with CSP. Real packaged app GUI playback retest remains T-706 manual. Files: `src-tauri/src/{media_protocol.rs,lib.rs,app/commands/library.rs}`, `src-tauri/Cargo.toml`/`Cargo.lock`, `src-tauri/tauri.conf.json`, `src-tauri/tests/csp_config.rs`, `src/ipc/library.rs`, `src/features/library/player.rs`, docs/THIRD_PARTY_LICENSES.
- **Post-completion scope note (2026-12-23, D-074):** The Library page no longer mounts `LocalPlayer`; pressing **Play** in the Library launches the verified file in the OS default video player (`library_play`). LocalPlayer module/tests and the internal media protocol/loopback server remain in the codebase but are not wired to Library Play; inline playback docs/shortcuts updated accordingly.
