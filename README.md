# Fetchly

Fetchly is a lightweight, local-first desktop app for **public YouTube
content** (YouTube only). It plays videos through YouTube's official embedded
player, downloads single videos or full/partial playlists with externally
installed [`yt-dlp`](https://github.com/yt-dlp/yt-dlp) and
[`FFmpeg`](https://ffmpeg.org/), manages a persistent download queue, and
keeps a local library of completed downloads with in-app playback.

Built with **Tauri 2** (Rust core) + **Leptos 0.8** (CSR Rust/WASM) + **Trunk**
+ organized CSS + SQLite (`sqlx`). No Node.js, Vite, React, or Tailwind.

> **Status:** implementation through Phase 6 (Product & Polish) is complete
> and verified offline with fixtures, the fake engine, and headless UI/DOM
> smoke checks: settings, bilingual English/Arabic UI with RTL, accessibility
> and keyboard shortcuts, notifications, About & Diagnostics, local rolling
> logs, and library/local playback are in place. Phase 7 (testing, packaging,
> 1.0 release) is in progress: Linux `.deb` and AppImage packages build and
> their contents and bundled documentation resources were inspected in the
> headless authoring environment (see
> [docs/linux-packaging.md](docs/linux-packaging.md)); Windows packaging and
> clean-machine/real desktop manual QA are still pending. See
> [Known limitations](#known-limitations) and
> [docs/PROGRESS.md](docs/PROGRESS.md).

## Scope and features

**In scope (v1):**

- **Home:** unified YouTube link/search input (search up to 10 results, or
  paste supported YouTube video/playlist URLs), quick links to Downloads and
  Library.
- **Watch:** official embedded YouTube player with custom accessible controls
  (Play/Pause, seek, volume/mute) and keyboard shortcuts, metadata/status
  (Available / Live / Scheduled / Unavailable), **Open on YouTube** via the
  system browser, playlist context panel, and a quality picker dialog.
- **Single-video download:** `Best available`, `Up to 1080p/720p/480p/360p`,
  or **Audio only (M4A)** (no FFmpeg needed); destination/filename preview;
  duplicate warnings; safe conflict-free naming (never overwrites existing
  files; adds `(2)` etc.); video prefers H.264/AAC MP4.
- **Playlist download:** select entries or download all; live read-only plan
  preview of what will download or be skipped (unavailable, live, missing ID,
  duplicate, already in library/downloading/downloaded) with reasons; playlist
  folder `<Playlist title> [<playlist_id>]` and numbered
  `NNN - <Title> [<id>].<ext>` files; grouped playlist card on Downloads with
  bulk Pause/Resume/Cancel/Retry-failed, per-entry Retry, aggregate progress,
  and chunked entry list.
- **Downloads queue:** live progress, speed, ETA, Muxing/Processing stages,
  pause/resume/cancel (with confirmation)/retry (bounded to 3 manual retries),
  concurrency 1–3, safe `.part` cleanup, startup reconciliation (interrupted
  running jobs become Paused; nothing auto-starts), and `--continue` resume.
- **Library:** completed downloads indexed automatically with search (title/
  channel), playlist filter, missing-file badges, refresh/verify, **Open
  folder**, confirmed **Delete** (file permanently or record-only when
  missing), and an inline local `<video>` player streaming via the custom
  `fetchly-media://` protocol with HTTP Range support and keyboard controls.
- **Settings:** download folder picker/reset, default quality, concurrency,
  notifications toggle, external yt-dlp/FFmpeg path overrides with engine
  status and refresh, language (English/العربية), and theme (System/Light/Dark).
  Changes apply live after saving.
- **About & Diagnostics:** app/engine/system versions, sanitized copyable
  diagnostics report (no paths, usernames, URLs, titles, or tokens), **Open
  logs folder**, keyboard shortcut list, and allowlisted local documentation
  buttons (user guide, usage policy, third-party licenses, engine setup,
  keyboard shortcuts).
- **Notifications:** in-app toasts for started/completed/failed and one
  aggregated playlist summary (no per-item or progress spam), plus optional OS
  desktop notifications when enabled and permitted.
- **Privacy:** local-only SQLite storage, rotating sanitized local logs, no
  accounts, no telemetry, no cloud sync, no remote logging, and no automatic
  update checks.

**Out of scope / rejected in v1:** live-stream downloads, private/members-only
or age/geo-restricted content, DRM/paywall/login/cookie bypass, MP3 conversion,
subtitle downloads, custom filename templates, proxies, accounts/cloud sync,
non-YouTube platforms, macOS, and automatic app updates (backlog). See
[docs/usage-policy.md](docs/usage-policy.md).

## Prerequisites

**Build toolchain (verified on Fedora 44 development machine):**

- Rust stable (`rustc`/`cargo` 1.98.1) with the `wasm32-unknown-unknown` target
- Trunk 0.22.2
- Tauri CLI v2 (`cargo tauri --version` → `tauri-cli 2.13.1`)
- Linux: WebKitGTK 4.1, GTK 3, libsoup 3, librsvg, and GStreamer development
  and runtime packages; the Ubuntu 22.04+ package list and runtime
  dependencies are in [Build and install on Linux](#build-and-install-on-linux)
  and [docs/linux-packaging.md](docs/linux-packaging.md)
- Windows: WebView2 runtime and MSVC build tools with the Tauri CLI (Windows
  build verification is still pending — see limitations)

Exact versions, install notes, and verification commands are in
[docs/dev-environment.md](docs/dev-environment.md).

**External runtime engines (not bundled):**

- `yt-dlp` (required for search, metadata, and downloads)
- `FFmpeg` (required for video muxing; audio-only M4A does not need it)
- Optional **Deno** JavaScript runtime for `yt-dlp` (recommended; newer
  `yt-dlp` warnings note that a JS runtime is needed for full YouTube support)

Install them yourself from official sources, make them available on `PATH`, or
set their executable paths in Fetchly Settings. Fetchly never installs,
updates, or runs setup commands for them. See
[docs/engine-setup.md](docs/engine-setup.md).

## Run in development

```bash
cargo tauri dev
```

Tauri invokes `trunk serve` for the UI (`http://localhost:1420`) and launches
the desktop window.

Build the UI only:

```bash
trunk build
```

## Build and install on Linux

Linux v1.0 targets Ubuntu 22.04+ (Debian-family) and equivalent WebKitGTK 4.1
desktop distributions. Fetchly builds a `.deb` and an AppImage with
`cargo tauri build` (see [docs/linux-packaging.md](docs/linux-packaging.md)
for configuration details, package contents, and verification notes).

**Build dependencies (Ubuntu 22.04+):**

```bash
sudo apt update
sudo apt install build-essential curl wget file pkg-config libssl-dev \
  libgtk-3-dev libwebkit2gtk-4.1-dev libsoup-3.0-dev librsvg2-dev \
  libxdo-dev libayatana-appindicator3-dev patchelf
rustup target add wasm32-unknown-unknown
# plus Rust stable, Trunk 0.22.2, and Tauri CLI v2 on PATH
```

On Fedora the equivalent packages are `webkit2gtk4.1-devel`, `gtk3-devel`,
`libsoup3-devel`, `librsvg2-devel`, `openssl-devel`, and `patchelf`.

Build the packages from the repository root:

```bash
# Debian package (recommended; Tauri's deb bundler is pure Rust)
cargo tauri build --bundles deb

# AppImage (downloads linuxdeploy/AppRun tools on the first build)
cargo tauri build --bundles appimage

# Both formats
cargo tauri build --bundles deb,appimage
```

`bundle.targets` remains `"all"` in `src-tauri/tauri.conf.json` so the same
configuration is used for future Windows packaging. On Linux, select formats
with `--bundles`: the full Linux `"all"` expansion also includes `rpm` and
`pacman`, which require `rpmbuild`/`makepkg` on the build host.

Expected artifacts for version `0.1.0` on x86_64:

- `target/release/bundle/deb/Fetchly_0.1.0_amd64.deb`
- `target/release/bundle/appimage/Fetchly_0.1.0_amd64.AppImage`

**Install and run:**

```bash
# Debian/Ubuntu package (apt resolves declared dependencies)
sudo apt install ./target/release/bundle/deb/Fetchly_0.1.0_amd64.deb
fetchly                  # or launch Fetchly from the desktop menu
sudo apt remove fetchly

# AppImage (no system install)
chmod +x target/release/bundle/appimage/Fetchly_0.1.0_amd64.AppImage
./target/release/bundle/appimage/Fetchly_0.1.0_amd64.AppImage
```

The `.deb` depends on `xdg-utils` (opening links, logs, and documents) plus
Tauri's required `libwebkit2gtk-4.1-0` and `libgtk-3-0`, and recommends the
GStreamer plugin packages `gstreamer1.0-plugins-base`,
`gstreamer1.0-plugins-good`, `gstreamer1.0-gtk3`, and
`gstreamer1.0-libav` for local MP4/M4A playback in WebKitGTK. On Ubuntu 24.04
the `t64` package variants satisfy the dependency names. If you install with
`--no-install-recommends`, install those GStreamer packages manually for
in-app local playback.

The AppImage does not bundle `xdg-utils`, GStreamer plugin modules, or the
external `yt-dlp`/`FFmpeg` engines; install `xdg-utils` and the GStreamer
plugin packages on the host for opening links/logs/documents and local media
playback. If FUSE is unavailable, run the AppImage with
`--appimage-extract-and-run`. AppImages are not signed in v1.0.

> **Release build baseline caveat:** AppImages do not bundle glibc, and both
> packages depend on the build host's C library baseline. Build final release
> packages on Ubuntu 22.04 (or an equivalent oldest supported baseline) so the
> artifacts run on Ubuntu 22.04+. The verification artifacts built on Fedora 44
> during T-704 required glibc 2.39 and are not suitable for Ubuntu 22.04; see
> [docs/linux-packaging.md](docs/linux-packaging.md) §5.

`yt-dlp`, `FFmpeg`, and optional Deno are **not bundled** in either package;
install them as described in [docs/engine-setup.md](docs/engine-setup.md) and
set their paths in Settings or place them on `PATH`.

Both packages bundle the About documentation under the Tauri resource
directory (`/usr/lib/Fetchly/` for `.deb`, `$APPDIR/usr/lib/Fetchly/` for
AppImage): `docs/user-guide.md`, `docs/usage-policy.md`,
`docs/engine-setup.md`, `docs/keyboard-shortcuts.md`,
`THIRD_PARTY_LICENSES.md`, and `LICENSE`. These are the exact relative paths
searched by the About page's `open_document` command; development builds fall
back to the repository root.

## Checks and tests

The repository is a Cargo workspace with four packages:

- `fetchly-ui` (root) — Leptos CSR UI, checked for `wasm32-unknown-unknown`
- `fetchly-shared` (`crates/shared`) — serde-only shared domain types/DTOs
- `fetchly` (`src-tauri`) — Tauri 2 core, checked natively
- `fetchly-fake-engine` (`test-support/fake-engine`) — offline deterministic
  stand-in for `yt-dlp` used by tests

These local commands mirror `.github/workflows/ci.yml`:

```bash
# Formatting
cargo fmt --check

# Lints
cargo clippy -p fetchly-shared -p fetchly -p fetchly-fake-engine --all-targets -- -D warnings
cargo clippy -p fetchly-ui --all-targets -- -D warnings

# Tests (all offline; no network access required — fixtures and fake engine only)
cargo test -p fetchly-shared
cargo test -p fetchly-fake-engine
cargo test -p fetchly
cargo test -p fetchly-ui

# Type-check UI for WASM
cargo check -p fetchly-ui --target wasm32-unknown-unknown

# Build the UI bundle
trunk build
```

`Cargo.lock` is committed for reproducible application builds; update it with
`cargo update` when intentionally changing dependencies.

## Continuous integration

[`.github/workflows/ci.yml`](.github/workflows/ci.yml) runs on `ubuntu-latest`
for every push and pull request with least-privilege `contents: read`
permissions, a 45-minute timeout, Cargo/Trunk caching, and no secrets. It
installs Rust 1.98.1 with the `wasm32-unknown-unknown` target, Trunk 0.22.2,
and the Linux Tauri 2/WebKitGTK build dependencies, then runs formatting,
clippy, the offline tests (shared, fake engine, core), the WASM UI check, and
`trunk build`. Automated tests never access YouTube or other external sites;
they rely only on local fixtures and the fake engine. If a step fails, the
captured logs and environment diagnostics are uploaded as the
`ci-failure-logs` artifact.

## Local logs and privacy

Fetchly writes **local-only** rolling logs under the app logs directory
resolved by Tauri (`AppPaths::logs_dir()`): `fetchly.log` plus up to two
rotated files (3 files × 1 MiB default). No telemetry, remote logging, or
automatic diagnostics upload is used. `RUST_LOG` can override the default
`info` filter (clamped to at most `debug`); sanitization rules, fields, fallback
behavior, and local diagnostics collection are documented in
[docs/logging.md](docs/logging.md). The About page can open the logs folder and
copy a sanitized diagnostics report.

All app data stays local: SQLite (`fetchly.db` under the app data directory)
stores settings, playlist metadata, download jobs, and the library index. The
only network traffic comes from YouTube via the official embedded player /
thumbnail images and `yt-dlp` requests when you search, browse, or download, or
from the browser when you choose **Open on YouTube**.

## Known limitations

- **External engines required:** `yt-dlp` and `FFmpeg` are not bundled and
  there is no in-app installation/update.
- **Production Linux embedded player origin:** `tauri://localhost` is rejected
  by YouTube with error 153 in packaged Linux builds; dev playback via
  `http://localhost:1420` works, and Fetchly surfaces error 153 with an **Open
  on YouTube** option without bypassing it. The loopback-HTTP origin strategy
  remains an open decision. Windows WebView2 playback is still pending manual
  verification.
- **Manual platform QA is still pending:** automated tests are offline; real
  Windows/Linux WebView playback, native pickers, clipboard, OS file-manager
  actions, OS notifications, and local media decoding/seeking/fullscreen are
  verified during release QA. Linux `.deb` and AppImage packages were built
  and inspected in the headless Fedora 44 build environment (see
  [docs/linux-packaging.md](docs/linux-packaging.md)), but installing on a
  clean Ubuntu 22.04+ machine and running the real GUI/core flow remain manual
  QA for T-706. Windows packaging (T-703) is still pending, and Windows engine
  setup steps were documented and reviewed but not executed in the Linux
  headless authoring environment.
- **Linux release build baseline:** the T-704 verification packages were built
  on Fedora 44 and require glibc 2.39 (Ubuntu 24.04+); rebuild release packages
  on Ubuntu 22.04 (glibc 2.35) or an equivalent oldest supported baseline
  before publishing 1.0 Linux artifacts for Ubuntu 22.04+.
- **yt-dlp JS runtime:** recent `yt-dlp` warns when no supported JavaScript
  runtime is found; install Deno on `PATH` for full format availability.
  Fetchly does not separately detect/display this warning.
- **No live downloads, MP3, subtitles, proxies, accounts, macOS, or auto-update
  in v1.** No bypass of DRM, paywalls, logins, cookies, or age/geo/sign-in
  restrictions.
- **Persistence nuances:** queued jobs from a previous session do not
  auto-start after relaunch (pause and resume them); an all-skipped playlist
  start has no persistent group card after restart; playlist downloads are
  limited to the first 1,000 entries; search returns up to 10 results.
- **Packaged docs:** Linux `.deb` and AppImage packages bundle the About
  documentation resources at the exact paths `open_document` expects; the same
  `tauri.conf.json` resource map applies to the future Windows package (T-703).
  If a document is missing, the About page shows a safe notice instead of
  failing.

For full details and the current execution status, see
[docs/PROGRESS.md](docs/PROGRESS.md).

## Documentation

- [docs/user-guide.md](docs/user-guide.md) — step-by-step usage: search, watch,
  single/playlist download, queue, library, settings, About/diagnostics,
  notifications, privacy, troubleshooting, known issues
- [docs/engine-setup.md](docs/engine-setup.md) — installing and configuring
  `yt-dlp` and `FFmpeg` (plus optional Deno) on Windows and Ubuntu/Linux
- [docs/usage-policy.md](docs/usage-policy.md) — public-content-only policy,
  copyright/YouTube Terms, no-bypass rules, privacy, and no affiliation
- [docs/logging.md](docs/logging.md) — local logging policy, rotation,
  sanitization, and diagnostics
- [docs/keyboard-shortcuts.md](docs/keyboard-shortcuts.md) — playback and
  dialog shortcuts
- [docs/performance.md](docs/performance.md) — offline performance
  measurements and responsiveness notes
- [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) — third-party crate and
  external-tool license notes
- [LICENSE](LICENSE) — Fetchly MIT License
- [docs/linux-packaging.md](docs/linux-packaging.md) — Linux bundle
  configuration, build prerequisites, deb/AppImage runtime dependencies,
  package contents, and verification results
- [docs/dev-environment.md](docs/dev-environment.md) — verified development
  toolchain matrix
- [docs/poc_report.md](docs/poc_report.md) — Phase 0 PoC findings and Gate G0
  decision
- [docs/implementation_plan.md](docs/implementation_plan.md) — architecture,
  flows, security constraints, task plan
- [docs/PROGRESS.md](docs/PROGRESS.md) — current status, decisions, gates,
  execution log
- [AGENTS.md](AGENTS.md) — workflow, rules, and commands for agents/contributors

## License

Fetchly is licensed under the **MIT License** — see [LICENSE](LICENSE)
(Copyright (c) 2026 Fetchly contributors).

Third-party Rust crates and system components are listed in
[THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md). `yt-dlp` and `FFmpeg` are
**not** bundled or covered by Fetchly's license; they are external,
user-installed tools under their own licenses (yt-dlp Unlicense; FFmpeg
LGPL/GPL depending on build).

Fetchly is an independent project and is **not affiliated with, endorsed by,
or sponsored by YouTube or Google LLC**. "YouTube" is a trademark of Google
LLC. See [docs/usage-policy.md](docs/usage-policy.md).

## Recommended IDE Setup

[VS Code](https://code.visualstudio.com/) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer).
