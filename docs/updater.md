# Fetchly Updater & Signed Release Guide

This document describes the Fetchly application updater (T-801): how it
checks for updates, how releases are signed and published, how maintainers set
up the signing key and GitHub secrets, and what remains for manual release QA.
It does **not** cover updating `yt-dlp` or `FFmpeg`; those external engines stay
user-installed (backlog T-803).

## Policy summary

- **Update checks are metadata-only.** Fetchly contacts the configured GitHub
  Releases `latest.json` endpoint over HTTPS to see whether a newer version
  exists.
- **No silent updates.** Checking never downloads or installs anything. The UI
  shows release notes and requires an explicit **Install update** confirmation
  in a modal before calling the install command.
- **Signed packages are verified before installation.** The updater embeds a
  dedicated minisign public key and enables `requireSignedVersion`; tampered
  artifacts, invalid signatures, and mismatched signed versions are rejected
  without replacing the installed application.
- **No telemetry.** Update checks and downloads go only to GitHub Releases.
  Fetchly sends no analytics, identifiers, cookies, or tokens to the project or
  any third party.
- **No built-in blocking updater dialog.** The core calls the
  `tauri-plugin-updater` Rust API and the About page owns the accessible
  confirmation UI; no JavaScript updater permission is granted to the WebView.
- **Separate from code signing.** The updater minisign key pair is distinct
  from any Windows Authenticode/build-signing certificate (T-703). An unsigned
  Windows installer may still trigger SmartScreen, while its updater artifact
  signature remains valid.

## Architecture

| Piece | Location / behavior |
|---|---|
| Plugin | `tauri-plugin-updater` 2.x, registered in `src-tauri/src/lib.rs`; configured in `src-tauri/tauri.conf.json` under `plugins.updater` |
| Endpoint | `https://github.com/samirammar/Fetchly/releases/latest/download/latest.json` (HTTPS only) |
| Artifact creation | `bundle.createUpdaterArtifacts: true` in `tauri.conf.json` |
| Signed version binding | `plugins.updater.requireSignedVersion: true`; the artifact signature's trusted comment must contain `version:<announced version>` |
| Public key | Base64 minisign public key embedded in `plugins.updater.pubkey` (fingerprint comment: `minisign public key: D61EE8B0757B495E`) |
| Windows install mode | Plugin default `passive` (visible progress UI); no `quiet`/silent mode configured |
| Core service | `src-tauri/src/services/updater.rs`: strict semver parsing/comparison (equal/older ignored), release-note/date sanitization, confirmation-aware install flow, injectable backend, `TauriUpdaterBackend` over `UpdaterExt` |
| Commands | `update_check` (returns safe `UpdateInfo` or `null`) and `update_install(expectedVersion)` (returns safe `UpdateInstallResult`); both call the plugin through the Rust API |
| Capabilities | No `updater:` permission is added to `src-tauri/capabilities/default.json`; the UI communicates only through the core commands |
| UI store | `src/state/update.rs`: `Idle → Checking → UpToDate / Available → Installing → Installed / Error`; one non-blocking startup check per app session; duplicate checks/installs guarded by state + request generations; no auto-install |
| About UI | Updates section on `#/about`: current version, check status, available version, sanitized selectable release notes, date; **Download & install** opens a confirmation modal with version/notes and **Install update** / **Cancel** |
| Release workflow | `.github/workflows/release.yml`: `v*` tag push or manual `workflow_dispatch` with a tag input; Ubuntu 22.04 signed deb/AppImage job followed by Windows signed NSIS/MSI job; publishes assets + `.sig` files + `latest.json` to the GitHub Release. Ran successfully as run `50962508337` and published `v1.0.0` (2026-12-22). The `v1.0.1` patch version is prepared; its tag/packages/updated `latest.json` are pending build/publication. |

### Safety rules in the core

- Versions must be strict SemVer 2.0.0 (`major.minor.patch` with optional
  prerelease/build metadata, at most 64 characters, no leading `v`, no whitespace
  or control characters). Malformed expected versions are rejected with safe
  `invalidInput` details; malformed endpoint versions become a safe internal
  error.
- Only strictly newer remote versions are offered; equal and older versions
  yield “You're up to date.”
- `update_install(expectedVersion)` validates the expected version, re-checks
  the endpoint, and requires the available version to equal the approved
  version exactly before asking the plugin to download/install. A mismatch or
  missing update never starts an install.
- Release notes are stripped of control/bidi characters, normalized to LF,
  trimmed, and capped at 4,000 Unicode scalar values. Publication dates accept
  only bounded ASCII date/time characters. Download URLs, signatures, raw
  manifest JSON, raw plugin/network errors, and paths are never part of the
  returned DTOs or logs; logs record only stable operation/category fields.
- Signature verification is enforced by `tauri-plugin-updater` when downloading
  and again when installing, using the embedded public key and
  `requireSignedVersion`. See [Invalid signatures](#invalid-signatures-and-tampering)
  for the offline test evidence.

## Signing key policy

The updater signing key is a **dedicated minisign/Ed25519 key pair** used only
for Tauri updater artifacts. Keep it outside the repository and separate from
build/Windows code-signing credentials.

### Current key material locations (authoring environment)

- Private key: `~/.config/fetchly/updater.key` (permissions `600`)
- Public key: `~/.config/fetchly/updater.key.pub` (permissions `600`; its
  base64 content is embedded in `src-tauri/tauri.conf.json` as
  `plugins.updater.pubkey`)
- Private-key password: `~/.config/fetchly/updater.password` (permissions
  `600`; parent directory `~/.config/fetchly` permissions `700`)

The private key and password are **never** committed, printed, logged, pasted
into issues, or stored in the repository. Back them up encrypted (for example
in a password manager or encrypted offline backup). Losing the private key
means you cannot sign future releases that existing installations will accept;
leaking it means an attacker who can publish a release under the repository or
tamper with the manifest could sign an artifact accepted by the embedded public
key.

### Generating a new key pair (if rotating or setting up a new environment)

```bash
umask 077
mkdir -p ~/.config/fetchly
chmod 700 ~/.config/fetchly
cargo tauri signer generate --ci -w ~/.config/fetchly/updater.key -p "<strong-password>"
# Store the same password in ~/.config/fetchly/updater.password with mode 600.
chmod 600 ~/.config/fetchly/updater.key ~/.config/fetchly/updater.key.pub
```

`cargo tauri signer generate` writes the private key and a `.pub` file. Put the
**exact base64 text** of `updater.key.pub` into
`src-tauri/tauri.conf.json` → `plugins.updater.pubkey` (it must decode to
`untrusted comment: minisign public key: ...` + the `RW...` key line). Never put
the private key or password in any config, test fixture, workflow, or doc.

### Rotation

1. Generate a new key pair outside the repo as above.
2. Replace `plugins.updater.pubkey` in `tauri.conf.json` with the new public
   key and commit it.
3. Tag and publish a release signed with the **new** private key. Existing
   installations still trust only the public key embedded in their current
   build, so they will continue to verify releases signed with the old key
   until they update to a build containing the new public key. Sign a
   transitional release with the old key (or accept manual reinstall) as
   appropriate, then retire the old key.
4. If the key is suspected compromised, rotate immediately, publish a clean
   release signed with the new key, and remove/withdraw affected release
   assets; users on older builds need a manually installed/reinstalled build
   with the new public key.

### GitHub Actions secrets

The release workflow expects two repository secrets (Settings → Secrets and
variables → Actions, or `gh secret set` as a repository admin):

| Secret | Value |
|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | Contents of `~/.config/fetchly/updater.key` (the private key string; no extra labels) |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Contents of `~/.config/fetchly/updater.password` |

The workflow fails fast if either secret is missing and never echoes their
values. `GITHUB_TOKEN` is the automatic workflow token; no other secrets are
required. When setting secrets, read from the files without printing them:

```bash
gh secret set TAURI_SIGNING_PRIVATE_KEY < ~/.config/fetchly/updater.key
gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD < ~/.config/fetchly/updater.password
```

Also verify that tag/release creation is restricted to trusted maintainers
(repository rulesets/branch protections) because anyone able to push a `v*` tag
or publish a release with the configured secrets could publish an update.

## Release process

1. **Bump versions and notes.** Update the workspace crates (`Cargo.toml` for
   `fetchly-ui`, `crates/shared/Cargo.toml`, `src-tauri/Cargo.toml` and
   `test-support/fake-engine/Cargo.toml` as applicable),
   `src-tauri/tauri.conf.json` `version`, `CHANGELOG.md`, and
   `docs/release-notes-1.0.md` (or the current release notes). Release notes
   become the updater manifest notes and appear in the About confirmation UI.
2. **Verify locally/CI.** Run the offline checks in
   [Verification](#verification) and CI; ensure the version is consistent.
3. **Configure secrets.** Confirm `TAURI_SIGNING_PRIVATE_KEY` and
   `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` are set for the repository.
4. **Tag the release commit.**
   ```bash
   git tag vX.Y.Z
   git push origin vX.Y.Z
   ```
   Pushing the `v*` tag triggers `.github/workflows/release.yml`. To rerun an
   existing tag, use **Actions → Release → Run workflow** and enter the existing
   tag (for example `v1.0.0`).
5. **Watch the workflow.**
   - `linux` runs on `ubuntu-22.04` (glibc 2.35 baseline), installs Rust
     1.98.1 + `wasm32-unknown-unknown`, Trunk 0.22.2, Tauri CLI 2.13.1, builds
     with `cargo tauri build --bundles deb,appimage`, and uploads signed
     artifacts + signatures + `latest.json` to the GitHub Release for the tag.
   - `windows` (`needs: linux`) runs on `windows-latest`, builds with
     `cargo tauri build --bundles nsis,msi`, and uploads its signed artifacts +
     signatures, merging Windows platform entries into the existing
     `latest.json`.
   - Before building, the workflow normalizes the updater signing password by
     stripping trailing CR/LF characters into the build environment (commit
     `7a119fe`), without printing or changing the repository secret.
   The action uses `includeUpdaterJson: true` and `updaterJsonPreferNsis: true`
   and only receives signing material through the two secrets above. Release
   creation uses `releaseDraft: false`; tag pushes publish directly.
6. **Verify the published release.**
   - Confirm the release contains `Fetchly_X.Y.Z_amd64.deb`,
     `Fetchly_X.Y.Z_amd64.AppImage`, `Fetchly_X.Y.Z_x64-setup.exe`,
     `Fetchly_X.Y.Z_x64_en-US.msi`, their `.sig` files, and `latest.json`.
   - Fetch the endpoint
     `https://github.com/samirammar/Fetchly/releases/latest/download/latest.json`
     and check `version`, `notes`, `pub_date`, and `platforms` entries
     (`linux-x86_64`, `linux-x86_64-appimage`, `linux-x86_64-deb`,
     `windows-x86_64`, `windows-x86_64-nsis`, `windows-x86_64-msi`).
   - The manifest is served over HTTPS but is not itself separately signed;
     each platform's artifact is signed and its trusted comment carries the
     signed version, which the app checks against the announced version
     (`requireSignedVersion`). Protect the repository/release/tag permissions.
   - **Published status (`v1.0.0` historical evidence, 2026-12-22):**
     `.github/workflows/release.yml` ran
     **successfully** as run `50962508337` (manual `workflow_dispatch` on
     `main` `7a119fe`, tag input `v1.0.0`) and published GitHub Release
     <https://github.com/samirammar/Fetchly/releases/tag/v1.0.0>
     (`2026-12-22T03:38:13Z`, annotated tag `v1.0.0` → `d17f6fe`; not
     draft/prerelease). Linux job `Signed Linux packages (Ubuntu 22.04)`
     succeeded 03:22:46→03:38:42 UTC; Windows job `Signed Windows packages
     (NSIS/MSI)` succeeded 03:38:45→04:04:09 UTC. The live
     `latest.json` was fetched and verified: `version: "1.0.0"`, 3,898 B,
     SHA-256
     `ce2ae746a48f39017d0185fc5feb379d8fc7d44c089ceeab330560d59172200c`,
     `pub_date` `2026-12-22T04:03:34.528Z`, with all six platform entries and
     asset URLs. Published Linux artifacts (`.deb` 8,976,754 B / AppImage
     87,022,072 B) were built on Ubuntu 22.04 (glibc 2.35 baseline); Windows
     installers (`x64-setup.exe` 6,397,269 B / `x64_en-US.msi` 7,868,416 B)
     were built on `windows-latest` and remain **unsigned Authenticode**.
     **Manual installed-app update e2e and clean-machine QA remain NOT RUN**
     (see below); do not claim those passed.
   - **Current version `1.0.1` (2026-12-22; packages pending publication):**
     `1.0.1` is a Linux packaging-fix patch (loopback HTTP origin for the
     production embed resolving Open Decision #6; AppImage external-engine
     environment sanitization). It is bumped in the workspace crates,
     `Cargo.lock`, and `src-tauri/tauri.conf.json`, but **no `v1.0.1` tag,
     signed artifacts, release workflow run, or updated `latest.json` have been
     published yet**; the live manifest still reports `version: "1.0.0"`. Once
     published through this workflow, `1.0.1` becomes the newer signed release
     for the installed-app update e2e from `1.0.0` (not yet run).

### Manual end-to-end update test (to run at release time)

This requires two signed published releases (an older installed build and a
newer release) on a real Windows or Ubuntu 22.04+ machine:

1. Publish/install an older signed build (for example `1.0.0`) using the matching
   packaged installer/AppImage.
2. Bump versions/release notes, tag/push the newer version (for example
   `1.0.1`), and let the release workflow publish `latest.json` + artifacts.
3. Launch the older installed app. The startup check should show **Update
   available** in About (or run **Check for updates**) with the new version and
   release notes; no download starts automatically.
4. Click **Download & install** → confirm the modal shows the version and notes.
   Press **Cancel**, `Escape`, or click the backdrop: no install request is sent.
5. Click **Download & install** → **Install update**. While pending, controls are
   disabled and close/Escape/backdrop are ignored. On success, the app shows the
   restart notice; restart and confirm the version is the new one.
6. Negative test (staging/local manifest or tampered release copy): tamper with
   the artifact or `.sig`/trusted comment, or point a test build at a manifest
   with a mismatched signed version; installation must fail safely without
   replacing the app and without raw error text in the UI/logs.

As of 2026-12-22 the signed GitHub Release workflow has run successfully and
published `v1.0.0` with a live verified `latest.json`; however, the
installed-app end-to-end update test above remains **NOT RUN** because only
`v1.0.0` is published (there is no older signed installed release to update
from, and no newer signed release has been published yet). The `1.0.1` patch
version is prepared with Linux loopback-origin and AppImage environment fixes,
but its packages/tag/`latest.json` are pending publication; once published,
`1.0.1` provides the newer signed release for the `1.0.0` → `1.0.1` installed
update e2e (still NOT RUN until executed). Clean-machine Windows/Ubuntu manual
QA also remains NOT RUN (T-706 resumed/in progress; Gate G7 open). Automated
offline tests cover the logic, config, release workflow, and signature
rejection below.

## Updating behavior on each platform

- **Windows (NSIS/MSI):** the updater downloads and verifies the signed
  installer, launches it in passive mode (visible progress, not silent), and
  the app exits after the installer is launched (`tauri-plugin-updater`
  behavior). A restart is required to run the new version. The published
  Windows `1.0.0` packages are **unsigned Authenticode** (no code-signing
  certificate configured; SmartScreen warning applies); the updater minisign
  signature is independent and still protects update delivery. Clean-machine
  Windows runtime/updater QA remains NOT RUN.
- **Linux AppImage:** the plugin replaces the running AppImage file in place
  (requires write permission to the AppImage file and a temp directory on the
  same mount point) and Fetchly shows a restart notice. The app does not
  auto-restart.
- **Linux `.deb`:** the plugin runs the system package installer (`pkexec`,
  graphical `zenity`/`kdialog` sudo prompt, or terminal `sudo`) and may require
  administrator authentication; canceling/failing authentication is reported as
  a safe install error. Use the AppImage if you prefer no elevation prompt.
- **Linux systems installed another way** (for example manually extracted
  binaries): replacement behavior depends on the plugin/bundle type; use the
  packaged `.deb` or AppImage for in-app updates.
- **External engines (`yt-dlp`, `FFmpeg`) are not updated** by this feature.
- The running app version comes from the packaged build (`Cargo.toml` /
  `tauri.conf.json`); both must be bumped before tagging a release.

## Privacy and network use

Enabling the updater adds GitHub Releases as a network destination:

- On app startup (once per session) and on manual **Check for updates**, the
  app sends an HTTPS `GET` to
  `https://github.com/samirammar/Fetchly/releases/latest/download/latest.json`
  using the updater plugin user agent. If offline or the endpoint fails, the
  check fails silently outside About (About can show a safe retryable message).
- Only after the user confirms the modal does the app `GET` the signed artifact
  from the release URL in the manifest. No credentials, cookies, telemetry,
  titles, paths, or settings are sent.
- GitHub receives normal HTTPS request metadata (for example IP address,
  user agent) as with any web request. Fetchly has no accounts, no update proxy,
  and no server of its own.

## Invalid signatures and tampering

`tauri-plugin-updater` 2.14.1 performs signature verification in
`Update::verify` inside `Update::download` before any install step and again in
`Update::install`:

1. Base64-decode the configured `pubkey` and the manifest `signature`.
2. Decode both with `minisign-verify` (`PublicKey::decode`,
   `Signature::decode`) and verify the payload with the prehashed/global
   signature settings enabled.
3. With `requireSignedVersion: true`, require the signature's trusted comment to
   contain `version:<version>` and compare it (SemVer-aware) to the manifest's
   announced version. Missing or mismatched signed versions are rejected.
4. Only a verified payload reaches the platform install step. Core and UI
   receive only a safe error code/category; raw plugin/minisign errors are not
   shown or logged.

Offline evidence is in `src-tauri/tests/updater_config.rs` (run by
`cargo test -p fetchly --offline --test updater_config`):

- The test verifies a committed **public** sample signature over sample bytes
  using the embedded public key and the same `minisign-verify` crate/API the
  plugin uses; the signature's trusted comment contains
  `version:1.0.0` (signed with `--app-version 1.0.0` by the Tauri CLI).
- Tampered payload bytes, a tampered trusted comment/version, tampered global
  signature bytes, malformed base64/signatures, and a different public key are
  all rejected.
- The same test file verifies the config uses the exact HTTPS
  `samirammar/Fetchly` endpoint, `requireSignedVersion: true`, no insecure
  transport/dangerous TLS flags, no downgrades, no silent Windows mode, no
  JavaScript updater capability permissions, and no private key material in the
  config or release workflow; the workflow only references signing secrets via
  GitHub secrets.

## Verification

Relevant offline commands (all run without internet access; fixtures/local
files only):

```bash
cargo fmt --check
cargo test -p fetchly-shared --offline
cargo test -p fetchly --offline
cargo test -p fetchly --offline --test updater_config
cargo test -p fetchly --offline --test csp_config
cargo test -p fetchly-ui --offline
cargo clippy -p fetchly -p fetchly-shared --all-targets --offline -- -D warnings
cargo clippy -p fetchly-ui --all-targets --offline -- -D warnings
cargo check -p fetchly-ui --target wasm32-unknown-unknown --offline
cargo clippy -p fetchly-ui --target wasm32-unknown-unknown --offline -- -D warnings
PATH="$HOME/.cache/trunk/wasm-bindgen-0.2.130:$PATH" trunk build --offline
```

Runtime/config checks (when the Tauri CLI is available):

```bash
cargo tauri info
# plus JSON schema validation of src-tauri/tauri.conf.json against Tauri's
# config.schema.json and plugin Config deserialization (covered by updater_config)
```

**`1.0.1` patch verification (2026-12-22, local/offline; update code unchanged):**
`fetchly-shared` 40; `fetchly` core 477 (320 lib + 157 integration); `fetchly-ui`
267; `fetchly-fake-engine` 38; `updater_config` 5/5 still passes (signed-version
and invalid-signature checks unchanged), `loopback_config` 6/6, `csp_config`
4/4, `process_runner` 19 unit tests; fmt/clippy native+UI/WASM, WASM check,
`trunk build`, `cargo check -p fetchly --features tauri/custom-protocol`, and
Tauri config schema validation (0 errors) passed. No `1.0.1` packages/tag/
manifest are published yet; installed updater e2e remains NOT RUN.

## Troubleshooting

- **Release workflow fails with `failed to decode secret key: incorrect updater
  private key password: Wrong password for that key` after Linux bundles are
  built** — the repository secret `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` likely
  contains a trailing newline from being set from a password file (first
  release attempt run `50958117223` hit exactly this). The workflow now has a
  **Normalize updater signing password** step that strips CR/LF into `GITHUB_ENV`
  before building (commit `7a119fe`), without printing or changing the secret;
  confirm the secret still matches `~/.config/fetchly/updater.password` and the
  key pair matches the embedded `plugins.updater.pubkey`, then rerun the
  workflow for the intended tag. Never log the secret or private key.
- **“Couldn't check for updates”** — GitHub Releases was unreachable or no
  release exists yet; check connectivity, retry from About, or wait for a
  published `latest.json`. The `v1.0.0` manifest is live at the endpoint above.
- **“Couldn't install the update” / verification error** — the manifest/version
  changed, the artifact signature or signed version did not verify, the release
  is missing a platform entry, or the platform installer failed. Fetchly does
  not apply unverified updates; check logs for the safe category and retry from
  About after confirming the release.
- **Linux `.deb` install fails** — authentication was canceled or the package
  manager failed; retry and approve the authorization prompt, or use the
  AppImage build.
- **Windows installer** — the plugin launches the NSIS/MSI installer in passive
  mode and exits Fetchly; finish and relaunch the app. An Authenticode/SmartScreen
  warning may appear because the Windows packages are not code-signed yet.
- **No update shown** — the running version is equal to or newer than the
  release, the endpoint has no newer release, or release was not published as
  the latest GitHub Release. Equal/older versions are ignored. As of
  2026-12-22 the live manifest is still `1.0.0`, so the prepared `1.0.1` patch
  will not be offered until its signed release + `latest.json` are published
  (no `1.0.1` publication is claimed).
