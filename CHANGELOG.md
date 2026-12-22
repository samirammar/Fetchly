# Changelog

All notable changes to Fetchly are documented in this file.

Fetchly follows [Semantic Versioning](https://semver.org/) for its application
and bundle version (`Cargo.toml` packages and `src-tauri/tauri.conf.json`).
`1.0.0` is the first public release; `1.0.1` is the patch release fixing two
Linux packaging defects reported from the published v1.0.0 packages (packages
and tag pending publication as of 2026-12-22). The repository was developed at
pre-release version `0.1.0` and advanced to `1.0.0` in T-706.

## 1.0.1 — 2026-12-22 (patch release prepared; packages pending publication)

> **Release status:** Version `1.0.1` is bumped in all four workspace crates,
> `Cargo.lock`, and `src-tauri/tauri.conf.json`. **Signed `1.0.1` packages, tag
> `v1.0.1`, and the updated `latest.json` have not been published yet**; the
> live release remains [v1.0.0](https://github.com/samirammar/Fetchly/releases/tag/v1.0.0).
> Package build/publication and packaged retests remain tracked in T-706. The
> verification below is local/offline unless stated.

### Fixed

- **Linux production embedded YouTube player origin (resolves Open Decision
  #6):** the published `1.0.0` Linux `.deb`/AppImage served the frontend from
  `tauri://localhost`, which YouTube rejects with player error 153 (dev
  playback via `http://localhost:1420` worked). Linux production builds
  (`cfg!(target_os = "linux") && !tauri::is_dev()`) now serve the embedded
  Trunk `dist` assets over a real loopback HTTP origin using the official
  `tauri-plugin-localhost` 2.4.0 dependency (Linux target only).
  `src-tauri/src/loopback.rs` selects an ephemeral free port strictly on
  `127.0.0.1`; the plugin binds only that address; and setup declares the real
  `http://127.0.0.1:<port>/` origin as the runtime `build.frontendDist`
  (`FrontendDist::Url`) and main window URL (`WebviewUrl::External`). The
  committed `tauri.conf.json` main window is created in setup (`"create":
  false`, preserving label `main`, title `Fetchly`, and 800×600 size); dev,
  Windows, and non-Linux builds keep `WebviewUrl::App("index.html")`. A
  runtime remote capability `linux-loopback-origin` is scoped to window
  `main`, `.local(false)`, and the exact loopback origin, mirroring the
  existing least-privilege permissions from `capabilities/default.json`
  (including the scoped YouTube-watch-only `opener:allow-open-url`).
  CSP/devCsp are unchanged; `window.location.origin` is the genuine loopback
  origin and the player bridge passes it percent-encoded without origin
  spoofing or bypass. Security caveat: the loopback server is unauthenticated
  but bound only to `127.0.0.1` and serves only the embedded public frontend
  assets through Tauri's AssetResolver (no filesystem, download/library data,
  secrets, or tokens); IPC remains ACL-gated. If no port can be allocated,
  setup logs a safe warning and falls back to the embedded app URL.
- **Linux AppImage inherited environment broke external `yt-dlp`/`FFmpeg`:**
  on `1.0.0` AppImage runs (user-visible “The download engine stopped
  unexpectedly.”), engine probes and downloads failed as
  `engine_process_failed` because AppImage `AppRun` exported `APPDIR`,
  `APPIMAGE`, `OWD`, `LD_LIBRARY_PATH`, `PYTHONHOME` (pointing at
  `/tmp/.mount.../usr/`), `PYTHONPATH`, `GIO_MODULE_DIR`, and
  `GSETTINGS_SCHEMA_DIR`, and prepended AppImage mount directories to `PATH`.
  `src-tauri/src/adapters/process_runner.rs` now spawns external engine child
  processes with a sanitized environment (`sanitized_engine_env`): when
  `APPDIR`/`APPIMAGE` are non-empty, those eight runtime variables are stripped
  and `PATH` entries inside the AppImage mount root(s) are removed using
  component-wise containment while preserving the order of remaining entries;
  non-AppImage environments are unchanged and all unrelated variables (`HOME`,
  `DISPLAY`, `WAYLAND_DISPLAY`, `XDG_*`, `LANG`, etc.) are preserved. This
  applies to all external `yt-dlp`/`FFmpeg` child processes (engine probes,
  metadata/search/playlist, downloads); test-only runner environment overrides
  still take precedence.

### Tests and local verification

- `cargo fmt --check`, native/shared/fake-engine clippy, UI host/WASM clippy,
  WASM check, and `trunk build` passed offline/headless.
- Offline test totals: `fetchly-shared` 40, `fetchly` core 477 (320 lib + 157
  integration), `fetchly-ui` 267, `fetchly-fake-engine` 38. New/updated
  coverage includes `src-tauri/tests/loopback_config.rs` 6/6 (strict loopback
  origin, ephemeral port, runtime app URL, create-false window config,
  capability permission parity, exact-origin URL pattern), the player bridge
  loopback-origin encoding test, 19 `process_runner` unit tests (AppImage
  environment stripping/PATH filtering/non-AppImage pass-through),
  `csp_config` 4/4, and `updater_config` 5/5.
- A local production-mode debug build (`cargo tauri build --debug --no-bundle
  --ci`, custom-protocol) under isolated XDG directories served the UI on
  `127.0.0.1:39841`: `GET /` returned `index.html` with the strict production
  CSP and hashed CSS/JS references, WASM returned `200 application/wasm`, and
  the WebView maintained loopback connections. Captured AppImage environment
  made `yt-dlp --version` and `ffmpeg -version` exit 1; with the sanitized
  environment both exited 0. `cargo check -p fetchly --features
  tauri/custom-protocol` passed, and Tauri config schema validation reported
  0 errors.
- **Remaining manual QA (NOT RUN):** build/publish signed `1.0.1` packages and
  updated `latest.json`; retest embedded YouTube playback in the packaged Linux
  WebView and a real AppImage download with system `yt-dlp`/`FFmpeg`;
  clean-machine Windows/Ubuntu install/launch/playback/download/uninstall QA;
  real installed-app update from `1.0.0` to `1.0.1`; Windows Authenticode
  signing decision/SmartScreen; and Windows WebView2 playback verification.
  Open Decision #6 is resolved by this implementation; no packaged `1.0.1`
  pass is claimed.

## 1.0.0 — 2026-12-22 (released; historical record)

> **Historical v1.0.0 record (superseded for Linux by 1.0.1):** v1.0.0 remains
> published, and its asset sizes/SHA-256 below remain historical release
> evidence. Its Linux `.deb`/AppImage have the two defects fixed in `1.0.1`
> above (production `tauri://localhost` origin error 153 and AppImage engine
> environment inheritance) and are superseded for Linux once `1.0.1` packages
> are published. The published `1.0.0` Windows installers remain the current
> published Windows build pending `1.0.1` publication.

> **Release status:** **Published** on 2026-12-22 as
> [GitHub Release v1.0.0](https://github.com/samirammar/Fetchly/releases/tag/v1.0.0)
> (annotated tag `v1.0.0` → `d17f6fe`, published `2026-12-22T03:38:13Z`).
> Release workflow run `50962508337` built and published signed updater
> artifacts on Ubuntu 22.04 (`Fetchly_1.0.0_amd64.deb` 8,976,754 B,
> `Fetchly_1.0.0_amd64.AppImage` 87,022,072 B) and Windows (`windows-latest`;
> `Fetchly_1.0.0_x64-setup.exe` 6,397,269 B, `Fetchly_1.0.0_x64_en-US.msi`
> 7,868,416 B), their `.sig` files, and the live updater manifest
> `https://github.com/samirammar/Fetchly/releases/latest/download/latest.json`
> (3,898 B, SHA-256
> `ce2ae746a48f39017d0185fc5feb379d8fc7d44c089ceeab330560d59172200c`, all six
> platform entries). Linux CI runs `50950108391`, `50956926159`, and
> `50962428971` are green; the first release attempt `50958117223` failed on a
> trailing newline in the password secret and was fixed by workflow commit
> `7a119fe` normalizing CR/LF before build. The ignored local `target/`
> `0.1.0` Fedora bundles from T-704 remain stale verification builds and are
> not release artifacts. **Still pending manual QA:** clean-machine Windows/
> Ubuntu installed-package QA, real installed-app update from an older signed
> version, and Windows Authenticode signing decision (published Windows
> installers are unsigned; SmartScreen warning applies). Open Decision #6
> (Linux production embedded-player origin error 153) was resolved in the
> `1.0.1` patch above (packaged retest pending). See
> [docs/release-notes-1.0.md](docs/release-notes-1.0.md) for exact artifact
> sizes/SHA-256, verification evidence, and the remaining checklist, and
> [docs/updater.md](docs/updater.md) for updater/signing details.

### Added

- **Desktop foundation:** YouTube-only desktop application built with Tauri 2
  (Rust core), Leptos 0.8 CSR (Rust/WASM), Trunk, organized CSS, and local
  SQLite (`sqlx` with runtime queries, migrations, WAL, foreign keys). No
  Node.js/Vite/React/Tailwind and no telemetry, accounts, cloud sync, or remote
  logging.
- **Application shell:** seven hash-routed, reload-free pages (**Home**,
  **Watch**, **Playlist**, **Downloads**, **Library**, **Settings**, **About**)
  with sidebar navigation, light/dark/system themes, bilingual English/العربية
  UI with full RTL layout, locale-aware number/byte/date/unit formatting,
  accessible controls/ARIA, visible focus, reduced-motion support, and shared
  player/dialog keyboard shortcuts.
- **Home, search, and URL handling:** unified YouTube link/search input;
  authoritative YouTube URL parser/normalizer (watch, youtu.be, shorts, embed,
  live, playlist; tracking parameters dropped; invalid links rejected inline);
  YouTube search via `yt-dlp` (up to 10 results, cancel/retry, stale-response
  protection, safe thumbnails, empty/error states).
- **Watch and playlists:** official embedded YouTube player through a
  postMessage-only bridge (strict origin/source/player-ID validation, no
  stream-URL extraction, no ad blocking, no spoofing); video metadata
  (Available/Live/Scheduled/Unavailable), thumbnail allow-list, **Open on
  YouTube** (scoped opener), playlist panel with entry selection/navigation,
  and quality picker dialog with availability reasons, filename/destination
  preview, duplicate warnings, and safe error copy.
- **Single-video downloads:** external `yt-dlp`/`FFmpeg` discovery, custom path
  overrides, version probing, shell-free argument arrays, `--ignore-config`,
  `--` before URLs, timeouts, cancellation, and process-tree termination.
  Quality presets `Best`, `1080p`, `720p`, `480p`, `360p`, and **Audio only
  (M4A)** (no FFmpeg needed), H.264/AAC MP4 preference with height-capped
  fallback, verified final-file checks, conflict-safe naming (`(2)`…`(9999)`,
  never overwrites user files), Windows/Linux sanitization, download-root
  containment, and duplicate blocking (active jobs; completed jobs with an
  existing file).
- **Playlist downloads:** read-only plan preview with skip reasons
  (unavailable, live, missing/invalid ID, duplicate-in-selection, active
  download, already in library, completed with existing file); numbered folder
  and file layout (`<Playlist title> [<id>]`,
  `NNN - <Title> [<id>].mp4/.m4a`); atomic grouped job creation; grouped
  playlist cards with bulk Pause/Resume/Cancel/Retry-failed and per-entry
  retry; aggregate progress/summaries; all-skipped handling; bounded retry
  (3); global concurrency 1–3.
- **Queue resilience:** persistent SQLite queue, live progress/speed/ETA and
  Muxing/Processing stages, pause/resume/cancel with confirmation,
  `--continue` resume, tracked `.part`/fragment/sidecar artifact cleanup,
  graceful shutdown interruption, and startup reconciliation (interrupted
  `running` jobs become `paused`; queued/paused jobs preserved; nothing ever
  auto-starts on launch).
- **Library and local playback:** automatic indexing of completed downloads,
  title/channel search, playlist filter, missing-file badges, refresh/verify,
  reveal in folder, confirmed permanent delete or record-only delete, a custom
  `fetchly-media://` protocol with strict canonical containment and HTTP
  Range/HEAD support, and an inline local `<video>` player with accessible
  custom controls, keyboard shortcuts, seeking, fullscreen detection, and
  missing/error states.
- **Settings:** download folder picker/reset, default quality (6 presets),
  concurrency (1–3), notifications toggle, external yt-dlp/FFmpeg paths with
  status/version cards and refresh, language (English/العربية), and theme
  (System/Light/Dark), with field validation and live apply on save.
- **Notifications:** core-authoritative notifications with in-app toast host
  and optional OS notifications (5 minimal capability permissions), single-job
  started/completed/failed/retry notices, one aggregated playlist summary per
  cycle, dedupe/terminal suppression, notification setting that suppresses OS
  notifications only, and safe validated tap navigation.
- **Signed, approval-gated app updates (T-801):** `tauri-plugin-updater` with a
  dedicated minisign signing key (public key embedded in `tauri.conf.json`,
  private key kept outside the repo), `requireSignedVersion`, an HTTPS GitHub
  Releases `latest.json` endpoint
  (`https://github.com/samirammar/Fetchly/releases/latest/download/latest.json`),
  a non-blocking startup check plus manual **Check for updates** in About,
  sanitized/bounded release notes, and an explicit confirmation modal
  (**Install update** / **Cancel**; Cancel/Escape/backdrop never install;
  pending disables close). Core `update_check`/`update_install(expectedVersion)`
  commands call the plugin Rust API (no JavaScript updater permissions) and
  reject version mismatches, invalid signatures, and raw errors; invalid
  signatures are rejected before installation. `.github/workflows/release.yml`
  builds signed Ubuntu 22.04 `.deb`/AppImage and Windows NSIS/MSI artifacts plus
  `latest.json` on `v*` tags using repository signing secrets; it ran
  successfully as run `50962508337` and published all signed artifacts,
  `.sig` files, and `latest.json` in the `v1.0.0` GitHub Release.
- **About, diagnostics, logging, and privacy:** app/engine/system versions,
  update status/release notes, sanitized copyable diagnostics report (bounded,
  scrubs paths/usernames/URLs/tokens), **Open logs folder**, allowlisted local
  documentation (user guide, usage policy, engine setup, keyboard shortcuts,
  third-party licenses, MIT license), and rolling local logs (3 × 1 MiB) with
  sanitized fields; no raw stderr in the UI, no paths from UI to core, no
  telemetry; update checks contact only GitHub Releases over HTTPS and never
  install without approval.
- **Unified error handling:** context-aware stderr/exit/IO/process classifier
  mapping to 29 stable `ErrorCode` values with stable EN/AR message and
  suggested-action keys; safe errors with retryability metadata and no raw
  stderr or file paths.
- **Performance polish:** 50 ms progress-event coalescing with ordered
  state/summary application, per-job reactive isolation, 50-item incremental
  rendering with **Show more** for long lists, and documented offline
  before/after benchmarks in [docs/performance.md](docs/performance.md).
- **Release/quality documentation and tooling:** offline fixtures and
  deterministic `fetchly-fake-engine` (no network in automated tests), CI
  workflow (`.github/workflows/ci.yml`), QA matrix
  ([docs/qa-matrix.md](docs/qa-matrix.md)), end-to-end offline flow tests,
  user guide ([docs/user-guide.md](docs/user-guide.md)), engine setup guide
  ([docs/engine-setup.md](docs/engine-setup.md)), usage policy
  ([docs/usage-policy.md](docs/usage-policy.md)), logging policy
  ([docs/logging.md](docs/logging.md)), keyboard shortcuts
  ([docs/keyboard-shortcuts.md](docs/keyboard-shortcuts.md)), Linux packaging
  guide ([docs/linux-packaging.md](docs/linux-packaging.md)), Windows
  packaging guide ([docs/windows-packaging.md](docs/windows-packaging.md)),
  updater and signing guide ([docs/updater.md](docs/updater.md)), signed
  release workflow (`.github/workflows/release.yml`), MIT
  [LICENSE](LICENSE), and [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).

### Known limitations and out of scope in 1.0

- **External engines are not bundled:** `yt-dlp` is required for search,
  metadata, and downloads; `FFmpeg` is required for video muxing (audio-only
  M4A does not need it); Deno is an optional recommended JS runtime for newer
  `yt-dlp`. Fetchly does not install/update them, and does not separately
  detect/display the `yt-dlp` JS-runtime warning. See
  [docs/engine-setup.md](docs/engine-setup.md).
- **Production Linux embedded-player origin (Open Decision #6; fixed in
  1.0.1):** packaged `1.0.0` Linux builds use `tauri://localhost`, which
  YouTube rejects with error 153; dev playback via `http://localhost:1420`
  works. Fetchly shows an understandable error state with **Open on YouTube**
  and does not spoof the origin. Resolved in `1.0.1` by serving the embedded UI
  from a genuine loopback HTTP origin (see above); packaged Linux playback
  retest on `1.0.1` remains pending. Windows WebView2 embedded playback
  (`http://tauri.localhost` expected) is unverified.
- **Linux AppImage engine environment defect (fixed in 1.0.1):** packaged
  `1.0.0` AppImage `AppRun` exported `APPDIR`/`PYTHONHOME`/`LD_LIBRARY_PATH`
  and related runtime values to child processes, breaking external
  Python-based `yt-dlp` and system `FFmpeg` probes/downloads (user-visible
  “The download engine stopped unexpectedly.” / `engine_process_failed`).
  Resolved in `1.0.1` by sanitizing the environment of external engine child
  processes (`process_runner::sanitized_engine_env`); packaged AppImage retest
  on `1.0.1` remains pending.
- **Windows packages published but unsigned Authenticode and not clean-machine
  verified:** `bundle.windows` config and documentation are complete (WebView2
  `downloadBootstrapper` silent, NSIS per-user English/Arabic, WiX per-machine
  `en-US` pinned upgrade code); `Fetchly_1.0.0_x64-setup.exe` and
  `Fetchly_1.0.0_x64_en-US.msi` were built on GitHub Actions `windows-latest`
  and published in `v1.0.0`. No code-signing certificate is configured, so the
  installers are **unsigned** and may trigger SmartScreen warnings; deciding on
  and applying Authenticode signing (or explicitly accepting the warning) and
  clean-machine Windows install/launch/playback/download/uninstall QA remain
  pending.
- **Linux packages published on the Ubuntu 22.04 baseline:** the earlier T-704
  verification `.deb`/AppImage were built on Fedora 44 at `0.1.0`, required
  glibc 2.39 (Ubuntu 24.04+), and are stale non-release local artifacts. The
  published `Fetchly_1.0.0_amd64.deb` (8,976,754 B) and
  `Fetchly_1.0.0_amd64.AppImage` (87,022,072 B) were built by the release
  workflow on `ubuntu-22.04` (glibc 2.35 baseline), resolving that limitation.
  AppImages are not code-signed and still require host GStreamer plugins and
  `xdg-utils`; clean-machine Ubuntu 22.04/24.04 install/launch/playback/uninstall
  QA remains **NOT RUN**.
- **Real desktop/WebView/OS manual QA not run in this environment:** automated
  verification is offline (fixtures, fake engine, unit/integration tests, and
  headless Chrome CDP mock smokes); real Tauri/WebView playback, native
  pickers, clipboard, file-manager reveal/delete, OS notifications, and local
  codec/seek/fullscreen behavior on installed packages remain manual release QA.
- **Updater published; installed-app update from an older version still manual
  QA:** the signed `v1.0.0` release and live `latest.json` are published and the
  release workflow ran successfully, but only `v1.0.0` is published as of
  2026-12-22 (`1.0.1` patch packages are pending publication), so a real
  installed-app update from an older packaged signed version on Windows/Ubuntu
  22.04 remains **NOT RUN** (the `1.0.0` → `1.0.1` path becomes testable after
  `1.0.1` publication). Updates require explicit approval and only update
  Fetchly itself (not `yt-dlp`/`FFmpeg`), using GitHub Releases over HTTPS.
- **Not included in 1.0 (out of scope / backlog):** macOS packaging/signing
  (T-802), in-app engine installation/update (T-803), MP3 conversion and
  metadata tags (T-804), subtitle downloads (T-805), live-stream downloads,
  private/members-only/age/geo-restricted content, DRM/paywall/login/cookie
  bypass, custom filename templates, proxies, accounts/cloud sync, other
  platforms, silent updates without approval, and telemetry.
- **Product limits:** queued jobs from a previous session do not auto-start;
  all-skipped playlist starts have no persistent group card after restart;
  playlists are capped at the first 1,000 entries; search returns up to 10
  results by default (adapter cap 20); local playback codec support depends on
  the platform webview; notifications require the app to be running. Two
  cosmetic pre-release UI wording spots (About license line and completed
  single-download note) do not affect behavior; the authoritative license is
  [LICENSE](LICENSE).
