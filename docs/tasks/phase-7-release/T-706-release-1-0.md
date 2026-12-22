# T-706 — 1.0 Release & Final Verification

| Field | Value |
|---|---|
| Phase | 7 — Testing, Packaging & 1.0 Release |
| Status | ⛔ Blocked |
| Estimate | 4–6 hours |
| Dependencies | T-703, T-704, T-705, T-702 |
| Priority | Critical |
| Owner | release subagent (orchestrated by main agent) |

## Goal
Prepare the 1.0 release: freeze versions, write release notes, perform final verification of gates/tests/packages, and publish the release on GitHub with its artifacts.

## Scope
- **In scope:**
  - Set version `1.0.0` in packages/config and tag Git (`v1.0.0`).
  - Write `docs/release-notes-1.0.md` and a concise `CHANGELOG.md` including what is out of scope/known limitations.
  - Run final CI and confirm `qa-matrix` is complete with no blocking defects.
  - Build final Windows/Linux packages, compute checksums, and upload them to GitHub Release.
  - Final smoke test of published packages, update the `docs/PROGRESS.md` dashboard, and close G7.
- **Out of scope:**
  - In-app auto-update (Backlog T-801).
  - macOS release (Backlog T-802).
  - Post-1.0 features.

## Implementation Steps
1. [x] Bump the version and update changelog/release docs. — Done (version `1.0.0` in all four workspace crates, `Cargo.lock`, and `src-tauri/tauri.conf.json`; new `CHANGELOG.md` + `docs/release-notes-1.0.md`; version-dependent tests/docs updated).
2. [x] Run CI and verify all gates G0–G6 are documented as complete. — Local equivalents passed offline, G0–G6 are documented closed in `docs/PROGRESS.md`, and GitHub-hosted CI is green on pushed `main`: runs `50950108391` (`ebc5f2f`), `50956926159` (`d17f6fe`), and `50962428971` (`7a119fe`) all completed **success**.
3. [x] Build final packages, verify checksums, and publish the release. — **Done 2026-12-22** via `.github/workflows/release.yml` run `50962508337` (**success**): signed `Fetchly_1.0.0_amd64.deb` + `.AppImage` built on `ubuntu-22.04` (glibc 2.35 baseline) and `Fetchly_1.0.0_x64-setup.exe` + `Fetchly_1.0.0_x64_en-US.msi` built on `windows-latest` (unsigned Authenticode), all `.sig` files, and live `latest.json` published at https://github.com/samirammar/Fetchly/releases/tag/v1.0.0 (annotated tag `v1.0.0` → `d17f6fe`; published `2026-12-22T03:38:13Z`). Exact sizes/SHA-256 are in the Execution Log. First attempt run `50958117223` failed on a trailing newline in the password secret; workflow commit `7a119fe` normalizes CR/LF before build and the rerun succeeded.
4. [ ] Run a smoke test from published packages and close G7 in PROGRESS. — **Blocked only on** clean-machine manual QA of the published packages (Windows 10/11 + Ubuntu 22.04), real installed-app updater e2e from an older signed release, Windows Authenticode signing decision/SmartScreen (packages are unsigned), and Open Decision #6 (Linux production embed origin error 153). Gate G7 remains open; `docs/PROGRESS.md` is orchestrator-owned.

## Deliverables
- Git tag and GitHub release `v1.0.0` with packages and checksums. — **Published 2026-12-22** at https://github.com/samirammar/Fetchly/releases/tag/v1.0.0 (annotated tag `v1.0.0` → `d17f6fe`, not draft/prerelease); 9 assets: signed `.deb`, `.AppImage`, `x64-setup.exe`, `x64_en-US.msi`, their four `.sig` files, and `latest.json` (exact sizes/SHA-256 in Execution Log).
- `CHANGELOG.md` and `docs/release-notes-1.0.md`. — **Created, linked from README, and updated for published v1.0.0 status, artifact sizes/checksums, live manifest evidence, and remaining manual-QA limitations.**
- Updated `docs/PROGRESS.md` with G7 closed. — **Not done (strict ownership: `docs/PROGRESS.md` is orchestrator-owned); orchestrator updated tracking/dashboard/§8 and D-059/D-061, and G7 stays open until manual QA/decision blockers clear.**

## Definition of Done
- [ ] All implementation steps are completed within the defined scope. — Steps 1–3 complete (including CI, tag, and release publication); step 4 blocked on clean-machine/manual QA, older-version installed updater e2e, Windows signing decision, and Open Decision #6 (see Blockers).
- [ ] Deliverables exist and are wired together. — `CHANGELOG.md` and `docs/release-notes-1.0.md` exist and are linked from README; `v1.0.0` tag and GitHub Release with signed Linux/Windows artifacts + `latest.json` are published; the G7-closed PROGRESS update remains pending manual QA.
- [x] Required tests are written and passing. — No new release-only tests required; version-dependent app-info/diagnostics expectations updated; all existing shared/core/UI/fake-engine suites pass offline (see Execution Log).
- [x] No new fmt/clippy/typecheck/build errors. — `cargo fmt --check`, native/WASM clippy, WASM check, `trunk build --offline`, and `csp_config` all pass.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`. — Both this file and the `docs/PROGRESS.md` tracking table remain `⛔ Blocked`; remaining blockers are recorded in `docs/PROGRESS.md` §8.
- [x] Any decision or deviation is recorded in the execution log and decision log. — Decision summary is recorded in this Execution Log; orchestrator recorded D-059 (release prep) and D-061 (release publication evidence) in `docs/PROGRESS.md`.
- [ ] All gates G0–G7 are documented as complete. — G0–G6 are documented closed in `docs/PROGRESS.md`; **G7 remains open** pending clean-machine manual QA and Open Decision #6 (packaging/CI/tag/release are now complete).
- [ ] Published packages pass a clean smoke test. — **NOT RUN:** published `1.0.0` packages now exist, but clean-machine Windows/Ubuntu 22.04 install/launch/playback/download/uninstall smoke tests have not been executed; stale ignored `0.1.0` Fedora bundles remain non-release artifacts.
- [x] No known blocking defects remain and known limitations are documented in release notes. — `docs/qa-matrix.md` records no unresolved automated blocking defects; known limitations and environment/manual-QA items are documented in `CHANGELOG.md` and `docs/release-notes-1.0.md` (manual QA/Open Decision #6 remain explicit, not claimed passed).

## Testing & Verification
- Smoke test final packages on Windows and Linux. — **NOT RUN:** published `1.0.0` packages exist (see Blockers), but no clean-machine Windows or Ubuntu 22.04 installed-package smoke test has been executed in this headless environment.
- Verify checksums, tag, and version. — **PASS:** version `1.0.0` verified across four crates, `Cargo.lock`, `tauri.conf.json`, and `cargo metadata`; annotated tag `v1.0.0` (→ `d17f6fe`) and GitHub Release published `2026-12-22T03:38:13Z`; all 9 asset sizes/SHA-256 verified and the live manifest fetched (3,898 B, SHA-256 `ce2ae746…200c`, 6 platform entries).

## Expected Files
- `Cargo.toml`, `src-tauri/Cargo.toml`, `crates/shared/Cargo.toml`, `test-support/fake-engine/Cargo.toml`, `Cargo.lock`, `src-tauri/tauri.conf.json`
- `CHANGELOG.md`
- `docs/release-notes-1.0.md`
- `docs/PROGRESS.md` (orchestrator-owned, not edited by T-706 subagent)

## Notes & Risks
- Never publish packages that were not tested on their platform.
- Be explicit in release notes about the yt-dlp/FFmpeg requirement and legal constraints.
- Never fabricate packages, checksums, tags, GitHub releases, or test results; existing ignored `0.1.0` Fedora bundles are stale and not release artifacts.

## Blockers
**Resolved 2026-12-22 (no longer blockers):** Windows NSIS/MSI build (`windows-latest`), Ubuntu 22.04 glibc 2.35 baseline Linux build, and GitHub remote/CI/tag/Release publication all completed via release workflow run `50962508337` — see the release-publication update in the Execution Log.

1. **Clean-machine manual QA of published packages NOT RUN (release blocker):** Windows 10/11 and Ubuntu 22.04/24.04 clean install/launch/embedded playback/local `<video>` playback/short real download/missing-engine behavior/OS notifications/clipboard/opener/pickers/reveal/delete/uninstall are **NOT RUN** on real desktops (`WIN NOT RUN`, `GUI NOT RUN` in `docs/qa-matrix.md`). Run the published signed artifacts on clean Windows 10/11 and Ubuntu 22.04 machines and update `docs/qa-matrix.md` only with actual evidence.
2. **Real installed-app updater e2e from an older signed release NOT RUN (release blocker):** only `v1.0.0` exists, so no update from an older signed installed version `/` newer signed release has been exercised on Windows or Ubuntu 22.04. The live manifest is verified and approval/invalid-signature gating is covered offline, but clean-machine updater e2e remains manual QA.
3. **Windows Authenticode signing decision pending (release blocker/risk):** published `Fetchly_1.0.0_x64-setup.exe` and `Fetchly_1.0.0_x64_en-US.msi` were built on `windows-latest` and are **unsigned Authenticode** (no certificate configured); expect a SmartScreen "Unknown publisher" warning. Decide/apply a real certificate signing path (`docs/windows-packaging.md` §6) or explicitly accept and document unsigned SmartScreen behavior. Updater minisign `.sig` files are independent and present.
4. **Real Tauri/WebView/OS manual QA + Open Decision #6 (release blocker/risk):** headless environment cannot run real Tauri/WebView windows or OS integrations. All automated verification is offline fixtures/fake-engine/unit/integration/headless Chrome CDP mocks. Manual real YouTube embedded playback (Linux packaged `tauri://localhost` returns YouTube error 153 — Open Decision #6 unresolved; Windows WebView2 `http://tauri.localhost` expected but unverified), Open on YouTube, embed-disabled fallback, native pickers, clipboard, OS notifications, reveal/delete, local codecs/seeking/fullscreen, RTL/themes/accessibility remain NOT RUN; `docs/qa-matrix.md` §7 must be executed on real Windows and Ubuntu 22.04/24.04 desktops. After all above pass/accept, mark T-706 complete, update `docs/PROGRESS.md`, and close G7.

## Execution Log
- **Started:** 2026-12-22 (release subagent; wave 7.4; orchestrated by main agent)
- **Completed:** — (blocked 2026-12-22; release preparation, verification, CI, tag, and GitHub Release publication complete within environment limits; manual QA/Open Decision #6/signing decision remain)
- **Implementation:**
  - **Version bump to `1.0.0`:** updated `Cargo.toml` (`fetchly-ui`), `src-tauri/Cargo.toml` (`fetchly`), `crates/shared/Cargo.toml` (`fetchly-shared`), `test-support/fake-engine/Cargo.toml` (`fetchly-fake-engine`), and the top-level `version` field in `src-tauri/tauri.conf.json` to `1.0.0`. Preserved `productName`, `identifier`, CSP/devCsp, capabilities, icons, product/bundle metadata, `bundle.resources`, Linux deb settings, Windows WebView2/NSIS/WiX settings, and `bundle.targets: "all"`. Updated `Cargo.lock` via `cargo check -p fetchly -p fetchly-shared --offline`: only the four workspace package entries changed to `1.0.0`; `cargo metadata --offline --no-deps` confirmed `fetchly`, `fetchly-ui`, `fetchly-shared`, and `fetchly-fake-engine` are `1.0.0`; unrelated lock entries with `0.1.0` versions untouched. No new crates/dependencies.
  - **Version-dependent tests/fixtures updated:** `src-tauri/src/app/commands/diagnostics.rs` `sample_app()` and report assertions now use `env!("CARGO_PKG_VERSION")` (no stale hardcoded app version; sanitizer fixture updated to `1.0.0`); test `AppInfo` fixtures in `src-tauri/src/app/state.rs` and integration tests (`e2e_flows.rs`, `library_files.rs`, `library_service.rs`, `resume_reconciliation.rs`, `playlist_download.rs`, `playlist_planner.rs`, `single_download_flow.rs`, `download_ipc.rs`, `download_manager.rs`) now use `env!("CARGO_PKG_VERSION")`; shared `app.rs`/`diagnostics.rs` serde fixtures and About page sample fixture updated to `1.0.0`. Production logic unchanged (no behavior changes outside version metadata/tests).
  - **Release documentation created:** new **`CHANGELOG.md`** with a 1.0.0 section (marked unreleased/publishing blocked, no fabricated release URL/checksum) summarizing all delivered phases/features (Tauri/Leptos/Trunk/SQLite YouTube-only app; shell/routing/themes/RTL; official postMessage embed player; URL parsing/search/metadata/playlist adapters; single + playlist downloads with quality presets/audio M4A; queue/resume/`--continue`/startup reconciliation/artifact cleanup/safe naming; library/`fetchly-media` local playback/reveal/delete; Settings; notifications/aggregation; About/diagnostics; unified safe error taxonomy; rolling sanitized logs; performance polish; offline test infrastructure/CI; packaging/docs/licenses) plus known limitations and out-of-scope backlog (T-801..T-805, live downloads/no bypass/no telemetry, etc.). New **`docs/release-notes-1.0.md`** with highlights, system requirements, unbundled external engine requirement + setup docs link, Linux (`Fetchly_1.0.0_amd64.deb`/`.AppImage`) and Windows (`Fetchly_1.0.0_x64-setup.exe`/`_x64_en-US.msi`) install notes explicitly marked not yet built/published, usage-policy/legal/license links, known limitations/release blockers, exact T-706 verification summary, and the 6-step remaining release checklist before publishing. Verified 89 local markdown links across CHANGELOG/release notes/README/packaging docs/qa-matrix: 0 broken; release-notes anchors resolve.
  - **Version/artifact references updated in docs (minimal targeted edits; NOT RUN statuses/claims preserved):** `README.md` status blockquote notes `1.0.0` bump and that ignored `0.1.0` T-704 verification bundles are stale/not release artifacts; Linux/Windows expected artifact names and install commands updated `0.1.0` → `1.0.0`; Linux baseline limitation clarified; added CHANGELOG/release-notes links to Documentation list. `docs/windows-packaging.md` config version row, NSIS/MSI headings, expected artifact names/paths, install and signature-verification commands updated to `1.0.0` (Windows NOT RUN/validation sections unchanged). `docs/linux-packaging.md` config version row, expected artifacts/install commands/manual checklist updated to `1.0.0`; historical T-704 `0.1.0` build results/checksums/control-field evidence retained accurately with an explicit stale/not-release/rebuild note. `docs/qa-matrix.md` current version noted `1.0.0` (T-703/T-704 validated at `0.1.0`), T-704 build table marked stale `0.1.0` verification artifacts not to be published, Linux manual install command and expected Windows artifact names updated to `1.0.0`; all `WIN NOT RUN`/`GUI NOT RUN`/NOT RUN statuses and claims preserved. `docs/PROGRESS.md`, other task files, source logic, capabilities/CSP, `.github/**` untouched; no git commit.
  - **Environment evidence for blockers (no installs/host changes):** host `Linux 7.3.6-200.fc44.x86_64` / Fedora Linux 44 Workstation x86_64, glibc 2.43; `rustc`/`cargo` 1.98.1; Trunk 0.22.2; `cargo tauri --version` `tauri-cli 2.13.1`; `rustup target list --installed` = `wasm32-unknown-unknown`, `x86_64-unknown-linux-gnu` only (no `x86_64-pc-windows-msvc`); `makensis`/`candle`/`light`/`wine` absent; no Windows host/VM/NSIS/WiX/signing cert; `git remote -v` empty; `gh` not found; token env check found no GitHub token (pattern inspected, no secrets printed); docker daemon unavailable, podman images only `docker.io/library/postgres:16-alpine` (no Ubuntu 22.04 glibc 2.35 baseline image/VM); no git tags (`git tag --list` empty). Existing ignored `target/release/bundle/{deb/Fetchly_0.1.0_amd64.deb (7,872,572 B), appimage/Fetchly_0.1.0_amd64.AppImage (109,660,664 B)}` left untouched (stale T-704 Fedora packages); existing `target/release/fetchly` requires `GLIBC_2.39`. Did not run `cargo tauri build` (Fedora packages explicitly invalid for Ubuntu 22.04 baseline); no tag/release/push; no system modifications or toolchain installs.
- **Files changed/created:**
  - Modified: `Cargo.toml`, `Cargo.lock`, `src-tauri/Cargo.toml`, `crates/shared/Cargo.toml`, `test-support/fake-engine/Cargo.toml`, `src-tauri/tauri.conf.json`, `src-tauri/src/app/state.rs`, `src-tauri/src/app/commands/diagnostics.rs`, `src-tauri/tests/{e2e_flows,library_files,library_service,resume_reconciliation,playlist_download,playlist_planner,single_download_flow,download_ipc,download_manager}.rs`, `crates/shared/src/{app,diagnostics}.rs`, `src/features/about/page.rs`, `README.md`, `docs/windows-packaging.md`, `docs/linux-packaging.md`, `docs/qa-matrix.md`, `docs/tasks/phase-7-release/T-706-release-1-0.md`.
  - New: `CHANGELOG.md`, `docs/release-notes-1.0.md`.
  - Not touched: `docs/PROGRESS.md` (pre-existing orchestrator edit remains; T-706 did not modify it), other task files, `.github/**`, capabilities/CSP, `LICENSE`/`THIRD_PARTY_LICENSES.md`/user-guide/engine-setup/usage-policy, icons. Pre-existing orchestrator edits (`docs/PROGRESS.md`, task-file start header) remain. No git commit.
- **Validation commands/results (exact, all run sequentially on Fedora 44 host, offline flags):**
  - `cargo fmt --check` → **PASS** (exit 0).
  - `cargo test -p fetchly-shared --offline` → **PASS** — 37 passed, 0 failed.
  - `cargo test -p fetchly-fake-engine --offline` → **PASS** — 38 passed (19 unit + 4 fixtures + 15 scenarios), 0 failed.
  - `cargo test -p fetchly --offline` → **PASS** — 445 passed = 299 lib/unit + 146 integration, 0 failed (clean standalone run; log `/tmp/opencode/t706-core-tests.log`).
  - `cargo test -p fetchly-ui --offline` → **PASS** — 258 passed, 0 failed.
  - `cargo clippy -p fetchly-shared -p fetchly -p fetchly-fake-engine --all-targets --offline -- -D warnings` → **PASS** (exit 0).
  - `cargo clippy -p fetchly-ui --all-targets --offline -- -D warnings` → **PASS** (exit 0).
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown --offline` → **PASS** (exit 0).
  - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown --offline -- -D warnings` → **PASS** (exit 0).
  - `PATH="$HOME/.cache/trunk/wasm-bindgen-0.2.130:$PATH" trunk build --offline` → **PASS** (Trunk 0.22.2, `✅ success`, `dist/` rebuilt).
  - `cargo test -p fetchly --test csp_config --offline` → **PASS** — 4/4 (production CSP, dev CSP, least-privilege capabilities, opener scope).
  - JSON parse + Python `jsonschema` 4.26.0 Draft 7 against Tauri CLI 2.13.1 `config.schema.json` → **PASS** — 0 errors; parsed `version=1.0.0`, `identifier=com.samirammar.fetchly`, `productName=Fetchly`.
  - `cargo tauri info` → **PASS** (exit 0; CLI 2.13.1 loaded/validated config; reports Fedora 44, WebKitGTK 4.1 2.54.3, rsvg2 not installed as pre-existing host state, tauri 2.13.1/tauri-build 2.8.1, CSP/frontendDist/devUrl).
  - `cargo check -p fetchly -p fetchly-shared --offline` → **PASS** (updated `Cargo.lock`; four workspace packages `1.0.0`).
  - `cargo metadata --offline --no-deps` → **PASS** — `fetchly-shared 1.0.0`, `fetchly 1.0.0`, `fetchly-fake-engine 1.0.0`, `fetchly-ui 1.0.0`.
  - `docs/qa-matrix.md` review → no unresolved automated blocking defects documented; manual `WIN NOT RUN`/`GUI NOT RUN`/clean-install items remain explicit release blockers; `docs/PROGRESS.md` read-only check → G0–G6 documented closed, G7 open.
  - `git status --short`/`git diff --stat` → only intended files modified/created (above) plus pre-existing orchestrator edits (`docs/PROGRESS.md`, task file start header); `git diff -- Cargo.lock` shows only the four workspace package version lines changed.
- **Deviations / limitations:**
  - **Task blocked (not completed) — updated after release publication:** originally final `1.0.0` package builds/checksums, `v1.0.0` tag/GitHub Release, and pushed-commit CI could not be done in the headless environment (no Windows host/MSVC/NSIS/WiX/signing cert; no Ubuntu 22.04 baseline host; no git remote/token; no real Tauri/WebView GUI). Those packaging/CI/tag/release blockers are now **resolved** by `.github/workflows/release.yml` run `50962508337` and GitHub Release https://github.com/samirammar/Fetchly/releases/tag/v1.0.0 (see release-publication update above); stale ignored `0.1.0` Fedora bundles remain historical/unusable for release. T-706 remains `⛔ Blocked` only on clean-machine Windows/Ubuntu QA of published packages, real installed-app update e2e from an older signed release, Windows Authenticode signing decision/SmartScreen, and Open Decision #6/real Tauri/WebView/OS manual QA; `docs/PROGRESS.md` is orchestrator-owned and Gate G7 remains open.
  - `docs/PROGRESS.md` not edited per strict ownership; other task files/T-703/T-704 NOT RUN statuses and `docs/qa-matrix.md` manual NOT RUN claims preserved (only version numbers/artifact names/stale-bundle annotations updated accurately).
  - `cargo tauri build` deliberately not run for Fedora packages (would take ~10+ min and produce Ubuntu-22.04-incompatible artifacts).
  - No new crates/dependencies, no source-logic/capabilities/CSP/`.github/**` changes, no system modifications/toolchain installs, no git commit.
- **Decision summary (orchestrator assigns D-number; no D-number assigned here):** [prep decision kept as recorded originally; see release-publication update below for resolution of packaging/CI/tag/release blockers]
  - **Release publication update (2026-12-22; recorded during docs sync, D-061 in `docs/PROGRESS.md`; resolves the earlier Windows-build, Ubuntu-22.04-baseline, and GitHub remote/CI/tag/release blockers):**
    - **GitHub repository & CI:** public repo https://github.com/samirammar/Fetchly; `main` HEAD `7a119fe`. CI runs completed **success**: `50950108391` (`ebc5f2f`), `50956926159` (`d17f6fe`), `50962428971` (`7a119fe`).
    - **Release workflow run:** `.github/workflows/release.yml` run `50962508337` (manual `workflow_dispatch` on `main` `7a119fe`, tag input `v1.0.0`) completed **success**: Linux job `Signed Linux packages (Ubuntu 22.04)` success 03:22:46→03:38:42 UTC; Windows job `Signed Windows packages (NSIS/MSI)` success 03:38:45→04:04:09 UTC (2026-12-22). Linux packages were built on GitHub Actions `ubuntu-22.04` (glibc 2.35 baseline), resolving the earlier T-704 Fedora 44 GLIBC_2.39 limitation; Windows packages were built on `windows-latest` but remain **unsigned Authenticode** (no code-signing certificate; SmartScreen warning still applies).
    - **First attempt failure & fix:** run `50958117223` failed after Linux bundles were built with `failed to decode secret key: incorrect updater private key password: Wrong password for that key` because the GitHub secret `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` had a trailing newline from its file. Commit `7a119fe` added a "Normalize updater signing password" step trimming CR/LF before build (secret value/password not printed or changed); rerun dispatch succeeded.
    - **Published release:** https://github.com/samirammar/Fetchly/releases/tag/v1.0.0 published `2026-12-22T03:38:13Z` (not draft, not prerelease); annotated tag `v1.0.0` (tag object `a9b822e8…`) points to commit `d17f6fe`; `main` later has workflow-normalization commit `7a119fe`.
    - **Live updater manifest:** https://github.com/samirammar/Fetchly/releases/latest/download/latest.json fetched live: `version: "1.0.0"`, 3,898 B, SHA-256 `ce2ae746a48f39017d0185fc5feb379d8fc7d44c089ceeab330560d59172200c`, `pub_date` `2026-12-22T04:03:34.528Z`; platform entries `linux-x86_64`, `linux-x86_64-appimage`, `linux-x86_64-deb`, `windows-x86_64`, `windows-x86_64-nsis`, `windows-x86_64-msi` (each with signature + GitHub asset URL).
    - **Published assets** (download prefix `https://github.com/samirammar/Fetchly/releases/download/v1.0.0/`):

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

    - **Remaining blockers after publication (task stays ⛔ Blocked; Gate G7 open):** clean-machine manual QA of published packages on Windows 10/11 and Ubuntu 22.04 (install/launch/playback/download/uninstall/OS integrations) **NOT RUN**; real installed-app update from an older signed release **NOT RUN** (only `v1.0.0` exists); Windows Authenticode signing decision/SmartScreen (installers unsigned); Open Decision #6 Linux production embedded-player origin error 153 unresolved/open + real Tauri/WebView/OS manual QA. No clean-machine/QA/installed-update pass is claimed.
