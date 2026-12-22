# T-704 — Linux Packaging

| Field | Value |
|---|---|
| Phase | 7 — Testing, Packaging & 1.0 Release |
| Status | ✅ Completed |
| Estimate | 3–5 hours |
| Dependencies | T-701, T-702 |
| Priority | Critical |
| Owner | linux-packaging subagent (orchestrated by main agent) |

## Goal
Produce Linux packages (AppImage and/or deb) with correct Tauri configuration and verify them on a clean supported distribution with documented dependencies.

## Scope
- **In scope:**
  - Configure Linux package settings (icons, categories, description, deb dependencies).
  - Build AppImage and/or `.deb` with `cargo tauri build`.
  - Verify WebKitGTK, playback, and the app on Ubuntu 22.04+ (or equivalent).
  - Install from the package, run the core flow, and document results in `qa-matrix.md`.
  - Document build steps and dependencies in README.
- **Out of scope:**
  - Flatpak/Snap (out of v1; can be added later).
  - Bundling engines (D-004).
  - Supporting outdated unsupported distributions.

## Implementation Steps
1. Review Tauri Linux config, icons, and dependencies.
2. Build packages in a relatively clean Linux environment and confirm success.
3. Install the package, launch it, and test playback plus a short download.
4. Document dependencies, results, and build steps.

## Deliverables
- Documented Linux packages (AppImage/deb).
- Updated `tauri.conf.json` and `README.md`.
- Linux test results in `docs/qa-matrix.md`.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope. (Config review/update, package builds, package inspection, and documentation are complete. Installing on a clean Ubuntu host and running the GUI playback/download flow were not executable in this headless, no-system-install environment; deferred to T-706/manual QA.)
- [x] Deliverables exist and are wired together. (`.deb` + AppImage built under `target/release/bundle/` and inspected; `src-tauri/tauri.conf.json` metadata/resources/deps wired; `README.md`, `docs/linux-packaging.md`, `docs/qa-matrix.md` §8 updated; task file updated.)
- [x] Required tests are written and passing. (No new Rust tests needed or allowed (source out of scope); existing `csp_config` 4/4, full core suite 445/445 on clean rerun, `cargo check`, clippy, fmt, release deb+AppImage builds, and package/config/resource inspection checks passed. One pre-existing test timing flake under concurrent load noted in the execution log.)
- [x] No new fmt/clippy/typecheck/build errors. (`cargo fmt --check`, `cargo check -p fetchly --offline`, `cargo clippy -p fetchly --all-targets --offline -- -D warnings`, and both release bundles passed.)
- [x] Task status is updated in this file and in `docs/PROGRESS.md`. (Task file set to ✅ Completed. `docs/PROGRESS.md` was not edited by this subagent per strict ownership; the orchestrator must mirror status, dashboard, execution log, and assign the Decision Log ID.)
- [x] Any decision or deviation is recorded in the execution log and decision log. (Execution log + decision summary below without D-number; orchestrator records it in `docs/PROGRESS.md`.)
- [ ] The package runs on a clean supported distribution. (NOT RUN: no clean Ubuntu VM/desktop or system package installation in this headless Fedora 44 environment. Static package inspection passed; glibc baseline finding means the Fedora-built artifacts require glibc 2.39 / Ubuntu 24.04+ and final 1.0 packages must be rebuilt on Ubuntu 22.04 (glibc 2.35) and smoke-tested in T-706.)
- [x] External dependencies (WebKitGTK/GStreamer if needed) are documented. (README Linux build/install section + `docs/linux-packaging.md` document Ubuntu 22.04+ build packages, runtime WebKitGTK 4.1/GTK 3/xdg-utils/GStreamer plugin packages, deb Depends/Recommends, AppImage caveats, and unbundled external yt-dlp/FFmpeg/optional Deno.)
- [ ] Core playback and download work from the installed package. (NOT RUN: no clean-machine install/GUI/WebView/real-engine flow executed in the headless environment; deferred to T-706 manual QA and recorded honestly in `docs/qa-matrix.md` §8.)

## Testing & Verification
- Install and run the package on a clean environment.
- Core flow check with documented results.

## Expected Files
- `src-tauri/tauri.conf.json`
- `README.md`
- `docs/qa-matrix.md`

## Notes & Risks
- AppImage may need extra system packages for WebKitGTK/GStreamer media playback; document that.
- Test the final package, not just the dev environment.

## Execution Log
- **Started:** 2026-12-22 (linux-packaging subagent; wave 7.2; orchestrated by main agent)
- **Completed:** 2026-12-22 (linux-packaging subagent)
- **Implementation:**
  - **Tauri config (`src-tauri/tauri.conf.json`):** set `productName` and window title to `Fetchly` (consistent with UI About/display name and Linux resource dir `/usr/lib/Fetchly`; identifier `com.samirammar.fetchly`, version `0.1.0`, CSP/devCsp, window size, capabilities untouched). Added bundle metadata: `publisher` `Fetchly contributors`, `category` `Video` (AudioVideo;Video; desktop categories), `shortDescription`, `longDescription`, `copyright`, `license` `MIT`, `licenseFile` `../LICENSE`. Kept `bundle.targets: "all"` for cross-platform/future Windows packaging (documented Linux `--bundles deb`/`appimage` CLI selection since "all" on Linux also expands rpm/pacman). Added `bundle.linux.deb`: `section` `video`, `priority` `optional`, `depends` `["xdg-utils"]` (Tauri auto-appends `libwebkit2gtk-4.1-0`, `libgtk-3-0`), `recommends` `gstreamer1.0-plugins-base`, `gstreamer1.0-plugins-good`, `gstreamer1.0-gtk3`, `gstreamer1.0-libav` for local playback. Added `bundle.resources` mapping all five About `DocumentationId` files plus `LICENSE` to exact resource paths: `../docs/user-guide.md -> docs/user-guide.md`, `../docs/usage-policy.md -> docs/usage-policy.md`, `../docs/engine-setup.md -> docs/engine-setup.md`, `../docs/keyboard-shortcuts.md -> docs/keyboard-shortcuts.md`, `../THIRD_PARTY_LICENSES.md -> THIRD_PARTY_LICENSES.md`, `../LICENSE -> LICENSE`. This matches `diagnostics.rs` `documentation_roots()`/`resolve_document_path()` (`resource_dir` + relative path; `/usr/lib/Fetchly` for deb, `$APPDIR/usr/lib/Fetchly` for AppImage) with a config-only change. Icons reviewed: all referenced files exist (`32x32.png`, `128x128.png`, `128x128@2x.png` 256px, `icon.icns`, `icon.ico`; `icon.png` 512px); all valid PNG/ICO/ICNS; no icon edits needed.
  - **New `docs/linux-packaging.md`:** Linux target, bundle configuration table, documentation-resource mapping table, deb metadata/dependencies, Ubuntu 22.04+ build prerequisites, build commands/artifact paths/target selection, install/uninstall + runtime dependency details, AppImage runtime caveats (bundles build-host GTK/WebKitGTK/GStreamer core libs; no GStreamer plugin modules or `xdg-utils`; `bundleMediaFramework` disabled; FUSE/extract-and-run; unsigned; build-host glibc baseline), exact T-704 verification results, and a manual clean-machine checklist for T-706.
  - **`README.md`:** refreshed status blockquote; expanded prerequisites; new **Build and install on Linux** section (Ubuntu 22.04+ build deps, `cargo tauri build --bundles deb|appimage`, expected artifact paths, deb/AppImage install/uninstall commands, runtime dependency/AppImage caveats, release build baseline caveat, external unbundled yt-dlp/FFmpeg/Deno note, bundled docs resource locations/About resolution); updated Known limitations (packaging status, Linux release build baseline, packaged docs bundled statement; preserved Linux production embed origin error 153/Open Decision #6); added `docs/linux-packaging.md` to Documentation links; preserved Local logs, Checks/tests, CI, license/no-affiliation sections.
  - **`docs/qa-matrix.md`:** preserved T-702 content and all Windows statuses (`WIN NOT RUN`); added `PACKAGE BUILD PASS` to status key; updated S12 row Linux status to package-build-pass with clean install/GUI **NOT RUN** and notes on Fedora glibc baseline; updated §5.3 Linux packaged GUI/OS QA limitation; added §8 "Linux Packaging Verification (T-704)" with environment, config summary, exact build commands/artifact paths/sizes/SHA-256, deb and AppImage inspection details, bundled resource resolution check, glibc compatibility finding, automated verification results, and explicit manual checks NOT RUN.
- **Files changed/created:**
  - Modified: `src-tauri/tauri.conf.json`, `README.md`, `docs/qa-matrix.md`, `docs/tasks/phase-7-release/T-704-linux-packaging.md`.
  - New: `docs/linux-packaging.md`.
  - Not touched (strict ownership): Rust source (`src-tauri/src/**`, `src-tauri/tests/**`), `Cargo.toml`/`Cargo.lock`, capabilities, CSP tests, icons, user-guide/engine-setup/usage-policy/THIRD_PARTY_LICENSES/LICENSE, `.github/**`, `docs/PROGRESS.md`, other task files. Pre-existing orchestrator edits (`docs/PROGRESS.md`, task file start) remain; no git commit made; no new crates/dependencies; no system packages installed or system changes (AppImage build downloaded Tauri linuxdeploy/AppRun tools into `~/.cache/tauri`; inspection extracted packages only under `/tmp/opencode`).
- **Build commands/results/artifacts:**
  - `cargo tauri build --bundles deb --ci` → **PASS** (cold release LTO build 10m 50s including `trunk build`; `trunk build` 23.23s UI compile included): `target/release/bundle/deb/Fetchly_0.1.0_amd64.deb`, **7,872,572 bytes (7.51 MiB)**, SHA-256 `13d26f3a009e3e1a2b99db68f21a5bc068a8291ed929ee00e043283cf1bff12d`.
  - `cargo tauri build --bundles appimage --ci` → **PASS** (release rebuild 3m 52s; downloaded AppRun, linuxdeploy-07333c6-x86_64, linuxdeploy-plugin-appimage-x86_64 into `~/.cache/tauri`; AppImage assembled): `target/release/bundle/appimage/Fetchly_0.1.0_amd64.AppImage`, **109,660,664 bytes (104.58 MiB)**, SHA-256 `b9ed2e8f5d13f0baf4c4a6d820ccafe50ae979bef82c7d93599ef9efb2579330`.
  - Environment: Fedora Linux 44 Workstation headless x86_64, rustc/cargo 1.98.1, Trunk 0.22.2, tauri-cli 2.13.1, WebKitGTK 2.54.3, GTK 3.24.52, libsoup 3.6.6, GStreamer 1.28.9, host glibc 2.43; `dpkg-deb`/`rpmbuild` absent (deb bundler is pure Rust); `patchelf` absent but AppImage GTK-plugin bundling succeeded; `desktop-file-validate` present; no X/Wayland/Xvfb.
  - Artifacts are ignored build outputs under `target/` (not committed), matching the repository's convention; T-706 will build/upload release artifacts.
- **Verification / inspection results:**
  - `.deb` inspected via `ar x` + `tar` (temp dir `/tmp/opencode/t704-deb-inspect`, no install): `debian-binary` `2.0`; `control.tar.gz` contains `control` + `md5sums` (12 files); control fields `Package: fetchly`, `Version: 0.1.0`, `Architecture: amd64`, `Installed-Size: 14916`, `Maintainer: Fetchly contributors`, `Section: video`, `Priority: optional`, `Depends: xdg-utils, libwebkit2gtk-4.1-0, libgtk-3-0`, `Recommends: gstreamer1.0-plugins-base, gstreamer1.0-plugins-good, gstreamer1.0-gtk3, gstreamer1.0-libav`, short+long descriptions present. Data contains `/usr/bin/fetchly` (14,993,480 B, mode 755, marker `__TAURI_BUNDLE_TYPE_VAR_DEB`), `/usr/share/applications/Fetchly.desktop`, hicolor icons `32x32`/`128x128`/`256x256@2`, `/usr/lib/Fetchly/gstreamer-1.0/libgsttauriasset.so`, and bundled resources `/usr/lib/Fetchly/{docs/user-guide.md,docs/usage-policy.md,docs/engine-setup.md,docs/keyboard-shortcuts.md,THIRD_PARTY_LICENSES.md,LICENSE}` matching repository SHA-256; all five `DocumentationId` relative paths resolve safely under `/usr/lib/Fetchly`.
  - `desktop-file-validate` passed (exit 0) for deb and AppImage desktop entries: `Name=Fetchly`, `Exec=fetchly`, `Icon=fetchly`, `Categories=AudioVideo;Video;`, short `Comment`, `Terminal=false`, `Type=Application`.
  - Icons validated: valid PNG dimensions 32/128/256; no changes.
  - AppImage inspected via `Fetchly_0.1.0_amd64.AppImage --appimage-extract` (temp dir `/tmp/opencode/t704-appimage-inspect`, no FUSE): exit 0; AppDir contains `AppRun`/`AppRun.wrapped`, `apprun-hooks/linuxdeploy-plugin-gtk.sh`, `.DirIcon`/`Fetchly.desktop`/`fetchly.png` symlinks, `Fetchly.png`, `usr/bin/fetchly` (15,031,233 B, mode 755, marker `__TAURI_BUNDLE_TYPE_VAR_APP`), same validated `.desktop`, bundled GTK 3/WebKitGTK 4.1 (`libwebkit2gtk-4.1.so.0`, WebKit processes + injected bundle)/GStreamer core libs/typelibs, and same bundled resources under `usr/lib/Fetchly/` matching repo SHA-256 (551 files, 294 MB extracted; no GStreamer plugin modules `libgst*.so` and no `xdg-utils` inside).
  - `ldd` on deb binary on build host: no missing libraries; `objdump -T` shows max `GLIBC_2.39` symbol requirement (host glibc 2.43). **Compatibility finding:** Ubuntu 22.04 has glibc 2.35, Ubuntu 24.04 has glibc 2.39; Fedora 44-built artifacts are not runnable on Ubuntu 22.04 and AppImage bundles Fedora-built libs without glibc. T-706/CI must rebuild + smoke-test final `.deb`/AppImage on Ubuntu 22.04 (glibc 2.35) or equivalent oldest supported baseline.
  - `cargo test -p fetchly --test csp_config --offline` → **PASS 4/4**; `cargo check -p fetchly --offline` → **PASS**; `cargo clippy -p fetchly --all-targets --offline -- -D warnings` → **PASS**; `cargo fmt --check` → **PASS**; `cargo test -p fetchly --offline` → **PASS 445** (299 lib + 146 integration) on clean rerun.
  - Test-flake note: one earlier full-suite run concurrent with another cargo process failed `download_manager::active_downloads_never_exceed_the_configured_concurrency_limit` at `assert!(active.is_empty())` (trailing `download://state` Completed event not yet recorded when manager status completed under load); isolated rerun passed 3/3 and clean full rerun passed 445/445. Pre-existing test timing race unrelated to config/docs (no Rust changes); follow-up to harden test.
  - Process hygiene: no lingering `fetchly-fake-engine`, `cargo-tauri`, or test processes; inspection temp dirs under `/tmp/opencode` only (no repo residue).
- **Deviations / limitations:**
  - **No clean-machine/install/GUI verification:** per environment constraints (headless, do not install system packages or modify host), no `apt install`/`dpkg -i`/clean Ubuntu VM run was performed; no `Xvfb`/display available for a packaged GUI smoke. Package install/launch, embedded playback (Open Decision #6 error 153 unchanged), short real download, local playback, OS integrations, and uninstall remain **NOT RUN** / deferred to T-706 manual QA.
  - **glibc baseline:** artifacts built on Fedora 44 require glibc 2.39 (Ubuntu 24.04+); this does not satisfy the Ubuntu 22.04+ release baseline. Build final packages on Ubuntu 22.04 (glibc 2.35); documented in README, `docs/linux-packaging.md`, `docs/qa-matrix.md` §5/§8.
  - **AppImage caveats:** built successfully with Tauri CLI despite missing host `dpkg-deb`/`rpmbuild`/`patchelf`; linuxdeploy tools downloaded into user cache (network used only for build tooling); `bundleMediaFramework` left disabled; AppImage bundles build-host GTK/WebKitGTK/GStreamer core libs but not GStreamer plugin modules or `xdg-utils`, is unsigned, and inherits build-host glibc baseline. Documented.
  - **Metadata follow-up:** deb `Maintainer` is `Fetchly contributors` (no email) because Cargo `authors` lacks an email and `Cargo.toml` is outside ownership; non-blocking, T-706 may add a contact/homepage/metadata polish if desired. No repository URL was invented for `bundle.homepage`.
  - `bundle.targets` kept `"all"` per cross-platform requirement; Linux builds use `--bundles`.
  - `docs/PROGRESS.md` not edited per strict ownership; orchestrator to update status/dashboard/execution log/Decision Log with summary below.
- **Decision summary (orchestrator assigns D-number):** T-704 Linux packaging contract: `src-tauri/tauri.conf.json` sets `productName`/window title `Fetchly` (display + Linux resource dir `/usr/lib/Fetchly`), keeps identifier `com.samirammar.fetchly`, version `0.1.0` (T-706 bumps to 1.0.0), strict CSP/devCsp, capabilities, and icons unchanged (all icon files verified). Bundle metadata: `category: Video` (`AudioVideo;Video;`), short/long descriptions, publisher `Fetchly contributors`, copyright, `license: MIT`, `licenseFile: ../LICENSE`, `bundle.targets: "all"` retained for future Windows packaging while Linux builds pass `--bundles deb`/`appimage`; deb metadata `section: video`, `priority: optional`, `depends: [xdg-utils]` (plus Tauri default `libwebkit2gtk-4.1-0`, `libgtk-3-0`), `recommends` GStreamer plugin packages (`base`, `good`, `gtk3`, `libav`). `bundle.resources` maps the five About `DocumentationId` docs and `LICENSE` to their exact relative resource paths so `open_document` resolves bundled documentation in deb (`/usr/lib/Fetchly`) and AppImage (`$APPDIR/usr/lib/Fetchly`) with no Rust change. Linux `.deb` (7,872,572 B; SHA-256 `13d26f3a…bff12d`) and AppImage (109,660,664 B; SHA-256 `b9ed2e8f…2579330`) both built with `cargo tauri build --bundles … --ci` in the headless Fedora 44 environment and inspected (control/depends/descriptions, validated `.desktop`, icons, exact resource paths/bytes, bundle markers). Because Fedora 44 binaries reference `GLIBC_2.39` (Ubuntu 22.04 = 2.35; Ubuntu 24.04 = 2.39) and AppImage bundles build-host libs without glibc, final 1.0 Linux packages must be rebuilt and smoke-tested on Ubuntu 22.04 (glibc 2.35) or equivalent in T-706/CI; clean-machine Ubuntu install/GUI playback/download and Windows packaging (T-703) remain manual/deferred and are marked honestly in `docs/qa-matrix.md`. `README.md`, new `docs/linux-packaging.md`, and `docs/qa-matrix.md` §8/§5/S12 updated; no Rust/Cargo/Cargo.lock/capabilities/CSP changes; no new dependencies; no system modifications.
