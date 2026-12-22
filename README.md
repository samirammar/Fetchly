# Fetchly

Fetchly is a lightweight, local-first desktop app for **public YouTube
content** (YouTube only). It plays videos through YouTube's official embedded
player, downloads single videos or full/partial playlists with externally
installed [`yt-dlp`](https://github.com/yt-dlp/yt-dlp) and
[`FFmpeg`](https://ffmpeg.org/), manages a persistent download queue, and
keeps a local library of completed downloads with in-app playback.

Built with **Tauri 2** (Rust core) + **Leptos 0.8** (CSR Rust/WASM) + **Trunk**
+ organized CSS + SQLite (`sqlx`). No Node.js, Vite, React, or Tailwind.

> **Status:** **Fetchly `1.0.1` is the current patch version (2026-12-22);
> signed `1.0.1` packages are pending build/publication.** Version `1.0.1`
> fixes two Linux packaging defects found in the published `v1.0.0` package:
> Linux production embedded-player origin error 153 (now served from a real
> loopback HTTP origin via `tauri-plugin-localhost`, resolving Open Decision
> #6) and the AppImage inherited environment breaking external
> `yt-dlp`/`FFmpeg` (sanitized external-engine child environment). See
> [CHANGELOG.md](CHANGELOG.md) and
> [docs/release-notes-1.0.md](docs/release-notes-1.0.md). **The latest
> published release remains
> [v1.0.0](https://github.com/samirammar/Fetchly/releases/tag/v1.0.0)**
> (`2026-12-22`, release workflow run `50962508337` **success**): signed
> updater Linux `.deb`/AppImage built on Ubuntu 22.04 (glibc 2.35 baseline) and
> Windows NSIS/MSI installers (Windows installers are **unsigned
> Authenticode** — expect a SmartScreen warning). The live updater manifest at
> `https://github.com/samirammar/Fetchly/releases/latest/download/latest.json`
> still reports `version: "1.0.0"` (3,898 B, SHA-256
> `ce2ae746a48f39017d0185fc5feb379d8fc7d44c089ceeab330560d59172200c`; all six
> platform entries) until `1.0.1` is published. Implementation through Phase 6
> and T-801 (signed, approval-gated auto-updates) is complete and verified
> offline; the ignored local `target/` `0.1.0` Fedora 44 bundles from T-704 are
> stale verification builds and not release artifacts, and the `1.0.0` Linux
> packages have the two defects fixed in `1.0.1`. **Remaining release QA
> (T-706 resumed/in progress, Gate G7 open):** build/publish signed `1.0.1`
> packages + updated `latest.json`; retest packaged Linux WebView playback and
> a real AppImage download; clean-machine Windows/Ubuntu installed-package
> manual QA; real installed-app update from `1.0.0` to `1.0.1` once published;
> Windows Authenticode signing decision/SmartScreen; and Windows WebView2
> playback verification. See [Known limitations](#known-limitations),
> [docs/release-notes-1.0.md](docs/release-notes-1.0.md), and
> [docs/PROGRESS.md](docs/PROGRESS.md).

## Download

### Current patch (`1.0.1`, packages pending publication)

Version `1.0.1` is bumped in the workspace crates, `Cargo.lock`, and
`src-tauri/tauri.conf.json`. **Signed `1.0.1` packages, tag `v1.0.1`, and the
updated `latest.json` have not been published yet**; expected artifact names
are `Fetchly_1.0.1_amd64.deb`, `Fetchly_1.0.1_amd64.AppImage`,
`Fetchly_1.0.1_x64-setup.exe`, `Fetchly_1.0.1_x64_en-US.msi`, their `.sig`
files, and `latest.json` (no sizes/SHA-256 fabricated). Build from source as
below, or update from the published `1.0.0` app through **About → Updates**
once the `1.0.1` release is published (the updater dialog does not depend on
embedded YouTube playback; real installed-app updater e2e `1.0.0` → `1.0.1`
remains manual QA).

### Published `1.0.0` artifacts (historical; Linux superseded by `1.0.1`)

Download all assets from
<https://github.com/samirammar/Fetchly/releases/tag/v1.0.0>:

- Linux (built on GitHub Actions `ubuntu-22.04`, glibc 2.35 baseline;
  **historical — these packages have the two defects fixed in `1.0.1`**):
  `Fetchly_1.0.0_amd64.deb` (8,976,754 B), `Fetchly_1.0.0_amd64.AppImage`
  (87,022,072 B), and their `.sig` files.
- Windows (built on `windows-latest`, unsigned Authenticode; current published
  Windows build pending `1.0.1` publication):
  `Fetchly_1.0.0_x64-setup.exe` (6,397,269 B),
  `Fetchly_1.0.0_x64_en-US.msi` (7,868,416 B), and their `.sig` files.
- Updater manifest (`1.0.0`): `latest.json` (3,898 B, SHA-256
  `ce2ae746a48f39017d0185fc5feb379d8fc7d44c089ceeab330560d59172200c`), served
  live at
  `https://github.com/samirammar/Fetchly/releases/latest/download/latest.json`
  until the `1.0.1` release workflow updates it. Exact per-asset SHA-256
  checksums for `1.0.0` and release/CI evidence are in
  [docs/release-notes-1.0.md](docs/release-notes-1.0.md#install). `yt-dlp` and
  `FFmpeg` remain external user-installed tools.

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

Current source builds for version `1.0.1` on x86_64 produce the expected
artifacts below (**signed `1.0.1` packages are pending build/publication**;
no `1.0.1` sizes/SHA-256 are fabricated):

- `Fetchly_1.0.1_amd64.deb`
- `Fetchly_1.0.1_amd64.AppImage`
- Source builds produce `target/release/bundle/deb/Fetchly_1.0.1_amd64.deb`
  and `target/release/bundle/appimage/Fetchly_1.0.1_amd64.AppImage`.

The previously published `1.0.0` Linux artifacts (`Fetchly_1.0.0_amd64.deb`
8,976,754 B, `Fetchly_1.0.0_amd64.AppImage` 87,022,072 B, built on
`ubuntu-22.04` by release workflow run `50962508337`) are **historical**: they
have the Linux production embedded-origin error 153 and AppImage engine
environment defects fixed in `1.0.1` (see
[Known limitations](#known-limitations)) and are superseded for Linux once
`1.0.1` packages are published.

**Install and run (for a `1.0.1` source build or once `1.0.1` packages are
published):**

```bash
# Debian/Ubuntu package (apt resolves declared dependencies)
sudo apt install ./target/release/bundle/deb/Fetchly_1.0.1_amd64.deb
fetchly                  # or launch Fetchly from the desktop menu
sudo apt remove fetchly

# AppImage (no system install)
chmod +x target/release/bundle/appimage/Fetchly_1.0.1_amd64.AppImage
./target/release/bundle/appimage/Fetchly_1.0.1_amd64.AppImage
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
`--appimage-extract-and-run`. AppImages are not signed in v1.0. **`1.0.1`
external-engine environment fix:** `1.0.0` AppImages exported AppImage runtime
variables (`APPDIR`, `PYTHONHOME`, `LD_LIBRARY_PATH`, etc.) and mount `PATH`
entries to child processes, breaking system `yt-dlp`/`FFmpeg`; `1.0.1`
sanitizes those variables/`PATH` entries for external engine child processes
while preserving unrelated environment and non-AppImage environments.

**Linux production embedded-player origin (`1.0.1`):** Linux production builds
do not use `tauri://localhost`; they serve the embedded Trunk frontend over a
real loopback HTTP origin (`http://127.0.0.1:<ephemeral port>/`) via the
official `tauri-plugin-localhost` 2.4.0 (Linux-target dependency) bound
strictly to `127.0.0.1`. The committed `tauri.conf.json` window uses
`"create": false` and is created in setup with the real loopback origin as the
window URL/runtime app URL (dev/Windows keep their existing URLs). The runtime
remote capability mirrors `capabilities/default.json` least-privilege
permissions and is scoped to the exact origin; CSP is unchanged and no origin
is spoofed. The unauthenticated loopback server serves only embedded public
frontend assets (no filesystem/download data/secrets); IPC remains ACL-gated.
See [docs/linux-packaging.md](docs/linux-packaging.md).

> **Release build baseline:** AppImages do not bundle glibc, and both packages
> depend on the build host's C library baseline. The published `1.0.0`
> `.deb`/AppImage were built by `.github/workflows/release.yml` on the
> `ubuntu-22.04` runner (glibc 2.35 baseline), so they resolve the earlier T-704
> Fedora 44 GLIBC_2.39 limitation; the ignored local `Fetchly_0.1.0_*` bundles
> remain stale verification artifacts. The pending `1.0.1` packages should
> likewise be built on Ubuntu 22.04 (or an equivalent oldest supported
> baseline); clean-machine Ubuntu QA remains **NOT RUN**. See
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

Current version `1.0.1` on x64 (source builds; **signed `1.0.1` packages are
pending build/publication** — no `1.0.1` sizes/SHA-256 are fabricated):

- In this Cargo workspace (target directory at the repository root):
  - `target/release/bundle/nsis/Fetchly_1.0.1_x64-setup.exe`
  - `target/release/bundle/msi/Fetchly_1.0.1_x64_en-US.msi`
- Equivalent path in a standalone `src-tauri`-only Tauri layout:
  - `src-tauri/target/release/bundle/nsis/Fetchly_1.0.1_x64-setup.exe`
  - `src-tauri/target/release/bundle/msi/Fetchly_1.0.1_x64_en-US.msi`

Previously published `1.0.0` artifacts on x64 (built by release workflow run
`50962508337` on `windows-latest`, **unsigned Authenticode**; sizes/SHA-256 in
[docs/release-notes-1.0.md](docs/release-notes-1.0.md#install)) remain the
current published Windows build pending `1.0.1` publication:
`Fetchly_1.0.0_x64-setup.exe` (6,397,269 B) and
`Fetchly_1.0.0_x64_en-US.msi` (7,868,416 B).

**Install and run (for a `1.0.1` source build or once `1.0.1` packages are
published; substitute `1.0.0` filenames for the currently published release):**

```powershell
# NSIS per-user installer (no admin needed; installs to %LOCALAPPDATA%\Fetchly)
.\target\release\bundle\nsis\Fetchly_1.0.1_x64-setup.exe

# MSI per-machine installer (requires administrator elevation)
msiexec /i .\target\release\bundle\msi\Fetchly_1.0.1_x64_en-US.msi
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
   `http://tauri.localhost` is expected, and Windows playback is unverified;
   Linux production 1.0.1+ uses a loopback HTTP origin, not `tauri://localhost`).
5. Download a short public video (`jNQXAC9IVRw` 360p) and a short playlist
   entry; verify progress, files, pause/resume/cancel process cleanup, Library
   indexing, local playback via `http://fetchly-media.localhost` with
   seeking/audio/fullscreen, and delete/reveal.
6. Verify About/bundled docs (no repository present), notifications, pickers,
   clipboard diagnostics, logs folder opener, EN/AR switch + RTL, themes, and
   sanitized logs; record all results in
   [docs/qa-matrix.md](docs/qa-matrix.md) Windows columns.

> **Windows verification status:** the current config is version `1.0.1`
> (packages pending build/publication); published `Fetchly_1.0.0_x64-setup.exe`
> (6,397,269 B) and `Fetchly_1.0.0_x64_en-US.msi` (7,868,416 B) were built on
> GitHub Actions `windows-latest` by release workflow run `50962508337` and
> published in the
> [v1.0.0 GitHub Release](https://github.com/samirammar/Fetchly/releases/tag/v1.0.0);
> they are **unsigned Authenticode** (SmartScreen warning may appear). Earlier
> static validation covered JSON/schema checks, `cargo check`, `csp_config`
> 4/4, fmt/clippy, core suite, icons/resources, and
> `cargo tauri inspect wix-upgrade-code`. **No clean-machine Windows
> install/launch/playback/download/uninstall QA has been run** in this headless
> environment (`WIN NOT RUN` in [docs/qa-matrix.md](docs/qa-matrix.md) §9), and
> the signing decision remains pending — verify on a real Windows x64 machine
> before T-706/Gate G7 closure. See
> [docs/windows-packaging.md](docs/windows-packaging.md).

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
(containing the signatures) to the GitHub Release, and requires the repository
secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`
(never stored in the repo). It ran **successfully** as run `50962508337`
(2026-12-22) and published
[v1.0.0](https://github.com/samirammar/Fetchly/releases/tag/v1.0.0) with all
signed Linux/Windows artifacts, `.sig` files, and the live `latest.json`
manifest; the first attempt `50958117223` failed on a trailing newline in the
password secret, fixed by commit `7a119fe` normalizing CR/LF before build.
The `1.0.1` patch version is prepared; its signed packages and updated
`latest.json` are **pending build/publication** through this workflow (no
`v1.0.1` run/artifacts exist yet). Signing key policy, release steps,
verification evidence, and limits are in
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
update after you explicitly approve it. No telemetry is sent. On Linux
production builds (`1.0.1`+), a local loopback HTTP server bound only to
`127.0.0.1` serves the embedded app frontend assets to the WebView so the
official YouTube embed receives a genuine HTTP origin; it exposes no
filesystem/download data or secrets, and IPC remains ACL-gated.

## Known limitations

- **External engines required:** `yt-dlp` and `FFmpeg` are not bundled and
  there is no in-app installation/update. The `1.0.0` Linux AppImage inherited
  AppImage runtime variables (`PYTHONHOME`, `LD_LIBRARY_PATH`, etc.) into
  external engine child processes, breaking system `yt-dlp`/`FFmpeg`; fixed in
  `1.0.1` via environment sanitization in `process_runner` (packaged AppImage
  retest pending).
- **Production Linux embedded player origin (resolved in `1.0.1`
  implementation; package pending):** `1.0.0` Linux packages served the
  frontend from `tauri://localhost`, which YouTube rejects with error 153.
  `1.0.1` Linux production builds serve the embedded frontend over a real
  loopback HTTP origin (`http://127.0.0.1:<ephemeral port>/`) via
  `tauri-plugin-localhost` 2.4.0 bound strictly to `127.0.0.1`, passing the
  genuine origin without spoofing (CSP unchanged; public frontend assets only;
  IPC ACL-gated). Open Decision #6 is resolved by this implementation; real
  packaged Linux WebView playback retest on `1.0.1` is still pending. On
  Windows, WebView2's production origin is expected to be
  `http://tauri.localhost` (handled by the player bridge policy), but embedded
  playback has **not** been verified on real Windows; this is part of Windows
  release QA.
- **Manual platform QA is still pending:** automated tests are offline; real
  Windows/Linux WebView playback, native pickers, clipboard, OS file-manager
  actions, OS notifications, and local media decoding/seeking/fullscreen are
  checked during manual release QA. The published `1.0.0` Linux `.deb`/AppImage
  were built on GitHub Actions `ubuntu-22.04` (glibc 2.35 baseline — the
  `1.0.0` packages themselves have the two Linux defects fixed in `1.0.1`) and
  the Windows NSIS/MSI installers on `windows-latest` (see
  [docs/release-notes-1.0.md](docs/release-notes-1.0.md) for sizes/SHA-256);
  `1.0.1` packages are pending build/publication. Clean-machine
  install/launch/playback/download/uninstall QA on Windows and Ubuntu 22.04
  remains **NOT RUN** (`WIN NOT RUN`/`GUI NOT RUN` in
  [docs/qa-matrix.md](docs/qa-matrix.md)) and is a remaining blocker for T-706
  and Gate G7.
- **Windows packages are unsigned Authenticode:** no code-signing certificate is
  configured, so the published `1.0.0` NSIS/MSI installers may trigger a
  SmartScreen "Unknown publisher" warning (updater `.sig` files are independent
  minisign signatures); this remains the case unless a certificate signing path
  is applied or unsigned behavior is explicitly accepted. Signing requires a
  real code-signing certificate on a Windows build host (or a configured
  `signCommand`) or an explicit decision to accept and document unsigned
  behavior; steps are in [docs/windows-packaging.md](docs/windows-packaging.md).
  Never treat an unsigned package as signed.
- **Linux release build baseline resolved via release workflow:** the T-704
  verification packages built locally on Fedora 44 at `0.1.0` required
  glibc 2.39 (Ubuntu 24.04+) and remain stale non-release artifacts. The
  published `Fetchly_1.0.0_amd64.deb` and `Fetchly_1.0.0_amd64.AppImage` were
  built on GitHub Actions `ubuntu-22.04` (glibc 2.35 baseline) in release run
  `50962508337`; the pending `1.0.1` Linux packages should be built on the same
  baseline. Clean-machine Ubuntu 22.04/24.04 install/playback/uninstall QA is
  still **NOT RUN**.
- **yt-dlp JS runtime:** recent `yt-dlp` warns when no supported JavaScript
  runtime is found; install Deno on `PATH` for full format availability.
  Fetchly does not separately detect/display this warning.
- **Built-in updates are published; `1.0.1` still needs publication and
  installed-app update remains manual QA:** the signed `v1.0.0` release and
  live `latest.json` are published and the updater requires explicit approval
  plus valid signature and signed-version verification before installing; About
  → Updates can install a newer signed release (such as `1.0.1` once published)
  after confirmation. Only `v1.0.0` is published as of 2026-12-22, so the real
  installed-app update from `1.0.0` to `1.0.1` on Windows/Ubuntu 22.04 remains
  **NOT RUN** manual release QA. External `yt-dlp`/`FFmpeg` are not updated by
  the app. See [docs/updater.md](docs/updater.md).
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

- [CHANGELOG.md](CHANGELOG.md) — release history: pending `1.0.1` Linux fixes
  (loopback origin, AppImage engine environment) plus published `1.0.0`
  feature summary/checksums and known limitations
- [docs/release-notes-1.0.md](docs/release-notes-1.0.md) — `1.0.1` patch notes
  (what broke in `1.0.0` Linux packages, fixes, local verification, pending
  publication/manual QA) and the historical published `1.0.0` release record
  with artifact sizes/SHA-256, install/engine requirements, verification and
  GitHub release/CI evidence, and remaining manual-QA checklist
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
  configuration (including `1.0.1` loopback HTTP origin and AppImage engine
  environment sanitization), build prerequisites, deb/AppImage runtime
  dependencies, package contents, verification results, and `1.0.1` package/QA
  status
- [docs/windows-packaging.md](docs/windows-packaging.md) — Windows bundle
  configuration (WebView2 bootstrapper, NSIS/MSI), build prerequisites and
  commands, signing/SmartScreen notes, published `1.0.0` release artifacts
  (unsigned Authenticode), `1.0.1` pending status, configuration validation
  results, and the clean Windows verification checklist (Windows manual QA not
  yet run)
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
