# Linux Packaging Guide (T-704)

This document covers how Fetchly is configured and built for Linux (`.deb` and
AppImage), what the packages install, the runtime dependencies they expect,
and what was verified in the release-packaging environment.

Supported v1.0 Linux target: **Ubuntu 22.04+** and equivalent Debian-family or
Fedora-style desktop distributions with WebKitGTK 4.1 and GTK 3. **Current
version: `1.0.1` (2026-12-22) — published on GitHub.** GitHub Release
[v1.0.1](https://github.com/samirammar/Fetchly/releases/tag/v1.0.1) (published
`2026-12-22T13:51:00Z`, annotated tag `v1.0.1` → commit `d7564c34`) contains the
signed `Fetchly_1.0.1_amd64.deb` and `Fetchly_1.0.1_amd64.AppImage` (built by
release workflow run `51072104013` **success** on GitHub Actions
`ubuntu-22.04`, glibc 2.35 baseline) plus their `.sig` files and the live
`latest.json` (now `version: "1.0.1"`, `pub_date`
`2026-12-22T13:57:03.833Z`). The `1.0.1` patch fixes two defects reported from
the published Linux `1.0.0` package: Linux production embedded-player origin
error 153 (now served from a real loopback HTTP origin via the official
`tauri-plugin-localhost` 2.4.0, resolving Open Decision #6) and the AppImage
inherited environment breaking external `yt-dlp`/`FFmpeg` (sanitized
external-engine child environment). The previously published `1.0.0` Linux
`.deb`/AppImage (built on `ubuntu-22.04` / glibc 2.35 baseline by release
workflow run `50962508337` and published at
<https://github.com/samirammar/Fetchly/releases/tag/v1.0.0>) are
**historical/superseded for Linux** by the published `1.0.1` packages; their
sizes/SHA-256 remain in §5 as release evidence. The T-704 verification run was
executed on the Fedora 44 headless authoring host, not on a clean Ubuntu VM.
Clean-machine Ubuntu 22.04/24.04 installation and GUI checks are still **NOT
RUN** manual release QA tracked in [qa-matrix.md](qa-matrix.md) (T-706 `🔄 In
progress`, Gate G7 open). See [release-notes-1.0.md](release-notes-1.0.md) for
the published `1.0.1` patch notes and remaining QA.

## 1. Bundle configuration

`src-tauri/tauri.conf.json` defines the Linux and cross-platform bundle
metadata:

| Field | Value | Purpose |
|---|---|---|
| `productName` | `Fetchly` | Window/desktop name, package filename prefix, and Linux resource directory name (`/usr/lib/Fetchly`). |
| `version` | `1.0.1` | Current release version (bumped from `0.1.0` → `1.0.0` in T-706; `1.0.1` patch published 2026-12-22). |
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

### Linux production loopback HTTP origin (1.0.1)

The `1.0.0` Linux packages served the embedded frontend from
`tauri://localhost`, which YouTube's official embed rejects with player error
153 (dev `http://localhost:1420` worked; Windows production
`http://tauri.localhost` is HTTP). For Linux production builds
(`cfg!(target_os = "linux") && !tauri::is_dev()`), `1.0.1` serves the embedded
Trunk `dist` assets over a real loopback HTTP origin and passes that genuine
origin through the player bridge (no origin spoofing or bypass; CSP/devCsp are
unchanged):

- **Dependency:** `[target.'cfg(target_os = "linux")'.dependencies]
  tauri-plugin-localhost = "2"` in `src-tauri/Cargo.toml` (resolved 2.4.0;
  Linux target only).
- **Origin/port selection (`src-tauri/src/loopback.rs`):** probes an ephemeral
  free port by binding `TcpListener` to `127.0.0.1:0` (never `0.0.0.0` or a
  LAN-reachable host), drops the probe, and uses the strict origin
  `http://127.0.0.1:<port>/`. If allocation fails, setup logs a safe warning
  and falls back to the embedded app URL.
- **Plugin/window wiring (`src-tauri/src/lib.rs`):** the localhost plugin is
  registered only on Linux production with `.host("127.0.0.1")` and the chosen
  port. `src-tauri/tauri.conf.json` main window now has `"create": false`
  (preserving default label `main`, title `Fetchly`, 800×600 dimensions) and is
  created in setup after logging/state initialization: Linux production uses
  `WebviewUrl::External(http://127.0.0.1:<port>/)`; dev
  (`http://localhost:1420`), Windows (`http://tauri.localhost`), and other
  platforms keep `WebviewUrl::App("index.html")`. Committed
  `build.frontendDist` stays `../dist`; runtime setup sets
  `config.build.frontendDist = FrontendDist::Url(origin)` via
  `Context::config_mut` so Tauri treats exactly the real HTTP origin as the app
  URL.
- **Capability:** runtime remote capability `linux-loopback-origin` is scoped
  to window `main`, `.local(false)`, and the exact origin URL
  (`http://127.0.0.1:<port>`), mirroring every least-privilege permission from
  `src-tauri/capabilities/default.json` (`core:default`, `dialog:allow-open`,
  five notification permissions, and scoped `opener:allow-open-url` for
  canonical YouTube watch URLs only). No broad filesystem/shell/HTTP
  permissions are added.
- **Security caveat:** `tauri-plugin-localhost` is an unauthenticated loopback
  HTTP server. It binds only `127.0.0.1` and serves only the embedded public
  frontend assets through Tauri's AssetResolver (no filesystem, download/library
  data, secrets, credentials, tokens, or extra endpoints). A local process can
  fetch the same static bundle already shipped in the app; IPC remains
  ACL-gated/protected by Tauri.

### External engine environment sanitization (AppImage, 1.0.1)

On the `1.0.0` Linux AppImage, the AppImage `AppRun` exported runtime variables
(`APPDIR`, `APPIMAGE`, `OWD`, `LD_LIBRARY_PATH`, `PYTHONHOME` pointing at
`/tmp/.mount.../usr/`, `PYTHONPATH`, `GIO_MODULE_DIR`, `GSETTINGS_SCHEMA_DIR`)
and prepended AppImage mount directories to `PATH`. External Python-based
`yt-dlp` and system `FFmpeg` inherited them and failed to start (user-visible
“The download engine stopped unexpectedly.” / `engine_process_failed`).
`1.0.1` adds pure `sanitized_engine_env(vars)` in
`src-tauri/src/adapters/process_runner.rs`, used by `run_production` for every
external engine child via `.env_clear().envs(sanitized_engine_env(...))`:

- If neither `APPDIR` nor `APPIMAGE` is non-empty, the environment is returned
  unchanged.
- When an AppImage is detected, those eight variables are stripped and `PATH`
  entries equal to or lexically inside the AppImage mount root(s) are removed
  with component-wise path containment while preserving order of other entries
  (dropping `PATH` only if empty). Unrelated variables (`HOME`, `DISPLAY`,
  `WAYLAND_DISPLAY`, `XDG_*`, `LANG`, etc.) are preserved.
- Applies to all external `yt-dlp`/`FFmpeg` child processes (engine probes,
  metadata/search/playlist, downloads); test-only runner environment overrides
  still take precedence. External engines remain unbundled.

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

Current version `1.0.1` on x86_64 is **published** (2026-12-22, release
workflow run `51072104013` **success** on `ubuntu-22.04`): download
`Fetchly_1.0.1_amd64.deb` (9,434,988 B) and `Fetchly_1.0.1_amd64.AppImage`
(87,431,672 B) from the
[v1.0.1 GitHub Release](https://github.com/samirammar/Fetchly/releases/tag/v1.0.1)
(see §5 for exact SHA-256 and `.sig` hashes). Source builds produce the
expected paths below:

- `target/release/bundle/deb/Fetchly_1.0.1_amd64.deb`
- `target/release/bundle/appimage/Fetchly_1.0.1_amd64.AppImage`

The previously published `1.0.0` binaries (historical/superseded for Linux)
were built on GitHub Actions `ubuntu-22.04` by release workflow run `50962508337`
and attached to the [v1.0.0 GitHub Release](https://github.com/samirammar/Fetchly/releases/tag/v1.0.0)
(see §5): the `1.0.0` paths were `target/release/bundle/deb/Fetchly_1.0.0_amd64.deb`
(8,976,754 B) and `target/release/bundle/appimage/Fetchly_1.0.0_amd64.AppImage`
(87,022,072 B). The published `1.0.1` packages were built on the same Ubuntu
22.04 (glibc 2.35) baseline.

Do not run plain `cargo tauri build` on a host without RPM/Pacman tooling: with
`bundle.targets: "all"` Tauri's Linux target expansion also selects `rpm` and
`pacman`, which need `rpmbuild`/`makepkg`. Keeping `"all"` in the config avoids
restricting the Windows target list for T-703; Linux builds select formats with
`--bundles`.

## 4. Installation and runtime dependencies

### Debian package (`.deb`)

```bash
sudo apt install ./Fetchly_1.0.1_amd64.deb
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
chmod +x Fetchly_1.0.1_amd64.AppImage
./Fetchly_1.0.1_amd64.AppImage
```

(For a local source build, substitute
`target/release/bundle/deb/Fetchly_1.0.1_amd64.deb` /
`target/release/bundle/appimage/Fetchly_1.0.1_amd64.AppImage`. Use
`Fetchly_1.0.0_...` filenames only for the historical published `1.0.0`
packages; Linux `1.0.0` packages are superseded by the published `1.0.1`
fixes.)

The AppImage contains the binary, desktop entry, icon, and the same bundled
`docs/` and `THIRD_PARTY_LICENSES.md`/`LICENSE` resources under
`usr/lib/Fetchly/` inside the AppDir (resolved at runtime through
`$APPDIR/usr/lib/Fetchly`).

Runtime caveats:

- The AppImage does **not** bundle the external engines `yt-dlp`/`FFmpeg`/Deno.
- **External engine environment (`1.0.1` fix):** `1.0.0` AppImage `AppRun`
  exported `APPDIR`, `APPIMAGE`, `OWD`, `LD_LIBRARY_PATH`, `PYTHONHOME`,
  `PYTHONPATH`, `GIO_MODULE_DIR`, `GSETTINGS_SCHEMA_DIR`, and mount `PATH`
  entries, causing external `yt-dlp`/`FFmpeg` to fail (user-visible “The
  download engine stopped unexpectedly.”). `1.0.1` sanitizes these for external
  engine child processes and preserves unrelated environment; see the
  subsection in §1.
- **Production origin (`1.0.1` fix):** the Linux production app serves embedded
  frontend assets over `http://127.0.0.1:<ephemeral port>/` through
  `tauri-plugin-localhost` instead of `tauri://localhost` (which YouTube
  rejected with error 153). See the loopback subsection in §1; the server is
  internal to the app runtime and adds no tray/background mode.
- `bundleMediaFramework` is left disabled (Fetchly streams local media through
  its own media endpoints and WebKitGTK, not the `asset://` GStreamer plugin):
  on Linux the player uses the app's tokenized loopback HTTP media server
  (`http://127.0.0.1:<port>/media/<token>/item/<id>`, because WebKitGTK cannot
  stream media from the custom `fetchly-media://` scheme). The linuxdeploy GTK plugin bundles GTK 3, WebKitGTK 4.1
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

## 5. Verification in the T-704 environment (historical) and `1.0.1` patch verification

### `1.0.1` patch verification and publication (2026-12-22)

- **Version consistency:** `1.0.1` in all four workspace crates, `Cargo.lock`,
  and `src-tauri/tauri.conf.json`.
- **Offline tests/builds:** `fetchly-shared` 40; `fetchly` core 477 (320 lib +
  157 integration); `fetchly-ui` 267; `fetchly-fake-engine` 38. New/updated
  coverage: `src-tauri/tests/loopback_config.rs` 6/6 (strict loopback origin,
  ephemeral port, runtime app URL declaration, window `create: false` config,
  capability permission parity, exact-origin URL pattern), `src-tauri/tests/csp_config.rs`
  4/4, `src-tauri/tests/updater_config.rs` 5/5, 19 `process_runner` unit tests,
  and the player-bridge test for the loopback origin. `cargo fmt --check`,
  native/shared/fake-engine clippy, UI host/WASM clippy, WASM check, `trunk
  build`, `cargo check -p fetchly --features tauri/custom-protocol`, and Tauri
  config schema validation (0 errors) passed.
- **Local production-mode debug server smoke:** `cargo tauri build --debug
  --no-bundle --ci` (custom-protocol) under isolated XDG directories listened
  on `127.0.0.1:39841`; `GET /` returned `index.html` with the strict
  production CSP (`'self'`, `frame-src https://www.youtube.com`, `connect-src
  'self' ipc: http://ipc.localhost`) and hashed CSS/JS references; WASM
  returned `200 application/wasm`; the WebView maintained loopback connections.
- **AppImage environment reproduction:** using the captured AppImage runtime
  environment, `yt-dlp --version` and `ffmpeg -version` both exited 1; with
  `sanitized_engine_env` applied both exited 0 (`yt-dlp 2026.12.12`, `ffmpeg
  8.1.3`). The environment sanitization tests cover AppImage markers,
  component-wise `PATH` filtering, trailing slashes, empty `PATH`, non-AppImage
  pass-through, and preservation of unrelated variables.
- **Published 1.0.1 Linux artifacts (verified 2026-12-22):** GitHub Release
  [v1.0.1](https://github.com/samirammar/Fetchly/releases/tag/v1.0.1) was
  published `2026-12-22T13:51:00Z` (not draft/prerelease; annotated tag
  `v1.0.1` tag object `61780e4b…` → commit
  `d7564c34cb6b0a4b94fcee4b835dab4ee256ed26`). Release workflow run
  `51072104013` completed **success**: Linux job `Signed Linux packages
  (Ubuntu 22.04)` 13:40:47→13:51:25 UTC on `ubuntu-22.04`; Windows job
  `Signed Windows packages (NSIS/MSI)` 13:51:28→13:57:32 UTC on
  `windows-latest`. CI runs on `d7564c3` (`51072104157`, `51072092479`) both
  success (prior `b81cc8b` `51055441692` success). Live `latest.json` reports
  `version: "1.0.1"`, `pub_date: "2026-12-22T13:57:03.833Z"`, 3,898 B,
  SHA-256 `5230afc3f122642e6b75aa766fdcb25bbab00399ac1ed3df819f7cc0c7a826b1`,
  all six platform entries.

  | Asset | Bytes | SHA-256 |
  |---|---:|---|
  | `Fetchly_1.0.1_amd64.deb` | 9,434,988 | `c221f6d5da1febe2788ec5d0cc57341aed641eb3f044245a00daf20cdb0ec374` |
  | `Fetchly_1.0.1_amd64.deb.sig` | 432 | `be7873c4869b82f5de32af4995d593e7e054dfcc4664bf6e7224d4ea65e87306` |
  | `Fetchly_1.0.1_amd64.AppImage` | 87,431,672 | `6a205b72dfaa06fdb68f4801c6a13bf8ae7e333e24836848833e6574280c6a86` |
  | `Fetchly_1.0.1_amd64.AppImage.sig` | 436 | `9729ae9437ad2c932db73d26d933cce9ecd4a2ce8139fa058c44e3e2ed100dfe` |
  | `latest.json` | 3,898 | `5230afc3f122642e6b75aa766fdcb25bbab00399ac1ed3df819f7cc0c7a826b1` |

- **Packaged AppImage loopback HTTP smoke (PASS):** the published
  `Fetchly_1.0.1_amd64.AppImage` was downloaded and its SHA-256 matched
  `6a205b72dfaa06fdb68f4801c6a13bf8ae7e333e24836848833e6574280c6a86`; it
  launched on a Fedora desktop with isolated XDG data/config/cache directories.
  `fetchly` listened on `127.0.0.1:33619`; `GET /` returned **200** `text/html`
  with the strict production CSP (`default-src 'self'`, `script-src 'self'
  'wasm-unsafe-eval'` + hashes, `frame-src https://www.youtube.com`,
  `media-src 'self' fetchly-media: http://fetchly-media.localhost http://127.0.0.1:*`,
  `connect-src 'self' ipc: http://ipc.localhost`, no wildcards) and hashed
  JS/CSS references; WASM returned **200 `application/wasm`** (106,839,798 B);
  local logging initialized; the test process was stopped and temporary files
  cleaned up; the existing v1.0.0 user app was left untouched.
- **NOT RUN:** real packaged WebKitGTK embedded YouTube playback retest (confirm
  error 153 gone), real `1.0.1` AppImage UI download with system
  `yt-dlp`/`FFmpeg` (confirm engine failure gone), clean-machine Ubuntu
  22.04/24.04 install/launch/GUI/uninstall, and installed updater e2e
  `1.0.0` → `1.0.1` via the live `latest.json`.

### T-704 environment and `0.1.0` verification (historical)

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

#### Final 1.0.0 release artifacts (GitHub Actions, 2026-12-22 — historical; Linux superseded by 1.0.1)

> **Historical Linux 1.0.0 artifacts:** these published sizes/SHA-256 remain
> release evidence, but the Linux `1.0.0` `.deb`/AppImage contain the two
> defects fixed in `1.0.1` (production `tauri://localhost` origin error 153 and
> AppImage external-engine environment inheritance) and are superseded for
> Linux by the published `1.0.1` packages (see the published `1.0.1` artifacts
> and packaged AppImage smoke in §5 above).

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

Clean-machine verification of the **published `v1.0.1` Linux artifacts**
([`Fetchly_1.0.1_amd64.deb` 9,434,988 B, `Fetchly_1.0.1_amd64.AppImage`
87,431,672 B](https://github.com/samirammar/Fetchly/releases/tag/v1.0.1)) is
required and must be recorded in [qa-matrix.md](qa-matrix.md) before
T-706/G7 sign-off. The previously published
[`v1.0.0` Linux artifacts](https://github.com/samirammar/Fetchly/releases/tag/v1.0.0)
(`Fetchly_1.0.0_amd64.deb`, `Fetchly_1.0.0_amd64.AppImage`) are
historical/superseded for Linux by the published `1.0.1` fixes (origin error
153 and AppImage engine environment). The packaged `1.0.1` AppImage passed a
local loopback HTTP server smoke (§5), but none of the clean-machine/GUI
verification below was possible in the headless authoring environment
(**NOT RUN**):

1. Download and verify the published `1.0.1` `.deb`/AppImage (record SHA-256
   from the actual published artifacts/§5), then install the `.deb` or run the
   AppImage on a clean Ubuntu 22.04 and 24.04 VM/container with a desktop
   session; verify apt resolves every dependency and `fetchly` launches from
   the menu.
2. Confirm About shows `Fetchly 1.0.1`, the engine cards show Missing on a fresh
   profile, and all five documentation buttons open the bundled files without
   the repository present.
3. Install `yt-dlp` and `FFmpeg` (see [engine-setup.md](engine-setup.md)),
   refresh engine status, play a short public video via the official embed and
   verify it loads in the real WebKitGTK build over the loopback HTTP origin
   (no error 153; inspect `http://127.0.0.1:<port>` behavior if possible),
   download a short video at 360p — including from the AppImage with system
   `yt-dlp`/`FFmpeg` to verify engine environment sanitization — play the
   downloaded file in Library with audio/video and seeking, and verify no
   `.part` files remain.
4. Verify **Open on YouTube**, **Open logs folder**, notifications, folder
   picker, file-manager reveal, and RTL/Arabic rendering on real WebKitGTK.
5. Verify **About → Updates** from an installed signed `1.0.0` build offers
   signed `1.0.1` (live `latest.json` reports `1.0.1`), requires explicit
   confirmation, installs and restarts on `1.0.1`, and rejects a tampered
   manifest/package; record the installed-app update e2e result (currently
   **NOT RUN**).
6. Uninstall and confirm no system files are left behind (user data may stay).
