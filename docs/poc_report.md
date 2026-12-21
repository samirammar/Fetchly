# Fetchly — Proof of Concept (Gate G0) Report

**Status:** In progress — T-002 engine and T-003 embedded player findings complete; T-004 (download/mux/playlist + final report) pending
**Last updated:** 2026-12-21
**Owner:** OpenCode agent  
**Target gate:** G0 — PoC Go/No-Go

This report collects the technical findings from the Phase 0 proof-of-concept tasks. Gate G0 remains closed until T-001..T-004 are complete and an explicit **Go** or **No-Go** decision is recorded in [PROGRESS.md](PROGRESS.md).

---

## 1. yt-dlp Engine Findings (T-002)

### Environment

| Component | Version / Value |
|---|---|
| OS | Fedora Linux 44 Workstation (x86_64, Wayland) |
| yt-dlp | `2026.12.12` (`~/.local/bin/yt-dlp`, user install) |
| FFmpeg | `8.1.3` (`/usr/bin/ffmpeg`) |
| Prototype crate | `src-tauri` (`fetchly` / `fetchly_lib`) |

### Invocation contract

The engine is invoked directly as an external process with an explicit argument array. No shell is used, stdin is null, stdout/stderr are captured privately, and `--ignore-config` plus the `--` separator before the URL are always applied:

```text
yt-dlp --ignore-config --dump-single-json --no-playlist --skip-download --no-warnings -- "https://www.youtube.com/watch?v=..."
```

No cookies, browser sessions, accounts, config files, or bypass options are used.

### Manual runs against public YouTube videos

All three runs succeeded with exit code `0` and empty stderr:

| Video URL | Title | Channel | Duration | Formats | Exit | Stderr |
|---|---|---|---:|---:|---:|---|
| `https://www.youtube.com/watch?v=jNQXAC9IVRw` | Me at the zoo | jawed | 19 s | 24 | 0 | empty |
| `https://www.youtube.com/watch?v=_OBlgSz8sSM` | Charlie bit my finger - again ! | HDCYT | 56 s | 16 | 0 | empty |
| `https://www.youtube.com/watch?v=dQw4w9WgXcQ` | Rick Astley - Never Gonna Give You Up (Official Video) (4K Remaster) | Rick Astley | 213 s | 48 | 0 | empty |

Observed top-level fields present in all three responses included `id`, `title`, `channel`, `uploader`, `duration`, `thumbnail`, `formats`, `view_count`, `upload_date`, and `description`.

Format entries vary between videos and entries. Across the three samples:

- `height` / `fps` were present on 12/24, 12/16, and 41/48 formats respectively.
- `filesize` or `filesize_approx` was present on 16/24, 6/16, and 27/48 formats.
- `acodec` was present on 22/24, 14/16, and 46/48 formats.
- Audio-only entries report `vcodec: "none"`; no format in these samples had `has_drm: true`.
- Some format fields (for example `width`, `height`, `fps`) were present but `null`.

The prototype parser therefore treats every field except `id` as optional and tolerates missing or `null` values.

### Error behavior

The unavailable and malformed-URL cases were tested with the same explicit argument array:

| Case | Command target | Exit | stdout | stderr (raw, diagnostic only) | Classification |
|---|---|---:|---|---|---|
| Unavailable video | `https://www.youtube.com/watch?v=aaaaaaaaaaa` | 1 | `null` | `ERROR: [youtube] aaaaaaaaaaa: This video is unavailable` | `VideoUnavailable` (`video_unavailable`) |
| Malformed URL | `not-a-url` | 1 | `null` | `ERROR: [generic] 'not-a-url' is not a valid URL` | `InvalidUrl` (`invalid_url`) |

The Rust prototype validates YouTube URLs before spawning the engine, so `not-a-url` is rejected locally with `InvalidUrl`. The classifier also maps the raw yt-dlp message above to `InvalidUrl` as a fallback.

Draft error categories (stable keys, no raw stderr exposed):

| Category | Stable key | Notes |
|---|---|---|
| `NotInstalled` | `engine_not_installed` | Binary not found on `PATH` |
| `InvalidUrl` | `invalid_url` | Rejected by the Rust validator or classified from stderr |
| `PrivateVideo` | `video_private` | Stderr contains private-video markers |
| `VideoUnavailable` | `video_unavailable` | Unavailable/removed-for-viewing markers |
| `DeletedVideo` | `video_deleted` | Removed/deleted/terminated-account markers |
| `Network` | `network_error` | DNS, connection, timeout, and HTTP error markers |
| `Blocked` | `youtube_sign_in_required` | Sign-in/bot-check markers; Fetchly never attempts to bypass this |
| `Timeout` | `engine_timeout` | Process group killed after the deadline |
| `Canceled` | `canceled` | Cooperative cancellation flag observed |
| `ProcessFailed { exit_code }` | `engine_process_failed` | Fallback for other non-zero exits |
| `Parse` | `engine_parse_error` | Invalid JSON, non-object output, or missing `id` |
| `Io` | `engine_io_error` | Spawn/monitor/pipe failure (details stay internal) |

The public-video runs in this environment did not trigger the bot-check path; the `Blocked` category is a defensive classification only. Fetchly must never add cookies, session extraction, or other workarounds if YouTube demands sign-in.

### Timeout and cancellation

- Default timeout: 60 seconds (`DEFAULT_TIMEOUT`).
- The runner polls the child wait future and a cooperative `Arc<AtomicBool>` cancellation flag every 50 ms.
- `stdin` is `Stdio::null()`; stdout is capped at 4 MiB and stderr at 64 KiB.
- On Unix the child is spawned in its own process group (`process_group(0)`) and termination sends `SIGKILL` to the whole group, with `start_kill()` as a fallback.
- Both timeout and cancellation kill the process tree and await pipe closure before returning. A test using `timeout 30 sleep 30` confirmed that descendants sharing the output pipes are killed and the call returns in under a second rather than waiting 30 seconds.
- Raw stderr is retained only in memory for classification; it is never exposed to the UI.

### Prototype and reusable assets

- `src-tauri/src/adapters/mod.rs` — adapters module.
- `src-tauri/src/adapters/yt_dlp.rs` — `YtDlpEngine`, `fetch_video_metadata`, `parse_video_metadata`, `validate_youtube_url`, and `classify_stderr`, plus unit tests.
- `src-tauri/examples/yt_dlp_poc.rs` — manual runner:
  ```bash
  cargo run -p fetchly --example yt_dlp_poc -- "https://www.youtube.com/watch?v=jNQXAC9IVRw"
  ```
- `test-assets/fixtures/video-info.json` — sanitized metadata sample for `jNQXAC9IVRw`.
- `test-assets/fixtures/video-info-alt.json` — sanitized metadata sample for `_OBlgSz8sSM`.

Sanitization removed URL/manifest/header/fragment fields, stripped thumbnail query parameters, and kept only core metadata and core format fields. Automated tests use these fixtures and synthetic stderr strings only; no automated test touches the internet.

Verification commands run:

```bash
cargo fmt --check
cargo clippy -p fetchly --all-targets -- -D warnings
cargo test -p fetchly
```

All 10 unit tests passed, including fixture parsing, URL validation, argument construction, error classification, timeout, cancellation, and descendant-process termination.

### Limitations and follow-ups

- This is a PoC adapter; the production adapter and service are T-202.
- URL validation is minimal and will be replaced by the authoritative parser in T-201.
- Playlist and search inspection are handled separately in T-203 and T-204.
- Windows process-tree termination via Job Objects is deferred to T-301; the PoC fallback terminates the direct child.
- Download, FFmpeg muxing, and playlist behavior are covered in T-004.

---

## 2. Embedded YouTube Player Findings (T-003)

### Environment and scope

| Component | Value |
|---|---|
| OS / session | Fedora Linux 44 Workstation, x86_64, Wayland |
| Tauri | `2.13.1` (CLI and crate) |
| WebView | WebKitGTK 4.1 `2.54.3` (Linux; Windows WebView2 not available on this machine) |
| UI | Leptos `0.8.23` (CSR) + Trunk `0.22.2`, WASM target `wasm32-unknown-unknown` |
| PoC page | `src/features/player/` (`protocol.rs`, `bridge.rs`, `view.rs`, `mod.rs`, `native_stub.rs`), mounted from `src/app.rs` |
| Public test videos | `jNQXAC9IVRw` ("Me at the zoo", 19 s), `dQw4w9WgXcQ` (3:34) |
| Error-path test video | `aaaaaaaaaaa` (not available on YouTube; used to exercise the embed error path) |

The PoC embeds only the official YouTube IFrame embed (`https://www.youtube.com/embed/<id>`). No stream URLs are extracted for viewing, ads are not blocked, and no embedding, DRM, age, geo, or login restriction is bypassed. The existing `core:default` and `opener:default` capabilities were left unchanged.

### Chosen bridge: postMessage-only widget bridge

`postMessage` alone proved reliable in `cargo tauri dev`, so the official `iframe_api` script is **not** loaded. The PoC uses the widget protocol directly and keeps the production CSP restricted to `frame-src https://www.youtube.com` (no external script origin).

- **Embed URL** (`protocol::embed_url`): `https://www.youtube.com/embed/<id>?enablejsapi=1&playsinline=1&widgetid=fetchly-player`, plus `&origin=<percent-encoded page origin>` only when the page origin is HTTP(S). Video IDs are validated as 11 ASCII `[A-Za-z0-9_-]` characters before entering the URL; paths or arbitrary input are rejected.
- **Handshake**: on load (and after each video change) the bridge sends `{ "event": "listening", "id": "fetchly-player", "channel": "widget" }` every 250 ms (up to 120 attempts) with `postMessage` target origin exactly `https://www.youtube.com`. It stops polling on the first valid response (or after a timeout). `readyToListen` is answered with another `listening` message.
- **Event subscriptions**: on the first response from the player, the bridge sends `addEventListener` commands for `onReady`, `onStateChange`, and `onError`. This matches the behavior of YouTube's own widget bridge (verified by reading the official `www-widgetapi.js` served from `https://www.youtube.com/s/player/32ecd6ef/www-widgetapi.vflset/www-widgetapi.js`; the script is not loaded by Fetchly).
- **Commands**: `{ "event": "command", "func": "<name>", "args": [...], "id": "fetchly-player", "channel": "widget" }` for `playVideo`, `pauseVideo`, `stopVideo`, `seekTo`, `mute`, `unMute`, `setVolume`, `getCurrentTime`, `getDuration`, and `addEventListener`. `seekTo` seconds are clamped to finite non-negative values; volume is capped at 100.
- **Events parsed**: `onReady`, `onStateChange` (states `-1`, `0`, `1`, `2`, `3`, `5`), `infoDelivery` / `initialDelivery` / `apiInfoDelivery` (`currentTime`, `duration`, `playerState`, `muted`, `volume`, `videoData.title`), `onError`, `readyToListen`, `alreadyInitialized`; unknown events are tolerated and malformed JSON is ignored.
- **Incoming validation**: the bridge accepts a `message` event only when `event.origin === "https://www.youtube.com"` and `event.source === iframe.contentWindow`; payloads with a different `widgetid` are ignored. Outgoing messages always target `https://www.youtube.com`, never `*`. No `eval`, no remote script, and no raw engine types cross into the UI.
- **UI**: the Leptos PoC page exposes Play, Pause, Stop, Mute/Unmute, a seek slider, time `current / duration`, state/connection/muted status, video ID input with three presets, diagnostics (page origin, embed origin param, active ID, title, volume), an event log, and error banners with stable message keys and guidance. Controls are disabled until the handshake/player is ready and whenever an error is active. `PlayerBridge::drop` clears the interval, removes window/iframe listeners, stops the iframe (`about:blank`), and removes it from the DOM.

### postMessage vs official `iframe_api` script

| Aspect | postMessage-only bridge (chosen) | Official `iframe_api` (`www-widgetapi.js`) |
|---|---|---|
| CSP impact | `frame-src https://www.youtube.com` only; no external script origin | Requires `script-src https://www.youtube.com` (external script) in addition to `frame-src`; widens the production CSP |
| External code | None; small Rust/WASM bridge and `serde_json` parser in `src/features/player/` | Official loader (`iframe_api`, ~1 KB) fetches versioned `www-widgetapi.js` (~27 KB) from YouTube and creates `YT.Player` |
| Handshake / queueing | Implemented in the Rust bridge: 250 ms `listening` polling, timeout, `addEventListener` on first response, `readyToListen` handling, own event dispatch | Official script handles handshake, command queueing before ready, API method wrappers, and `playerInfo` caching |
| Observed reliability (WebKitGTK 4.1) | Handshake completed in 1–2 listening attempts across dev/production; `onReady`, `onStateChange`, `infoDelivery`, `onError` all received; Play/Pause/Stop/Seek/Mute/Unmute and time updates worked | Not runtime-tested; loading it was conditional on postMessage proving unreliable |
| Debuggability | Event log shows handshake attempts, commands, state/error events; code is auditable and offline-testable | Behavior lives in an external minified script; harder to test offline |

**Decision:** use the postMessage-only bridge for the PoC (D-002/D-012), keeping the stricter CSP and zero external scripts. If WebView2-specific quirks appear on Windows in T-205, the documented fallback is adding `https://www.youtube.com` to `script-src` and loading the official script; that trade-off must be re-evaluated against least-privilege CSP. Reading the official widget source was used only as protocol reference (`widgetid`, `addEventListener`, `readyToListen`, `initialDelivery`).

### Page origin handling (dev and production)

| Context | Page origin | Embed `origin` param | Result |
|---|---|---|---|
| `cargo tauri dev` (Trunk on `http://localhost:1420`) | `http://localhost:1420` | `http%3A%2F%2Flocalhost%3A1420` | ✅ Played; titles, state, time, and all controls worked |
| Windows production (expected, not verified on Windows) | `http://tauri.localhost` | `http%3A%2F%2Ftauri.localhost` | Handled by `OriginPolicy`; needs verification on Windows in T-205/T-703 |
| Linux production (`cargo tauri build --debug --no-bundle`, binary run directly) | `tauri://localhost` (non-HTTP custom scheme) | omitted | ⚠️ CSP/WASM/UI loaded and the iframe handshake completed, then YouTube fired `onError` **153** (the iframe itself displayed "Error 153") |

`OriginPolicy` only adds the `origin` query parameter for `http://` and `https://` origins; custom schemes omit it. The production Linux failure matches known Tauri behavior (tauri-apps/tauri issue #14422): YouTube requires an acceptable HTTP(S) web origin/referrer for embedded playback, and `tauri://localhost` is not one. The error is mapped to `player_error_origin_configuration` (code 153) and surfaced in the UI with guidance; no origin spoofing or restriction bypass was attempted.

**Production follow-up (Open Decision #6, D-012):** before/within T-205 and T-101, choose a production origin strategy so Linux playback can work: for example serve the embedded frontend over loopback HTTP (`http://localhost:<ephemeral-port>`, e.g. via Tauri's localhost plugin or a minimal internal server bound to `127.0.0.1`) so a valid `origin` can be passed, then re-verify CSP (`connect-src`/`frame-src`) and the `OriginPolicy`. Windows production (`http://tauri.localhost`) still needs verification on a Windows machine. Dev playback satisfies the T-003 DoD, and the production constraint is recorded rather than bypassed.

### CSP configuration and verification

`src-tauri/tauri.conf.json` now sets both CSPs (previously `csp: null`):

- **Production `csp`**: `default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self' data:; font-src 'self'; frame-src https://www.youtube.com; connect-src 'self' ipc: http://ipc.localhost; object-src 'none'; base-uri 'self'; form-action 'self'`
- **`devCsp`**: same, with dev-only `'unsafe-inline'` in `script-src`/`style-src` for Trunk's inline bootstrap/reload script and `ws://localhost:1420` in `connect-src`.

Rationale and checks:

- `frame-src` is exactly `https://www.youtube.com`; no wildcard, HTTP, `data:`, or `blob:` sources are allowed outside `img-src data:`.
- `script-src` needs `'wasm-unsafe-eval'` for WASM compilation; `'unsafe-inline'` and `'unsafe-eval'` are absent from production. Tauri's production asset codegen computes the SHA-256 hash of Trunk's inline WASM-init `<script type="module">` and appends it to `script-src` automatically; a production debug build loaded WASM and rendered/operated the UI under this CSP.
- `connect-src` keeps Tauri IPC working (`'self' ipc: http://ipc.localhost`).
- With `build.devUrl` pointing at Trunk's HTTP server, Trunk serves the dev page without a CSP header (confirmed with `curl -D - http://localhost:1420/`); Tauri applies `csp` to embedded production assets (and `devCsp` when Tauri itself serves the dev HTML). Production CSP was therefore verified with the built binary, not via `cargo tauri dev`.
- Capabilities remain least privilege: `src-tauri/capabilities/default.json` still has only `core:default` and `opener:default` for window `main`.

### Manual verification results

All observations came from the live app via the Linux AT-SPI accessibility tree (controls, status values, event log) plus the dev/production logs.

| Test | Result |
|---|---|
| `cargo tauri dev` initial load (`jNQXAC9IVRw`) | Embed loaded; origin policy logged `page=http://localhost:1420, embed origin param=http://localhost:1420`; handshake completed after 1 listening attempt; `onReady`; states `Unstarted (-1)` → `Buffering (3)` → `Playing (1)`; title "Me at the zoo"; time advanced to `0:19 / 0:19` and state `Ended (0)` |
| Play from ended | `Play` command sent; buffered and played from `0:00`, time advanced |
| Pause | `Pause` command sent; state `Paused (2)`; time stopped advancing (`0:04` across 1.2 s checks) |
| Seek | Slider value set to `12.0` while paused; `SeekTo { seconds: 12.0, allow_seek_ahead: true }` sent; time displayed `0:12 / 0:19`; `Play` resumed from `0:12` → `0:13` → `0:16` |
| Mute / Unmute | `Mute` toggled `MUTED` to `yes`; button became `Unmute`; `UnMute` toggled back to `no`; logged commands confirmed |
| Long public video (`dQw4w9WgXcQ`) | Loaded fresh embed, handshake attempt 1, title "Rick Astley - Never Gonna Give You Up (Official Video) (4K Remaster)", duration `3:34`; played `0:00` → `0:07`; paused; time stable |
| Unavailable video (`aaaaaaaaaaa`) in dev | Loaded fresh embed; `onReady` then `onError: code 150 (player_error_embedding_disabled)`; error banner shown; all playback controls disabled; title/time reset; loading the public preset recovered with a new handshake and playback |
| Production binary on Linux | `page=tauri://localhost`, origin param omitted, WASM/UI/CSP worked, iframe loaded, handshake succeeded, then `onError: code 153 (player_error_origin_configuration)`; error banner shown and controls disabled |
| Accessibility / UI | AT-SPI exposed the document, controls, status fields, event log, and iframe; controls have labels/disabled states, ARIA live status/error regions, visible focus styles, dark/light tokens, logical CSS properties, and `prefers-reduced-motion` support |

No GStreamer packages needed to be installed; playback worked with the existing Fedora 44 runtime (`gstreamer1`, `plugins-base`, `plugins-good`, WebKitGTK 4.1).

### Error codes, observed behavior and proposed UX

| Code | Stable message key | Observed in T-003 | Proposed handling |
|---|---|---|---|
| 2 | `player_error_invalid_request` | No (mapped and unit-tested) | Show error banner; offer player reload or another public video; never auto-retry in a loop |
| 5 | `player_error_html5_player` | No (mapped and unit-tested) | Explain webview/HTML5 playback failure; mention WebKitGTK/GStreamer or WebView2 components; offer reload |
| 100 | `player_error_video_not_found` | No live (the unavailable ID produced 150 instead); mapped and unit-tested | Explain video is unavailable/private/deleted; keep ID editable; let the user choose another public video |
| 101 | `player_error_embedding_disabled` | No live public embed-disabled video found (see below); mapped and unit-tested | Do not bypass; explain embedding is disabled; in the watch page (T-206) offer an explicit action to open the validated watch URL on YouTube |
| 150 | `player_error_embedding_disabled` | ✅ Observed live on `aaaaaaaaaaa` in dev (`onReady` followed by `onError` 150) | Same handling as 101. Because the error can arrive after `onReady`, controls must remain gated on the error state; recovery by loading another public video worked |
| 153 | `player_error_origin_configuration` | ✅ Observed live in the Linux production debug build (`tauri://localhost`) | Explain the origin limitation; keep dev playback working; resolve production origin strategy in T-205 (loopback HTTP / localhost plugin); never spoof origins or bypass |

**Embed-disabled sample search:** YouTube metadata was searched via `yt-dlp --match-filter "playable_in_embed == false"` across TV/movie/music/sports/news/regional/Indian/Japanese channels and queries (roughly 300+ candidates); none reported `playable_in_embed == false`, so no public owner-disabled video was available in this session. The embedding-disabled error path was still exercised live: the unavailable test ID `aaaaaaaaaaa` made the official embed emit `onError` code 150 in dev. Codes 2, 5, 100, and 101 remain covered by protocol unit tests and the documented handling plan; the UI maps all codes through stable keys (translation of keys is deferred to T-602).

### Automated tests

- `src/features/player/protocol.rs` — 15 host-side unit tests (no network/DOM): dev/Windows/Linux origin policy and URL encoding, video ID validation, listening/command envelopes, value clamping, event parsing (`onReady`, `onStateChange`, `infoDelivery`, `initialDelivery`, `apiInfoDelivery`, `readyToListen`, `alreadyInitialized`, malformed/unknown), string/numeric player IDs, time formatting, and error keys/messages/guidance for codes 2, 5, 100, 101, 150, 153, and unknown. Native stub in `native_stub.rs` lets `cargo test -p fetchly-ui` compile without WASM.
- `src-tauri/tests/csp_config.rs` — 3 integration config tests: production CSP strictness and YouTube-only `frame-src`, dev CSP (`ws://localhost:1420` + YouTube-only `frame-src`), and capabilities least privilege (`core:default`, `opener:default` only).

Verification commands run on the final tree:

```bash
cargo fmt --check
cargo clippy -p fetchly --all-targets -- -D warnings
cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings
cargo clippy -p fetchly-ui --all-targets -- -D warnings
cargo test -p fetchly          # 10 yt-dlp unit + 3 CSP config tests passed
cargo test -p fetchly-ui       # 15 protocol tests passed
cargo check -p fetchly-ui --target wasm32-unknown-unknown
trunk build
cargo tauri build --debug --no-bundle   # production debug binary smoke-tested
cargo tauri dev                # manual checks in the table above
```

### Limitations and follow-ups

- **Production Linux origin (error 153)**: current `tauri://localhost` origin is rejected by YouTube; the loopback-HTTP/localhost solution must be selected and implemented in T-205/T-101 and then re-verified on Linux and Windows. This is tracked as D-012 and Open Decision #6; it does not bypass embedding restrictions.
- **Windows verification**: `OriginPolicy` handles `http://tauri.localhost`, but WebView2 playback and CSP behavior have not been run on Windows yet (T-703/T-205).
- **PoC vs production component**: `src/features/player/` is intentionally a PoC; T-205 should promote the protocol/bridge into the production player component, connect busy/error state to the shared error taxonomy (`ApiError`/`ErrorCode`, T-105/T-405), and add i18n message keys (T-602). The UI is English-only in T-003.
- **iframe_api fallback**: not implemented because postMessage was reliable; if WebView2 requires it, add `script-src https://www.youtube.com` and evaluate the CSP trade-off.
- **Embed-disabled test video**: no public owner-disabled video was found; live evidence for code 150 came from the unavailable ID in the official embed.
- **Dev CSP**: Trunk's external dev server does not receive Tauri's CSP header; production CSP was verified via the built binary.
- **GStreamer**: playback worked on this Fedora 44 host; distribution-specific GStreamer plugin requirements remain a packaging concern (T-704).

---

## 3. Download, Mux & Playlist Findings (T-004)

Pending — to be completed in T-004.

---

## 4. G0 Decision

Not decided. Gate G0 remains closed until T-001..T-004 are complete and an explicit decision is recorded in [PROGRESS.md](PROGRESS.md).
