# Fetchly Release Notes (1.0.x)

## 1.0.1 — Patch Release (2026-12-22; package pending publication)

**Version:** `1.0.1` (all four workspace crates, `Cargo.lock`, and
`src-tauri/tauri.conf.json` bumped 2026-12-22).

**Status:** **Patch fixes implemented and locally verified; signed `1.0.1`
packages, tag `v1.0.1`, and updated `latest.json` are NOT published yet.** The
live published release remains
[v1.0.0](https://github.com/samirammar/Fetchly/releases/tag/v1.0.0), whose
`latest.json` still announces `version: "1.0.0"`. T-706 is resumed/in
progress; package build/publication and real packaged retests remain pending.

### What was broken in the v1.0.0 Linux package

Both defects were reported from running the published Linux v1.0.0 AppImage:

1. **Embedded YouTube player error 153 (`tauri://localhost`):** the packaged
   Linux v1.0.0 build served the embedded frontend from the custom
   `tauri://localhost` origin. YouTube's official embed rejects that origin
   with player error 153; dev playback at `http://localhost:1420` worked
   because it is a real HTTP origin. Windows production uses
   `http://tauri.localhost` (also HTTP).
2. **AppImage environment broke external engines (“The download engine
   stopped unexpectedly.”):** the AppImage `AppRun` exported `APPDIR`,
   `APPIMAGE`, `OWD`, `LD_LIBRARY_PATH`, `PYTHONHOME` (for example
   `/tmp/.mount.../usr/`), `PYTHONPATH`, `GIO_MODULE_DIR`, and
   `GSETTINGS_SCHEMA_DIR`, and prepended AppImage mount directories to `PATH`.
   External Python-based `yt-dlp` failed to start (`Fatal Python error: Failed
   to import encodings module`, exit 1), and system `FFmpeg` failed to load
   (`libgnutls.so.30: version 'GNUTLS_3_7_7' not found`, exit 1). Logs showed
   engine probes exiting and metadata/download failures classified as
   `engine_process_failed`.

### Fixes in 1.0.1

- **Linux production loopback HTTP origin (resolves Open Decision #6):** new
  `src-tauri/src/loopback.rs`, a Linux-only `tauri-plugin-localhost = "2"`
  dependency (resolved 2.4.0), and setup wiring in `src-tauri/src/lib.rs`. On
  Linux production builds only (`cfg!(target_os = "linux") &&
  !tauri::is_dev()`), Fetchly selects an ephemeral free port strictly on
  `127.0.0.1`, runs `tauri-plugin-localhost` bound to host `127.0.0.1` serving
  the embedded Trunk `dist` assets via Tauri's AssetResolver, and declares the
  real origin `http://127.0.0.1:<port>/` as the runtime `build.frontendDist`
  (`FrontendDist::Url`) so Tauri treats exactly this genuine HTTP origin as
  the app URL. The main window is configured with `"create": false` in
  `src-tauri/tauri.conf.json` (preserving label `main`, title `Fetchly`, and
  800×600 size) and created in setup with `WebviewUrl::External(origin)` on
  Linux production, or existing `WebviewUrl::App("index.html")` in
  dev/Windows/non-Linux. A runtime remote capability `linux-loopback-origin`
  is scoped to window `main`, `.local(false)`, and the exact origin, mirroring
  all least-privilege permissions from `capabilities/default.json` (including
  the scoped opener permission for canonical YouTube watch URLs only).
  CSP/devCsp are unchanged; `window.location.origin` is the genuine loopback
  origin and the player bridge forwards it percent-encoded as `origin` with no
  spoofing or bypass. Security caveat: the loopback HTTP server is
  unauthenticated, but binds only `127.0.0.1`, serves only embedded public
  frontend assets (no filesystem, download/library data, secrets, or extra
  endpoints), and IPC remains ACL-gated. If port allocation fails, setup logs
  a safe warning and falls back to the embedded app URL.
- **External engine environment sanitization for AppImages:** in
  `src-tauri/src/adapters/process_runner.rs`, `run_production` now spawns every
  external engine child with `.env_clear().envs(sanitized_engine_env(...))`.
  When `APPDIR` or `APPIMAGE` is non-empty, `sanitized_engine_env` strips the
  eight AppImage runtime variables (`APPDIR`, `APPIMAGE`, `OWD`,
  `LD_LIBRARY_PATH`, `PYTHONHOME`, `PYTHONPATH`, `GIO_MODULE_DIR`,
  `GSETTINGS_SCHEMA_DIR`) and filters `PATH` entries inside the AppImage mount
  root(s) using component-wise containment, preserving the order of all
  remaining entries (and dropping `PATH` only if no entries remain).
  Non-AppImage environments pass through unchanged; unrelated variables
  (`HOME`, `DISPLAY`, `WAYLAND_DISPLAY`, `XDG_*`, `LANG`, etc.) are preserved;
  test-only runner environment overrides still take precedence. Applies to all
  external `yt-dlp`/`FFmpeg` processes (engine probes, metadata, search,
  playlist, downloads).

### Testing and local verification (1.0.1)

- All four workspace crates, `Cargo.lock`, and `src-tauri/tauri.conf.json` are
  version `1.0.1`.
- Offline verification passed: `cargo fmt --check`; native/shared/fake-engine
  clippy; UI host/WASM clippy; WASM check (`cargo check -p fetchly-ui --target
  wasm32-unknown-unknown`); `trunk build`; `cargo check -p fetchly --features
  tauri/custom-protocol`; Tauri config JSON schema validation (0 errors).
- Offline test totals: `fetchly-shared` 40; `fetchly` core 477 (320 lib + 157
  integration); `fetchly-ui` 267; `fetchly-fake-engine` 38. New/updated
  coverage: `src-tauri/tests/loopback_config.rs` 6/6, the player bridge test
  for `http://127.0.0.1:43123` percent-encoded origin, 19 `process_runner`
  unit tests, `csp_config` 4/4, `updater_config` 5/5.
- Local production-mode debug build (`cargo tauri build --debug --no-bundle
  --ci`, custom-protocol) under isolated XDG directories: the process listened
  on `127.0.0.1:39841`; `GET /` returned `index.html` with the strict
  production CSP (`'self'`, `frame-src https://www.youtube.com`, `connect-src
  'self' ipc: http://ipc.localhost`) and hashed CSS/JS references; WASM
  returned `200 application/wasm`; the WebView maintained loopback connections.
- Captured AppImage environment reproduction: with the inherited AppImage
  environment, `yt-dlp --version` and `ffmpeg -version` both exited 1; with
  the sanitized environment both exited 0 (`yt-dlp 2026.12.12`, `ffmpeg
  8.1.3`).

### Remaining manual QA for 1.0.1 (NOT RUN)

- Build/tag/publish signed `1.0.1` packages (Linux `.deb`/AppImage, Windows
  NSIS/MSI, `.sig` files) and updated `latest.json` through the release
  workflow; record real artifact sizes/SHA-256 and run IDs only when actually
  published (none are fabricated here).
- Retest embedded YouTube playback in the real packaged Linux WebView and a
  real AppImage download with system `yt-dlp`/`FFmpeg` on the v1.0.1 package.
- Clean-machine Windows/Ubuntu installed-package QA, real installed-app update
  e2e from `v1.0.0` to `v1.0.1` once signed/published, Windows Authenticode
  signing decision/SmartScreen, and Windows WebView2 playback verification.
- **Open Decision #6 is resolved by the loopback HTTP origin implementation
  (2026-12-22)**; packaged Linux playback retest remains manual QA, not a
  decision blocker.

---

# Fetchly 1.0.0 Release Notes (Historical — published 2026-12-22)

> **Historical record:** v1.0.0 remains published and the artifact
> sizes/SHA-256 below remain historical release evidence. The published
> v1.0.0 Linux `.deb`/AppImage have the two defects fixed in 1.0.1 above and
> are superseded for Linux once 1.0.1 packages are published. The published
> v1.0.0 Windows installers remain the current published Windows build pending
> 1.0.1 publication.

**Version:** `1.0.0` (workspace packages and Tauri bundle version updated
2026-12-22)  
**Status:** **Published 2026-12-22** — GitHub Release
[v1.0.0](https://github.com/samirammar/Fetchly/releases/tag/v1.0.0) (published
`2026-12-22T03:38:13Z`, annotated tag `v1.0.0` → commit `d17f6fe`). Signed
updater artifacts, `.sig` files, and `latest.json` are live:
`https://github.com/samirammar/Fetchly/releases/latest/download/latest.json`.
Clean-machine Windows/Ubuntu manual QA, a real installed-app update from an
older signed version, and Windows Authenticode signing remain pending; Open
Decision #6 and the v1.0.0 Linux AppImage engine-environment defect are
resolved by the `1.0.1` implementation above (packaged retests pending). See
[Known limitations and remaining release QA](#known-limitations-and-remaining-release-qa).
The ignored `target/` `.deb`/AppImage files named `Fetchly_0.1.0_*` are stale
T-704 Fedora 44 verification builds, **not** release artifacts.

See also [CHANGELOG.md](../CHANGELOG.md), [README.md](../README.md),
[docs/updater.md](updater.md), and [docs/PROGRESS.md](PROGRESS.md).

## Highlights

- **YouTube-only desktop app:** local-first Tauri 2 + Leptos 0.8 (CSR/WASM) +
  SQLite application for public YouTube content, available in English and
  العربية with RTL layout, light/dark/system themes, keyboard shortcuts, and
  accessible controls.
- **Official embedded playback:** Watch page with the official YouTube IFrame
  embed through a postMessage-only bridge, metadata/status states, playlist
  panel, **Open on YouTube**, and embed-disabled/error fallbacks without stream
  extraction, ad blocking, or restriction bypass.
- **Search and URL handling:** unified Home input for YouTube search or pasted
  video/playlist links, with validation and safe inline errors.
- **Single-video downloads:** quality presets `Best`, `1080p`, `720p`, `480p`,
  `360p`, and **Audio only (M4A)**; quality dialog with availability reasons,
  filename/destination preview, duplicate warnings; safe conflict-free naming
  and verified final files inside the download folder.
- **Playlist downloads:** read-only preview with skip reasons, original
  numbering, grouped playlist cards, bulk Pause/Resume/Cancel/Retry-failed and
  per-entry retry, aggregate progress, and bounded retry.
- **Resilient queue:** persistent queue, pause/resume/cancel, `--continue`
  resume with tracked artifact cleanup, concurrency 1–3, and startup
  reconciliation (interrupted running jobs become paused; nothing auto-starts).
- **Library and local playback:** automatic indexing, search/filter, missing
  badges, reveal in folder, confirmed delete, custom `fetchly-media://` local
  streaming with HTTP Range/HEAD, and inline local `<video>` player.
- **Settings and product polish:** folder/quality/concurrency/notification/
  language/theme settings, external yt-dlp/FFmpeg path overrides and status
  refresh, notifications with playlist aggregation, About & Diagnostics with a
  sanitized copyable report and allowlisted local docs, rolling sanitized local
  logs, unified safe error codes/messages, and performance improvements
  (progress coalescing, incremental 50-item lists).
- **Signed, approval-gated app updates (T-801):** `tauri-plugin-updater` 2.14.1
  with an embedded minisign public key and `requireSignedVersion: true`,
  startup/manual update checks against
  `https://github.com/samirammar/Fetchly/releases/latest/download/latest.json`,
  an About **Updates** section with release notes, and an explicit confirmation
  modal before downloading/installing. No silent downloads, installs, or
  telemetry; invalid signatures are rejected. `.github/workflows/release.yml`
  published signed Linux `.deb`/AppImage and Windows NSIS/MSI artifacts plus
  `latest.json` in run `50962508337` (**success**) — see
  [docs/updater.md](updater.md).
- **Privacy:** local-only SQLite storage and logs; no accounts, telemetry,
  remote logging, or cloud sync. Update checks contact only GitHub Releases
  over HTTPS and nothing is installed without approval.

## System requirements

- **Windows (v1.0 target):** Windows 10 (1903+) or Windows 11, x64. The app
  uses the Microsoft Edge WebView2 Runtime (normally present; the installer is
  configured to download Microsoft's bootstrapper silently only when it is
  missing, which requires internet during installation only in that case).
  The published NSIS/MSI installers are **unsigned Authenticode** and may show
  a SmartScreen "Unknown publisher" warning (see
  [docs/windows-packaging.md](windows-packaging.md) §6).
- **Linux (v1.0 target):** Ubuntu 22.04+ x64 (Debian-family) or an equivalent
  desktop distribution with WebKitGTK 4.1 and GTK 3. The `.deb` depends on
  `xdg-utils`, `libwebkit2gtk-4.1-0`, and `libgtk-3-0`, and recommends GStreamer
  plugin packages for local playback; the AppImage does not bundle GStreamer
  plugin modules or `xdg-utils`, so install them on the host for local media
  and opening links/logs/documents. The published `1.0.0` `.deb`/AppImage were
  built on GitHub Actions `ubuntu-22.04` (glibc 2.35 baseline), so they resolve
  the earlier Fedora 44 `0.1.0` GLIBC_2.39 limitation.
- **External runtime tools (not bundled):** `yt-dlp` is required for search,
  metadata, and all downloads. `FFmpeg` is required for video muxing; audio-only
  M4A does not need FFmpeg. Deno is an optional recommended JavaScript runtime
  for newer `yt-dlp`. See [External engines](#external-engines-not-bundled).

## External engines (not bundled)

Fetchly **does not bundle, install, or update** `yt-dlp`, `FFmpeg`, or an
optional JavaScript runtime such as Deno. Install them yourself from official
sources and make them available on `PATH` or set their executable paths in
**Settings → Engines**. Fetchly never runs package-manager commands or setup
scripts.

- Step-by-step setup for Windows 10/11 and Ubuntu 22.04+: [docs/engine-setup.md](engine-setup.md)
- In-app engine status: **Settings → Engines** or **About**
- `yt-dlp` is invoked with `--ignore-config` and explicit argument arrays;
  cookie/session extraction is not supported.
- Recent `yt-dlp` versions warn when no supported JavaScript runtime is found;
  install Deno on `PATH` for full format availability (Fetchly does not
  separately detect/display that warning).

## Install

Published release: <https://github.com/samirammar/Fetchly/releases/tag/v1.0.0>
(download URL prefix
`https://github.com/samirammar/Fetchly/releases/download/v1.0.0/`). All nine
assets from release workflow run `50962508337` were verified:

| Asset | Bytes | SHA-256 |
|---|---:|---|
| `Fetchly_1.0.0_amd64.AppImage` | 87,022,072 | `3138044e8a98afd81000a54da9a87e760ead28377cac2448a4bdbfa73fde6bb5` |
| `Fetchly_1.0.0_amd64.AppImage.sig` | 436 | `b95a74d1f89b1e0f5ef9bb5ce384f92bf6a622cc3897f7ec0da051d469c7cfac` |
| `Fetchly_1.0.0_amd64.deb` | 8,976,754 | `21d6f794c1e2e05e9cf4487acb7ac787a56c8af1452cc0993f55245702236804` |
| `Fetchly_1.0.0_amd64.deb.sig` | 432 | `748d0f0a54d8bcf1112863afead57d40789845b757a36b012fe18950e494673b` |
| `Fetchly_1.0.0_x64-setup.exe` | 6,397,269 | `04f1ff0dc4c9c90820b844933602a94e4230798711001cb6706989674977768a` |
| `Fetchly_1.0.0_x64-setup.exe.sig` | 436 | `d6bb58474bcdc9893768a9e63e382c94c68ac3f9f19a922390d61f563a21c256` |
| `Fetchly_1.0.0_x64_en-US.msi` | 7,868,416 | `dec93be4c4e15433cb8453ef987d24b5619541bd7b1c5d32ccb5033695960913` |
| `Fetchly_1.0.0_x64_en-US.msi.sig` | 436 | `6f93a5ed5085c8b55108e9f372986e65f4cc08835c91f6680b6b4eccd87d78e1` |
| `latest.json` | 3,898 | `ce2ae746a48f39017d0185fc5feb379d8fc7d44c089ceeab330560d59172200c` |

The live updater manifest at
`https://github.com/samirammar/Fetchly/releases/latest/download/latest.json`
reports `version: "1.0.0"`, `pub_date: "2026-12-22T04:03:34.528Z"`, and six
platform entries (`linux-x86_64`, `linux-x86_64-appimage`, `linux-x86_64-deb`,
`windows-x86_64`, `windows-x86_64-nsis`, `windows-x86_64-msi`), each with a
signature and GitHub asset URL. The `.sig` files sign the updater artifacts;
the Windows executables/installers themselves have no Authenticode
certificate signature. See [docs/updater.md](updater.md) for key/release
policy.

### Linux (`.deb` and AppImage)

Download the published artifacts (or build from source on Ubuntu 22.04 — see
[docs/linux-packaging.md](linux-packaging.md) for prerequisites and
verification notes):

```bash
# Debian/Ubuntu package
sudo apt install ./Fetchly_1.0.0_amd64.deb
fetchly                  # or launch Fetchly from the desktop menu
sudo apt remove fetchly

# AppImage (no system install)
chmod +x Fetchly_1.0.0_amd64.AppImage
./Fetchly_1.0.0_amd64.AppImage
```

If FUSE is unavailable, run the AppImage with `--appimage-extract-and-run`.
AppImages are not Authenticode/code-signed in v1.0 (updater `.sig` files are
separate). Both packages bundle the About documentation resources under
`/usr/lib/Fetchly/` (`$APPDIR/usr/lib/Fetchly/` for AppImage). Packaging is
configured for `bundle.targets: "all"`; select Linux formats with `--bundles`:

```bash
cargo tauri build --bundles deb
cargo tauri build --bundles appimage
```

The ignored `Fetchly_0.1.0_*` bundles that were built locally on Fedora 44 are
stale verification artifacts and must not be installed or published as the 1.0
release.

### Windows (NSIS and MSI)

Download the published installers from the release page (the same artifacts
can be built on a Windows x64 host with Visual Studio 2022 C++ Build Tools
(MSVC), Rust stable MSVC toolchain plus the `wasm32-unknown-unknown` target,
Trunk 0.22.2, and Tauri CLI v2; see
[docs/windows-packaging.md](windows-packaging.md) §3–§4 and the clean-machine
checklist in §8):

```powershell
cargo tauri build --bundles nsis,msi
```

Published x64 artifacts (built on GitHub Actions `windows-latest`, **unsigned
Authenticode**):

- NSIS: `Fetchly_1.0.0_x64-setup.exe`
- MSI: `Fetchly_1.0.0_x64_en-US.msi`

The NSIS installer is per-user (`currentUser`, installs under
`%LOCALAPPDATA%\Fetchly`, no admin prompt; English/Arabic OS-selected UI). The
MSI is a single per-machine `en-US` installer (requires administrator/UAC;
installs under `C:\Program Files\Fetchly`; pinned upgrade code). Windows
packages have **no Authenticode signing certificate configured**, so expect a
SmartScreen "Unknown publisher" warning and never treat an unsigned package as
signed; the separate minisign `.sig` files only validate updater artifacts.
See [docs/windows-packaging.md](windows-packaging.md) §6 for signing guidance.

## Usage policy and legal

- Fetchly is for **public YouTube content only**. It does not bypass DRM,
  paywalls, logins, age/geo restrictions, or sign-in walls; no cookies/session
  extraction; no live-stream downloads. See
  [docs/usage-policy.md](usage-policy.md).
- Online viewing uses only the official embedded YouTube player; no stream-URL
  extraction for viewing and no ad blocking.
- Fetchly is independent and **not affiliated with, endorsed by, or sponsored
  by YouTube or Google LLC**.
- Fetchly source code is licensed under the **MIT License** — see
  [LICENSE](../LICENSE). Third-party Rust crates, system components, and
  external tools are summarized in
  [THIRD_PARTY_LICENSES.md](../THIRD_PARTY_LICENSES.md). `yt-dlp` (Unlicense)
  and `FFmpeg` (LGPL/GPL depending on build) are external, user-installed tools
  not covered by Fetchly's license.
- Usage guide: [docs/user-guide.md](user-guide.md); keyboard shortcuts:
  [docs/keyboard-shortcuts.md](keyboard-shortcuts.md); logging/privacy:
  [docs/logging.md](logging.md).

## Known limitations and remaining release QA

**Historical v1.0.0 status (2026-12-22):** these limitations apply to the
`v1.0.0` packages. **Open Decision #6 is now resolved by the `1.0.1` loopback
HTTP origin implementation above (packaged retest pending), and the `1.0.0`
Linux AppImage engine-environment defect is fixed in `1.0.1` (packaged retest
pending).** The remaining manual QA for `1.0.1` is listed at the top of this
document.

**Packaging and GitHub publication are complete (2026-12-22):** the `v1.0.0`
tag and GitHub Release exist, CI is green, and signed Linux/Windows artifacts +
`latest.json` are published. **Remaining release QA/decisions before T-706 and
Gate G7 can close:**

1. **Clean-machine manual QA of published packages NOT RUN.** The published
   Windows NSIS/MSI (built on `windows-latest`) and Ubuntu 22.04 `.deb`/AppImage
   (built on GitHub Actions `ubuntu-22.04`, glibc 2.35 baseline) have not been
   installed/launched in a real desktop environment here. Clean-machine
   Windows 10/11 and Ubuntu 22.04/24.04 install/uninstall, embedded playback,
   native pickers, clipboard, OS notifications and clicks, reveal/delete,
   bundled About docs, local codecs/seeking/fullscreen, RTL/themes, and
   uninstall remain **NOT RUN** (`WIN NOT RUN`, `GUI NOT RUN` in
   [docs/qa-matrix.md](qa-matrix.md)).
2. **Windows packages are unsigned Authenticode.** No code-signing certificate
   is configured, so SmartScreen may warn about an unknown publisher. Decide
   and apply a real certificate signing path on a Windows host or explicitly
   accept/document unsigned behavior. Never describe the installers as signed.
3. **Real installed-app update from an older signed version NOT RUN.** Only
   `v1.0.0` is published, so there is no older signed installed build to update
   from yet; once `1.0.1` signed packages and `latest.json` are published, the
   `1.0.0` → `1.0.1` installed update becomes testable (still NOT RUN). The
   live `latest.json` is verified and approval/invalid-signature/config
   behavior is covered by offline tests, but the end-to-end installed update
   on Windows/Ubuntu 22.04 remains manual QA. Updates require explicit approval,
   update only Fetchly itself (not `yt-dlp`/`FFmpeg`), and use GitHub Releases
   over HTTPS.
4. **Real desktop/WebView/OS manual QA + Open Decision #6.** Automated
   verification is offline (fixtures, fake engine, unit/integration tests, and
   headless Chrome CDP mocks). Packaged `v1.0.0` Linux builds used
   `tauri://localhost`, which YouTube rejects with player error 153; Fetchly
   shows a clear error state with **Open on YouTube** and does not spoof the
   origin. **Open Decision #6 is resolved in the `1.0.1` implementation above**
   by serving the embedded UI over a loopback HTTP origin; packaged Linux
   playback retest on `1.0.1` remains NOT RUN. Windows WebView2 embedded
   playback (`http://tauri.localhost` expected) must be verified on a real
   desktop.

**Why these docs were updated:** the earlier T-706 preparation passed offline
tests but was blocked on Windows/Linux package builds, GitHub CI/tag/release,
and manual QA. `.github/workflows/release.yml` run `50962508337` later succeeded
(see Verification summary). At `v1.0.0` publication T-706 was `⛔ Blocked` on
the manual QA/decisions above; it is now `🔄 In progress` for the `1.0.1` patch
(Open Decision #6 resolved by the `1.0.1` loopback implementation; packaged
Linux retest, clean-machine QA, installed updater e2e from `1.0.0` to pending
`1.0.1`, and Windows signing decision remain).

**Product limitations in 1.0:**

- External `yt-dlp`, `FFmpeg`, and optional Deno are not bundled, installed,
  or updated by Fetchly; there is no in-app engine installation/update, and the
  `yt-dlp` JS-runtime warning is not separately displayed.
- Queued jobs from a previous session do not auto-start after restart;
  interrupted running jobs become Paused. All-skipped playlist starts have no
  persistent group card after restart. Playlists are capped at the first 1,000
  entries; search returns up to 10 results by default (adapter cap 20).
- Local playback codec support depends on the platform webview; MP4
  (H.264/AAC) is preferred and WebM/other formats may not play everywhere.
  Notifications only appear while the app is running; some Linux desktops may
  not deliver notification clicks. Two cosmetic pre-release UI wording spots
  (About license line and completed single-download note) remain; the
  authoritative license is [LICENSE](../LICENSE).
- **Out of scope / backlog for post-1.0:** macOS (T-802), in-app engine
  installation/updates (T-803), MP3 conversion and metadata tags (T-804),
  subtitles/sidecar downloads (T-805), live-stream downloads, private/
  members-only or age/geo-restricted content, DRM/paywall/login/cookie bypass,
  custom filename templates, proxies, accounts/cloud sync, non-YouTube
  platforms, silent updates without approval, and telemetry.

## Verification summary

Final T-706 offline verification was run on the headless Fedora 44 Linux
authoring host (rustc/cargo 1.98.1, Trunk 0.22.2, Tauri CLI 2.13.1, glibc 2.43)
with all tests offline (fixtures/fake engine/temporary SQLite only). All
commands below passed:

| Command / check | Result |
|---|---|
| `cargo fmt --check` | **PASS** — no formatting diffs |
| `cargo test -p fetchly-shared --offline` | **PASS** — 37 passed (T-801 update below brings it to 40) |
| `cargo test -p fetchly-fake-engine --offline` | **PASS** — 38 passed (19 unit + 4 fixtures + 15 scenarios) |
| `cargo test -p fetchly --offline` | **PASS** — 445 passed (299 lib/unit + 146 integration) at T-706 snapshot; 466 after T-801 |
| `cargo test -p fetchly-ui --offline` | **PASS** — 258 passed at T-706 snapshot; 266 after T-801 |
| `cargo clippy -p fetchly-shared -p fetchly -p fetchly-fake-engine --all-targets --offline -- -D warnings` | **PASS** |
| `cargo clippy -p fetchly-ui --all-targets --offline -- -D warnings` | **PASS** |
| `cargo check -p fetchly-ui --target wasm32-unknown-unknown --offline` | **PASS** |
| `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown --offline -- -D warnings` | **PASS** |
| `PATH="$HOME/.cache/trunk/wasm-bindgen-0.2.130:$PATH" trunk build --offline` | **PASS** — `dist/` built |
| `cargo test -p fetchly --test csp_config --offline` | **PASS** — 4/4 (CSP, dev CSP, capabilities, opener scope) |
| JSON parse + Tauri CLI 2.13.1 `config.schema.json` validation (Python `jsonschema` 4.26 Draft 7) | **PASS** — 0 errors; `version` = `1.0.0`, `identifier` = `com.samirammar.fetchly`, `productName` = `Fetchly` |
| `cargo tauri info` | **PASS** (exit 0; config loaded by Tauri CLI 2.13.1) |
| Version consistency | **PASS** — `fetchly`, `fetchly-ui`, `fetchly-shared`, and `fetchly-fake-engine` are `1.0.0` in manifests, `Cargo.lock`, and `cargo metadata`; `src-tauri/tauri.conf.json` `version` is `1.0.0` |
| Gate status review (read-only) | **G0–G6 documented closed** in [docs/PROGRESS.md](PROGRESS.md); **G7 open** |
| QA matrix review | No unresolved automated blocking defects documented in [docs/qa-matrix.md](qa-matrix.md); manual Windows/GUI items remain **NOT RUN** release blockers |

### Updater addition (T-801) before publication

The updater plugin/config, About UI, release workflow, and offline tests were
added before publication: shared 40, core 466 (315 lib + 151 integration,
including `updater_config` 5/5 valid/tampered signature rejection using the
same `minisign-verify` API as the plugin), UI 266, fake-engine 38; fmt,
native/host/WASM clippy, WASM check, `trunk build`, Tauri schema validation,
release YAML parse, and offline CDP mock smoke 19/19 passed. See
[docs/updater.md](updater.md).

### GitHub CI and release publication (verified 2026-12-22)

- **GitHub repository:** <https://github.com/samirammar/Fetchly> (`main` HEAD
  `7a119fe`). CI runs completed **success**: `50950108391` (`ebc5f2f`),
  `50956926159` (`d17f6fe`), and `50962428971` (`7a119fe`).
- **Release workflow `.github/workflows/release.yml`:** run `50962508337`
  (manual `workflow_dispatch` on `main` `7a119fe`, tag input `v1.0.0`)
  completed **success**: Linux job `Signed Linux packages (Ubuntu 22.04)`
  03:22:46→03:38:42 UTC; Windows job `Signed Windows packages (NSIS/MSI)`
  03:38:45→04:04:09 UTC (2026-12-22). The Linux packages were built on
  `ubuntu-22.04` (glibc 2.35 baseline), resolving the T-704 Fedora 44
  GLIBC_2.39 limitation; Windows packages were built on `windows-latest` and
  remain unsigned Authenticode.
- **First release attempt fix:** run `50958117223` failed after Linux bundles
  were built with `failed to decode secret key: incorrect updater private key
  password: Wrong password for that key` because the repository secret
  `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` had a trailing newline from its file.
  Commit `7a119fe` added a "Normalize updater signing password" workflow step
  trimming CR/LF before build (secret unchanged, never printed); the rerun
  succeeded. See [docs/updater.md](updater.md) troubleshooting.
- **Release & manifest:** https://github.com/samirammar/Fetchly/releases/tag/v1.0.0
  published `2026-12-22T03:38:13Z` (not draft/prerelease); annotated tag
  `v1.0.0` points to `d17f6fe` (tag object `a9b822e8…`). Live `latest.json`
  (`https://github.com/samirammar/Fetchly/releases/latest/download/latest.json`)
  has `version: "1.0.0"`, 3,898 B, SHA-256
  `ce2ae746a48f39017d0185fc5feb379d8fc7d44c089ceeab330560d59172200c`,
  `pub_date` `2026-12-22T04:03:34.528Z`, and all six platform entries; asset
  sizes/SHA-256 are in the [Install](#install) table.

**Still NOT RUN after publication:** clean-machine Windows/Ubuntu installed-
package QA, real installed-app update from an older signed version, real
Tauri/WebView/OS manual checks, and Windows Authenticode signing decision. Open
Decision #6 was resolved by the `1.0.1` loopback HTTP origin implementation
(packaged retest pending). The stale local `0.1.0` Fedora bundles remain
non-release artifacts.

## Historical v1.0.0 remaining checklist (kept for record; v1.0.1 supersedes Linux)

**Historical note:** the Linux v1.0.0 artifacts were later found to have the
two defects fixed in `1.0.1` above; run the packaged Linux/AppImage checks on
the `1.0.1` packages once signed/published. Windows `1.0.0` installers remain
the current published Windows build pending `1.0.1` publication.

Only manual QA/decisions remain before T-706 completion and Gate G7 closure:

1. **Clean-machine Windows QA + signing decision:** install/launch/uninstall
   the published `Fetchly_1.0.0_x64-setup.exe` (per-user NSIS) and
   `Fetchly_1.0.0_x64_en-US.msi` (per-machine) on clean Windows 10 (1903+)/
   Windows 11 x64 VMs; verify WebView2 bootstrapper behavior, Start Menu/Apps
   metadata and icons, bundled About docs, missing/present engines, embedded
   YouTube playback/Open on YouTube/embed-disabled fallback, short download,
   pause/resume/cancel process cleanup, Library local playback, notifications,
   pickers, clipboard, File Explorer reveal/delete, RTL/themes, and uninstall
   data retention; verify Authenticode status (`NotSigned` today) and either
   apply a real certificate signing path or explicitly accept/document
   SmartScreen warnings; record results in [docs/qa-matrix.md](qa-matrix.md) §9
   and [docs/windows-packaging.md](windows-packaging.md) (replace `WIN NOT RUN`
   only with actual evidence).
2. **Clean-machine Ubuntu 22.04/24.04 QA:** install/run the published
   `Fetchly_1.0.0_amd64.deb` and `Fetchly_1.0.0_amd64.AppImage` on clean
   Ubuntu 22.04 (glibc 2.35) and 24.04 desktop machines; verify apt dependency
   resolution/launch, About docs at `/usr/lib/Fetchly/` (and AppDir resources),
   missing/present engines, embedded playback/error 153 state, short download,
   local `<video>` playback/seeking/fullscreen, notifications, pickers, logs
   opener, reveal/delete, RTL/themes, and uninstall; update
   [docs/qa-matrix.md](qa-matrix.md) and
   [docs/linux-packaging.md](linux-packaging.md) with actual results.
3. **Real installed-app updater e2e:** with an older signed installed release
   and a newer signed release (using the configured signing key/secrets and
   release workflow), verify startup/manual **Update available** + release
   notes, Cancel/Escape/backdrop never install, **Install update** installs
   only after confirmation, restart shows the new version, and tampered
   manifest/signature/version is rejected without replacing the app on both
   Windows and Ubuntu 22.04. Record results; as of 2026-12-22 only `v1.0.0` is
   published (`1.0.1` packages pending), so this requires publishing `1.0.1`
   or another later signed release and remains NOT RUN.
4. **Open Decision #6 (resolved in 1.0.1 implementation) and manual
   Tauri/WebView/OS QA:** the Linux loopback HTTP origin strategy is
   implemented in `1.0.1` (no origin spoofing); verify packaged Linux embedded
   playback on `1.0.1` once published, verify Windows WebView2 playback
   (`http://tauri.localhost` expected), and complete the manual QA procedure
   in [docs/qa-matrix.md](qa-matrix.md) §7. Only then mark T-706 complete,
   update [docs/PROGRESS.md](PROGRESS.md) (orchestrator-owned), and close Gate
   G7.
