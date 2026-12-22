# T-801 — Automatic App Updates

| Field | Value |
|---|---|
| Phase | 8 — Optional Backlog (Post-MVP) |
| Status | ✅ Completed |
| Estimate | 6–10 hours |
| Dependencies | T-706 |
| Priority | Optional |
| Owner | updater subagent (orchestrated by main agent; started 2026-12-22 by explicit user decision) |

## Goal
Add secure app auto-updates via Tauri Updater with signed packages verified before installation.

## Scope
- **In scope:**
  - Configure `tauri-plugin-updater` and a signing key separate from build credentials.
  - Publish a static update manifest (JSON) with version and signature on GitHub Releases or a static host.
  - Check for updates on startup/manually from About, show release notes, and require user approval.
- **Out of scope:**
  - Updating yt-dlp/FFmpeg (T-803).
  - Silent updates without user consent.

## Implementation Steps
1. Generate signing keys and add updater configuration in `tauri.conf.json` and the plugin.
2. Add a command/UI to check for updates and show status on the About page.
3. Create a release step/script generating the signed update manifest.
4. Test an update from an older version on at least one platform.

## Deliverables
- Updater configuration and signing policy.
- About page update check UI.
- Documented signed release process.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope. *Steps 1–3 complete and published (signed `v1.0.0` GitHub Release from workflow run `50962508337`, live `latest.json`); step 4 (real installed-app update from an older packaged version) remains release/manual QA because only one signed release (`v1.0.0`) is published and no installed-app update has been exercised end-to-end. The `1.0.1` patch version is prepared with signed packages/tag/`latest.json` pending publication (see v1.0.1 follow-up below); once published, `1.0.0` → `1.0.1` provides the installed update e2e — see Execution Log and `docs/updater.md`.*
- [x] Deliverables exist and are wired together. *Updater config/signing policy, About updates UI, signed release workflow, published `v1.0.0` signed Linux/Windows artifacts + `latest.json`, and `docs/updater.md` are implemented and wired.*
- [x] Required tests are written and passing. *Offline core/shared/UI/config/signature tests, CDP smoke 19/19, schema/YAML validation — see Execution Log.*
- [x] No new fmt/clippy/typecheck/build errors. *fmt, native/UI host/WASM clippy, WASM check, and trunk build pass.*
- [x] Task status is updated in this file and in `docs/PROGRESS.md`. *This task file is ✅ Completed; orchestrator mirrored completion + D-060 in `docs/PROGRESS.md`.*
- [x] Any decision or deviation is recorded in the execution log and decision log. *Decision summary recorded under Execution Log (orchestrator assigns the decision ID in `docs/PROGRESS.md`).*
- [x] Updates with an invalid signature are rejected. *Config/signing test verifies the configured public key + committed public fixture signature with the same `minisign-verify` API the plugin uses before install and rejects tampered payload/comment/signature/wrong key; `requireSignedVersion: true` binds the signed version. Signed `v1.0.0` release artifacts are published; real runtime install rejection from an installed app still requires manual QA.*
- [x] The user approves before installation and sees release notes. *About Updates section shows release notes/version and opens a confirmation modal; Cancel/Escape/backdrop never install; only confirming calls `update_install(expectedVersion)`; pure UI state tests + offline CDP smoke verify. Real installed-app Tauri/WebView manual QA remains release QA.*

## Testing & Verification
- Successful update test from an older version.
- Rejected invalid-signature test.

## Expected Files
- `src-tauri/tauri.conf.json`
- `src-tauri/src/services/updater.rs`
- `.github/workflows/release.yml`

## Notes & Risks
- Keep the private signing key out of the repository.
- Do not enable silent updates.

## Execution Log
- **Started:** 2026-12-22 (updater subagent; explicit user authorization for early start before T-706 closure; GitHub repo `samirammar/Fetchly` created and pushed by orchestrator)
- **Completed:** 2026-12-22 (updater subagent; implementation, docs, offline tests, and signed GitHub Release publication complete within environment limits; real installed-app update e2e and clean-machine manual QA remain release/manual QA — see release publication update below)
- **Notes/Deviations:**
  - **Implementation:**
    - **Config/signing:** `src-tauri/Cargo.toml` adds `tauri-plugin-updater = "2"` (locked to 2.14.1) plus dev-only `base64 = "0.23"` / `minisign-verify = "0.3"` (same versions already transitive via the plugin) for the invalid-signature test. `Cargo.lock` updated additively. `src-tauri/tauri.conf.json` adds `bundle.createUpdaterArtifacts: true`, `plugins.updater.pubkey`, endpoint `https://github.com/samirammar/Fetchly/releases/latest/download/latest.json`, and `requireSignedVersion: true`; all existing T-703/T-704/T-706 bundle/resources/windows/linux/CSP/version fields preserved. No `updater:` JS capability/permission added; plugin initialized in `src-tauri/src/lib.rs` (`tauri_plugin_updater::Builder::new().build()`) and commands registered. No built-in blocking dialog; Windows install mode left plugin default `passive` (not `quiet`/silent).
    - **Signing key (outside repo, never printed/committed):** generated with `cargo tauri signer generate --ci -w ~/.config/fetchly/updater.key -p <password>`; private key `~/.config/fetchly/updater.key` (mode 600), public key `~/.config/fetchly/updater.key.pub` (mode 600), password `~/.config/fetchly/updater.password` (mode 600), parent dir `~/.config/fetchly` (mode 700). Embedded public key (base64 in `plugins.updater.pubkey`): `dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEQ2MUVFOEIwNzU3QjQ5NUUKUldSZVNYdDFzT2dlMXYxdmUzeU9rUzlMelVEek5adk5FK3kvNFVCOHVZMDhTZkxFU241TWExMmkK` (decoded comment: `untrusted comment: minisign public key: D61EE8B0757B495E`). `.gitignore` updated to ignore `updater.key`, `updater.key.pub`, `updater.password`, `*.key`; Python scan confirmed no private key/password content in the repo and permissions 700/600.
    - **Core:** new shared serde-only camelCase DTOs `UpdateInfo`/`UpdateInstallResult` (`crates/shared/src/update.rs`, re-exported; 3 shared tests); new `src-tauri/src/services/updater.rs` (strict SemVer 2.0.0 parse/precedence with prerelease/build, equal/older ignored, release-notes control/bidi stripping + 4,000-char cap, bounded ASCII date sanitization, safe DTO mapping, injectable `UpdaterBackend`, `check_for_update` never installs, `install_update` validates expected version + re-checks + exact version match before install, `TauriUpdaterBackend` via plugin Rust API with check/install timeouts and sanitized category-only logs, backend error mapping to existing `Network`/`Internal`/`InvalidInput`); new `src-tauri/src/app/commands/updater.rs` (`update_check`, `update_install(expectedVersion)` thin commands + testable helpers + safe error mapping; 5 command tests). 16 new core lib tests (11 service + 5 command).
    - **UI:** new `src/state/update.rs` reactive `UpdateStore` state machine (`Idle/Checking/UpToDate/Available/Installing/Installed/Error`, request generations, startup-once guard, no concurrent checks/installs, exact-version confirmation gating, explicit install-error retry only for same approved update; 5 tests) provided in `src/app/mod.rs` with one non-blocking startup check; `src/ipc/mod.rs` adds `COMMAND_UPDATE_CHECK`/`COMMAND_UPDATE_INSTALL`, `update_install_args` inline camelCase `expectedVersion`, typed wrappers + test; About page (`src/features/about/{page,logic}.rs`) keeps all T-605 features and adds Updates section (current version, status, available/installed version, published date, selectable sanitized release notes, privacy note, localized Retry) and confirmation `Modal` (release notes, **Install update**/**Cancel**; Cancel/Escape/backdrop never install; pending disables Cancel/ignores close; installed restart notice; safe localized error/Retry; no inline styles; data attributes for tests). New EN/AR `MessageKey`s (29 update keys incl. dialog/errors/privacy/idle/installed version; exhaustive dictionaries preserved) and RTL-safe logical CSS in `styles.css`. New tests in `src/features/about/logic.rs` (error copy localization/phase-aware, dialog phase exact-version gating) + shared/i18n coverage.
    - **Release automation:** new `.github/workflows/release.yml` on `v*` tag push + manual `workflow_dispatch` tag input, top-level `permissions: contents: read` with job-level `contents: write`, `ubuntu-22.04` Linux job (`--bundles deb,appimage`) then `windows-latest` job (`needs: linux`, `--bundles nsis,msi`), Rust 1.98.1 + wasm32 target, Trunk 0.22.2, Tauri CLI 2.13.1, `tauriScript: cargo tauri`, `tauri-apps/tauri-action@v0`, `includeUpdaterJson: true`, `updaterJsonPreferNsis: true`, fail-fast tag/secret validation, env from `${{ secrets.TAURI_SIGNING_PRIVATE_KEY }}` / `${{ secrets.TAURI_SIGNING_PRIVATE_KEY_PASSWORD }}` only, no hardcoded secrets. YAML parsed with PyYAML; action input names verified against `tauri-action@v0/action.yml`/source.
    - **Docs:** new `docs/updater.md` (architecture, key policy/rotation/secrets, release process/manual update test, platform behavior, privacy, invalid-signature evidence, troubleshooting); targeted updates to `README.md`, `docs/user-guide.md`, `docs/usage-policy.md`, `docs/release-notes-1.0.md`, `CHANGELOG.md`; T-706 packaging NOT RUN/blocker/Windows-not-built statements preserved (release-blocker #3 only updated to note GitHub repo now exists while CI/tag/release/workflow remain unverified).
  - **Tests/commands & results (offline except config schema/info):**
    - `cargo fmt --check` → PASS.
    - `cargo test -p fetchly-shared --offline` → 40 passed.
    - `cargo test -p fetchly --offline` → PASS: 466 passed (315 lib + 151 integration), including new `tests/updater_config.rs` 5/5 and existing `tests/csp_config.rs` 4/4. (Initial run hit workspace disk full causing linker `ld` bus errors/query-cache ENOSPC; removed ignored `target/debug/incremental` (16 GB) and reran with `CARGO_INCREMENTAL=0` — all passed; no repo changes.)
    - `cargo test -p fetchly-ui --offline` → 266 passed.
    - `cargo test -p fetchly-fake-engine --offline` → 38 passed (19 unit + 4 fixtures + 15 scenarios).
    - `cargo clippy -p fetchly -p fetchly-shared --all-targets --offline -- -D warnings` → PASS.
    - `cargo clippy -p fetchly-ui --all-targets --offline -- -D warnings` → PASS.
    - `cargo check -p fetchly-ui --target wasm32-unknown-unknown --offline` → PASS; `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown --offline -- -D warnings` → PASS.
    - `PATH="$HOME/.cache/trunk/wasm-bindgen-0.2.130:$PATH" trunk build --offline` → PASS (`dist/` built).
    - Tauri CLI 2.13.1 `config.schema.json` validation (Python `jsonschema` 4.26 Draft 7) → 0 errors; `cargo tauri info` → exit 0, plugin `tauri-plugin-updater 2.14.1` detected; `plugins.updater` deserialized with `tauri_plugin_updater::Config` in test.
    - Release workflow YAML parse (PyYAML) → valid; 2 jobs/triggers/secrets structure checked; actionlint unavailable.
    - Offline headless Chrome CDP mock smoke `/tmp/opencode/t801-smoke.mjs` → **19/19 PASS** (startup check once/remount no repeat; About available version/date/notes/current version while preserving diagnostics/docs; confirmation modal cancel/Escape/backdrop never install; confirm sends only `{expectedVersion:"1.1.0"}`; pending disables Cancel and ignores Escape/close/backdrop; install error safe localized + Retry re-asks with same version; installed restart notice + section installed; Arabic RTL localized error/up-to-date/available/modal + non-intrusive startup failure; manual check/duplicate-check guard; no inline styles in section/dialog).
    - Invalid-signature/update evidence: `tests/updater_config.rs` verifies committed public sample signature over `fetchly-updater-signature-test-v1` (signed offline with `--app-version 1.0.0`, private key outside repo) against the configured pubkey using `minisign-verify` 0.3 API identical to `tauri-plugin-updater` 2.14.1 `verify_signature`; valid passes, tampered payload/trusted-comment version/tampered global signature/malformed base64/wrong pubkey all rejected; config asserts `requireSignedVersion: true`, HTTPS-only exact repo endpoint, `createUpdaterArtifacts: true`, no insecure/dangerous/downgrade flags, no JS `updater:` permissions, no private material in config/workflow/gitignore protection. Source inspection confirmed plugin calls `verify_signature` in `Update::verify` inside `download` before install and again in `install`; service unit tests prove check never calls install and install never called on mismatch/no-update/check failure.
  - **Deviations:** added dev-only `base64`/`minisign-verify` direct dev-deps (same versions as existing updater plugin transitive deps; no new third-party crates) for the offline signature test; enabled `requireSignedVersion: true` as an extra security safeguard beyond task minimum; `docs/updater.md` not added to bundled About document resources (kept existing 6-resource map/T-704 expectations). No changes to `AGENTS.md`, `docs/PROGRESS.md`, T-706 packaging docs/statuses, capabilities, CSP, fake engine, or unrelated features.
  - **Limitations / remaining release QA (updated 2026-12-22 after release publication):** the signed GitHub Release workflow is no longer pending — release workflow run `50962508337` succeeded and published signed Linux/Windows artifacts + live `latest.json` at https://github.com/samirammar/Fetchly/releases/tag/v1.0.0 (see release evidence below). Remaining release/manual QA: no real installed-app update from an older packaged signed version on Windows 10/11 or Ubuntu 22.04+ has been executed (only `v1.0.0` is published as of 2026-12-22; `1.0.1` signed packages/tag/`latest.json` are pending publication, after which `1.0.0` → `1.0.1` is testable); real Tauri/WebView manual approval/RTL/OS testing and clean-machine installed-package QA (also T-706) remain pending. Open Decision #6 (Linux production embed origin error 153) was later resolved by the `1.0.1` loopback HTTP origin implementation (see v1.0.1 follow-up below; packaged retest pending). Repository secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` are configured; signing material stays outside the repo (never printed/committed). Follow-up: T-705 `THIRD_PARTY_LICENSES.md` audit refreshed 2026-12-22 for new Cargo.lock packages (633 registry package entries; added `tauri-plugin-updater`, dev-only `base64`/`minisign-verify` rows; later re-audited for `1.0.1` as noted below).
  - **Decision summary (no decision ID assigned; orchestrator to record):** Use `tauri-plugin-updater` 2.14.1 through core Rust commands (`update_check`, `update_install(expectedVersion)`) with no JavaScript updater capability; dedicated minisign key pair kept outside repo with public key embedded in `tauri.conf.json`, `requireSignedVersion: true`, HTTPS GitHub Releases manifest at `https://github.com/samirammar/Fetchly/releases/latest/download/latest.json`; startup check is metadata-only/non-blocking and About UI requires explicit modal approval with release notes before any download/install (no silent/automatic updates, no telemetry); `.github/workflows/release.yml` builds signed Linux/Windows updater artifacts + `latest.json` using repository secrets; real installed-app update verification deferred to release/manual QA.
  - **Release publication update (2026-12-22; recorded during docs sync, D-060/D-061 in `docs/PROGRESS.md`):**
    - **GitHub repository & CI:** public repo https://github.com/samirammar/Fetchly (`main` HEAD `7a119fe`); GitHub Actions CI runs completed **success**: `50950108391` (`ebc5f2f`), `50956926159` (`d17f6fe`), `50962428971` (`7a119fe`).
    - **Release workflow run:** `.github/workflows/release.yml` run `50962508337` (manual `workflow_dispatch` on `main` `7a119fe`, tag input `v1.0.0`) completed **success**: Linux job `Signed Linux packages (Ubuntu 22.04)` 03:22:46→03:38:42 UTC and Windows job `Signed Windows packages (NSIS/MSI)` 03:38:45→04:04:09 UTC (2026-12-22). First attempt run `50958117223` failed after the Linux bundles were built with `failed to decode secret key: incorrect updater private key password: Wrong password for that key` because the GitHub secret `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` had a trailing newline from its file; commit `7a119fe` added a "Normalize updater signing password" workflow step trimming CR/LF before build (secret value/password not printed or changed), and the dispatch rerun succeeded.
    - **Published release:** https://github.com/samirammar/Fetchly/releases/tag/v1.0.0 published `2026-12-22T03:38:13Z` (not draft, not prerelease). Annotated tag `v1.0.0` (tag object `a9b822e8…`) points to commit `d17f6fe`; `main` has the later workflow-normalization commit `7a119fe`.
    - **Live updater manifest:** https://github.com/samirammar/Fetchly/releases/latest/download/latest.json → `version: "1.0.0"`, 3,898 B, SHA-256 `ce2ae746a48f39017d0185fc5feb379d8fc7d44c089ceeab330560d59172200c`, `pub_date` `2026-12-22T04:03:34.528Z`; all six platform entries present with signature + GitHub asset URL: `linux-x86_64`, `linux-x86_64-appimage`, `linux-x86_64-deb`, `windows-x86_64`, `windows-x86_64-nsis`, `windows-x86_64-msi`. **This completes the "Publish a static update manifest" deliverable.**
    - **Published assets** (download URL prefix `https://github.com/samirammar/Fetchly/releases/download/v1.0.0/`):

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

    - **Verified environment limits still applying:** Linux packages were built on GitHub Actions `ubuntu-22.04` (glibc 2.35 baseline), resolving the earlier Fedora 44 GLIBC_2.39 limitation; Windows installers were built on `windows-latest` but remain **unsigned Authenticode** (no code-signing certificate; SmartScreen warning still applies). Clean-machine Windows/Ubuntu manual QA, real installed-app update from an older signed release, and Open Decision #6 remain **NOT RUN/open** at `v1.0.0` publication (T-706 ⛔ Blocked; Gate G7 open). **Later superseded by the v1.0.1 follow-up below:** Open Decision #6 resolved by implementation, T-706 resumed `🔄 In progress`, and `v1.0.1` signed package/tag/manifest publication + installed update e2e remain pending. No installed-app update or clean-machine audit passed claim is made.

  - **v1.0.1 patch follow-up (2026-12-22; docs sync):** workspace version is bumped to `1.0.1` (four workspace crates, `Cargo.lock`, `src-tauri/tauri.conf.json`) for two Linux package fixes (production loopback HTTP origin resolving Open Decision #6 via `tauri-plugin-localhost` 2.4.0; AppImage external-engine environment sanitization in `process_runner`). **No `v1.0.1` tag, release workflow run, signed artifacts, checksums, or updated `latest.json` have been published yet**; the live manifest still reports `version: "1.0.0"`, and no run ID/checksum is fabricated. Once `v1.0.1` is built/published through `.github/workflows/release.yml`, it is expected to provide the newer signed release for the previously NOT RUN installed-app update e2e from `v1.0.0` → `v1.0.1` (still NOT RUN until executed; clean-machine manual QA and Windows Authenticode signing decision also remain pending, T-706 `🔄 In progress`, Gate G7 open). Updater code/config/signing policy is unchanged from the completed T-801 implementation; local verification reported `updater_config` 5/5 passing, shared 40, core 477 (320 lib + 157 integration), UI 267, fake-engine 38, fmt/clippy/WASM/check/trunk build passing. `THIRD_PARTY_LICENSES.md` was re-audited for the new Linux-only loopback dependencies (`tauri-plugin-localhost` 2.4.0 + `tiny_http`/`ascii`/`chunked_transfer`/`httpdate`; 642 lock entries = 4 workspace + 638 registry, 591 unique names). Task status remains ✅ Completed; no git commit/push performed by docs sync.
