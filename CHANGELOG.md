# Changelog

All notable changes to Fetchly are documented in this file.

Fetchly follows [Semantic Versioning](https://semver.org/) for its application
and bundle version (`Cargo.toml` packages and `src-tauri/tauri.conf.json`).
No earlier public releases are recorded: the repository was developed at
pre-release version `0.1.0` and advanced to `1.0.0` in T-706.

## 1.0.0 — 2026-12-22 (unreleased — release preparation complete, publishing blocked)

> **Release status:** Version metadata, changelog, release notes, and offline
> verification for `1.0.0` are complete in the repository. Final Windows and
> Ubuntu 22.04 baseline packages, checksums, the `v1.0.0` git tag, and the
> GitHub Release have **not** been produced or published because the current
> environment has no Windows build host/VM, no Ubuntu 22.04 (glibc 2.35)
> baseline environment, and no GitHub remote/token. The ignored `target/`
> `0.1.0` Linux bundles from T-704 are stale verification builds and are not
> release artifacts. The signed updater feature (T-801) and its release
> workflow are implemented and offline-tested, but no signed release artifacts
> or update manifest have been published/run yet. See
> [docs/release-notes-1.0.md](docs/release-notes-1.0.md)
> for the exact blockers, verification summary, and remaining release
> checklist, and [docs/updater.md](docs/updater.md) for updater/signing details.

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
  `latest.json` on `v*` tags using repository signing secrets; not yet run.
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
  explicitly accepted before release. Windows WebView2 embedded playback
  (`http://tauri.localhost` expected) is unverified.
- **Windows packages not yet built or verified:** `bundle.windows` config and
  documentation are complete (WebView2 `downloadBootstrapper` silent, NSIS
  per-user English/Arabic, WiX per-machine `en-US` pinned upgrade code), but
  NSIS/MSI artifacts were not built and clean-machine Windows QA was not run
  in the headless Linux environment. The packages are unsigned and may trigger
  SmartScreen warnings; a signing decision is required before publishing.
- **Linux 1.0.0 packages not yet built on the supported baseline:** T-704
  verification `.deb`/AppImage packages were built on Fedora 44 at `0.1.0`,
  require glibc 2.39 (Ubuntu 24.04+), and are not suitable for Ubuntu 22.04.
  Final `1.0.0` packages must be rebuilt, inspected, checksummed, and
  smoke-tested on Ubuntu 22.04 (glibc 2.35) or an equivalent oldest supported
  baseline. AppImages are unsigned and still require host GStreamer plugins and
  `xdg-utils`.
- **Real desktop/WebView/OS manual QA not run in this environment:** automated
  verification is offline (fixtures, fake engine, unit/integration tests, and
  headless Chrome CDP mock smokes); real Tauri/WebView playback, native
  pickers, clipboard, file-manager reveal/delete, OS notifications, and local
  codec/seek/fullscreen behavior remain manual release QA.
- **Updater pending signed release/manual verification:** the updater is
  implemented and offline-tested, but no signed `latest.json`/artifacts have
  been published, `.github/workflows/release.yml` has not run, and a real
  installed-app update from an older packaged version on Windows/Ubuntu 22.04
  remains manual release QA. Updates require explicit approval, only update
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
