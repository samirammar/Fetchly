# Changelog

All notable changes to Fetchly are documented in this file.

Fetchly follows [Semantic Versioning](https://semver.org/) for its application
and bundle version (`Cargo.toml` packages and `src-tauri/tauri.conf.json`).
`1.0.0` is the first public release. `1.0.1` fixed two Linux packaging defects
reported from the published v1.0.0 packages (`v1.0.1` GitHub Release published
2026-12-22); `1.0.2` added the Fetchly brand mark, modern UI refresh,
authenticated YouTube support, and library improvements (published 2026-12-23);
`1.0.3` fixes single-video download titles (published 2026-12-23). The repository was developed at
pre-release version `0.1.0` and advanced to `1.0.0` in T-706.

## 1.0.3 — 2026-12-23 (patch release)

### Fixed

- **Single-video download titles:** single-video jobs now fetch video metadata
  through the configured `yt-dlp` before queueing (public-first with the
  existing authorized-session retry) and persist the real title, channel, and
  duration, so the Downloads list and library show the title instead of the
  YouTube video ID. Live, scheduled, unavailable, metadata-mismatched, and
  metadata-failed starts are rejected safely before any job is created; the UI
  IPC payload remains unchanged (`{videoIdOrUrl, preset}` only).

## 1.0.2 — 2026-12-23 (patch release)

### Changed

- **New brand mark:** added the PhotoCraft-designed Fetchly logo (tile
  gradient plus F-play monogram) as package/window icons, logo-only top-bar
  home link, startup splash logo, and About page mark.
- **Authenticated YouTube content:** official Google/YouTube sign-in, private
  and unlisted content support, authorized channel-membership/YouTube Premium
  downloads, and sidebar account card with sanitized display name.
- **Library playback and metadata:** library entries show playlist titles,
  Linux local media streams through the tokenized loopback server, and Play
  launches the verified file in the OS default video player.
- **Modern visual refresh:** updated design tokens, surfaces, spacing, radii,
  shadows, typography, and gradients across light/dark/system themes while
  preserving WCAG AA/AA-UI contrast (verified for every text, accent, status,
  focus, and interactive-border token pair in both themes). Added refined
  buttons, form controls, cards, tabs/badges, dialogs with blurred backdrops,
  progress bars, skeletons, empty states, toasts, sidebar navigation/account
  card, and responsive RTL-safe layouts. No external assets, fonts, CDN
  dependencies, inline styles, or CSP changes were introduced.
- **Fixed app shell layout:** the top bar and sidebar now stay fixed while only
  the main pane scrolls. The sidebar (including the YouTube account card) no
  longer scrolls out of view, and the main pane keeps its own scroll position
  during live progress/state updates, filtering, and list re-renders. Route
  changes alone reset the main pane to the top.

### Fixed

- **Startup splash screen:** replaced the empty dark startup window with a
  branded Fetchly splash (deep aurora background, gradient logo, sliding brand
  wordmark, and animated loading ring) shown immediately from static HTML/CSS
  with no inline styles. It fades out only after the app shell mounts and the
  initial settings load completes (with a 6-second failsafe), and the native
  window background now matches the splash to avoid any black flash.
- **Mouse-wheel over scrollbars:** removed the nested scroll container and
  `overscroll-behavior: contain` from the playlist entries list (which trapped
  wheel input and broke scrolling in WebKitGTK/Linux) so playlists flow in the
  single main pane. Added custom WebKit/WebView2 scrollbar rendering (WebKit's
  own scrollbar path rather than the GTK overlay widget) with slim pill thumbs
  and stable scrollbar gutters; wheel scrolling now works the same over page
  content and over the scrollbar itself, in LTR and RTL.
- **Disappearing list / unexpected jump to top:** the playlist list no longer
  sits in a clipped nested scroller, keyed lists remain mounted during live
  updates, and the sidebar/top bar remain visible while the main pane scrolls.
  Live download progress and state events preserve the main pane scroll
  position instead of resetting the view; only actual route changes scroll back
  to the top.

## 1.0.1 — 2026-12-22 (published patch release)

> **Release status:** **Published 2026-12-22** as GitHub Release
> [v1.0.1](https://github.com/samirammar/Fetchly/releases/tag/v1.0.1)
> (published `2026-12-22T13:51:00Z`, not draft/prerelease; annotated tag
> `v1.0.1` tag object `61780e4b…` → commit
> `d7564c34cb6b0a4b94fcee4b835dab4ee256ed26`). Release workflow run
> `51072104013` completed **success** (Linux job `ubuntu-22.04`
> 13:40:47→13:51:25 UTC; Windows job `windows-latest` 13:51:28→13:57:32 UTC)
> and published signed `1.0.1` Linux/Windows updater artifacts, `.sig` files,
> and the updated live manifest
> `https://github.com/samirammar/Fetchly/releases/latest/download/latest.json`
> (`version: "1.0.1"`, `pub_date: "2026-12-22T13:57:03.833Z"`, 3,898 B,
> SHA-256 `5230afc3f122642e6b75aa766fdcb25bbab00399ac1ed3df819f7cc0c7a826b1`,
> all six platform entries). CI runs on `d7564c3` (`51072104157`,
> `51072092479`) both completed **success** (prior `b81cc8b` `51055441692`
> success). The published packaged AppImage passed a loopback HTTP server smoke
> (HTTP 200 strict-CSP HTML + `200 application/wasm`); real packaged WebView
> playback/download retests and remaining manual QA are **NOT RUN** (below).
> T-706 is `🔄 In progress` and Gate G7 remains open. The verification below is
> local/offline unless stated.

### Published artifacts (2026-12-22, verified)

GitHub Release https://github.com/samirammar/Fetchly/releases/tag/v1.0.1
(download prefix
`https://github.com/samirammar/Fetchly/releases/download/v1.0.1/`):

| Asset | Bytes | SHA-256 |
|---|---:|---|
| `Fetchly_1.0.1_amd64.AppImage` | 87,431,672 | `6a205b72dfaa06fdb68f4801c6a13bf8ae7e333e24836848833e6574280c6a86` |
| `Fetchly_1.0.1_amd64.AppImage.sig` | 436 | `9729ae9437ad2c932db73d26d933cce9ecd4a2ce8139fa058c44e3e2ed100dfe` |
| `Fetchly_1.0.1_amd64.deb` | 9,434,988 | `c221f6d5da1febe2788ec5d0cc57341aed641eb3f044245a00daf20cdb0ec374` |
| `Fetchly_1.0.1_amd64.deb.sig` | 432 | `be7873c4869b82f5de32af4995d593e7e054dfcc4664bf6e7224d4ea65e87306` |
| `Fetchly_1.0.1_x64-setup.exe` | 6,410,279 | `3cbf428568a148541bf930ae086282eea6d8a9b4d3381bab4d4c500c5605392e` |
| `Fetchly_1.0.1_x64-setup.exe.sig` | 436 | `5e3bd0ea27273adb8105b3d58b4e077ed8ef71b8ea2753723ea7d583e073d826` |
| `Fetchly_1.0.1_x64_en-US.msi` | 7,888,896 | `f97f93ad741efcfa2ff8ec50d5c6295e8ea69b8862ff10cba488e845785d2500` |
| `Fetchly_1.0.1_x64_en-US.msi.sig` | 436 | `f85815e2cb48ffbaa0e464017e9adc91eba8c8c1d2e9465f21ddace65ef5fca3` |
| `latest.json` | 3,898 | `5230afc3f122642e6b75aa766fdcb25bbab00399ac1ed3df819f7cc0c7a826b1` |

Windows installers remain unsigned Authenticode (the `.sig` files sign updater
artifacts only).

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
- **Published packaged AppImage loopback HTTP smoke (PASS):** the published
  `Fetchly_1.0.1_amd64.AppImage` SHA-256 matched `6a205b72…6a86`; launched on
  a Fedora desktop with isolated XDG directories, `fetchly` listened on
  `127.0.0.1:33619`, `GET /` returned **200** `text/html` with the strict
  production CSP and hashed JS/CSS references, WASM returned **200
  `application/wasm`** (106,839,798 B), local logging initialized, the test
  process was stopped and temp files cleaned up, and the existing v1.0.0 user
  app was untouched.
- **Remaining manual QA (NOT RUN):** retest embedded YouTube playback in the
  real packaged Linux WebView on `1.0.1` (confirm error 153 gone) and a real
  `1.0.1` AppImage UI download with system `yt-dlp`/`FFmpeg` (confirm engine
  failure gone); clean-machine Windows 10/11 and Ubuntu 22.04/24.04
  install/launch/playback/download/uninstall QA; real installed-app update
  from `1.0.0` to `1.0.1` via the live `latest.json`; Windows Authenticode
  signing decision/SmartScreen; and Windows WebView2 playback verification.
  Open Decision #6 is resolved by the published implementation; no packaged
  real-GUI/WebView `1.0.1` pass or clean-machine pass is claimed. T-706 is
  `🔄 In progress` and Gate G7 remains open.

## 1.0.0 — 2026-12-22 (released; historical record)

> **Historical v1.0.0 record (superseded for Linux by published 1.0.1):**
> v1.0.0 remains published, and its asset sizes/SHA-256 below remain
> historical release evidence. Its Linux `.deb`/AppImage have the two defects
> fixed in `1.0.1` above (production `tauri://localhost` origin error 153 and
> AppImage environment inheritance) and are superseded for Linux by the
> published `1.0.1` packages. `1.0.1` is now the current published release for
> Linux and Windows; the `1.0.0` Windows installers remain historical evidence.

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
> Ubuntu installed-package QA of the published `1.0.1` packages, real
> installed-app update from the published `v1.0.0` to `v1.0.1`, and Windows
> Authenticode signing decision (published Windows installers are unsigned;
> SmartScreen warning applies). Open Decision #6 (Linux production
> embedded-player origin error 153) was resolved in the `1.0.1` patch above and
> published in `v1.0.1` (real packaged WebView playback retest still NOT RUN).
> See [docs/release-notes-1.0.md](docs/release-notes-1.0.md) for exact artifact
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
  published 1.0.1):** packaged `1.0.0` Linux builds used `tauri://localhost`,
  which YouTube rejects with error 153; dev playback via `http://localhost:1420`
  works. Fetchly shows an understandable error state with **Open on YouTube**
  and does not spoof the origin. Resolved in published `1.0.1` by serving the
  embedded UI from a genuine loopback HTTP origin (see above); the published
  `1.0.1` AppImage served strict-CSP HTML and WASM in a loopback HTTP smoke,
  but real packaged Linux WebView playback retest remains **NOT RUN**. Windows
  WebView2 embedded playback (`http://tauri.localhost` expected) is unverified.
- **Linux AppImage engine environment defect (fixed in published 1.0.1):**
  packaged `1.0.0` AppImage `AppRun` exported
  `APPDIR`/`PYTHONHOME`/`LD_LIBRARY_PATH` and related runtime values to child
  processes, breaking external Python-based `yt-dlp` and system `FFmpeg`
  probes/downloads (user-visible “The download engine stopped unexpectedly.” /
  `engine_process_failed`). Resolved in published `1.0.1` by sanitizing the
  environment of external engine child processes
  (`process_runner::sanitized_engine_env`); real packaged AppImage UI download
  retest on `1.0.1` remains **NOT RUN**.
- **Windows packages published but unsigned Authenticode and not clean-machine
  verified:** `bundle.windows` config and documentation are complete (WebView2
  `downloadBootstrapper` silent, NSIS per-user English/Arabic, WiX per-machine
  `en-US` pinned upgrade code); the published `1.0.1` (`Fetchly_1.0.1_x64-setup.exe`,
  `Fetchly_1.0.1_x64_en-US.msi`) and historical `1.0.0` installers were built on
  GitHub Actions `windows-latest`. No code-signing certificate is configured, so
  the installers are **unsigned** and may trigger SmartScreen warnings; deciding
  on and applying Authenticode signing (or explicitly accepting the warning) and
  clean-machine Windows install/launch/playback/download/uninstall QA remain
  pending/NOT RUN.
- **Linux packages published on the Ubuntu 22.04 baseline:** the earlier T-704
  verification `.deb`/AppImage were built on Fedora 44 at `0.1.0`, required
  glibc 2.39 (Ubuntu 24.04+), and are stale non-release local artifacts. The
  published `1.0.1` (`Fetchly_1.0.1_amd64.deb` 9,434,988 B,
  `Fetchly_1.0.1_amd64.AppImage` 87,431,672 B) and historical `1.0.0` packages
  were built by the release workflow on `ubuntu-22.04` (glibc 2.35 baseline),
  resolving that limitation. AppImages are not code-signed and still require
  host GStreamer plugins and `xdg-utils`; clean-machine Ubuntu 22.04/24.04
  install/launch/playback/uninstall QA remains **NOT RUN**.
- **Real desktop/WebView/OS manual QA not run in this environment:** automated
  verification is offline (fixtures, fake engine, unit/integration tests, and
  headless Chrome CDP mock smokes), plus the packaged `1.0.1` AppImage loopback
  HTTP server smoke; real packaged WebView YouTube playback, native pickers,
  clipboard, file-manager reveal/delete, OS notifications, and local
  codec/seek/fullscreen behavior on installed packages remain manual release QA.
- **Updater published; installed-app update from an older version still manual
  QA:** both signed `v1.0.0` and `v1.0.1` releases are published, and the live
  `latest.json` now reports `version: "1.0.1"` (six platform entries); the
  release workflow ran successfully both times. A real installed-app update
  from the older packaged signed `1.0.0` to `1.0.1` on Windows/Ubuntu 22.04
  remains **NOT RUN** via About → Updates (now testable against the live
  manifest). Updates require explicit approval and only update Fetchly itself
  (not `yt-dlp`/`FFmpeg`), using GitHub Releases over HTTPS.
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
