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
> 1.0 release) is in progress: the workspace and bundle version is `1.0.0`
> (bumped from `0.1.0` in T-706), and release preparation (changelog, release
> notes, offline verification) is done. Linux `.deb` and AppImage packages
> built during T-704 at `0.1.0` and their contents/bundled documentation
> resources were inspected in the headless authoring environment (see
> [docs/linux-packaging.md](docs/linux-packaging.md)); those ignored `0.1.0`
> artifacts are stale verification builds and must not be released. The Windows bundle
> configuration and documentation are in place (see
> [docs/windows-packaging.md](docs/windows-packaging.md)), but Windows
> NSIS/MSI packages were **not** built or verified in this headless Linux
> environment. Building/clean-machine verifying Windows packages and deciding
> signing/SmartScreen handling, plus clean-machine/real desktop manual QA,
> remain release blockers for 1.0. See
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
  logs folder**, keyboard shortcut list, allowlisted local documentation
  buttons (user guide, usage policy, third-party licenses, engine setup,
  keyboard shortcuts), and an **Updates** section.
- **Signed, approval-gated updater:** checks GitHub Releases
  (`latest.json`) once non-blockingly at startup and manually from About,
  shows release notes, and downloads/installs a signed update only after an
  explicit confirmation modal (**Install update**); no silent downloads or
  installs, no telemetry, and signature/signed-version verification through
  `tauri-plugin-updater`. See [docs/updater.md](docs/updater.md).
- **Notifications:** in-app toasts for started/completed/failed and one
  aggregated playlist summary (no per-item or progress spam), plus optional OS
  desktop notifications when enabled and permitted.
- **Privacy:** local-only SQLite storage, rotating sanitized local logs, no
  accounts, no telemetry, no cloud sync, no remote logging. Update checks
  contact only GitHub Releases over HTTPS and nothing is installed without your
  approval.

**Out of scope / rejected in v1:** live-stream downloads, private/members-only
or age/geo-restricted content, DRM/paywall/login/cookie bypass, MP3 conversion,
subtitle downloads, custom filename templates, proxies, accounts/cloud sync,
non-YouTube platforms, macOS, and silent/automatic updates without user
approval. See [docs/usage-policy.md](docs/usage-policy.md).

## Prerequisites

**Build toolchain (verified on Fedora 44 development machine):**

- Rust stable (`rustc`/`cargo` 1.98.1) with the `wasm32-unknown-unknown` target
- Trunk 0.22.2
- Tauri CLI v2 (`cargo tauri --version` → `tauri-cli 2.13.1`)
- Linux: WebKitGTK 4.1, GTK 3, libsoup 3, librsvg, and GStreamer development
  and runtime packages; the Ubuntu 22.04+ package list and runtime
  dependencies are in [Build and install on Linux](#build-and-install-on-linux)
  and [docs/linux-packaging.md](docs/linux-packaging.md)
- Windows: Windows 10 (1903+) or Windows 11 x64 build host with Visual Studio
  2022 C++ Build Tools (MSVC + Windows SDK), Rust stable MSVC toolchain with
  the `wasm32-unknown-unknown` target, Trunk 0.22.2, Tauri CLI v2, and WebView2
  runtime (or let the installer download it) — see
  [Build and install on Windows](#build-and-install-on-windows). Node.js is not
  required.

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
configuration is used for Windows packaging (see
[Build and install on Windows](#build-and-install-on-windows)). On Linux,
select formats with `--bundles`: the full Linux `"all"` expansion also includes
`rpm` and `pacman`, which require `rpmbuild`/`makepkg` on the build host.

Expected artifacts for version `1.0.0` on x86_64:

- `target/release/bundle/deb/Fetchly_1.0.0_amd64.deb`
- `target/release/bundle/appimage/Fetchly_1.0.0_amd64.AppImage`

**Install and run:**

```bash
# Debian/Ubuntu package (apt resolves declared dependencies)
sudo apt install ./target/release/bundle/deb/Fetchly_1.0.0_amd64.deb
fetchly                  # or launch Fetchly from the desktop menu
sudo apt remove fetchly

# AppImage (no system install)
chmod +x target/release/bundle/appimage/Fetchly_1.0.0_amd64.AppImage
./target/release/bundle/appimage/Fetchly_1.0.0_amd64.AppImage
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

## Build and install on Windows

Windows v1.0 targets **Windows 10 (1903+) and Windows 11 x64**. Fetchly ships
an NSIS per-user installer and a WiX per-machine MSI built with
`cargo tauri build` (configuration details, signing notes, and the full
clean-machine checklist are in
[docs/windows-packaging.md](docs/windows-packaging.md)). The same
`src-tauri/tauri.conf.json` metadata, icons, CSP/capabilities, and bundled
documentation resources as Linux are used, plus the `bundle.windows` settings:

- **WebView2:** `downloadBootstrapper` with `silent: true` — the installer
  checks for the Evergreen WebView2 runtime first and only downloads/runs
  Microsoft's bootstrapper when it is missing (internet needed only during
  installation when WebView2 is absent).
- **NSIS:** per-user install (`currentUser`, no administrator prompt) under
  `%LOCALAPPDATA%\Fetchly`; English and Arabic installer languages selected
  automatically from the OS language (fallback English); Fetchly
  installer/uninstaller icon.
- **MSI:** single `en-US` per-machine installer (requires administrator/UAC)
  under `C:\Program Files\Fetchly`; upgrade identity pinned to
  `7724b0cd-c870-58ea-a6aa-6e49e0b684da`.
- **Signing:** no certificate is configured — builds are **unsigned** (see
  signing/SmartScreen notes below).

**Build prerequisites (Windows x64 host):**

- Windows 10 (1903+) or Windows 11 x64.
- Visual Studio 2022 Build Tools with the **Desktop development with C++**
  workload (MSVC v143 + Windows 10/11 SDK).
- Rust stable MSVC toolchain (`rustup default stable-msvc`) and the
  `wasm32-unknown-unknown` target (`rustup target add wasm32-unknown-unknown`).
- Trunk 0.22.2 and Tauri CLI v2 (`tauri-cli 2.13.1` verified with the shared
  config); Node.js is **not** required.
- Internet access on the first build (crates, Trunk's wasm-bindgen tool, and
  Tauri's automatic download of NSIS 3.13 and WiX 3.14.1 on Windows if not
  already installed; set `NSIS_PATH` to reuse a local NSIS install).
- WebView2 Evergreen Runtime (standard on Windows 10/11; the installer handles
  a missing runtime as described above).
- External `yt-dlp`, `FFmpeg`, and optional Deno are **not** build dependencies
  and are **not bundled** — install them separately as described in
  [docs/engine-setup.md](docs/engine-setup.md) and place them on `PATH` or set
  their paths in Settings.

Build from the repository root on Windows:

```powershell
# Both Windows formats (NSIS + MSI)
cargo tauri build --bundles nsis,msi

# Or one format at a time
cargo tauri build --bundles nsis
cargo tauri build --bundles msi
```

`bundle.targets` remains `"all"` in `src-tauri/tauri.conf.json` so the shared
config stays cross-platform; on Windows pass `--bundles nsis,msi` to select
both native installer targets explicitly. Tauri runs `trunk build` and the
release build (LTO), so a cold build takes several minutes.

Expected artifacts for version `1.0.0` on x64 (not produced in the headless
Linux authoring environment):

- In this Cargo workspace (target directory at the repository root):
  - `target/release/bundle/nsis/Fetchly_1.0.0_x64-setup.exe`
  - `target/release/bundle/msi/Fetchly_1.0.0_x64_en-US.msi`
- Equivalent path in a standalone `src-tauri`-only Tauri layout:
  - `src-tauri/target/release/bundle/nsis/Fetchly_1.0.0_x64-setup.exe`
  - `src-tauri/target/release/bundle/msi/Fetchly_1.0.0_x64_en-US.msi`

**Install and run:**

```powershell
# NSIS per-user installer (no admin needed; installs to %LOCALAPPDATA%\Fetchly)
.\target\release\bundle\nsis\Fetchly_1.0.0_x64-setup.exe

# MSI per-machine installer (requires administrator elevation)
msiexec /i .\target\release\bundle\msi\Fetchly_1.0.0_x64_en-US.msi
```

Uninstall through **Windows Settings > Apps** (search for Fetchly) or the
uninstaller installed with the app. Uninstalling removes application files,
shortcuts, and registry entries; user downloads, the SQLite database
(`%APPDATA%\com.samirammar.fetchly\fetchly.db`), and local logs
(`%LOCALAPPDATA%\com.samirammar.fetchly\logs`) remain unless removed manually.
The default download folder is `<user Downloads>\Fetchly` (changeable in
Settings).

Windows packages consume the same bundled About documentation resources as
Linux, installed next to the executable (Tauri's Windows resource directory is
the executable folder): `docs/user-guide.md`, `docs/usage-policy.md`,
`docs/engine-setup.md`, `docs/keyboard-shortcuts.md`,
`THIRD_PARTY_LICENSES.md`, and `LICENSE` — the exact relative paths resolved by
the About page's `open_document` command.

**Signing and SmartScreen:** no code-signing certificate is configured in this
repository, so Windows packages are **unsigned** and SmartScreen may show an
"Unknown publisher" / "Windows protected your PC" warning. Never treat an
unsigned build as signed. Signing on a Windows host with a real certificate
(`bundle.windows.certificateThumbprint`, optional `timestampUrl`/`tsp`, or a
custom `bundle.windows.signCommand`) and verification steps are documented in
[docs/windows-packaging.md](docs/windows-packaging.md) §6.

**Windows verification checklist (to run on a real Windows host/VM):**

1. Build both installers with `cargo tauri build --bundles nsis,msi` and record
   artifact names, sizes, and SHA-256 hashes (or `NotSigned`/signature status if
   signing is enabled).
2. On a clean Windows 10 (1903+) and Windows 11 x64 VM, install/uninstall both
   the NSIS per-user installer and MSI per-machine installer; verify launch,
   Start Menu/Apps & Features metadata and icon, app version, WebView2
   bootstrapper behavior, and that uninstall preserves user data.
3. Fresh profile: verify missing-engine cards and clear safe download errors;
   install `yt-dlp`/`FFmpeg` (optional Deno), refresh engine cards, verify
   audio-only M4A works without FFmpeg.
4. Open `jNQXAC9IVRw` and verify official embedded YouTube playback/controls and
   **Open on YouTube** in WebView2 (record actual origin behavior;
   `http://tauri.localhost` is expected, and Linux's error 153 is
   Linux-specific but Windows playback is unverified).
5. Download a short public video (`jNQXAC9IVRw` 360p) and a short playlist
   entry; verify progress, files, pause/resume/cancel process cleanup, Library
   indexing, local playback via `http://fetchly-media.localhost` with
   seeking/audio/fullscreen, and delete/reveal.
6. Verify About/bundled docs (no repository present), notifications, pickers,
   clipboard diagnostics, logs folder opener, EN/AR switch + RTL, themes, and
   sanitized logs; record all results in
   [docs/qa-matrix.md](docs/qa-matrix.md) Windows columns.

> **Windows verification status (T-703):** configuration and documentation
> were validated statically on headless Linux (JSON parse and Tauri config
> schema validation, `cargo check -p fetchly --offline`, `csp_config` 4/4,
> `cargo fmt --check`, clippy, core 445 tests, icon/resource checks, and
> `cargo tauri inspect wix-upgrade-code`). **No Windows NSIS/MSI installer was
> built, installed, launched, or tested** in this environment: there is no
> Windows host/VM, MSVC Windows toolchain, NSIS/WiX toolchain, or signing
> certificate here. Windows build/install/run/sign QA is **NOT RUN** and is a
> release blocker for 1.0 — build and verify on a Windows x64 host before
> publishing. See [docs/windows-packaging.md](docs/windows-packaging.md) and
> [docs/qa-matrix.md](docs/qa-matrix.md) §9.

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

[`.github/workflows/release.yml`](.github/workflows/release.yml) is a separate
tag-triggered (`v*`) / manual release workflow. It builds signed updater
artifacts on Ubuntu 22.04 (`.deb` + AppImage) and Windows (NSIS + MSI), uploads
the signed artifacts, their `.sig` files, and the `latest.json` manifest
(containing the signatures) to the GitHub Release, and
requires the repository secrets `TAURI_SIGNING_PRIVATE_KEY` and
`TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (never stored in the repo). The workflow
has not been run yet; signing key policy, release steps, and limits are in
[docs/updater.md](docs/updater.md).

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
stores settings, playlist metadata, download jobs, and the library index. Network
traffic comes from YouTube via the official embedded player / thumbnail images
and `yt-dlp` requests when you search, browse, or download, from the browser
when you choose **Open on YouTube**, and from the built-in updater when it checks
GitHub Releases over HTTPS on startup/manual request or downloads a signed
update after you explicitly approve it. No telemetry is sent.

## Known limitations

- **External engines required:** `yt-dlp` and `FFmpeg` are not bundled and
  there is no in-app installation/update.
- **Production Linux embedded player origin:** `tauri://localhost` is rejected
  by YouTube with error 153 in packaged Linux builds; dev playback via
  `http://localhost:1420` works, and Fetchly surfaces error 153 with an **Open
  on YouTube** option without bypassing it. The loopback-HTTP origin strategy
  remains an open decision. On Windows, WebView2's production origin is
  expected to be `http://tauri.localhost` (handled by the player bridge
  policy), but embedded playback has **not** been verified on real Windows;
  this is part of Windows release QA.
- **Manual platform QA is still pending:** automated tests are offline; real
  Windows/Linux WebView playback, native pickers, clipboard, OS file-manager
  actions, OS notifications, and local media decoding/seeking/fullscreen are
  verified during release QA. Linux `.deb` and AppImage packages were built
  and inspected in the headless Fedora 44 build environment (see
  [docs/linux-packaging.md](docs/linux-packaging.md)), but installing on a
  clean Ubuntu 22.04+ machine and running the real GUI/core flow remain manual
  QA for T-706. Windows packaging configuration and documentation are in place
  (T-703, [docs/windows-packaging.md](docs/windows-packaging.md)), but the
  Windows NSIS/MSI installers were **not built or verified** here because no
  Windows host/VM, MSVC Windows toolchain, NSIS/WiX toolchain, or signing
  certificate is available in the headless Linux environment. Windows
  build/install/launch/uninstall, embedded playback, engine setup, and all
  `WIN NOT RUN` items in [docs/qa-matrix.md](docs/qa-matrix.md) remain
  **NOT RUN** and a release blocker for 1.0.
- **Windows packages are unsigned:** no code-signing certificate is configured,
  so SmartScreen may warn about an unknown publisher. Signing requires a real
  code-signing certificate on a Windows build host (or a configured
  `signCommand`); steps are documented in
  [docs/windows-packaging.md](docs/windows-packaging.md). Never treat an
  unsigned package as signed.
- **Linux release build baseline:** the T-704 verification packages were built
  on Fedora 44 at pre-release version `0.1.0` and require glibc 2.39
  (Ubuntu 24.04+); they are stale verification artifacts and not 1.0 release
  packages. Rebuild final `1.0.0` packages on Ubuntu 22.04 (glibc 2.35) or an
  equivalent oldest supported baseline before publishing 1.0 Linux artifacts
  for Ubuntu 22.04+.
- **yt-dlp JS runtime:** recent `yt-dlp` warns when no supported JavaScript
  runtime is found; install Deno on `PATH` for full format availability.
  Fetchly does not separately detect/display this warning.
- **Built-in updates need signed published releases:** the updater checks
  GitHub Releases and requires explicit approval plus valid signature and
  signed-version verification before installing. No signed releases exist yet,
  the `.github/workflows/release.yml` workflow has not been run, and the real
  installed-app update end-to-end test on Windows/Ubuntu 22.04 remains manual
  release QA. External `yt-dlp`/`FFmpeg` are not updated by the app. See
  [docs/updater.md](docs/updater.md).
- **No live downloads, MP3, subtitles, proxies, accounts, or macOS in v1.** No
  bypass of DRM, paywalls, logins, cookies, or age/geo/sign-in restrictions.
- **Persistence nuances:** queued jobs from a previous session do not
  auto-start after relaunch (pause and resume them); an all-skipped playlist
  start has no persistent group card after restart; playlist downloads are
  limited to the first 1,000 entries; search returns up to 10 results.
- **Packaged docs:** Linux `.deb` and AppImage packages bundle the About
  documentation resources at the exact paths `open_document` expects; the same
  `tauri.conf.json` resource map is configured for Windows packaging (T-703),
  where the Tauri resource directory is the executable folder. Verify bundled
  document opening in the built Windows package during release QA. If a
  document is missing, the About page shows a safe notice instead of failing.

For full details and the current execution status, see
[docs/PROGRESS.md](docs/PROGRESS.md).

## Documentation

- [CHANGELOG.md](CHANGELOG.md) — release history, 1.0.0 feature summary, and
  known limitations
- [docs/release-notes-1.0.md](docs/release-notes-1.0.md) — Fetchly 1.0 release
  notes, install/engine requirements, verification status, and remaining
  release checklist (platform packaging/QA blockers)
- [docs/user-guide.md](docs/user-guide.md) — step-by-step usage: search, watch,
  single/playlist download, queue, library, settings, About/diagnostics,
  updates, notifications, privacy, troubleshooting, known issues
- [docs/updater.md](docs/updater.md) — signed updater architecture, signing
  key policy and GitHub secrets, release workflow, approval flow, limitations,
  and manual update-test checklist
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
- [docs/windows-packaging.md](docs/windows-packaging.md) — Windows bundle
  configuration (WebView2 bootstrapper, NSIS/MSI), build prerequisites and
  commands, signing/SmartScreen notes, configuration validation results, and
  the clean Windows verification checklist (Windows packages not yet built)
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
