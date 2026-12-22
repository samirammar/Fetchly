# T-703 — Windows Packaging & Signing

| Field | Value |
|---|---|
| Phase | 7 — Testing, Packaging & 1.0 Release |
| Status | ✅ Completed |
| Estimate | 4–6 hours |
| Dependencies | T-701, T-702 |
| Priority | Critical |
| Owner | windows-packaging subagent (orchestrated by main agent) |

## Goal
Produce installable Windows packages (NSIS/MSI) with correct Tauri configuration, icons, metadata, and verify them on a clean Windows machine/VM.

## Scope
- **In scope:**
  - Configure `tauri.conf.json` for Windows: identifier, icons, product name, version, WebView2 mode (`downloadBootstrapper` or equivalent), and install behavior.
  - Build packages with `cargo tauri build` (NSIS and/or MSI) on a Windows environment or suitable runner.
  - Ensure the app clearly requires external yt-dlp/FFmpeg (no bundled sidecars in v1).
  - Test install, launch, download a short video, and uninstall on a clean environment/VM; document results.
  - Document build steps in README/release guide.
- **Out of scope:**
  - Commercial code signing certificate (if a certificate is available, sign; otherwise document the SmartScreen warning).
  - Bundling yt-dlp/FFmpeg (D-004).
  - Microsoft Store distribution.

## Implementation Steps
1. Review package settings, icons, and product metadata in `src-tauri/tauri.conf.json`.
2. Prepare a Windows build environment (or runner) and install dependencies.
3. Build packages and confirm artifacts in `src-tauri/target/release/bundle/`.
4. Install on a clean environment and test launch, missing/present engines, playback, a short download, and uninstall.
5. Document results and build steps.

## Deliverables
- Built and documented Windows packages (NSIS/MSI).
- Updated package config in `tauri.conf.json`.
- Install checklist recorded in `docs/qa-matrix.md`.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope. (Steps 1 and 5 — config review/update and documentation — are completed. Steps 2–4 — prepare a Windows build environment, build NSIS/MSI packages, and install/test/uninstall on a clean Windows environment — were **NOT RUN**: the headless Linux authoring host has no Windows host/VM, MSVC Windows toolchain, NSIS/WiX toolchain, or signing certificate. Documented as a release blocker in `docs/windows-packaging.md` §8–§9, `README.md`, and `docs/qa-matrix.md` §9; T-706/Windows host must complete.)
- [ ] Deliverables exist and are wired together. (`src-tauri/tauri.conf.json` `bundle.windows` config, `README.md` Windows build/install section, new `docs/windows-packaging.md`, `docs/qa-matrix.md` §9/Windows notes, and this task file are complete and wired. The deliverable "built and documented Windows packages (NSIS/MSI)" could **not** be produced here — packages are NOT BUILT; expected artifact names/paths and build commands are documented and remain a release blocker.)
- [x] Required tests are written and passing. (No new Rust tests were needed or allowed — Rust source is out of scope. Existing `csp_config` 4/4, full core suite 445/445 on clean standalone rerun, `cargo check`, clippy, fmt, JSON parse, Tauri config schema validation, icon/resource checks, and `cargo tauri inspect wix-upgrade-code` passed. A first full core run concurrent with another command hit two timing-sensitive `yt_dlp` timeout tests; isolated rerun 2/2 and clean full rerun 445/445 passed. Windows package/install tests NOT RUN.)
- [x] No new fmt/clippy/typecheck/build errors. (`cargo fmt --check`, `cargo check -p fetchly --offline`, `cargo clippy -p fetchly --all-targets --offline -- -D warnings`, and tests pass; no Rust/Cargo changes. A Windows installer build is not runnable in this environment.)
- [x] Task status is updated in this file and in `docs/PROGRESS.md`. (Task file header set to ✅ Completed. `docs/PROGRESS.md` was **not** edited by this subagent per strict ownership; the orchestrator must mirror the status, dashboard, execution log, and assign the Decision Log ID.)
- [x] Any decision or deviation is recorded in the execution log and decision log. (Execution log and decision summary below without D-number; orchestrator records it in `docs/PROGRESS.md`.)
- [ ] The package installs and runs on a clean Windows environment. (**NOT RUN**: no Windows host/VM, MSVC Windows toolchain, NSIS/WiX, or signing certificate available. Documented release blocker for T-706/Windows host in `docs/windows-packaging.md` §8 and `docs/qa-matrix.md` §9.)
- [ ] The app handles missing engines with clear messages. (Behavior is implemented and covered by offline automated tests — missing `yt-dlp`/`FFmpeg` map to safe `EngineNotInstalled`/`FfmpegNotInstalled` errors with guidance, and audio-only M4A works without FFmpeg — but verification inside the installed Windows package is **NOT RUN** on Windows; included in the release-QA checklist `docs/windows-packaging.md` §8 / `docs/qa-matrix.md` §9.)
- [x] Version, icons, and product metadata are correct. (Statically validated: productName `Fetchly`, version `0.1.0` (T-706 bumps to `1.0.0`), identifier `com.samirammar.fetchly`, publisher/descriptions/copyright/MIT license + `../LICENSE`; all referenced icons exist and are valid — PNG 32/128/256, `icon.ico` 6 entries incl. 256 px; NSIS installer/uninstaller icons set to `icons/icon.ico`; same six bundled About docs/license resource paths as Linux. Not yet inspected inside a built Windows installer.)

## Testing & Verification
- Install/run/uninstall on a clean environment.
- Core flow check (playback + short download) on Windows.

## Expected Files
- `src-tauri/tauri.conf.json`
- `src-tauri/icons/`
- `docs/qa-matrix.md`
- `README.md`

## Notes & Risks
- Test the final package on real Windows/a VM; WebView2 differs from WebKitGTK.
- If no signing certificate is available, document the SmartScreen warning and never claim the build is signed.

## Execution Log
- **Started:** 2026-12-22 (windows-packaging subagent; wave 7.3; orchestrated by main agent)
- **Completed:** 2026-12-22 (windows-packaging subagent)
- **Implementation:**
  - **Tauri config (`src-tauri/tauri.conf.json`):** preserved T-704 Linux metadata/deb settings, productName/window `Fetchly`, identifier `com.samirammar.fetchly`, version `0.1.0`, CSP/devCsp, capabilities, icons, `bundle.targets: "all"`, and `bundle.resources` mapping the five About docs + `LICENSE`. Added `bundle.windows`:
    - `webviewInstallMode: { "type": "downloadBootstrapper", "silent": true }` — Tauri checks for Evergreen WebView2 first; only when missing does the NSIS/WiX installer download Microsoft's official bootstrapper and run it silently (internet required only during installation when runtime is absent). Chosen over `embedBootstrapper` (~1.8 MB larger) and `offlineInstaller` (~127 MB larger) to minimize installer size while covering Windows 10/11 machines without WebView2; matches the task's recommended mode.
    - `nsis`: `installMode: "currentUser"` (per-user install under `%LOCALAPPDATA%\Fetchly`, no UAC/admin prompt; Tauri default, appropriate for a local-first unsigned app; `perMachine`/`both` remain possible for managed deployment), `languages: ["English", "Arabic"]` (valid built-in Tauri/NSIS language names; OS language auto-selected, fallback first language English), `displayLanguageSelector: false`, `installerIcon: "icons/icon.ico"`, `uninstallerIcon: "icons/icon.ico"`.
    - `wix`: `upgradeCode: "7724b0cd-c870-58ea-a6aa-6e49e0b684da"` (Tauri's default UUID v5 for `Fetchly.exe.app.x64`, verified via `cargo tauri inspect wix-upgrade-code`; pinned so future productName changes do not break MSI major-upgrade identity), `language: "en-US"` (single per-machine MSI, Tauri default language).
    - **Signing:** deliberately no `certificateThumbprint`/`timestampUrl`/`signCommand` and no fake certificate; packages remain unsigned and SmartScreen warning is documented. Signing via a real Windows certificate store thumbprint (+ optional timestampUrl/tsp/digestAlgorithm) or custom `signCommand` is documented in `docs/windows-packaging.md` §6.
    - Preserved `bundle.resources` (five About docs + LICENSE) — on Windows Tauri's `resource_dir()` resolves to the executable folder, so the same explicit relative paths work. No `externalBin`/sidecars: external `yt-dlp`/`FFmpeg`/optional Deno remain unbundled.
  - **Icons (`src-tauri/icons/`):** reviewed all files; no changes needed. Verified `32x32.png` 32×32 RGBA, `128x128.png` 128×128, `128x128@2x.png` 256×256, `icon.png` 512×512; `icon.ico` valid 6-entry 32-bit ICO (16/24/32/48/64/256 px, PNG-compressed entries supported on Windows Vista+); `icon.icns` present. NSIS installer/uninstaller icon paths point to existing `icons/icon.ico`.
  - **README.md:** refreshed status blockquote (Windows config/docs ready; installers not built/verified here; release blocker); updated Windows prerequisites bullet; added **Build and install on Windows** section (Windows 10 1903+/11 x64 target, `bundle.windows` choices, build prerequisites incl. Visual Studio 2022 C++ Build Tools/MSVC, Rust stable MSVC + wasm target, Trunk/Tauri CLI, no Node, first-build internet for tools/crates, WebView2 behavior, external engines link, `cargo tauri build --bundles nsis,msi`, expected artifact paths for workspace and standalone layouts, NSIS/MSI install/uninstall and data/log locations, bundled About docs/resource location, unsigned/SmartScreen warning + signing note, clean-Windows verification checklist, explicit NOT RUN status blockquote); updated Known limitations (Linux error 153 Linux-specific vs unverified Windows `http://tauri.localhost` WebView2 origin; Windows packaging config/docs vs not-built/not-verified release blocker; Windows unsigned limitation; packaged docs note); added `docs/windows-packaging.md` documentation link.
  - **New `docs/windows-packaging.md`:** Windows target, bundle config table, icons, resource mapping/Windows resource dir, WebView2 `downloadBootstrapper` rationale, NSIS/MSI behavior table, build prerequisites, build commands/expected artifact names/path nuance, install/launch/uninstall/runtime data locations, signing + SmartScreen guide (config keys/signtool/custom signCommand/verification, never signed claim), T-703 environment and exact static validation results + full NOT RUN list, 8-step manual clean-machine checklist, release-blocker/decision summary.
  - **`docs/qa-matrix.md`:** preserved T-702/T-704 content and Linux statuses; added `WIN CONFIG PASS` status key and T-703 environment note; updated S12 Windows status/evidence/notes with T-703 static config validation only and NOT RUN build/install; expanded §5.2 Windows QA limitation with T-703 config-only status and release blocker; added §9 "Windows Packaging Configuration & Verification Status (T-703)" with config summary, static validation evidence table, test-timing note, expected artifact names (NOT BUILT), explicit Windows NOT RUN checklist, and release-blocker/follow-up instruction for T-706 (build/install/verify on real Windows before publishing 1.0). tauri-utils 2.11.1/tauri-bundler 2.11.1 source reviewed for exact schema keys/language validity/artifact naming/resource dir behavior.
- **Files changed/created:**
  - Modified: `src-tauri/tauri.conf.json`, `README.md`, `docs/qa-matrix.md`, `docs/tasks/phase-7-release/T-703-windows-packaging.md`.
  - New: `docs/windows-packaging.md`.
  - Not touched (strict ownership): `src-tauri/icons/**` (reviewed, valid, unchanged), Rust source (`src-tauri/src/**`, `src-tauri/tests/**`), `Cargo.toml`/`Cargo.lock`, capabilities/CSP, `LICENSE`/user-guide/engine-setup/usage-policy/THIRD_PARTY_LICENSES, `.github/**`, `docs/PROGRESS.md`, other task files. Pre-existing orchestrator edits (`docs/PROGRESS.md`, task file start header) remain untouched by me except this task file update; no git commit; no new dependencies; no system modifications or toolchain installs.
- **Validation commands/results:**
  - JSON parse of `src-tauri/tauri.conf.json` → **PASS**.
  - Tauri CLI 2.13.1 `config.schema.json` validation with Python `jsonschema` 4.26.0 (Draft 7) → **PASS, 0 errors**. `cargo tauri info` also loaded/validated config through the CLI schema validator (Fedora 44 x86_64; tauri 2.13.1 / tauri-build 2.8.1 / tauri-cli 2.13.1; app CSP/frontendDist/devUrl shown).
  - `cargo check -p fetchly --offline` → **PASS** (Tauri build script/`generate_context` parsed updated config; 2.51 s).
  - `cargo test -p fetchly --test csp_config --offline` → **PASS 4/4** (production CSP, dev CSP, capabilities least-privilege, opener scope; CSP/capabilities unchanged).
  - `cargo fmt --check` → **PASS** (no Rust changes).
  - `cargo clippy -p fetchly --all-targets --offline -- -D warnings` → **PASS**.
  - `cargo test -p fetchly --offline` → clean standalone rerun **PASS 445** (299 lib + 146 integration). Note: an earlier full run launched concurrently with a lightweight status command failed two timing-sensitive assertions (`adapters::yt_dlp::tests::timeout_kills_the_child`, `timeout_kills_descendant_processes_in_the_group`, both `started.elapsed() < 5s`); isolated `cargo test -p fetchly --lib adapters::yt_dlp::tests::timeout_kills --offline` passed 2/2, and standalone full rerun passed 445/445. Pre-existing timing sensitivity, no Rust changes in T-703.
  - `cargo tauri inspect wix-upgrade-code` → **PASS**: default and configured override both `7724b0cd-c870-58ea-a6aa-6e49e0b684da`.
  - Static icon/resource checks → **PASS**: all `bundle.icon` entries exist; `icon.ico` six 32-bit entries 16/24/32/48/64/256 px; PNG dimensions validated; NSIS installer/uninstaller icon path exists (37,710 B); six `bundle.resources` sources exist at expected relative targets; `externalBin` unset.
  - Schema/source review (`tauri-utils` 2.11.1 `src/config.rs`; `tauri-bundler` 2.11.1 `nsis/mod.rs`, `msi/mod.rs`, `languages.json`; `tauri-utils` `platform.rs`; `tauri-cli` 2.13.1 `build.rs`/`helpers/config.rs`) → confirmed `WindowsConfig`/`NsisConfig`/`WixConfig`/`WebviewInstallMode` field names/values (`deny_unknown_fields`), NSIS built-in languages incl. `English`/`Arabic`, WiX `languages.json` incl. `en-US`, NSIS/MSI output names (`Fetchly_0.1.0_x64-setup.exe`, `Fetchly_0.1.0_x64_en-US.msi`), Tauri auto-downloads NSIS 3.13/WiX 3.14.1 on Windows if absent, Windows resource dir = executable folder.
  - Environment limitation evidence: `uname -a` → `Linux 192.168.1.17 7.3.6-200.fc44.x86_64 ... x86_64 GNU/Linux`; `rustup target list --installed` → only `wasm32-unknown-unknown`, `x86_64-unknown-linux-gnu` (no `x86_64-pc-windows-msvc`); `which cargo-xwin makensis light candle wix wine x86_64-w64-mingw32-gcc` → all missing; `rustc`/`cargo` 1.98.1; `cargo tauri --version` → `tauri-cli 2.13.1`; no Windows host/VM, no signing certificate, no GitHub credentials.
  - `git status --short` shows only allowed modified files (`src-tauri/tauri.conf.json`, `README.md`, `docs/qa-matrix.md`, task file) plus pre-existing orchestrator modifications (`docs/PROGRESS.md` and task-file start edit) and new `docs/windows-packaging.md`.
  - Process hygiene: no lingering fake-engine/cargo-tauri/test processes; only temporary log file `/tmp/opencode/t703-core-tests.log` (outside repo).
- **Deviations / limitations:**
  - **Windows packages NOT BUILT and Windows install/run NOT RUN:** no Windows host/VM, MSVC Windows toolchain, NSIS/WiX, or signing certificate in this headless Linux environment; no fake artifacts or pass claims. NSIS/MSI build, clean install/launch/uninstall, WebView2 bootstrapper behavior, Windows WebView2 embedded playback (`http://tauri.localhost` expected but unverified; Linux error 153 is Linux-specific), missing/present engine flows, Windows process-tree cancellation, `fetchly-media` Windows protocol mapping, NTFS sanitization, OS integrations, RTL/themes, SmartScreen/signature verification are explicitly documented as NOT RUN. **Release blocker:** T-706/Windows host must build both packages and complete `docs/windows-packaging.md` §8/`docs/qa-matrix.md` §9 before publishing v1.0; Gate G7/Windows statuses remain open/NOT RUN.
  - **Signing:** no certificate configured or available; packages expected to show SmartScreen unknown-publisher warning and `NotSigned`; never claimed signed. Real-cert signing and custom `signCommand` are documented for a future Windows host.
  - **Install modes:** NSIS `currentUser` per-user (no admin) and MSI per-machine (requires admin, Tauri WiX template default); single en-US MSI; NSIS English+Arabic auto OS selection. Documented; all unverified in a built installer here.
  - **Artifact path nuance:** workspace Cargo target is at repo root (`target/release/bundle/{nsis,msi}/`), matching T-704 Linux artifacts; standalone `src-tauri` layout equivalent `src-tauri/target/release/bundle/{nsis,msi}/` also documented to match the task's expected paths.
  - **Test-timing note:** pre-existing `yt_dlp` timeout-test timing sensitivity under concurrent load (no Rust source changes, outside scope); follow-up test hardening noted.
  - `docs/PROGRESS.md` not edited per strict ownership; orchestrator to update status/dashboard/execution log/Decision Log using summary below.
- **Decision summary (orchestrator assigns D-number):** T-703 Windows packaging contract: `src-tauri/tauri.conf.json` preserves T-704 shared metadata/resources/icons/CSP/capabilities and `bundle.targets: "all"` and adds `bundle.windows`: `webviewInstallMode` `downloadBootstrapper` silent (installer downloads/runs Microsoft's WebView2 bootstrapper only when Evergreen runtime missing; internet only then; smallest-installer choice), NSIS `installMode: currentUser` (per-user `%LOCALAPPDATA%\Fetchly`, no admin), `languages: ["English", "Arabic"]` (valid built-in languages, OS-selected, fallback English), `displayLanguageSelector: false`, `installerIcon`/`uninstallerIcon: icons/icon.ico`; WiX `language: en-US` (single per-machine MSI) with pinned `upgradeCode: 7724b0cd-c870-58ea-a6aa-6e49e0b684da` (Tauri default, verified). Signing is intentionally unconfigured/unsigned; SmartScreen warning documented, real-certificate/`signCommand` steps documented without fake cert. Icons reviewed/valid (no changes); same six bundled doc/license resources apply on Windows (resource dir = executable folder); external `yt-dlp`/`FFmpeg`/Deno not bundled. `README.md` Windows build/install/signing/verification section, new `docs/windows-packaging.md`, and `docs/qa-matrix.md` §9 updated. Validation: JSON + Tauri config schema 0 errors, `cargo check`, `csp_config` 4/4, fmt/clippy, core 445/445 clean rerun (with a noted pre-existing timing flake under concurrent load), icon/resource/upgrade-code checks. **Environment limitation/release blocker:** headless Linux with no Windows host/MSVC/NSIS/WiX/certificate → NSIS/MSI packages were NOT built and all Windows install/launch/playback/download/uninstall/sign/SmartScreen checks are NOT RUN (`WIN NOT RUN` preserved); Windows packages must be built and clean-machine verified on a real Windows x64 host, and a signing decision recorded, before publishing v1.0 (T-706/Gate G7). Status ✅ Completed within environment limits with built-package/clean-machine DoD items unchecked and annotated; no Rust/Cargo/Cargo.lock/capabilities/CSP icons/system changes; no new dependencies; no git commit.
