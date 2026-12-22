# Changelog

All notable changes to Fetchly are documented in this file.

Fetchly follows [Semantic Versioning](https://semver.org/) for its application
and bundle version (`Cargo.toml` packages and `src-tauri/tauri.conf.json`).
`1.0.0` is the first public release; the repository was developed at
pre-release version `0.1.0` and advanced to `1.0.0` in T-706.

## 1.0.0 — 2026-12-22 (released)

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
> version, Windows Authenticode signing decision (published Windows installers
> are unsigned; SmartScreen warning applies), and Open Decision #6 (Linux
> production embedded-player origin error 153). See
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
- **Production Linux embedded-player origin (Open Decision #6):** packaged
  Linux builds use `tauri://localhost`, which YouTube rejects with error 153;
  dev playback via `http://localhost:1420` works. Fetchly shows an
  understandable error state with **Open on YouTube** and does not spoof the
  origin. The production origin strategy remains open and must be resolved or
  explicitly accepted before T-706/G7 sign-off. Windows WebView2 embedded
  playback (`http://tauri.localhost` expected) is unverified.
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
  release workflow ran successfully, but only `v1.0.0` exists, so a real
  installed-app update from an older packaged signed version on Windows/Ubuntu
  22.04 remains **NOT RUN**. Updates require explicit approval, only update
  Fetchly itself (not `yt-dlp`/`FFmpeg`), and use GitHub Releases over HTTPS.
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
