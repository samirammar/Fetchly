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
- [ ] All implementation steps are completed within the defined scope. *Steps 1–3 complete; step 4 (real installed-app update from an older packaged version) remains release/manual QA because no signed release/packages exist yet — see Execution Log and `docs/updater.md`.*
- [x] Deliverables exist and are wired together. *Updater config/signing policy, About updates UI, signed release workflow, and `docs/updater.md` are implemented and wired.*
- [x] Required tests are written and passing. *Offline core/shared/UI/config/signature tests, CDP smoke 19/19, schema/YAML validation — see Execution Log.*
- [x] No new fmt/clippy/typecheck/build errors. *fmt, native/UI host/WASM clippy, WASM check, and trunk build pass.*
- [x] Task status is updated in this file and in `docs/PROGRESS.md`. *This task file is ✅ Completed; orchestrator mirrored completion + D-060 in `docs/PROGRESS.md`.*
- [x] Any decision or deviation is recorded in the execution log and decision log. *Decision summary recorded under Execution Log (orchestrator assigns the decision ID in `docs/PROGRESS.md`).*
- [x] Updates with an invalid signature are rejected. *Config/signing test verifies the configured public key + committed public fixture signature with the same `minisign-verify` API the plugin uses before install and rejects tampered payload/comment/signature/wrong key; `requireSignedVersion: true` binds the signed version. Real runtime install rejection still requires a published signed release/manual QA.*
- [x] The user approves before installation and sees release notes. *About Updates section shows release notes/version and opens a confirmation modal; Cancel/Escape/backdrop never install; only confirming calls `update_install(expectedVersion)`; pure UI state tests + offline CDP smoke verify. Real Tauri/WebView manual QA remains release QA.*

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
- **Completed:** 2026-12-22 (updater subagent; implementation, docs, and offline tests complete within environment limits; real installed-app update e2e and the signed GitHub Release workflow run remain release/manual QA)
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
  - **Limitations / remaining release QA:** no signed GitHub Release exists; `.github/workflows/release.yml` has not been executed on GitHub; `v1.0.0` tag/release/checksums not produced; real installed-app update from an older packaged version on Windows 10/11 or Ubuntu 22.04+ and real Tauri/WebView manual approval/RTL testing remain pending release/manual QA (T-706 blockers unchanged; Open Decision #6 unaffected). Repository secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` must be configured by the maintainer/orchestrator using `~/.config/fetchly/updater.key` / `~/.config/fetchly/updater.password` (never printed/committed). Follow-up: T-705 `THIRD_PARTY_LICENSES.md` audit may need refresh for new Cargo.lock transitive packages from `tauri-plugin-updater` (outside T-801 allowed file scope).
  - **Decision summary (no decision ID assigned; orchestrator to record):** Use `tauri-plugin-updater` 2.14.1 through core Rust commands (`update_check`, `update_install(expectedVersion)`) with no JavaScript updater capability; dedicated minisign key pair kept outside repo with public key embedded in `tauri.conf.json`, `requireSignedVersion: true`, HTTPS GitHub Releases manifest at `https://github.com/samirammar/Fetchly/releases/latest/download/latest.json`; startup check is metadata-only/non-blocking and About UI requires explicit modal approval with release notes before any download/install (no silent/automatic updates, no telemetry); `.github/workflows/release.yml` builds signed Linux/Windows updater artifacts + `latest.json` using repository secrets; real installed-app update verification deferred to release/manual QA.
