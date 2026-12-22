# Windows Packaging Guide (T-703)

This document covers how Fetchly is configured and built for Windows (NSIS and
MSI), what the installers install, the build prerequisites, code-signing and
SmartScreen notes, and what was (and was not) verified in the release-packaging
environment.

Supported v1.0 Windows target: **Windows 10 (1903+) and Windows 11, x64**.
T-703 configuration and documentation were prepared and validated statically on
a headless Linux (Fedora 44) authoring host that has **no Windows host/VM, no
Windows MSVC toolchain, no NSIS/WiX toolchain, and no code-signing certificate**.
The `1.0.0` NSIS/MSI installers were built and published (2026-12-22) by
`.github/workflows/release.yml` run `50962508337` on GitHub Actions
`windows-latest`, and the `1.0.1` installers were later built and published
(2026-12-22) by release workflow run `51072104013` on `windows-latest`
(published at
[v1.0.1](https://github.com/samirammar/Fetchly/releases/tag/v1.0.1); CI runs
`51072104157`/`51072092479` on `d7564c3` and prior `51055441692` on `b81cc8b`
are green). Both remain **unsigned Authenticode** (no certificate configured;
expect a SmartScreen warning). **Version `1.0.1` (2026-12-22) is the current
published patch version** fixing two Linux package defects (production
loopback HTTP origin error 153 and AppImage engine-environment inheritance);
the Windows bundle configuration is unchanged, the shared main window now uses
`"create": false` and is created in setup with the same title/size and
`WebviewUrl::App("index.html")` on Windows, and the version is `1.0.1`. The
live `latest.json` reports `version: "1.0.1"` (`pub_date`
`2026-12-22T13:57:03.833Z`, 3,898 B, SHA-256
`5230afc3f122642e6b75aa766fdcb25bbab00399ac1ed3df819f7cc0c7a826b1`, all six
platform entries). No clean-machine Windows install/launch/runtime test has
been executed yet: that manual QA, the real installed updater e2e
`1.0.0` → `1.0.1`, and the signing decision remain blockers for T-706/Gate G7
(see [qa-matrix.md](qa-matrix.md) §9). Nothing in this document claims that a
Windows package passed install or runtime testing or is signed.

## 1. Bundle configuration

`src-tauri/tauri.conf.json` keeps the shared cross-platform metadata from
T-704/T-705 and adds Windows-specific settings under `bundle.windows`:

| Field | Value | Purpose |
|---|---|---|
| `productName` | `Fetchly` | Window title, installer display name, installation folder (`Fetchly`), WiX `Product Name`. |
| `version` | `1.0.1` | Current config version (bumped `0.1.0` → `1.0.0` in T-706; `1.0.1` patch published 2026-12-22). WiX requires numeric `major.minor.patch[.build]`. |
| `identifier` | `com.samirammar.fetchly` | Stable app data/log directory identity and MSI/bundle identifier. |
| `bundle.targets` | `"all"` | Cross-platform target selection (unchanged from T-704). On Windows, build with `--bundles nsis,msi` (see §4). |
| `bundle.publisher` | `Fetchly contributors` | WiX `Manufacturer` / NSIS publisher metadata. |
| `bundle.shortDescription` / `bundle.longDescription` | App summary / multi-paragraph description | Installer metadata and Windows Apps & Features description. |
| `bundle.copyright` | `Copyright (c) 2026 Fetchly contributors` | Installer/executable metadata. |
| `bundle.license` / `bundle.licenseFile` | `MIT` / `../LICENSE` | License metadata; NSIS shows the license page and WiX converts the license text to RTF for its license dialog. |
| `bundle.icon` | `icons/32x32.png`, `icons/128x128.png`, `icons/128x128@2x.png`, `icons/icon.icns`, `icons/icon.ico` | All files exist and were validated; Windows executable/installer icon uses the valid multi-size `icon.ico`. |
| `bundle.resources` | Five About documents + `LICENSE` (see below) | Same explicit resource map as Linux; Windows resolves the Tauri resource directory to the executable folder. |
| `bundle.windows.webviewInstallMode` | `{ "type": "downloadBootstrapper", "silent": true }` | Installs the WebView2 Evergreen runtime only when missing (§2). |
| `bundle.windows.nsis` | `installMode: "currentUser"`, `languages: ["English", "Arabic"]`, `displayLanguageSelector: false`, `installerIcon`/`uninstallerIcon: "icons/icon.ico"` | Per-user NSIS installer with OS-selected English/Arabic UI and Fetchly icon (§2). |
| `bundle.windows.wix` | `upgradeCode: "7724b0cd-c870-58ea-a6aa-6e49e0b684da"`, `language: "en-US"` | Single per-machine MSI with a pinned upgrade identity (§2). |

No code-signing fields (`certificateThumbprint`, `timestampUrl`, `signCommand`)
are configured; the packages are **unsigned** by default (see §6). No
`externalBin`/sidecars are configured: `yt-dlp`, `FFmpeg`, and optional Deno
are **not bundled** (D-004) and must be installed separately as described in
[engine-setup.md](engine-setup.md).

The Windows configuration values were checked against the Tauri 2.13.1
`config.schema.json` and the `tauri-utils` 2.11.1 config types (`WindowsConfig`,
`NsisConfig`, `WixConfig`, `WebviewInstallMode`, all `deny_unknown_fields`).
The NSIS language names `English` and `Arabic` are built-in Tauri bundler/NSIS
languages (no custom `.nsh`/`.nlf` files are added); WiX `en-US` is a built-in
language from the bundler's `languages.json`. `downloadBootstrapper` is a valid
tagged `WebviewInstallMode` variant (`type` + `silent`).

### Icons

All referenced icon files exist in `src-tauri/icons/` and are valid:

- `32x32.png` (32×32 RGBA), `128x128.png` (128×128), `128x128@2x.png` (256×256)
- `icon.ico` (6 entries: 16, 24, 32, 48, 64, and 256 px, 32-bit; PNG-compressed
  entries are supported on Windows Vista+)
- `icon.icns` (included for the shared icon list; unused on Windows)
- `icon.png` exists (512×512) but is not listed in `bundle.icon`

`bundle.windows.nsis.installerIcon` and `uninstallerIcon` explicitly point to
`icons/icon.ico` (resolved relative to `src-tauri/` by the Tauri CLI, which
sets its working directory to the Tauri project dir during bundling), so the
installer and uninstaller use the Fetchly icon instead of the generic NSIS
icon. No icon files were changed in T-703.

### Bundled documentation resources

The `bundle.resources` map copies the files to the exact relative paths
expected by `src-tauri/src/app/commands/diagnostics.rs`:

| Repository source | Installed resource path | About document ID |
|---|---|---|
| `docs/user-guide.md` | `docs/user-guide.md` | `user_guide` |
| `docs/usage-policy.md` | `docs/usage-policy.md` | `usage_policy` |
| `THIRD_PARTY_LICENSES.md` | `THIRD_PARTY_LICENSES.md` | `third_party_licenses` |
| `docs/engine-setup.md` | `docs/engine-setup.md` | `engine_setup` |
| `docs/keyboard-shortcuts.md` | `docs/keyboard-shortcuts.md` | `keyboard_shortcuts` |
| `LICENSE` | `LICENSE` | (not opened in About; shipped for license visibility) |

On Windows, Tauri's `resource_dir()` always resolves to the directory
containing the main executable (verified in `tauri-utils`'s
`platform::resource_dir_from`), so the files are installed alongside the
executable (for example `%LOCALAPPDATA%\Fetchly\docs\...` for NSIS or
`C:\Program Files\Fetchly\docs\...` for MSI). The same allowlist and canonical
containment checks in `open_document` apply. Actual bundled-document opening on
Windows must be verified after building the package (§8).

## 2. WebView2 and installer behavior

### WebView2 install mode: `downloadBootstrapper` (silent)

Tauri's `WebviewInstallMode` enum supports `skip`, `downloadBootstrapper`,
`embedBootstrapper`, `offlineInstaller`, and `fixedRuntime`. Fetchly uses:

```json
"webviewInstallMode": {
  "type": "downloadBootstrapper",
  "silent": true
}
```

- On Windows 10/11 the Evergreen WebView2 Runtime is normally already present
  (bundled with Microsoft Edge). Both the NSIS and WiX templates check the
  WebView2 registry entries first and skip installation when a runtime exists.
- When WebView2 is missing, the installer downloads Microsoft's official
  bootstrapper from `go.microsoft.com` and runs it with `/silent` (no user
  prompt). **The target machine needs internet access only during installation
  when WebView2 is missing**; the app itself does not require WebView2
  installation at runtime beyond normal operation.
- This keeps the installer smaller than `embedBootstrapper` (which embeds the
  ~1.8 MB bootstrapper; requires internet when runtime is missing) or
  `offlineInstaller` (which embeds the ~127 MB offline installer) and avoids
  shipping a fixed runtime (`fixedRuntime`).
- `silent: true` matches Tauri's default and avoids an extra WebView2 prompt;
  the NSIS/WiX scripts pass `/silent` to Microsoft's bootstrapper.

### NSIS installer (`Fetchly_1.0.0_x64-setup.exe`)

| Setting | Value | Rationale |
|---|---|---|
| `installMode` | `currentUser` | Per-user install under `%LOCALAPPDATA%\Fetchly`; no administrator/UAC prompt; registry entries under `HKCU`; uninstaller registered in Windows Settings > Apps. Best fit for a local-first app and unsigned builds. Tauri's alternative modes `perMachine` (Program Files, admin, `HKLM`) and `both` (user chooses; still requires elevation per Tauri schema docs) are not enabled. |
| `languages` | `["English", "Arabic"]` | Both are valid built-in NSIS/Tauri bundler language names. The installer picks the OS language automatically and falls back to the first language (`English`) when the OS language is not in the list. |
| `displayLanguageSelector` | `false` | No extra language picker dialog (Tauri only shows it when `true` and more than one language is configured). Installer UI follows the OS language, matching the bilingual app. |
| `installerIcon` / `uninstallerIcon` | `icons/icon.ico` | Fetchly icon for installer/uninstaller. |
| Compression / installer target | Tauri defaults (`lzma`, `x86-unicode` 32-bit NSIS stub) | Standard defaults; the application binary itself is x64. |
| License / metadata | Shared bundle metadata + `../LICENSE` | License page, product/version/publisher/description metadata from the shared config. |

The NSIS installer creates the Start Menu shortcut, registers the uninstaller
and application metadata, and supports the standard Tauri uninstall flow.
Installing and uninstalling do **not** delete user downloads or app data.

### WiX MSI installer (`Fetchly_1.0.0_x64_en-US.msi`)

| Setting | Value | Rationale |
|---|---|---|
| `language` | `en-US` | Single MSI in the default Tauri language (a list/map of languages would produce one MSI per language). |
| `upgradeCode` | `7724b0cd-c870-58ea-a6aa-6e49e0b684da` | Tauri's default UUID v5 for `Fetchly.exe.app.x64` (verified with `cargo tauri inspect wix-upgrade-code`; both default and configured override match). Pinned so future MSI versions keep the same upgrade identity even if `productName` changes. |
| Install scope | Per-machine (Tauri's WiX template `InstallScope="perMachine"`) | Installs under `C:\Program Files\Fetchly`; requires administrator/UAC elevation; uninstall via Windows Settings > Apps or `msiexec /x`. |
| License / metadata | Shared bundle metadata + `../LICENSE` converted to RTF by the bundler | License dialog and Add/Remove Programs metadata. |
| Other WiX options | Defaults | No custom `.wxs` template/fragments, no custom banner/dialog images, no elevated update task, no FIPS mode, `allowDowngrades` default `true`. |

## 3. Build prerequisites (Windows x64 build host)

- **Windows 10 (1903+) or Windows 11 x64** with a desktop session (needed to
  run the installer and GUI QA as well as build).
- **Visual Studio 2022 Build Tools** with the **Desktop development with C++**
  workload (MSVC v143 toolset + Windows 10/11 SDK). Rust's MSVC target uses
  the MSVC linker; MinGW is not used.
- **Rust stable MSVC toolchain** via rustup (`rustc`/`cargo` 1.98.1 is the
  verified workspace toolchain; use `rustup default stable-msvc` or
  `stable-x86_64-pc-windows-msvc`) plus the WebAssembly UI target:
  `rustup target add wasm32-unknown-unknown`.
- **Trunk 0.22.2** and **Tauri CLI v2** (`tauri-cli 2.13.1` used for config/tool
  validation) on `PATH`. Tauri runs `trunk build` via
  `build.beforeBuildCommand`. **Node.js is not required.**
- **NSIS / WiX tools are handled by the Tauri CLI on Windows:**
  - NSIS: Tauri looks for `makensis` on `PATH` (or `NSIS_PATH`) and otherwise
    downloads NSIS 3.13 and its plugins into the Tauri tools cache on Windows.
  - WiX: Tauri downloads and SHA-256-verifies WiX 3.14.1 (`wix314-binaries.zip`)
    into the Tauri tools cache if missing. Cached in the user's Tauri cache
    directory, or under `target/.tauri` if `bundle.useLocalToolsDir` is enabled
    (not enabled here).
  - **Internet access is required on the first Windows build** for crates,
    Trunk's wasm-bindgen tool, and (if not preinstalled) NSIS/WiX tooling.
- **WebView2 Evergreen Runtime** is normally present on Windows 10/11; if
  missing, the installer fetches it via `downloadBootstrapper` (§2).
- **External engines are neither build dependencies nor bundled:** install
  `yt-dlp`, `FFmpeg`, and optional Deno separately for runtime testing per
  [engine-setup.md](engine-setup.md) (Windows section). No setup script or
  engine binary is shipped in the package.
- **Code-signing certificate (optional):** not required to build, and none is
  configured in this repository. See §6.

## 4. Build commands and expected artifacts

Run from the repository root on Windows:

```powershell
# Both Windows installer formats
cargo tauri build --bundles nsis,msi

# Or one at a time
cargo tauri build --bundles nsis
cargo tauri build --bundles msi
```

`cargo tauri build` runs `trunk build` for the Leptos/WASM UI and builds the
release binary with the workspace release profile (LTO, strip, abort). Use
`--ci` for non-interactive CI builds. `bundle.targets` remains `"all"` so the
same shared config works across platforms; `--bundles nsis,msi` explicitly
selects both native Windows targets (plain `cargo tauri build` on Windows also
selects both native Windows targets, while on Linux the same flag selects
Linux formats).

Current version `1.0.1` on x64 is **published** (2026-12-22, release workflow
run `51072104013` **success** on `windows-latest`; **unsigned Authenticode**):

- NSIS: `Fetchly_1.0.1_x64-setup.exe` — **6,410,279 B**, SHA-256
  `3cbf428568a148541bf930ae086282eea6d8a9b4d3381bab4d4c500c5605392e`
- MSI: `Fetchly_1.0.1_x64_en-US.msi` — **7,888,896 B**, SHA-256
  `f97f93ad741efcfa2ff8ec50d5c6295e8ea69b8862ff10cba488e845785d2500`
- Updater signatures (minisign, not Authenticode):
  `Fetchly_1.0.1_x64-setup.exe.sig` (436 B, SHA-256
  `5e3bd0ea27273adb8105b3d58b4e077ed8ef71b8ea2753723ea7d583e073d826`) and
  `Fetchly_1.0.1_x64_en-US.msi.sig` (436 B, SHA-256
  `f85815e2cb48ffbaa0e464017e9adc91eba8c8c1d2e9465f21ddace65ef5fca3`),
  published with the [v1.0.1 GitHub Release](https://github.com/samirammar/Fetchly/releases/tag/v1.0.1).

Source builds produce the same-named installers under
`target/release/bundle/{nsis,msi}/` (or
`src-tauri/target/release/bundle/{nsis,msi}/` in a standalone `src-tauri`
layout).

Historical published artifacts for version `1.0.0` on x64 (built and published
2026-12-22 by release workflow run `50962508337` on `windows-latest`;
**unsigned Authenticode**; local T-703 static validation did not build them;
superseded by published `1.0.1`):

- NSIS: `Fetchly_1.0.0_x64-setup.exe` — **6,397,269 B**, SHA-256
  `04f1ff0dc4c9c90820b844933602a94e4230798711001cb6706989674977768a`
- MSI: `Fetchly_1.0.0_x64_en-US.msi` — **7,868,416 B**, SHA-256
  `dec93be4c4e15433cb8453ef987d24b5619541bd7b1c5d32ccb5033695960913`
- Updater signatures (minisign, not Authenticode):
  `Fetchly_1.0.0_x64-setup.exe.sig` (436 B, SHA-256
  `d6bb58474bcdc9893768a9e63e382c94c68ac3f9f19a922390d61f563a21c256`) and
  `Fetchly_1.0.0_x64_en-US.msi.sig` (436 B, SHA-256
  `6f93a5ed5085c8b55108e9f372986e65f4cc08835c91f6680b6b4eccd87d78e1`),
  published with the [v1.0.0 GitHub Release](https://github.com/samirammar/Fetchly/releases/tag/v1.0.0).

Full release asset checksums/manifest details are in
[release-notes-1.0.md](release-notes-1.0.md) (live `latest.json` now reports
`version: "1.0.1"`, `pub_date` `2026-12-22T13:57:03.833Z`, 3,898 B, SHA-256
`5230afc3f122642e6b75aa766fdcb25bbab00399ac1ed3df819f7cc0c7a826b1`); the
published `1.0.1` patch (Linux loopback origin + AppImage env fixes; Windows
bundle configuration unchanged, shared window `create: false` created in
setup, version `1.0.1`) is covered at the top of that document and in
[CHANGELOG.md](../CHANGELOG.md).

## 5. Install, launch, and uninstall behavior

The filenames below use the current published `1.0.1` installers
(`Fetchly_1.0.1_x64-setup.exe`, `Fetchly_1.0.1_x64_en-US.msi`); for a source
build substitute the `target\release\bundle\...` paths, or use the historical
`Fetchly_1.0.0_...` names for the older release. Behavior is unchanged.

### NSIS (recommended per-user installer, no admin required)

- Run `Fetchly_1.0.1_x64-setup.exe` and follow the wizard (license page,
  install directory). Default install location: `%LOCALAPPDATA%\Fetchly`.
- A Start Menu shortcut named **Fetchly** is created; the app is registered in
  Windows Settings > Apps for the current user.
- Uninstall through Windows Settings > Apps (select Fetchly > Uninstall) or the
  uninstaller in the install directory.
- Uninstalling removes the application files, shortcuts, and registry entries;
  it intentionally does not delete downloaded media, the SQLite database, or
  logs.

### MSI (per-machine, requires administrator)

- Install with `msiexec /i Fetchly_1.0.1_x64_en-US.msi` (or double-click the
  MSI and approve UAC). Default install location: `C:\Program Files\Fetchly`.
- Creates the Start Menu shortcut and a standard Windows Installer entry.
- Uninstall through Windows Settings > Apps or
  `msiexec /x Fetchly_1.0.1_x64_en-US.msi`. User downloads and app data are
  left in place.

### Runtime data locations on Windows

These paths are resolved by Tauri/`AppPaths` and were not exercised in a real
Windows app launch in this environment:

- SQLite database: `%APPDATA%\com.samirammar.fetchly\fetchly.db`
- Rolling local logs: `%LOCALAPPDATA%\com.samirammar.fetchly\logs\fetchly.log`
  (plus rotated `.1`/`.2`)
- Default downloads: `<user Downloads>\Fetchly` (overridable in Settings)
- Bundled About documents/license: next to the installed executable
  (`docs/...`, `THIRD_PARTY_LICENSES.md`, `LICENSE`)

Microsoft Store distribution is out of scope for v1.0.

## 6. Code signing and SmartScreen

**Current status: unsigned Authenticode.** No certificate thumbprint, timestamp
server, or custom signing command is configured, and no certificate exists in
the authoring environment. The published `1.0.0` and `1.0.1` Windows installers
were built on `windows-latest` without signing; Windows SmartScreen may
therefore show a "Windows protected your PC" / "Unknown publisher" warning when
launching a downloaded installer, and the file's signature status is
`NotSigned`. This must be disclosed to users and must never be described as a
signed build. The updater `.sig` files are separate minisign signatures and do
not Authenticode-sign the executables.

Remaining decision for T-706/G7 closure: either sign future/rebuilt packages
with a real code-signing certificate on a Windows host, or explicitly accept
and document the unsigned SmartScreen warning. Never use a placeholder/fake
certificate; the package is already published unsigned.

### Signing with a certificate on a Windows host

If a code-signing certificate is installed in the Windows certificate store on
the build host, configure it in an uncommitted/local config overlay (for
example a `tauri build --config <overlay.json>` merge; do not commit private
keys or certificates, and keep machine-specific paths out of the shared
config):

```json
{
  "bundle": {
    "windows": {
      "certificateThumbprint": "<40-character SHA-1 thumbprint of your code-signing certificate>",
      "digestAlgorithm": "sha256",
      "timestampUrl": "https://<your-ca-timestamp-server>",
      "tsp": true
    }
  }
}
```

- Tauri runs `signtool.exe` from the Windows SDK by default (`/fd <digest>`,
  `/sha1 <thumbprint>`, `/d <ProductName>`, optional `/tr <url> /td <digest>`
  when `tsp` is true, otherwise `/t <url>`). Timestamping is strongly
  recommended so signatures remain valid after certificate expiry.
- `digestAlgorithm` defaults to `sha256` in Tauri; the example sets it
  explicitly.
- **Custom/HSM/cloud signing:** set `bundle.windows.signCommand` to a string
  (`"my-sign-tool args %1"`) or an object
  `{ "cmd": "my-sign-tool", "args": ["args", "%1"] }`. `%1` is replaced with
  the path to the binary being signed. Tauri signs the application binary and
  the NSIS/MSI outputs (and NSIS plugins/uninstaller where applicable); test
  the full signing flow on Windows.
- After signing, verify with PowerShell:
  `Get-AuthenticodeSignature .\Fetchly_1.0.1_x64-setup.exe | Format-List Status,StatusMessage,SignerCertificate`
  and `signtool verify /pa /all <file>` for both the NSIS and MSI artifacts;
  expected status is `Valid` (unsigned builds report `NotSigned`).
- The certificate itself, its password, and any HSM credentials must never be
  committed to the repository or logged.

## 7. Verification in the T-703 environment

**Environment:** headless Linux (Fedora 44, kernel
`7.3.6-200.fc44.x86_64`, x86_64), `rustc`/`cargo` 1.98.1, `tauri-cli` 2.13.1,
Trunk 0.22.2. Installed Rust targets: `wasm32-unknown-unknown`,
`x86_64-unknown-linux-gnu` (**no `x86_64-pc-windows-msvc`**). Not available:
`cargo-xwin`, `makensis`, `light`, `candle`, `wix`, `wine`,
`x86_64-w64-mingw32-gcc`; no Windows host/VM, no signing certificate, no GitHub
credentials. No system packages or toolchains were installed and no host
configuration was modified.

**Checks run and exact results:**

| Check | Result |
|---|---|
| JSON parse of `src-tauri/tauri.conf.json` | **PASS** — parses; `bundle.windows` contains only schema-valid keys/values. |
| Tauri config JSON schema validation (Tauri CLI 2.13.1 `config.schema.json`, Python `jsonschema` 4.26 Draft 7) | **PASS** — 0 errors. `cargo tauri info` also loaded/validated the config through the CLI's schema validator. |
| Schema/source review (`tauri-utils` 2.11.1 `config.rs`) | **PASS** — confirmed exact allowed keys/values for `WindowsConfig`, `WebviewInstallMode` (`type: downloadBootstrapper`, optional `silent`), `NsisConfig` (`installMode`, `languages`, `displayLanguageSelector`, `installerIcon`, `uninstallerIcon`), `WixConfig` (`upgradeCode` UUID, `language`), and built-in language lists. |
| `cargo check -p fetchly --offline` | **PASS** — Tauri build script/`generate_context` parsed the updated config. |
| `cargo test -p fetchly --test csp_config --offline` | **PASS** — 4/4 (`production_csp_is_strict_and_allows_the_official_embed`, `dev_csp_keeps_youtube_frames_and_allows_trunk_localhost`, `capabilities_stay_least_privilege`, `opener_url_scope_matches_only_canonical_youtube_watch_urls`). CSP/capabilities unchanged. |
| `cargo fmt --check` | **PASS** (no Rust changes). |
| `cargo clippy -p fetchly --all-targets --offline -- -D warnings` | **PASS**. |
| `cargo test -p fetchly --offline` | **PASS** — 445 tests (299 lib/unit + 146 integration) on a clean standalone rerun. Note: an earlier run started while another command was running hit two timing-sensitive assertions in `adapters::yt_dlp::tests::timeout_kills_the_child` and `timeout_kills_descendant_processes_in_the_group` (`started.elapsed() < 5s`); the two tests passed 2/2 in isolation and the standalone full rerun passed 445/445. Pre-existing timing sensitivity, unrelated to config/docs (no Rust changes). |
| `cargo tauri inspect wix-upgrade-code` | **PASS** — default and configured override both `7724b0cd-c870-58ea-a6aa-6e49e0b684da`. |
| Icon validation | **PASS** — `32x32.png` 32×32, `128x128.png` 128×128, `128x128@2x.png` 256×256, `icon.png` 512×512; `icon.ico` six 32-bit entries (16/24/32/48/64/256 px); all `bundle.icon` and NSIS icon paths exist. No icon files changed. |
| Resource map check | **PASS** — all six `bundle.resources` source files exist; target relative paths unchanged; `externalBin` unset (no sidecars). |

**Not run in the T-703 environment (later release build status noted):**

- Building NSIS (`makensis`) and MSI (`candle`/`light`) outputs in T-703 —
  **later performed by release workflow run `50962508337` (`v1.0.0`) and run
  `51072104013` (`v1.0.1`) on `windows-latest`** producing the sizes/SHA-256
  in §4; Authenticode signing was not performed (unsigned).
- WebView2 `downloadBootstrapper` behavior on a machine without WebView2
  (online and offline cases).
- Clean Windows 10 (1903+)/Windows 11 install of the NSIS per-user installer
  and MSI per-machine installer; UAC/per-user behavior; launch; Start Menu,
  desktop, and Apps & Features metadata/icons; bundled About docs opening;
  uninstall and leftover data checks.
- Code signing and signature verification; SmartScreen behavior (unsigned
  package is `NotSigned`).
- Windows WebView2 embedded YouTube playback (`http://tauri.localhost` origin
  is expected by the bridge policy; Linux production `1.0.1` uses a genuine
  loopback HTTP origin resolving Open Decision #6 in the published release,
  with a packaged AppImage HTTP server smoke passed but real Linux WebView
  playback retest still NOT RUN; Windows playback is **unverified**),
  embed-disabled error handling, Open on YouTube.
- Missing-engine UI and present-engine flows on Windows; search; single and
  playlist downloads; pause/resume/cancel process-tree termination (Windows
  `taskkill /T /F` path / Job Object note); local playback through
  `http://fetchly-media.localhost` with Range/seeking/fullscreen; notifications,
  pickers, clipboard, logs opener, reveal-in-Folder, and delete flows; RTL/Arabic
  and theme rendering; Windows path sanitization on NTFS.
- Real installed-app updater e2e from an older signed release
  (`v1.0.0` and `v1.0.1` are published; live `latest.json` reports `1.0.1`,
  so `1.0.0` → `1.0.1` is testable, but remains **NOT RUN**) and live manifest
  update flow on Windows.
- Any Windows runtime check in `docs/qa-matrix.md`; all Windows statuses remain
  `WIN NOT RUN`.

## 8. Manual clean-machine checklist (release QA for T-706/G7)

Run on a real Windows host/VM using the **published `v1.0.1` packages**
([`Fetchly_1.0.1_x64-setup.exe` 6,410,279 B,
`Fetchly_1.0.1_x64_en-US.msi`
7,888,896 B](https://github.com/samirammar/Fetchly/releases/tag/v1.0.1)), or
the historical published
[v1.0.0 release](https://github.com/samirammar/Fetchly/releases/tag/v1.0.0)
artifacts (`Fetchly_1.0.0_x64-setup.exe`, `Fetchly_1.0.0_x64_en-US.msi`; or a
rebuild of the exact release commit `d17f6fe`), and record OS build, package
filename, size, SHA-256, date, and results in [qa-matrix.md](qa-matrix.md):

1. **Artifacts & signature status:** download and verify the `1.0.1` (or
   historical `1.0.0`) `.exe`/`.msi` against the sizes/SHA-256 in §4; or
   rebuild with `cargo tauri build --bundles nsis,msi` using the §3
   prerequisites; confirm names/version/metadata. If signing is chosen, verify
   both artifacts are `Valid` with
   `Get-AuthenticodeSignature`/`signtool verify`; otherwise record `NotSigned`
   and the SmartScreen warning.
2. **NSIS clean install/uninstall:** on a clean Windows 10/11 VM (and a VM
   without WebView2 if feasible), run the NSIS installer as a standard user;
   confirm no admin prompt, install under `%LOCALAPPDATA%\Fetchly`, Start Menu
   shortcut and app icon, About shows Fetchly + correct version/identifier and
   all five bundled documents open with the repository absent, and uninstall
   removes app files/shortcuts while leaving user downloads/data. Confirm
   WebView2 bootstrapper behavior if runtime was missing (internet required only
   then).
3. **MSI clean install/uninstall:** on a clean VM, install the MSI with
   elevation; verify per-machine install under `C:\Program Files\Fetchly`,
   Start Menu/Apps & Features metadata, version/icon, bundled docs, and
   uninstall; verify major upgrade/identity behavior with the pinned
   `upgradeCode` using a later version when available.
4. **Engines:** on a fresh profile without `yt-dlp`/`FFmpeg`, verify Settings
   engine cards show Missing/guidance and starting a download fails safely with
   `EngineNotInstalled`/`FfmpegNotInstalled` and no files. Install
   `yt-dlp`/`FFmpeg` (and optional Deno) per `docs/engine-setup.md`, refresh
   engine cards, confirm versions show, and verify audio-only M4A works without
   FFmpeg.
5. **Playback:** open `jNQXAC9IVRw` ("Me at the zoo") and verify metadata,
   official embed playback/controls, and Open on YouTube on WebView2. Record
   the actual origin/behavior (`http://tauri.localhost` expected; the Linux
   production 1.0.1 loopback HTTP origin resolves error 153 on Linux, while
   Windows playback remains unverified — if Windows also fails, record it).
   Verify an embed-disabled video shows the safe fallback.
6. **Downloads & library:** download `jNQXAC9IVRw` at 360p and a short public
   playlist entry; verify progress, final files, no `.part`/temporary
   leftovers, pause/resume/cancel terminating child processes (no lingering
   `yt-dlp`/`ffmpeg`), library indexing, local playback via
   `http://fetchly-media.localhost` with seeking/audio/fullscreen, and
   confirmed delete/reveal behavior.
7. **OS integrations & polish:** notifications permission/display/tap, folder
   and file pickers, clipboard diagnostics copy, Open logs folder, reveal in
   File Explorer, EN↔AR live switch + RTL, light/dark themes, keyboard
   shortcuts, and sanitized local logs.
8. **Record results:** update `docs/qa-matrix.md` Windows columns only with
   actual execution evidence (replace `WIN NOT RUN` only after the step
   passes), update `docs/release-notes-1.0.md`/README/PROGRESS/T-706 status,
   and retain artifact hashes. Also verify the installed-app updater e2e from
   the published signed `v1.0.0` to published signed `v1.0.1` via the live
   `latest.json` (currently **NOT RUN**).

## 9. Release status and decision summary

- **Packaging blockers resolved 2026-12-22:** `.github/workflows/release.yml`
  run `50962508337` on `windows-latest` built and published
  `Fetchly_1.0.0_x64-setup.exe` (6,397,269 B) and
  `Fetchly_1.0.0_x64_en-US.msi` (7,868,416 B), their updater `.sig` files, and
  Windows entries in `latest.json` in the
  [v1.0.0 GitHub Release](https://github.com/samirammar/Fetchly/releases/tag/v1.0.0).
  Release workflow run `51072104013` (**success**) later built and published
  `Fetchly_1.0.1_x64-setup.exe` (6,410,279 B) and
  `Fetchly_1.0.1_x64_en-US.msi` (7,888,896 B), their `.sig` files, and the
  updated `latest.json` (now `version: "1.0.1"`, `pub_date`
  `2026-12-22T13:57:03.833Z`, 3,898 B, SHA-256
  `5230afc3f122642e6b75aa766fdcb25bbab00399ac1ed3df819f7cc0c7a826b1`, all six
  platform entries) in the
  [v1.0.1 GitHub Release](https://github.com/samirammar/Fetchly/releases/tag/v1.0.1);
  CI runs `51072104157`/`51072092479` on `d7564c3` and prior `51055441692` on
  `b81cc8b` are green. The installers are **unsigned Authenticode** (no
  certificate configured). T-703 had validated the configuration statically on
  headless Linux and could not build Windows packages locally.
- **Remaining blockers for T-706/G7:** clean-machine Windows manual QA has
  **not** been run (`WIN NOT RUN` in `docs/qa-matrix.md`; published `1.0.1`
  packages are available, Windows bundle settings are unchanged, shared main
  window is created in setup with `"create": false`, and packages remain
  unsigned unless the signing decision changes); the checklist in §8 must be
  executed on a real Windows host/VM and results recorded with actual evidence.
  The Authenticode signing decision (real certificate or documented unsigned
  SmartScreen warning) and the real installed-app updater e2e from published
  `1.0.0` to published `1.0.1` via the live `latest.json` also remain open
  (NOT RUN). Do not describe Windows packages as tested or signed before that
  evidence exists.
- **Configuration summary:** `bundle.windows` uses WebView2
  `downloadBootstrapper` (silent), NSIS per-user `currentUser` installer with
  English/Arabic OS-selected UI and Fetchly installer/uninstaller icon, and a
  single `en-US` per-machine WiX MSI with pinned upgrade code
  `7724b0cd-c870-58ea-a6aa-6e49e0b684da`. No signing certificate/SmartScreen
  claim is made; signing keys are documented for a future Windows host. Shared
  product metadata, icons, bundled documentation resources, CSP/capabilities,
  and `bundle.targets: "all"` are preserved from T-704; external
  `yt-dlp`/`FFmpeg`/Deno remain unbundled.
