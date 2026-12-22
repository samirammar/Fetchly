# Linux Packaging Guide (T-704)

This document covers how Fetchly is configured and built for Linux (`.deb` and
AppImage), what the packages install, the runtime dependencies they expect,
and what was verified in the release-packaging environment.

Supported v1.0 Linux target: **Ubuntu 22.04+** and equivalent Debian-family or
Fedora-style desktop distributions with WebKitGTK 4.1 and GTK 3. The T-704
verification run below was executed on the Fedora 44 headless authoring host,
not on a clean Ubuntu VM. The final `1.0.0` `.deb` and AppImage were later built
on GitHub Actions `ubuntu-22.04` (glibc 2.35 baseline) by release workflow run
`50962508337` and published at <https://github.com/samirammar/Fetchly/releases/tag/v1.0.0>
(sizes/SHA-256 below and in [release-notes-1.0.md](release-notes-1.0.md)).
Clean-machine Ubuntu 22.04/24.04 installation and GUI checks are still **NOT
RUN** manual release QA tracked in [qa-matrix.md](qa-matrix.md) (T-706 blocked,
Gate G7 open).

## 1. Bundle configuration

`src-tauri/tauri.conf.json` defines the Linux and cross-platform bundle
metadata:

| Field | Value | Purpose |
|---|---|---|
| `productName` | `Fetchly` | Window/desktop name, package filename prefix, and Linux resource directory name (`/usr/lib/Fetchly`). |
| `version` | `1.0.0` | Release version (bumped from `0.1.0` in T-706). |
| `identifier` | `com.samirammar.fetchly` | Stable app data/log directory and package identity. |
| `bundle.targets` | `"all"` | Shared configuration for Linux, Windows (NSIS/MSI), and other Tauri bundle targets. On Linux, pass `--bundles deb` or `--bundles appimage` because the full set also includes RPM and Pacman targets that require host tools (`rpmbuild`, `makepkg`). |
| `bundle.category` | `Video` | Freedesktop desktop categories `AudioVideo;Video;` and macOS video category. |
| `bundle.shortDescription` | `Lightweight YouTube video player, downloader, and local library` | `.desktop` `Comment=` and first line of the Debian `Description:`. |
| `bundle.longDescription` | Multi-paragraph app description | Debian long description, Windows installer description. |
| `bundle.publisher` / `bundle.copyright` | `Fetchly contributors` / `Copyright (c) 2026 Fetchly contributors` | Maintainer/installer metadata. The generated deb `Maintainer` field comes from Cargo `authors` (`Fetchly contributors`, no email); updating Cargo metadata to include a contact email is a non-blocking follow-up outside T-704's config/docs scope. |
| `bundle.license` / `bundle.licenseFile` | `MIT` / `../LICENSE` | RPM/license metadata and Windows installer license file. |
| `bundle.icon` | `32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.icns`, `icon.ico` | All referenced files exist in `src-tauri/icons/`; PNG dimensions validated (32, 128, 256; `icon.png` is 512×512 for the window icon). |

### Bundled documentation resources

The About page's `open_document` command resolves allowlisted documents inside
the Tauri resource directory (`app.path().resource_dir()`), falling back to the
repository root in development. On Linux packaged builds, Tauri resolves the
resource directory to `/usr/lib/<productName>` for `.deb` installations
(`/usr/lib/Fetchly`) and `$APPDIR/usr/lib/Fetchly` inside an AppImage. The
`bundle.resources` map copies the files to the exact relative paths expected by
`src-tauri/src/app/commands/diagnostics.rs`:

| Repository source | Installed resource path | About document ID |
|---|---|---|
| `docs/user-guide.md` | `docs/user-guide.md` | `user_guide` |
| `docs/usage-policy.md` | `docs/usage-policy.md` | `usage_policy` |
| `THIRD_PARTY_LICENSES.md` | `THIRD_PARTY_LICENSES.md` | `third_party_licenses` |
| `docs/engine-setup.md` | `docs/engine-setup.md` | `engine_setup` |
| `docs/keyboard-shortcuts.md` | `docs/keyboard-shortcuts.md` | `keyboard_shortcuts` |
| `LICENSE` | `LICENSE` | (not opened in About; shipped for license visibility) |

Because the resource map uses explicit target paths, the resolver's canonical
containment check succeeds and no Rust source change is required. The same map
applies to future Windows packages (resource directory = executable folder).

### Debian package metadata

Tauri automatically appends `libwebkit2gtk-4.1-0` and `libgtk-3-0` to the
Debian `Depends:` field. T-704 adds:

- `Depends: xdg-utils` — used by `tauri-plugin-opener` (`xdg-open`) for
  **Open on YouTube**, **Open logs folder**, and opening bundled documents.
- `Recommends: gstreamer1.0-plugins-base, gstreamer1.0-plugins-good,
  gstreamer1.0-gtk3, gstreamer1.0-libav` — GStreamer plugins needed by WebKitGTK
  for local `<video>`/audio playback of downloaded MP4/M4A files. They are
  recommended rather than hard dependencies so minimal/headless installations
  can still install the app; users who pass `--no-install-recommends` should
  install them manually for in-app playback.
- `Section: video`, `Priority: optional`.

Ubuntu 24.04 renamed some Debian packages with the `t64` suffix (for example
`libwebkit2gtk-4.1-0t64`, `libgtk-3-0t64`); those packages satisfy the
22.04-era dependency names declared by Tauri. If a future distribution changes
the names without compatibility provides, update `bundle.linux.deb.depends` or
the Tauri version in a follow-up.

## 2. Build prerequisites (Ubuntu 22.04+)

Install the Tauri 2 Linux build dependencies:

```bash
sudo apt update
sudo apt install build-essential curl wget file pkg-config libssl-dev \
  libgtk-3-dev libwebkit2gtk-4.1-dev libsoup-3.0-dev librsvg2-dev \
  libxdo-dev libayatana-appindicator3-dev patchelf
```

Plus the project toolchain documented in [dev-environment.md](dev-environment.md):

- Rust stable (`rustc`/`cargo` 1.98.1 verified) with the
  `wasm32-unknown-unknown` target
- Trunk 0.22.2
- Tauri CLI v2 (`cargo tauri --version` → `tauri-cli 2.13.1`)
- For AppImage builds: network access on the first build (Tauri downloads
  `linuxdeploy`, `AppRun`, and the AppImage output plugin into
  `~/.cache/tauri`). `patchelf` is a standard Tauri Linux prerequisite for
  AppImage/tooling workflows; the T-704 build succeeded without it on the
  Fedora 44 host because only Tauri's embedded linuxdeploy GTK plugin path was
  used, but keep it installed on build machines.

External runtime engines are **not** build dependencies and are not bundled:
`yt-dlp` (required), `FFmpeg` (required for video muxing; audio-only M4A does
not need it), and optional Deno (recommended for newer `yt-dlp` builds). See
[engine-setup.md](engine-setup.md).

On Fedora hosts the package names are `webkit2gtk4.1-devel`, `gtk3-devel`,
`libsoup3-devel`, `librsvg2-devel`, `openssl-devel`, `patchelf`, and
`gstreamer1-plugins-{base,good,bad-free}` plus `gstreamer1-plugins-good-gtk`
(provides the GTK video sink).

## 3. Build commands

From the repository root:

```bash
# Debian package (pure-Rust bundling; does not require dpkg-deb or rpmbuild)
cargo tauri build --bundles deb

# AppImage (downloads linuxdeploy/AppRun tooling on first run)
cargo tauri build --bundles appimage

# Both formats in one release build
cargo tauri build --bundles deb,appimage
```

`cargo tauri build` runs `trunk build` for the Leptos/WASM UI and then builds
the release binary with the workspace release profile (LTO, strip, abort). On a
cold build this can take several minutes.

Artifacts for version `1.0.0` on x86_64 (source builds; the published binaries
were built on GitHub Actions `ubuntu-22.04` by release workflow run `50962508337`
and are attached to the [v1.0.0 GitHub Release](https://github.com/samirammar/Fetchly/releases/tag/v1.0.0) —
see §5):

- `target/release/bundle/deb/Fetchly_1.0.0_amd64.deb` (published: 8,976,754 B)
- `target/release/bundle/appimage/Fetchly_1.0.0_amd64.AppImage` (published: 87,022,072 B)

Do not run plain `cargo tauri build` on a host without RPM/Pacman tooling: with
`bundle.targets: "all"` Tauri's Linux target expansion also selects `rpm` and
`pacman`, which need `rpmbuild`/`makepkg`. Keeping `"all"` in the config avoids
restricting the Windows target list for T-703; Linux builds select formats with
`--bundles`.

## 4. Installation and runtime dependencies

### Debian package (`.deb`)

```bash
sudo apt install ./target/release/bundle/deb/Fetchly_1.0.0_amd64.deb
fetchly                  # or launch Fetchly from the desktop menu
sudo apt remove fetchly  # uninstall (keeps user data under ~/.local/share)
```

The package installs:

- `/usr/bin/fetchly` — release binary
- `/usr/share/applications/Fetchly.desktop` — desktop entry (`Name=Fetchly`,
  `Exec=fetchly`, `Icon=fetchly`, `Categories=AudioVideo;Video;` plus the short
  description as `Comment`)
- `/usr/share/icons/hicolor/{32x32,128x128,256x256@2}/apps/fetchly.png` — icons
- `/usr/lib/Fetchly/docs/{user-guide,usage-policy,engine-setup,keyboard-shortcuts}.md`,
  `/usr/lib/Fetchly/THIRD_PARTY_LICENSES.md`, `/usr/lib/Fetchly/LICENSE` —
  bundled documentation resources found by About `open_document`

Runtime dependencies declared by the package: `libwebkit2gtk-4.1-0`,
`libgtk-3-0`, `xdg-utils`; recommended GStreamer packages for local media
playback as listed above. External `yt-dlp`/`FFmpeg` binaries must still be
installed separately and configured in Settings or placed on `PATH`.

### AppImage

```bash
chmod +x target/release/bundle/appimage/Fetchly_1.0.0_amd64.AppImage
./target/release/bundle/appimage/Fetchly_1.0.0_amd64.AppImage
```

The AppImage contains the binary, desktop entry, icon, and the same bundled
`docs/` and `THIRD_PARTY_LICENSES.md`/`LICENSE` resources under
`usr/lib/Fetchly/` inside the AppDir (resolved at runtime through
`$APPDIR/usr/lib/Fetchly`).

Runtime caveats:

- The AppImage does **not** bundle the external engines `yt-dlp`/`FFmpeg`/Deno.
- `bundleMediaFramework` is left disabled (Fetchly streams local media through
  its own `fetchly-media://` protocol and WebKitGTK, not the `asset://`
  GStreamer plugin). The linuxdeploy GTK plugin bundles GTK 3, WebKitGTK 4.1
  (including WebKit processes and injected bundle), and GStreamer **core**
  libraries from the build host, but it does **not** bundle GStreamer plugin
  modules (`libgst*.so` codec/plugin files) or `xdg-utils`. The AppImage
  therefore still expects host GStreamer plugin packages
  (`gstreamer1.0-plugins-base`, `gstreamer1.0-plugins-good`,
  `gstreamer1.0-gtk3`, `gstreamer1.0-libav`) for local playback, plus
  `xdg-utils` for opening links, logs, and bundled documents.
- **Build-host baseline matters:** AppImages do not bundle glibc, and the
  bundled GTK/WebKitGTK/GStreamer libraries come from the build host. Build
  release artifacts on the oldest supported distribution (Ubuntu 22.04,
  glibc 2.35) so they run on Ubuntu 22.04+. An AppImage built on a newer
  distribution (such as the Fedora 44 verification host used here) inherits
  newer glibc/library requirements and is only suitable for hosts at least
  that new.
- Some distributions require FUSE 2 to mount AppImages. If FUSE is unavailable,
  run with `--appimage-extract-and-run` or extract the AppImage manually.
- AppImages are not signed in v1.0.

## 5. Verification in the T-704 environment

**Environment:** Fedora Linux 44 (Workstation, x86_64, headless), `rustc`/`cargo`
1.98.1, Trunk 0.22.2, `tauri-cli` 2.13.1, WebKitGTK 4.1 2.54.3, GTK 3.24.52,
libsoup 3.6.6, GStreamer 1.28.9, `desktop-file-validate` present, `dpkg-deb`
and `rpmbuild` **not** installed (Tauri's pure-Rust deb bundler does not need
`dpkg-deb`), `patchelf` not found in PATH (the AppImage build still completed
using Tauri's embedded linuxdeploy GTK plugin). Host glibc is 2.43.

**Build commands and results:**

> **Note:** The packages recorded below were built locally while the workspace
> version was the pre-release `0.1.0`. They remain historical T-704 compatibility
> and packaging evidence only; they are **not** `1.0.0` release artifacts. The
> ignored local `target/` copies of these `0.1.0` bundles are stale and must not
> be published. Final `1.0.0` `.deb`/AppImage packages were built on GitHub
> Actions `ubuntu-22.04` by release workflow run `50962508337` and published in
> the v1.0.0 GitHub Release — see the next subsection.

| Command | Result | Artifact |
|---|---|---|
| `cargo tauri build --bundles deb --ci` | **PASS** — cold release build (LTO) 10m 50s, including `trunk build`; deb bundling succeeded | `target/release/bundle/deb/Fetchly_0.1.0_amd64.deb` — **7,872,572 bytes (7.51 MiB)**, SHA-256 `13d26f3a009e3e1a2b99db68f21a5bc068a8291ed929ee00e043283cf1bff12d` |
| `cargo tauri build --bundles appimage --ci` | **PASS** — release rebuild 3m 52s; downloaded AppRun, linuxdeploy, and linuxdeploy-plugin-appimage into `~/.cache/tauri`; AppImage creation succeeded | `target/release/bundle/appimage/Fetchly_0.1.0_amd64.AppImage` — **109,660,664 bytes (104.58 MiB)**, SHA-256 `b9ed2e8f5d13f0baf4c4a6d820ccafe50ae979bef82c7d93599ef9efb2579330` |

#### Final 1.0.0 release artifacts (GitHub Actions, 2026-12-22)

Built and published by `.github/workflows/release.yml` run `50962508337`
(**success**; Linux job `Signed Linux packages (Ubuntu 22.04)` success
03:22:46→03:38:42 UTC) on the GitHub Actions `ubuntu-22.04` runner (glibc 2.35
baseline), in the
[v1.0.0 GitHub Release](https://github.com/samirammar/Fetchly/releases/tag/v1.0.0).
The first release attempt run `50958117223` failed after Linux bundles were
built because the password secret contained a trailing newline; workflow commit
`7a119fe` normalizes CR/LF before build and the rerun succeeded.

| Asset | Bytes | SHA-256 | Notes |
|---|---:|---|---|
| `Fetchly_1.0.0_amd64.deb` | 8,976,754 | `21d6f794c1e2e05e9cf4487acb7ac787a56c8af1452cc0993f55245702236804` | Built on Ubuntu 22.04 (glibc 2.35 baseline) |
| `Fetchly_1.0.0_amd64.deb.sig` | 432 | `748d0f0a54d8bcf1112863afead57d40789845b757a36b012fe18950e494673b` | Updater minisign signature |
| `Fetchly_1.0.0_amd64.AppImage` | 87,022,072 | `3138044e8a98afd81000a54da9a87e760ead28377cac2448a4bdbfa73fde6bb5` | Built on Ubuntu 22.04; AppImage not code-signed |
| `Fetchly_1.0.0_amd64.AppImage.sig` | 436 | `b95a74d1f89b1e0f5ef9bb5ce384f92bf6a622cc3897f7ec0da051d469c7cfac` | Updater minisign signature |
| `latest.json` | 3,898 | `ce2ae746a48f39017d0185fc5feb379d8fc7d44c089ceeab330560d59172200c` | Live manifest with all 6 platform entries |

The published Linux archives were not unpacked/re-inspected here beyond
size/SHA-256 and manifest verification; T-704's local `0.1.0` inspection above
verified package metadata, `.desktop`, icons, dependencies, and bundled docs
for the same configuration.

**Verification commands and results:**

| Check | Result |
|---|---|
| `cargo test -p fetchly --test csp_config --offline` | **PASS** — 4/4 (production CSP, dev CSP, least-privilege capabilities, opener scope) with updated config |
| `cargo check -p fetchly --offline` | **PASS** (Tauri config/build-script/generate_context load) |
| `cargo clippy -p fetchly --all-targets --offline -- -D warnings` | **PASS** |
| `cargo fmt --check` | **PASS** (no Rust changes) |
| `cargo test -p fetchly --offline` | **PASS** — 445 passed (299 lib + 146 integration) on clean rerun; see test-flake note below |
| `.deb` inspection (`ar x` + `tar`, no system install) | **PASS** — `debian-binary` = `2.0`; `control.tar.gz` has `control` + `md5sums` (12 files); `data.tar.gz` has `/usr/bin/fetchly` (14,993,480 B, mode 755), `/usr/share/applications/Fetchly.desktop`, three hicolor icons, and all bundled docs/license resources |
| `.deb` `control` fields | **PASS** — `Package: fetchly`, `Version: 0.1.0`, `Architecture: amd64`, `Installed-Size: 14916`, `Maintainer: Fetchly contributors`, `Section: video`, `Priority: optional`, `Depends: xdg-utils, libwebkit2gtk-4.1-0, libgtk-3-0`, `Recommends: gstreamer1.0-plugins-base, gstreamer1.0-plugins-good, gstreamer1.0-gtk3, gstreamer1.0-libav`; short + long descriptions present |
| `desktop-file-validate` on package `.desktop` (deb and AppImage) | **PASS** — exit 0; `Name=Fetchly`, `Exec=fetchly`, `Icon=fetchly`, `Categories=AudioVideo;Video;`, `Comment` = short description, `Terminal=false`, `Type=Application` |
| Package icon validation (Pillow) | **PASS** — 32×32, 128×128, 256×256 (`128x128@2x.png` installed under `hicolor/256x256@2`) valid PNGs |
| Bundled docs resolution simulation (repo SHA-256 vs deb vs AppImage) | **PASS** — all 6 resources (`.deb` and AppImage extracted `usr/lib/Fetchly/{docs/user-guide.md,docs/usage-policy.md,docs/engine-setup.md,docs/keyboard-shortcuts.md,THIRD_PARTY_LICENSES.md,LICENSE}`) exist inside the resource root, match repository bytes, and resolve under the `DocumentationId` relative paths (`THIRD_PARTY_LICENSES.md` at resource root, the other four under `docs/`); canonical containment passes |
| AppImage extraction (`--appimage-extract`, no FUSE) | **PASS** — exit 0; AppDir contains `AppRun`, `AppRun.wrapped`, `apprun-hooks/linuxdeploy-plugin-gtk.sh`, `.DirIcon`/`Fetchly.desktop`/`fetchly.png` symlinks, `Fetchly.png`, `usr/bin/fetchly` (15,031,233 B, mode 755), same `.desktop`, GTK/WebKitGTK/GStreamer core libs, WebKit processes, typelibs, and the bundled resources at `usr/lib/Fetchly/`; 551 files / 294 MB extracted |
| Binary bundle markers | **PASS** — deb binary contains `__TAURI_BUNDLE_TYPE_VAR_DEB`; AppImage binary contains `__TAURI_BUNDLE_TYPE_VAR_APP`; original `target/release/fetchly` restored to `UNK` marker after bundling |
| `ldd` on deb binary (host) | **PASS** — no missing shared libraries on the Fedora 44 host (`libwebkit2gtk-4.1.so.0`, `libgtk-3.so.0`, `libsoup-3.0.so.0`, `libjavascriptcoregtk-4.1.so.0`, etc. resolve) |

**Important compatibility finding — glibc baseline (resolved for published
1.0.0):** the release binary built locally on Fedora 44 references `GLIBC_2.39`
symbols (oldest-to-newest observed: `GLIBC_2.17` … `GLIBC_2.39`; host glibc
2.43). Ubuntu 22.04 provides glibc 2.35 and Ubuntu 24.04 provides glibc 2.39,
so the local Fedora 44 `0.1.0` artifacts are **not runnable on Ubuntu 22.04**
and are not final release binaries. **Release follow-up completed:** the final
`Fetchly_1.0.0_amd64.deb`/`AppImage` were built by the release workflow on
GitHub Actions `ubuntu-22.04` (glibc 2.35 baseline) and published in `v1.0.0`
(see above), resolving the build-host baseline limitation. The AppImage still
bundles libraries from its build host (the Ubuntu 22.04 runner) and does not
bundle GStreamer plugin modules or `xdg-utils`; clean-machine Ubuntu 22.04/24.04
install/GUI smoke tests remain **NOT RUN**.

**Not verified (headless/no system modification):**

- Clean Ubuntu 22.04/24.04 VM install (`apt install ./Fetchly_...deb`), desktop
  launch, embedded YouTube playback, short download, local `<video>` playback,
  OS notifications/clipboard/pickers/opener, and uninstall — **NOT RUN**;
  deferred to T-706/manual QA (see §6 and `qa-matrix.md`).
- Running the packaged GUI binary headless — no X/Wayland display or Xvfb is
  available on the authoring host; no GUI smoke was claimed.
- Windows package build/publish — performed by release workflow run
  `50962508337` on `windows-latest` (unsigned Authenticode); Windows runtime
  smoke tests remain **NOT RUN** (see [qa-matrix.md](qa-matrix.md) §9).
- Test note: one `cargo test -p fetchly --offline` run executed concurrently
  with another cargo process hit a timing failure in
  `download_manager::active_downloads_never_exceed_the_configured_concurrency_limit`
  (`assert!(active.is_empty())` while the final state event was not yet
  recorded). The isolated test passed 3/3 reruns and a clean full-suite rerun
  passed 445/445. This is a pre-existing test timing race unrelated to the
  config/docs changes (no Rust source changed); T-706/follow-up should harden
  the test to wait for terminal events, not only status.

## 6. Manual clean-machine checklist (T-706 / release QA)

Clean-machine verification of the published
[`v1.0.0` Linux artifacts](https://github.com/samirammar/Fetchly/releases/tag/v1.0.0)
(`Fetchly_1.0.0_amd64.deb`, `Fetchly_1.0.0_amd64.AppImage`) was not possible in
the headless authoring environment and must be recorded in
[qa-matrix.md](qa-matrix.md) before T-706/G7 sign-off:

1. Download and verify the `.deb`/AppImage (SHA-256 in the release notes), then
   install the `.deb` or run the AppImage on a clean Ubuntu 22.04 and 24.04
   VM/container with a desktop session; verify apt resolves every dependency
   and `fetchly` launches from the menu.
2. Confirm About shows `Fetchly 1.0.0`, the engine
   cards show Missing on a fresh profile, and all five documentation buttons
   open the bundled files without the repository present.
3. Install `yt-dlp` and `FFmpeg` (see [engine-setup.md](engine-setup.md)),
   refresh engine status, play a short public video via the official embed
   (note Open Decision #6 production Linux error 153), download a short video
   at 360p, play the downloaded file in Library with audio/video and seeking,
   and verify no `.part` files remain.
4. Verify **Open on YouTube**, **Open logs folder**, notifications, folder
   picker, file-manager reveal, and RTL/Arabic rendering on real WebKitGTK.
5. Uninstall and confirm no system files are left behind (user data may stay).
