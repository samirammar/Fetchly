# Fetchly — Proof of Concept (Gate G0) Report

**Status:** ✅ Complete — T-001..T-004 findings written; **G0 decision: Go** recorded in [PROGRESS.md](PROGRESS.md)
**Last updated:** 2026-12-21
**Owner:** OpenCode agent  
**Target gate:** G0 — PoC Go/No-Go

This report collects the technical findings from the Phase 0 proof-of-concept tasks. All four PoC tasks are complete and the explicit **Go** decision is recorded in [PROGRESS.md](PROGRESS.md); the tracked follow-ups and conditions are listed in §4.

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

### Environment and test inputs

| Component / input | Value |
|---|---|
| OS | Fedora Linux 44 Workstation (x86_64, Wayland) |
| yt-dlp | `2026.12.12` |
| FFmpeg / ffprobe / ffplay | `8.1.3` |
| Test video | `https://www.youtube.com/watch?v=dQw4w9WgXcQ` (213 s, 720p available) |
| Test playlist | `https://www.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz` ("Public Domain Short Films", 367 entries) |
| Working directory | `/tmp/opencode/t004` (large test outputs and partial files were removed after verification) |

All invocations used explicit argument arrays, `--ignore-config`, `--` before the URL, and no shell/cookies/login.

### 720p download + FFmpeg mux

Command used for the muxed 720p run:

```bash
yt-dlp --ignore-config --newline --progress \
  --progress-template "download:downloaded=%(progress.downloaded_bytes)s total=%(progress.total_bytes)s total_est=%(progress.total_bytes_estimate)s speed=%(progress.speed)s eta=%(progress.eta)s" \
  --print after_move:filepath \
  -f "bv*[height=720][ext=mp4]+ba[ext=m4a]/b[height<=720][ext=mp4]/b[height<=720]" \
  --merge-output-format mp4 \
  -o "/tmp/opencode/t004/sample-720p.%(ext)s" \
  -- "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
```

Result: exit code `0`, wall time `12.9 s`, 43 stdout lines (42 progress lines + final filepath), and a `21 MB` final file. `--simulate --print` with the same selector confirmed the selected formats:

| Stream | Format ID | Codec | Details |
|---|---|---|---|
| Video | `398` | AV1 (`av01.0.05M.08`) | MP4, 1280x720, 25 fps, video-only, 17,593,076 bytes |
| Audio | `140` | AAC (`mp4a.40.2`) | M4A, stereo, ~129 kbps, 3,449,447 bytes |
| Output | `sample-720p.mp4` | AV1 + AAC | 21,082,324 bytes, 213.09 s, ~791 kbps, `mov,mp4,m4a,3gp,3g2,mj2` |

Verification:

- `ffprobe` reported video stream `av1` 1280x720 @ 25/1 and audio stream `aac` stereo.
- `ffmpeg -v error -i sample-720p.mp4 -f null -` completed with no errors (full decode).
- Local playback with `ffplay -autoexit -ss 209 sample-720p.mp4` exited `0` with no decoder errors (played the final seconds on the Fedora desktop).
- **Codec finding:** this selector chose AV1 720p (`398`) over the H.264 720p format (`136`, 26,455,880 bytes). A selector preferring AVC, `bv*[height=720][ext=mp4][vcodec^=avc1]+ba[ext=m4a]/...`, selects `136+140` (H.264 + AAC). The production format builder (T-302/T-304) should make codec preference explicit rather than relying on yt-dlp's default ordering; AV1 playback depends on the target OS/WebView/player. This is tracked as Open Decision #8.
- A tiny synthetic media fixture was generated with FFmpeg for tests: `test-assets/sample.mp4` is 2.0 s, 320x180 @ 25 fps H.264 (`libopenh264`, because this host's FFmpeg build has no `libx264` encoder) + mono AAC 48 kbps, 52,696 bytes. It passed `ffprobe`, full decode, and `ffplay -autoexit` (exit `0`). The 21 MB downloaded test output was deleted before task close.

### Numeric progress template

Verified template (stable key names, raw numeric placeholders, no localized/unit text):

```text
--newline --progress \
--progress-template "download:downloaded=%(progress.downloaded_bytes)s total=%(progress.total_bytes)s total_est=%(progress.total_bytes_estimate)s speed=%(progress.speed)s eta=%(progress.eta)s"
```

Actual observed lines (representative; the full capture is in `test-assets/fixtures/progress-lines.txt`):

```text
downloaded=1024 total=17593076 total_est=NA speed=81345.61821246614 eta=216
...
downloaded=17593076 total=17593076 total_est=NA speed=2197423.4686250384 eta=0
downloaded=17593076 total=17593076 total_est=NA speed=2343521.1754620858 eta=NA
downloaded=1024 total=3449447 total_est=NA speed=116898.48659535669 eta=29
...
downloaded=3449447 total=3449447 total_est=NA speed=2214500.502407736 eta=NA
filepath=/downloads/sample-720p.mp4
```

(`filepath=` is the normalized `after_move:filepath` line; the earlier progress lines are verbatim from the run.)

Behavior observed and parser rules for T-302/T-303:

- Fields are `key=value` tokens separated by spaces: `downloaded`, `total`, `total_est` in bytes; `speed` in bytes/second (finite decimal); `eta` in seconds (integer). Unavailable values print literally `NA` (observed for `total_est` when the exact total was known, and for `eta` on completion); parsers must treat `NA` as `None`, not as zero or an error.
- Numeric output is locale-independent: `.` is always the decimal separator and digits are ASCII. A second run on `_OBlgSz8sSM` (240p) with `LC_ALL=ar_EG.utf8` exited `0` and emitted the same ASCII/`.` format (`total=676866` then `total=904950`).
- Progress resets between download phases: the selector downloads the video stream (`17,593,076` bytes), then the audio stream (`3,449,447` bytes). A UI progress model must track phase totals (or sum phases) so progress does not jump backwards; the final muxed-file size is the sum. There is no numeric merge percentage, so the UI should show a processing/muxing phase after the last download progress until completion.
- `--print after_move:filepath` printed the final path on the last stdout line only after the merge completed; the path existed and decoded successfully. For production, T-302 should use an unambiguous sentinel/prefix for this line and must re-verify that the final file exists and its path is safe before marking a job `Completed`.
- Progress lines are newline-delimited thanks to `--newline`; stdout is not a single JSON document during downloads and must be parsed line-by-line.

### Playlist inspection (`--flat-playlist --dump-single-json`)

Command and result:

```bash
yt-dlp --ignore-config --flat-playlist --dump-single-json --no-warnings -- \
  "https://www.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz"
```

- Exit code `0` in `3.9 s`; empty stderr; `533,487` bytes of JSON.
- Playlist `PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz`, title "Public Domain Short Films", uploader/channel "Public Domain Stuff", `_type: "playlist"`, `extractor: "youtube:tab"`, `playlist_count: 367`, `entries` length `367`.
- Every entry had an `id`, non-empty `title`, and positive integer `duration` (`B-yqjttO1_Q` / "The Private Life of a Cat (1947)" / 1322 s first). Flat entries also contained `url`, `ie_key`, `uploader`, `channel`, `channel_id`, `availability`, `live_status`, `view_count`, `thumbnails`, and `__x_forwarded_for_ip` (the latter and some metadata were `null` on entries).
- Saved fixture: `test-assets/fixtures/playlist.json` (367 entries, 100,579 bytes). Sanitization kept top-level `_type`, `id`, `title`, `uploader`, `channel`, `playlist_count`, `extractor`, `extractor_key`, `availability`, `view_count`, and per-entry `id`, `title`, `duration`, `uploader`, `channel`, `ie_key`, `availability`, `live_status`. It removed every URL, thumbnail, channel/uploader ID, forwarded-IP field, and other query/client metadata; the fixture contains no `http://`, `https://`, or `ytimg` strings.
- Flat mode returns entry metadata without fetching each video's full details (fast), so nullable fields (`availability`, `live_status`, etc.) and unavailable/deleted entries must be handled tolerantly in T-203/T-401. The fixture is a snapshot for offline tests; T-107 may extend it with fake-engine cases.

### Cancellation and process-tree termination

PoC process-tree design:

- **Unix (verified):** spawn yt-dlp in its own process group (`tokio::process::Command::process_group(0)` in the T-002 adapter; `setsid`/`start_new_session` in the manual PoC). Cancellation sends `SIGKILL` to the entire group (`libc::kill(-pgid, SIGKILL)` / `killpg`), then awaits/reaps the child and closes pipes. Any child FFmpeg inherits the same process group, so it is terminated with yt-dlp.
- **Windows (planned, T-301):** assign the child to a Job Object configured to kill the whole job (and `KILL_ON_JOB_CLOSE`), then call `TerminateJobObject` on cancellation/timeout. The current PoC's direct-child fallback is insufficient for FFmpeg children and is not Windows-verified; T-301 must implement and test the Job Object path.
- Cancellation is also responsible for removing `.part`/temporary files and never marking the job completed; queue/state reconciliation is T-303/T-404.

Manual verification on Fedora 44 (same format selector, output under `/tmp/opencode/t004`, `start_new_session=True`, `SIGKILL` to `-pgid`):

| Case | Observed before kill | Action | Observed after kill |
|---|---|---|---|
| Cancel mid-download | `yt-dlp` in process group; partial `cancel-mid.f398.mp4.part` had reached `1,047,552` bytes | `killpg(pgid, SIGKILL)` | yt-dlp exit `-9`; no process-group members; no leftover processes; partial files removed |
| Cancel during FFmpeg mux | Caught the actual merge child: `ffmpeg -y -loglevel repeat+info -i file:/tmp/.../cancel-merge.f398.mp4 -i file:/tmp/.../cancel-merge.f140.m4a -c copy -map 0:v:0 -map 1:a:0 -movflags +faststart file:/tmp/.../cancel-merge.temp.mp4`; process group contained both `yt-dlp` and `ffmpeg` | `killpg(pgid, SIGKILL)` | yt-dlp exit `-9`; no process-group members; no leftover `yt-dlp`/`ffmpeg` processes (`pgrep -a -x 'yt-dlp|ffmpeg|ffplay'` empty); partial/temporary files removed |

No orphan processes remained in either case. T-002 already verified the Rust adapter's process-group kill with a `sleep` descendant launched by `timeout`; T-004 verifies the same signal path against real yt-dlp and its real FFmpeg child.

### Fixtures and offline tests

| Artifact | Details |
|---|---|
| `test-assets/fixtures/progress-lines.txt` | 43 lines: 42 numeric progress lines from the 720p run (showing video and audio phases, `total_est=NA`, completion `eta=NA`) + sanitized `filepath=/downloads/sample-720p.mp4` |
| `test-assets/fixtures/playlist.json` | Sanitized flat inspection snapshot (367 entries) |
| `test-assets/sample.mp4` | 52,696-byte synthetic 2 s H.264 + AAC test media |
| `src-tauri/tests/poc_fixtures.rs` | 3 offline tests: progress schema/numeric/NA/two phases/final filepath, playlist shape/sanitization, tiny MP4 `ftyp` header |

Verification commands:

```bash
cargo fmt --check
cargo clippy -p fetchly --all-targets -- -D warnings
cargo clippy -p fetchly-ui --all-targets -- -D warnings
cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings
cargo test -p fetchly          # 10 yt-dlp + 3 CSP config + 3 PoC fixture tests
cargo test -p fetchly-ui       # 15 protocol tests
cargo check -p fetchly-ui --target wasm32-unknown-unknown
trunk build
```

### Limitations and follow-ups

- **yt-dlp JavaScript runtime warning (risk):** every yt-dlp run emitted `WARNING: [youtube] No supported JavaScript runtime could be found. Only deno is enabled by default... YouTube extraction without a JS runtime has been deprecated, and some formats may be missing.` The tested downloads and playlist inspections still succeeded, but upstream yt-dlp is moving toward requiring a JS runtime for full YouTube extraction. This is tracked as Open Decision #7 for T-301/T-705 (detect/document the requirement; do not silently bundle new engines in v1).
- **Codec selection (Open Decision #8):** the initial selector produced AV1 + AAC; T-302/T-304 must choose and test an explicit codec preference (recommended H.264/AVC + AAC in MP4 for broad compatibility, with fallback) on both target platforms.
- **Windows cancellation:** Job Object termination and Windows verification are required in T-301/T-703; the PoC only verifies Unix process groups.
- **Multi-stream progress:** progress resets between video and audio phases and has no merge percentage; T-302/T-303 must implement phase-aware aggregation and explicit muxing state.
- **Playlist flat entries:** nullable/partial fields and per-entry availability need tolerant parsing and resolution in T-203/T-401; never assume every flat entry is playable or downloadable.
- **Large test media:** the 21 MB downloaded file was deleted; only the tiny synthetic fixture is committed.

---

## 4. G0 Decision

**Decision: Go** — recorded in [PROGRESS.md](PROGRESS.md) on 2026-12-21 (Decision Log D-013). Gate G0 is opened; Phase 1 / T-101 may start.

### Rationale

All mandatory Phase 0 tracks succeeded within scope:

| Track | Task | Outcome |
|---|---|---|
| Development environment & Tauri 2 | T-001 | ✅ Rust/WASM/Trunk/Tauri toolchain installed and starter app verified; versions in [dev-environment.md](dev-environment.md) |
| Isolated yt-dlp metadata engine | T-002 | ✅ Metadata extraction, tolerant parsing, timeout, cancellation, process-group kill, and error classification verified |
| Embedded YouTube playback | T-003 | ✅ Official IFrame embed controlled through a postMessage-only bridge in `cargo tauri dev`; play/pause/seek/mute/time verified; strict CSP; Linux production origin error 153 tracked as D-012/Open Decision #6 |
| Download, mux, progress, playlist, cancellation | T-004 | ✅ 720p AV1+AAC MP4 downloaded/muxed/decoded/played locally; numeric progress/NA behavior verified; flat playlist inspected and sanitized fixture saved; cancellation during download and FFmpeg mux left no orphan processes; fixtures/tests added |

There is no fundamental blocker to the architecture (Tauri 2 + Leptos + external yt-dlp/FFmpeg + SQLite). The known limitations are concrete, scoped follow-ups with owners in the plan rather than reasons to stop the project.

### Conditions and tracked follow-ups

| Risk / condition | Required action | Owner / task |
|---|---|---|
| Linux production WebView origin returns YouTube error 153 (`tauri://localhost`) | Choose and implement loopback-HTTP/localhost origin strategy; re-verify production CSP and dev/prod playback; never spoof origins or bypass embedding rules | T-101 / T-205 (D-012, Open Decision #6) |
| Windows WebView2 and playback verification pending | Verify production `http://tauri.localhost`, CSP, and player behavior on Windows | T-205 / T-703 |
| yt-dlp warns a JavaScript runtime (Deno) is required for full YouTube support | Detect/document the runtime requirement and keep engines external; update diagnostics/user docs as needed | T-301 / T-705 (Open Decision #7) |
| Default selector may pick AV1 over H.264 | Decide and implement explicit output codec preference and test playback on target platforms | T-302 / T-304 (Open Decision #8) |
| Windows process-tree cancellation | Implement Job Object termination for yt-dlp + FFmpeg children and test it | T-301 / T-703 |
| Multi-phase progress and merge phase | Aggregate video/audio stream phases, parse `NA` values, and surface processing/muxing state until final filepath verification | T-302 / T-303 |
| Flat playlist entries may be unavailable/partial | Resolve/validate per-entry metadata tolerantly and handle partial failures | T-203 / T-401 |

**G0 recommendation to the orchestrator: Go.** Proceed to Phase 1 with the above conditions tracked in PROGRESS.md; G0 does not waive the production-origin or Windows verification requirements for release.
