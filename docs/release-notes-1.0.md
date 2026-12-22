# Fetchly 1.0.0 Release Notes

**Version:** `1.0.0` (workspace packages and Tauri bundle version updated
2026-12-22)  
**Status:** **Not yet published.** Release preparation, version metadata,
documentation, and offline final verification are complete, but final Windows
and Ubuntu 22.04 baseline packages, checksums, the `v1.0.0` git tag, and the
GitHub Release are blocked in the current headless Linux environment (see
[Known limitations and release blockers](#known-limitations-and-release-blockers)
and [Remaining release checklist](#remaining-release-checklist-before-publishing)).
The ignored `target/` `.deb`/AppImage files named `Fetchly_0.1.0_*` are stale
T-704 verification builds and are **not** release artifacts. The signed updater
plugin, About update UI, and release workflow (T-801) are implemented and
covered by offline tests, but no signed GitHub Release has been published or
run yet; see [docs/updater.md](updater.md).

See also [CHANGELOG.md](../CHANGELOG.md), [README.md](../README.md), and
[docs/PROGRESS.md](PROGRESS.md).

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
- **Signed, approval-gated app updates (T-801):** `tauri-plugin-updater` with an
  embedded minisign public key and signed-version binding, startup/manual update
  checks against `https://github.com/samirammar/Fetchly/releases/latest/download/latest.json`,
  an About **Updates** section with release notes, and an explicit confirmation
  modal before downloading/installing. No silent downloads, installs, or
  telemetry; invalid signatures are rejected. Release automation is in
  `.github/workflows/release.yml` (signed Linux `.deb`/AppImage and Windows
  NSIS/MSI artifacts plus `latest.json`; not yet run) — see
  [docs/updater.md](updater.md).
- **Privacy:** local-only SQLite storage and logs; no accounts, telemetry,
  remote logging, or cloud sync. Update checks contact only GitHub Releases
  over HTTPS and nothing is installed without approval.

## System requirements

- **Windows (v1.0 target):** Windows 10 (1903+) or Windows 11, x64. The app
  uses the Microsoft Edge WebView2 Runtime (normally present; the installer is
  configured to download Microsoft's bootstrapper silently only when it is
  missing, which requires internet during installation only in that case).
- **Linux (v1.0 target):** Ubuntu 22.04+ x64 (Debian-family) or an equivalent
  desktop distribution with WebKitGTK 4.1 and GTK 3. The `.deb` depends on
  `xdg-utils`, `libwebkit2gtk-4.1-0`, and `libgtk-3-0`, and recommends GStreamer
  plugin packages for local playback; the AppImage does not bundle GStreamer
  plugin modules or `xdg-utils`, so install them on the host for local media
  and opening links/logs/documents. Final 1.0.0 packages must be built on the
  Ubuntu 22.04 (glibc 2.35) baseline; Fedora 44-built `0.1.0` verification
  packages require glibc 2.39 and are not release-ready.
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

Expected `1.0.0` artifact names are listed below. They have **not yet been
built or published** for Windows or on the Ubuntu 22.04 Linux baseline.

### Linux (`.deb` and AppImage)

Build on the Ubuntu 22.04 baseline (see
[docs/linux-packaging.md](linux-packaging.md) for prerequisites and
verification notes):

```bash
cargo tauri build --bundles deb
cargo tauri build --bundles appimage
```

Expected artifacts for x86_64:

- `target/release/bundle/deb/Fetchly_1.0.0_amd64.deb`
- `target/release/bundle/appimage/Fetchly_1.0.0_amd64.AppImage`

Install and run once built:

```bash
# Debian/Ubuntu package
sudo apt install ./target/release/bundle/deb/Fetchly_1.0.0_amd64.deb
fetchly                  # or launch Fetchly from the desktop menu
sudo apt remove fetchly

# AppImage (no system install)
chmod +x target/release/bundle/appimage/Fetchly_1.0.0_amd64.AppImage
./target/release/bundle/appimage/Fetchly_1.0.0_amd64.AppImage
```

If FUSE is unavailable, run the AppImage with `--appimage-extract-and-run`.
AppImages are unsigned in v1.0. Both packages bundle the About documentation
resources under `/usr/lib/Fetchly/` (`$APPDIR/usr/lib/Fetchly/` for AppImage).
The ignored `Fetchly_0.1.0_*` bundles currently under `target/` are stale
Fedora 44 verification artifacts and must not be installed or published as the
1.0 release.

### Windows (NSIS and MSI)

Build on a Windows x64 host with Visual Studio 2022 C++ Build Tools (MSVC),
Rust stable MSVC toolchain plus the `wasm32-unknown-unknown` target, Trunk
0.22.2, and Tauri CLI v2 (see
[docs/windows-packaging.md](windows-packaging.md) §3–§4 and the clean-machine
checklist in §8):

```powershell
cargo tauri build --bundles nsis,msi
```

Expected artifacts on x64 (not yet built):

- NSIS: `target/release/bundle/nsis/Fetchly_1.0.0_x64-setup.exe`
- MSI: `target/release/bundle/msi/Fetchly_1.0.0_x64_en-US.msi`

The NSIS installer is per-user (`currentUser`, installs under
`%LOCALAPPDATA%\Fetchly`, no admin prompt; English/Arabic OS-selected UI). The
MSI is a single per-machine `en-US` installer (requires administrator/UAC;
installs under `C:\Program Files\Fetchly`; pinned upgrade code). Windows
packages are **unsigned** unless signed with a real certificate on the Windows
build host; expect a SmartScreen "Unknown publisher" warning and never treat
an unsigned package as signed. See
[docs/windows-packaging.md](windows-packaging.md) §6 for signing guidance.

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

## Known limitations and release blockers

**Release blockers before publishing `v1.0.0`:**

1. **Windows packages not built and Windows QA not run.** The current
   environment is headless Fedora 44 Linux with no Windows host/VM, no
   `x86_64-pc-windows-msvc` Rust target/MSVC, no NSIS/WiX, and no signing
   certificate. NSIS/MSI artifacts do not exist, and clean-machine Windows
   install/launch/playback/download/uninstall checks are **NOT RUN**
   (`WIN NOT RUN` in [docs/qa-matrix.md](qa-matrix.md) §9). A signing decision
   (real certificate or documented unsigned SmartScreen warning) is required.
2. **Linux 1.0.0 packages not rebuilt on the supported baseline or smoke
   tested.** T-704 `.deb`/AppImage packages were built on Fedora 44 at `0.1.0`,
   require GLIBC 2.39, and are not runnable on Ubuntu 22.04 (glibc 2.35);
   clean-machine install/GUI/core-flow checks are **NOT RUN**. Final `1.0.0`
   `.deb` and AppImage artifacts must be built on Ubuntu 22.04 (or equivalent
   baseline), inspected, checksummed, and smoke tested.
3. **CI, tag, and GitHub Release not executed.** The public GitHub repository
   now exists at `https://github.com/samirammar/Fetchly`, but the `v1.0.0` git
   tag (not created), the GitHub Release with verified artifacts and SHA-256
   checksums, and the new signed updater release workflow
   (`.github/workflows/release.yml`, requiring `TAURI_SIGNING_PRIVATE_KEY` and
   `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` repository secrets) have not been
   executed or verified here; the pushed-commit CI run in
   `.github/workflows/ci.yml` must be confirmed green before release.
4. **Real desktop/WebView/OS manual QA not run; Linux production embed origin
   open.** All automated tests are offline (fixtures, fake engine, headless
   Chrome CDP mocks). Real Tauri/WebView playback on Windows/Linux, native
   pickers/clipboard/opener/reveal, OS notification delivery/taps, and local
   media decoding/seeking/fullscreen are unverified. Packaged Linux builds use
   `tauri://localhost`, which YouTube rejects with player error 153; Fetchly
   shows a clear error state with **Open on YouTube** and does not spoof the
   origin. The production origin strategy (**Open Decision #6**) must be
   resolved or explicitly accepted, and Windows WebView2 embedded playback
   (`http://tauri.localhost` expected) must be verified before release.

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
- **Updates require a published signed release and manual verification.** No
  signed release manifests/artifacts have been published; the updater release
  workflow and the real installed-app update test (from an older packaged
  version on Windows/Ubuntu 22.04) remain pending release/manual QA. Updates
  require explicit user approval and only update Fetchly itself (not
  `yt-dlp`/`FFmpeg`).
- **Out of scope / backlog for post-1.0:** macOS (T-802), in-app engine
  installation/updates (T-803), MP3 conversion and metadata tags (T-804),
  subtitles/sidecar downloads (T-805), live-stream downloads, private/
  members-only or age/geo-restricted content, DRM/paywall/login/cookie bypass,
  custom filename templates, proxies, accounts/cloud sync, non-YouTube
  platforms, silent updates without approval, and telemetry.

## Verification summary

Final T-706 verification was run on the headless Fedora 44 Linux authoring
host (rustc/cargo 1.98.1, Trunk 0.22.2, Tauri CLI 2.13.1, glibc 2.43) with all
tests offline (fixtures/fake engine/temporary SQLite only). All commands below
passed:

| Command / check | Result |
|---|---|
| `cargo fmt --check` | **PASS** — no formatting diffs |
| `cargo test -p fetchly-shared --offline` | **PASS** — 37 passed |
| `cargo test -p fetchly-fake-engine --offline` | **PASS** — 38 passed (19 unit + 4 fixtures + 15 scenarios) |
| `cargo test -p fetchly --offline` | **PASS** — 445 passed (299 lib/unit + 146 integration) |
| `cargo test -p fetchly-ui --offline` | **PASS** — 258 passed |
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

**Not run in T-706 (blocked):** `1.0.0` Windows NSIS/MSI build, `1.0.0` Linux
Debian/AppImage rebuild on Ubuntu 22.04, package inspection/checksums for
`1.0.0`, clean-machine install/GUI smoke tests, CI on a pushed commit,
`v1.0.0` tag creation, and GitHub Release publication. No packages, checksums,
tags, releases, or pass results were fabricated.

**T-801 updater addition (after the T-706 snapshot above):** the updater
plugin/config, About UI, release workflow, and offline tests were added before
publication. The test counts above are the T-706 snapshot; T-801 adds shared,
core, and UI tests and an `updater_config` integration test (semver/sanitization,
confirmation-gated install flow, config/capabilities, release workflow, and
invalid-signature rejection). The signed release workflow has not been run and
no installed update has been exercised end-to-end; see
[docs/updater.md](updater.md).

## Remaining release checklist before publishing

1. **Windows build + QA + signing decision (Windows x64 host):** follow
   [docs/windows-packaging.md](windows-packaging.md) §3–§4 and §8 to build
   `Fetchly_1.0.0_x64-setup.exe` and `Fetchly_1.0.0_x64_en-US.msi` with the
   exact release commit; decide and apply signing (real certificate on the
   Windows host) or explicitly document unsigned SmartScreen warnings; record
   artifact names, sizes, and SHA-256 hashes; complete clean-machine install/
   launch/playback/download/uninstall checks; replace `WIN NOT RUN` in
   [docs/qa-matrix.md](qa-matrix.md) §9 only with actual execution evidence.
2. **Linux baseline rebuild + QA (Ubuntu 22.04 / glibc 2.35):** rebuild both
   `Fetchly_1.0.0_amd64.deb` and `Fetchly_1.0.0_amd64.AppImage` on Ubuntu 22.04
   (or an equivalent oldest supported baseline); inspect package metadata,
   desktop entry, icons, dependencies, and bundled documentation resources;
   record sizes and SHA-256 hashes; run clean-machine Ubuntu 22.04/24.04
   install/launch/playback/download/local-playback/uninstall smoke checks;
   update the Linux entries in [docs/qa-matrix.md](qa-matrix.md) and
   [docs/linux-packaging.md](linux-packaging.md).
3. **Manual desktop/WebView/OS QA + Open Decision #6:** complete the real
   Tauri/WebView/OS manual checks in [docs/qa-matrix.md](qa-matrix.md) §7
   (embedded playback/controls, Open on YouTube, embed-disabled fallback,
   pickers, clipboard, notifications, reveal/delete, OS local codecs, RTL/
   themes/accessibility) on both platforms; resolve or explicitly accept the
   Linux production embedded-player origin issue (error 153, Open Decision #6)
   and verify Windows WebView2 embedded playback (`http://tauri.localhost`).
4. **CI on pushed commit:** push the release commit to a GitHub remote and
   confirm `.github/workflows/ci.yml` is green on that commit (fmt, native and
   WASM clippy, offline tests for shared/fake-engine/core/UI, WASM check, and
   Trunk build). Not possible in this environment (no remote/token).
5. **Tag and GitHub Release:** configure the `TAURI_SIGNING_PRIVATE_KEY` and
   `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` repository secrets (see
   [docs/updater.md](updater.md)), create the `v1.0.0` git tag on the verified
   commit, and publish a GitHub Release containing the verified Windows and
   Ubuntu 22.04-built Linux artifacts with their SHA-256 checksums plus the
   signed updater artifacts and `latest.json` signature manifest produced by
   `.github/workflows/release.yml` (or equivalent signed build). Never upload
   untested or stale `0.1.0` artifacts, and verify the release workflow output
   before announcing the update endpoint as live.
6. **Final smoke from published artifacts:** install/run the downloaded release
   artifacts on clean Windows 10/11 and Ubuntu 22.04/24.04 machines and confirm
   version `1.0.0`, About/diagnostics/docs, missing/present engines, playback,
   download, library, and uninstall. Only then mark T-706 complete, update
   [docs/PROGRESS.md](PROGRESS.md), and close Gate G7.
