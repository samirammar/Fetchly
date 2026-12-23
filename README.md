# Fetchly

Fetchly is a lightweight, local-first desktop app for **YouTube only**. It
plays videos through YouTube's official embedded player, supports optional
official Google/YouTube sign-in to view **and download** authorized private,
unlisted, channel-membership, or YouTube Premium content, downloads public
single videos or full/partial playlists with externally installed
[`yt-dlp`](https://github.com/yt-dlp/yt-dlp) and
[`FFmpeg`](https://ffmpeg.org/), manages a persistent download queue, and
keeps a local library of completed downloads with in-app playback. Private and
authenticated-only content works through the normal quality dialog and queue
only when your signed-in account is entitled to access it.

Built with **Tauri 2** (Rust core) + **Leptos 0.8** (CSR Rust/WASM) + **Trunk**
+ organized CSS + SQLite (`sqlx`). No Node.js, Vite, React, or Tailwind.

> **Status:** **Fetchly `1.0.3` is the current published release (2026-12-23).**
> GitHub Release
> [v1.0.3](https://github.com/samirammar/Fetchly/releases/tag/v1.0.3)
> (published `2026-12-23T04:17:55Z`, not draft/prerelease; annotated tag
> `v1.0.3` tag object `cb6cea98…` → commit
> `e3c62989e2778fd3656a9b46d2f86edc530a5097`) was built by release workflow
> run `51244566696` **success** (Linux on `ubuntu-22.04`, Windows on
> `windows-latest`; Windows installers are **unsigned Authenticode** — expect a
> SmartScreen warning). Version `1.0.3` fixes single-video download titles:
> `download_start_single` resolves metadata through the configured `yt-dlp`
> before queueing (public-first with the existing authorized-session retry),
> persists the real title/channel/duration, and rejects live, scheduled,
> unavailable, metadata-mismatched, and metadata-failed starts safely before
> creating a job (UI IPC payload remains `{videoIdOrUrl, preset}` only). It
> includes the `1.0.2` brand mark, modern light/dark/RTL UI refresh with
> branded splash and fixed shell/scroll behavior, authenticated YouTube support
> (private/unlisted, channel-membership/Premium viewing and downloads, sidebar
> account card), and library improvements (playlist titles, Linux loopback
> media server, Play in OS default player). The live updater manifest at
> `https://github.com/samirammar/Fetchly/releases/latest/download/latest.json`
> now reports `version: "1.0.3"` (`pub_date: "2026-12-23T04:25:03.945Z"`,
> 3,898 B, SHA-256
> `35af1e5bbeec53728344cf665cfebb94d15739da365ff7a2071ebbf325d8a1fb`, all six
> platform entries), so a published `1.0.0`, `1.0.1`, or `1.0.2` app can check
> and approve the update to `1.0.3`. **Remaining manual QA (NOT RUN; T-706
> `🔄 In progress`, Gate G7 open):** real packaged Linux WebView YouTube
> playback and authenticated/private flow retest, real `1.0.3` AppImage UI
> download with system `yt-dlp`/`FFmpeg`, clean-machine Windows 10/11 and
> Ubuntu 22.04/24.04 installed-package QA, real installed-app update
> `1.0.0`/`1.0.1`/`1.0.2` → `1.0.3` via the live `latest.json`, Windows WebView2
> playback, and Windows Authenticode signing decision/SmartScreen.
> Implementation through Phase 6 and T-801 (signed, approval-gated
> auto-updates) is complete and verified offline; the ignored local `target/`
> `0.1.0` Fedora 44 bundles from T-704 remain stale verification builds and
> not release artifacts. See [CHANGELOG.md](CHANGELOG.md),
> [docs/release-notes-1.0.md](docs/release-notes-1.0.md), and
> [docs/PROGRESS.md](docs/PROGRESS.md).

## Download

### Current release (`1.0.3`, published 2026-12-23)

Download all assets from
<https://github.com/samirammar/Fetchly/releases/tag/v1.0.3> (download URL
prefix `https://github.com/samirammar/Fetchly/releases/download/v1.0.3/`). All
nine assets from release workflow run `51244566696` (**success**) were
verified:

| Asset | Bytes | SHA-256 |
|---|---:|---|
| `Fetchly_1.0.3_amd64.AppImage` | 87,652,856 | `e75e4d277b82741808d352313d7ea7a730d9ca15ec1d8d3a8f98546ccbc8d40a` |
| `Fetchly_1.0.3_amd64.AppImage.sig` | 436 | `93a9ca237f80211888c555634c3cf7b04bfb3a939666ec1457c4684b17554f98` |
| `Fetchly_1.0.3_amd64.deb` | 9,681,912 | `cd80fb64636d45d1590d1ad532e39236bd3366753ec683f9dbc9cf2f8ef3b991` |
| `Fetchly_1.0.3_amd64.deb.sig` | 432 | `bdf9f00d16eaef1a48a89f2896f00b3d894c6460f5f9c65177e779eaa77fe7e6` |
| `Fetchly_1.0.3_x64-setup.exe` | 6,463,005 | `e004e6e6713a2cda6de3bbcf47e8836a26863b96fa1cac37d7ecfebf215e11f3` |
| `Fetchly_1.0.3_x64-setup.exe.sig` | 436 | `5bb268764548db5beecc88da9c54c06c7c498cfc1570b80513fad3d7361d76f5` |
| `Fetchly_1.0.3_x64_en-US.msi` | 7,974,912 | `ddf010f63ed52e80403a2ebfabcb00abd824f213c1ea9ba2f39012cb7148ed08` |
| `Fetchly_1.0.3_x64_en-US.msi.sig` | 436 | `20eaa44365c85a100fc245f00fbdeae1d2896d8eb4b2f83afbbf6ea381f50ae6` |
| `latest.json` | 3,898 | `35af1e5bbeec53728344cf665cfebb94d15739da365ff7a2071ebbf325d8a1fb` |

The live updater manifest at
`https://github.com/samirammar/Fetchly/releases/latest/download/latest.json`
reports `version: "1.0.3"`, `pub_date: "2026-12-23T04:25:03.945Z"`, with all
six platform entries (`linux-x86_64`, `linux-x86_64-appimage`,
`linux-x86_64-deb`, `windows-x86_64`, `windows-x86_64-nsis`,
`windows-x86_64-msi`). Windows installers remain **unsigned Authenticode**
(expect a SmartScreen warning; the `.sig` files sign updater artifacts only).
A published `1.0.0`/`1.0.1`/`1.0.2` app can check and approve the update to
`1.0.3` through **About → Updates**; the real installed-app updater e2e remains
manual QA (**NOT RUN**). Exact per-asset SHA-256 checksums and release/CI
evidence are in [docs/release-notes-1.0.md](docs/release-notes-1.0.md#install).
`yt-dlp` and `FFmpeg` remain external user-installed tools.

### Historical published `1.0.2` artifacts

Download all `1.0.2` assets from
<https://github.com/samirammar/Fetchly/releases/tag/v1.0.2>. The `1.0.2` patch
(tag `v1.0.2` → commit `81c2d6d5`; release workflow run `51218809846`
**success**) added the brand mark, modern UI refresh, authenticated YouTube
support, and library improvements. Per-asset SHA-256 checksums are recorded in
[docs/release-notes-1.0.md](docs/release-notes-1.0.md#published-102-artifacts-verified-2026-12-23).

### Historical published `1.0.1` artifacts

Download all `1.0.1` assets from
<https://github.com/samirammar/Fetchly/releases/tag/v1.0.1>. Linux packages
(tag `v1.0.1` → commit `d7564c3`) fixed the loopback HTTP player origin
(error 153) and AppImage engine environment; Windows MSI/NSIS installers are
unsigned Authenticode. Release workflow run `51072104013` **success**;
per-asset SHA-256 checksums are recorded in
[docs/release-notes-1.0.md](docs/release-notes-1.0.md#published-101-artifacts-verified-2026-12-22).

### Historical published `1.0.0` artifacts (superseded for Linux)

Download all `1.0.0` assets from
<https://github.com/samirammar/Fetchly/releases/tag/v1.0.0>:

- Linux (built on GitHub Actions `ubuntu-22.04`, glibc 2.35 baseline;
  **historical — these packages have the two defects fixed in `1.0.1`**):
  `Fetchly_1.0.0_amd64.deb` (8,976,754 B), `Fetchly_1.0.0_amd64.AppImage`
  (87,022,072 B), and their `.sig` files.
- Windows (built on `windows-latest`, unsigned Authenticode; superseded by
  later releases): `Fetchly_1.0.0_x64-setup.exe` (6,397,269 B),
  `Fetchly_1.0.0_x64_en-US.msi` (7,868,416 B), and their `.sig` files.
- Updater manifest (`1.0.0` historical): `latest.json` (3,898 B, SHA-256
  `ce2ae746a48f39017d0185fc5feb379d8fc7d44c089ceeab330560d59172200c`) was
  served at the `v1.0.0` release; the live endpoint now serves the current
  `1.0.3` manifest above.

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
  channel), playlist filter showing stored playlist titles (ID fallback), card
  playlist-title badges, missing-file badges, refresh/verify, **Play** (opens
  the verified file in the operating system's default video player; the UI
  sends only the library record ID and the core validates containment before
  launching), **Open folder**, and confirmed **Delete** (file permanently or
  record-only when missing).
- **Settings:** optional **YouTube account** card (official Google/YouTube
  sign-in window for authorized private/membership viewing/downloading,
  disconnect clears local browsing data), sidebar account card with
  sign-in/sign-out controls, the signed-in account's YouTube display name
  (generic fallback), and connection time, download folder
  picker/reset, default quality, concurrency, notifications toggle, external
  yt-dlp/FFmpeg path overrides with engine status and refresh, language
  (English/العربية), and theme (System/Light/Dark). Changes apply live after
  saving.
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
  telemetry, no cloud sync, no remote logging. The optional YouTube sign-in
  session stays only in the app's restricted local WebView data store. The
  account card shows the signed-in account's YouTube display name, fetched
  with the app's own session cookies in memory from YouTube's fixed account
  menu endpoint; only that sanitized display name plus the connection
  flag/time are stored in local SQLite (never email, channel handle, avatar,
  cookies, or tokens). For authorized private downloads, Fetchly may hand this
  app's own session to its local `yt-dlp` process through a temporary `0600`
  cookie jar that is deleted right after the job; it never imports external
  browser cookies, never logs credentials/tokens, never stores cookies in
  SQLite, and never sends auth data to project servers. Public content is tried without cookies first; only when
  authenticated extraction is required may `yt-dlp` fetch its official
  hash-verified JavaScript challenge-solver component from `yt-dlp/ejs` GitHub
  Releases and cache it locally. Update checks contact only GitHub Releases
  over HTTPS and nothing is installed without your approval.

**Out of scope / rejected in v1:** live-stream downloads, downloading
content you are not authorized to access or members-only/age/geo-restricted
content without legitimate entitlement, DRM/paywall/login-wall/cookie bypass,
MP3 conversion, subtitle downloads, custom filename templates, proxies, cloud
sync, non-YouTube platforms, macOS, and silent/automatic updates without user
approval. Optional official Google/YouTube sign-in allows authorized
private/unlisted, channel-membership, and YouTube Premium content the account
is entitled to access to be viewed and downloaded through the normal flow;
external browser cookie extraction and `--cookies-from-browser` are never used.
See [docs/usage-policy.md](docs/usage-policy.md).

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
- Supported **JavaScript runtime** for `yt-dlp` (Deno recommended; Node, Bun,
  and QuickJS are also recognized when on `PATH`). Recent `yt-dlp` uses it
  (plus its official `yt-dlp/ejs` challenge-solver script) for authenticated
  private/unlisted extraction; Fetchly enables installed runtimes and permits
  the official hash-verified solver download from GitHub Releases only on
  authenticated runs. Public content works without it.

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

Current version `1.0.3` on x86_64 is **published** (2026-12-23, release
workflow run `51244566696` **success** on `ubuntu-22.04`, glibc 2.35 baseline):
`Fetchly_1.0.3_amd64.deb` (9,681,912 B) and `Fetchly_1.0.3_amd64.AppImage`
(87,652,856 B), with `.sig` files and exact SHA-256 hashes in
[docs/release-notes-1.0.md](docs/release-notes-1.0.md#install). Source builds
produce the same-named artifacts under `target/release/bundle/deb/` and
`target/release/bundle/appimage/`.

The previously published `1.0.0` Linux artifacts (`Fetchly_1.0.0_amd64.deb`
8,976,754 B, `Fetchly_1.0.0_amd64.AppImage` 87,022,072 B, built on
`ubuntu-22.04` by release workflow run `50962508337`) are **historical**: they
have the Linux production embedded-origin error 153 and AppImage engine
environment defects fixed in published `1.0.1` (see
[Known limitations](#known-limitations)). The published `1.0.1` AppImage passed
a loopback HTTP server smoke (strict-CSP HTML 200 + WASM `200 application/wasm`);
real packaged `1.0.3` AppImage UI download/playback QA remains **NOT RUN**.

**Install and run (published `1.0.3` artifacts, or substitute the
`target/release/bundle/...` source-build paths):**

```bash
# Debian/Ubuntu package (apt resolves declared dependencies)
sudo apt install ./Fetchly_1.0.3_amd64.deb
fetchly                  # or launch Fetchly from the desktop menu
sudo apt remove fetchly

# AppImage (no system install)
chmod +x Fetchly_1.0.3_amd64.AppImage
./Fetchly_1.0.3_amd64.AppImage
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
> depend on the build host's C library baseline. The published `1.0.3` (and
> historical `1.0.0`–`1.0.2`) `.deb`/AppImage were built by `.github/workflows/release.yml`
> on the `ubuntu-22.04` runner (glibc 2.35 baseline), so they resolve the earlier
> T-704 Fedora 44 GLIBC_2.39 limitation; the ignored local `Fetchly_0.1.0_*`
> bundles remain stale verification artifacts. Clean-machine Ubuntu QA remains
> **NOT RUN**. See [docs/linux-packaging.md](docs/linux-packaging.md) §5.

`yt-dlp`, `FFmpeg`, and JavaScript runtimes (Deno/Node/Bun/QuickJS) are **not bundled** in either package;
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
- External `yt-dlp`, `FFmpeg`, and JavaScript runtimes (Deno/Node/Bun/QuickJS) are **not** build dependencies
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

Current version `1.0.3` on x64 is **published** (2026-12-23, release workflow
run `51244566696` **success** on `windows-latest`, **unsigned Authenticode**):

- `Fetchly_1.0.3_x64-setup.exe` — **6,463,005 B**, SHA-256
  `e004e6e6713a2cda6de3bbcf47e8836a26863b96fa1cac37d7ecfebf215e11f3`
- `Fetchly_1.0.3_x64_en-US.msi` — **7,974,912 B**, SHA-256
  `ddf010f63ed52e80403a2ebfabcb00abd824f213c1ea9ba2f39012cb7148ed08`

Updater signatures (`Fetchly_1.0.3_x64-setup.exe.sig` 436 B, SHA-256
`5bb268764548db5eecc88da9c54c06c7c498cfc1570b80513fad3d7361d76f5`;
`Fetchly_1.0.3_x64_en-US.msi.sig` 436 B, SHA-256
`20eaa44365c85a100fc245f00fbdeae1d2896d8eb4b2f83afbbf6ea381f50ae6`), all
release hashes, and historical `1.0.0`–`1.0.2` artifacts are in
[docs/release-notes-1.0.md](docs/release-notes-1.0.md#install). Source builds
produce the same-named installers under
`target/release/bundle/nsis/` and `target/release/bundle/msi/` in this
workspace (or `src-tauri/target/release/bundle/{nsis,msi}/` in a standalone
Tauri layout).

Previously published `1.0.2` artifacts on x64 (built by release workflow run
`51218809846` on `windows-latest`, **unsigned Authenticode**):
`Fetchly_1.0.2_x64-setup.exe` (6,460,599 B) and
`Fetchly_1.0.2_x64_en-US.msi` (7,970,816 B). Earlier `1.0.1`/`1.0.0` artifacts
also remain historical release evidence.

**Install and run (published `1.0.3` installers, or substitute the
`target\release\bundle\...` source-build paths):**

```powershell
# NSIS per-user installer (no admin needed; installs to %LOCALAPPDATA%\Fetchly)
.\Fetchly_1.0.3_x64-setup.exe

# MSI per-machine installer (requires administrator elevation)
msiexec /i .\Fetchly_1.0.3_x64_en-US.msi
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
   install `yt-dlp`/`FFmpeg` and a JavaScript runtime (Deno/Node/Bun), refresh engine cards, verify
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

> **Windows verification status:** the current published `1.0.3` installers
> (`Fetchly_1.0.3_x64-setup.exe` 6,463,005 B and
> `Fetchly_1.0.3_x64_en-US.msi` 7,974,912 B) were built on GitHub Actions
> `windows-latest` by release workflow run `51244566696` and published in the
> [v1.0.3 GitHub Release](https://github.com/samirammar/Fetchly/releases/tag/v1.0.3);
> historical `1.0.2`, `1.0.1`, and `1.0.0` installers remain in their releases.
> The installers are **unsigned Authenticode** (SmartScreen warning may appear).
> Earlier static validation covered JSON/schema checks, `cargo check`,
> `csp_config` 4/4, fmt/clippy, core suite, icons/resources, and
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
signed Linux/Windows artifacts, `.sig` files, and its `latest.json` manifest;
the first attempt `50958117223` failed on a trailing newline in the password
secret, fixed by commit `7a119fe` normalizing CR/LF before build. It later ran
**successfully** as run `51072104013` and published
[v1.0.1](https://github.com/samirammar/Fetchly/releases/tag/v1.0.1) (Linux job
on `ubuntu-22.04` 13:40:47→13:51:25 UTC, Windows job on `windows-latest`
13:51:28→13:57:32 UTC; annotated tag `v1.0.1` → commit `d7564c34`; published
`2026-12-22T13:51:00Z`) with signed Linux/Windows artifacts, `.sig` files, and
the updated live `latest.json` (`version: "1.0.1"`, `pub_date`
`2026-12-22T13:57:03.833Z`, 3,898 B, SHA-256
`5230afc3f122642e6b75aa766fdcb25bbab00399ac1ed3df819f7cc0c7a826b1`, all six
platform entries). Later runs `51218809846` and `51244566696` **success**
published [v1.0.2](https://github.com/samirammar/Fetchly/releases/tag/v1.0.2)
and [v1.0.3](https://github.com/samirammar/Fetchly/releases/tag/v1.0.3) (the
live `latest.json` now reports `version: "1.0.3"`, all six platform entries).
CI runs on `e3c6298` (`51244566669`, `51244556590`) and prior commits
`acdfff5` (`51238234398`), `6304bb9` (`51223926256`), and `d7564c3`
(`51072104157`, `51072092479`) are green. Signing key policy, release steps,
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
stores settings, playlist metadata, download jobs, the library index, and the
non-secret YouTube connection flag/time plus sanitized account display name.
Network traffic comes from YouTube via the official embedded player / thumbnail
images, one authenticated account display-name request to YouTube's account
menu endpoint using the app's own session cookies in memory when connected,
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
  published `1.0.1` via environment sanitization in `process_runner` (real
  packaged AppImage UI download retest remains **NOT RUN**).
- **Production Linux embedded player origin (resolved in published `1.0.1`):**
  `1.0.0` Linux packages served the frontend from `tauri://localhost`, which
  YouTube rejects with error 153. `1.0.1` Linux production builds serve the
  embedded frontend over a real loopback HTTP origin
  (`http://127.0.0.1:<ephemeral port>/`) via `tauri-plugin-localhost` 2.4.0
  bound strictly to `127.0.0.1`, passing the genuine origin without spoofing
  (CSP unchanged; public frontend assets only; IPC ACL-gated). Open Decision #6
  is resolved by this published implementation; the published `1.0.1` AppImage
  passed a loopback HTTP server smoke (200 strict-CSP HTML + WASM), but real
  packaged Linux WebView YouTube playback retest is still **NOT RUN**. On
  Windows, WebView2's production origin is expected to be
  `http://tauri.localhost` (handled by the player bridge policy), but embedded
  playback has **not** been verified on real Windows; this is part of Windows
  release QA.
- **Manual platform QA is still pending:** automated tests are offline; real
  Windows/Linux WebView playback, native pickers, clipboard, OS file-manager
  actions, OS notifications, and local media decoding/seeking/fullscreen are
  checked during manual release QA. The published `1.0.3` and historical
  `1.0.0`–`1.0.2` Linux `.deb`/AppImage were built on GitHub Actions
  `ubuntu-22.04` (glibc 2.35 baseline), and the Windows NSIS/MSI installers on
  `windows-latest` (see
  [docs/release-notes-1.0.md](docs/release-notes-1.0.md) for sizes/SHA-256).
  Clean-machine install/launch/playback/download/uninstall QA on Windows and
  Ubuntu 22.04 remains **NOT RUN** (`WIN NOT RUN`/`GUI NOT RUN` in
  [docs/qa-matrix.md](docs/qa-matrix.md)) and is a remaining blocker for T-706
  and Gate G7.
- **Windows packages are unsigned Authenticode:** no code-signing certificate is
  configured, so the published `1.0.0`–`1.0.3` NSIS/MSI installers may
  trigger a SmartScreen "Unknown publisher" warning (updater `.sig` files are
  independent minisign signatures); this remains the case unless a certificate
  signing path is applied or unsigned behavior is explicitly accepted. Signing
  requires a real code-signing certificate on a Windows build host (or a
  configured `signCommand`) or an explicit decision to accept and document
  unsigned behavior; steps are in
  [docs/windows-packaging.md](docs/windows-packaging.md). Never treat an
  unsigned package as signed.
- **Linux release build baseline resolved via release workflow:** the T-704
  verification packages built locally on Fedora 44 at `0.1.0` required
  glibc 2.39 (Ubuntu 24.04+) and remain stale non-release artifacts. The
  published `1.0.3` packages (`Fetchly_1.0.3_amd64.deb` 9,681,912 B,
  `Fetchly_1.0.3_amd64.AppImage` 87,652,856 B) and historical `1.0.0`–`1.0.2`
  packages were built on GitHub Actions `ubuntu-22.04` (glibc 2.35 baseline)
  in release runs `51244566696`, `51218809846`, `51072104013`, and
  `50962508337`. Clean-machine Ubuntu 22.04/24.04 install/playback/uninstall
  QA is still **NOT RUN**.
- **yt-dlp JavaScript runtime / authenticated extraction:** recent `yt-dlp`
  needs a supported JavaScript runtime plus its official `yt-dlp/ejs` solver
  script for authenticated (private/unlisted) extraction. Fetchly enables
  configured Node/Bun/Deno/QuickJS runtimes on `PATH` and permits the official
  hash-verified solver download from GitHub Releases (cached locally) only on
  authenticated attempts; it does not bundle/install runtimes or separately
  detect/display the warning. Install Deno (recommended) or Node/Bun/QuickJS
  on `PATH` if private metadata/download fails; signed-in public downloads are
  retried without cookies first and keep working without a runtime.
- **Built-in updates are published; installed-app update remains manual QA:**
  the signed `v1.0.0`–`v1.0.3` releases and live `latest.json` (now announcing
  `1.0.3`) are published, and the updater requires explicit approval plus
  valid signature and signed-version verification before installing; About →
  Updates can install the signed `1.0.3` release from an installed older build
  after confirmation. The real installed-app update from `1.0.0`–`1.0.2` to
  `1.0.3` on Windows/Ubuntu 22.04 remains **NOT RUN** manual release QA.
  External `yt-dlp`/`FFmpeg` are not updated by the app. See
  [docs/updater.md](docs/updater.md).
- **No live downloads, MP3, subtitles, proxies, or macOS in v1.** Optional
  official Google/YouTube sign-in enables viewing and downloading authorized
  private/unlisted content via a temporary local cookie jar for `yt-dlp`; any
  DRM, paywall, login-wall, external-cookie, or age/geo/sign-in bypass is
  rejected. Live Google sign-in, real private-content metadata/download, and
  private-video playback inside the packaged app remain **NOT RUN** manual QA
  (Google may reject embedded sign-in in some WebViews; Open on YouTube remains
  available).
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

- [CHANGELOG.md](CHANGELOG.md) — release history: published `1.0.3` single-video
  title fix, `1.0.2` brand/UI/auth/library additions, `1.0.1` Linux fixes, and
  the historical `1.0.0` feature summary, with release notes
- [docs/release-notes-1.0.md](docs/release-notes-1.0.md) — published `1.0.3`
  patch notes and artifact checksums, plus historical `1.0.2`/`1.0.1`/`1.0.0`
  release records, install/engine requirements, verification and GitHub
  release/CI evidence, and remaining manual-QA checklist
- [docs/user-guide.md](docs/user-guide.md) — step-by-step usage: search, watch,
  single/playlist download, queue, library, settings, About/diagnostics,
  updates, notifications, privacy, troubleshooting, known issues
- [docs/updater.md](docs/updater.md) — signed updater architecture, signing
  key policy and GitHub secrets, release workflow, approval flow, limitations,
  and manual update-test checklist
- [docs/engine-setup.md](docs/engine-setup.md) — installing and configuring
  `yt-dlp` and `FFmpeg` (plus a supported JavaScript runtime) on Windows and Ubuntu/Linux
- [docs/usage-policy.md](docs/usage-policy.md) — public and authorized-content
  policy, authorized private/unlisted viewing and downloads, copyright/YouTube
  Terms, no-bypass rules, privacy, and no affiliation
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
  dependencies, package contents, verification results, published `1.0.3`
  artifacts, and manual QA status
- [docs/windows-packaging.md](docs/windows-packaging.md) — Windows bundle
  configuration (WebView2 bootstrapper, NSIS/MSI), build prerequisites and
  commands, signing/SmartScreen notes, published `1.0.3` and historical
  `1.0.0`–`1.0.2` release artifacts (unsigned Authenticode), configuration
  validation results, and the clean Windows verification checklist (Windows
  manual QA not yet run)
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
