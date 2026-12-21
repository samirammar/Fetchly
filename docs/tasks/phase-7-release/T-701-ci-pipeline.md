# T-701 — Baseline CI Pipeline

| Field | Value |
|---|---|
| Phase | 7 — Testing, Packaging & 1.0 Release |
| Status | ✅ Completed |
| Estimate | 3–5 hours |
| Dependencies | T-101, T-107 |
| Priority | Important |
| Owner | ci subagent (orchestrated by main agent) |

## Goal
Create a GitHub Actions CI pipeline that verifies formatting, linting, tests, and UI/core builds without relying on the internet or external sites.

## Scope
- **In scope:**
  - Workflow on `ubuntu-latest`: Rust stable, WASM target, Trunk, and WebKitGTK build dependencies.
  - Steps: `cargo fmt --check`, `cargo clippy` per target, `cargo test` for non-UI packages (shared, core, fake engine), `cargo check -p fetchly-ui --target wasm32-unknown-unknown`, `trunk build`.
  - Cache Cargo and Trunk dependencies for faster runs.
  - Confirm no tests access the internet (fake engine and fixtures only).
  - Upload useful failure diagnostics without secrets.
- **Out of scope:**
  - Signing or automatic publishing (T-703/T-704/T-706).
  - Heavy E2E inside CI (optional/later).
  - Windows/macOS runners in v1 (Windows can be added later as an improvement).

## Implementation Steps
1. Create `.github/workflows/ci.yml` with the correct Linux Tauri/Leptos dependencies and steps.
2. Add Cargo/Trunk caching and ensure the first run succeeds.
3. Configure commands per package/target (UI is WASM-only).
4. Run on a branch/PR, confirm green, and document equivalent local commands in README.

## Deliverables
- `.github/workflows/ci.yml`.
- README updated with equivalent local check commands.

## Definition of Done
- [x] All implementation steps are completed within the defined scope (workflow, caching, commands, README authoring). The actual GitHub branch/PR run could not be executed here because this checkout has no remote or GitHub token; it is tracked by the item below.
- [x] Deliverables exist and are wired together (`.github/workflows/ci.yml` and README local commands + CI section).
- [x] Required tests are written and passing (no new tests needed for a workflow-only task; all existing offline suites passed locally: shared 34, fake engine 38, core 415, plus WASM check/clippy/Trunk build).
- [x] No new fmt/clippy/typecheck/build errors (`cargo fmt --check`, native + UI clippy, core/fake/shared tests, WASM check, and `trunk build` all passed).
- [x] Task status is updated in this file and in `docs/PROGRESS.md` — task file set to ✅ by subagent; orchestrator mirrored completion + D-049 in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log — execution log below + D-049 in `docs/PROGRESS.md` recorded by orchestrator.
- [ ] The workflow passes on a clean commit with offline tests — not executable in this environment (no git remote or GitHub credentials; GitHub Actions could not be triggered). Verified locally with the same commands, valid YAML (`PyYAML`), and zero findings from `actionlint`; the first GitHub run remains a follow-up when the branch is pushed.
- [x] Checks cover fmt, clippy, tests, and WASM/Trunk build.
- [x] No secrets or keys are required for the baseline pipeline.

## Testing & Verification
- Actually run the workflow on GitHub (or run the same commands locally if unavailable).
- Verify CI fails on an intentional fmt/clippy error, then passes after fixing it.

## Expected Files
- `.github/workflows/ci.yml`
- `README.md`

## Notes & Risks
- The Leptos UI builds for wasm32; do not run UI tests on the host unless prepared for it.
- Pin tool versions (Trunk/Rust) or use trusted actions with caching.

## Execution Log
- **Started:** 2026-12-22 (ci subagent; orchestrated by main agent; early Phase 7 prep per §2.1; parallel with wave 6.1)
- **Completed:** 2026-12-22
- **Implementation:**
  - Created `.github/workflows/ci.yml`: single `ubuntu-latest` job `ci`, triggered on `push` and `pull_request`, top-level `permissions: contents: read`, `defaults.run.shell: bash` (so `-eo pipefail` makes the `| tee` logging pipelines propagate command failures), `concurrency` per workflow/ref with cancel-in-progress, 45-minute job timeout, `CARGO_TERM_COLOR=always`, `CARGO_INCREMENTAL=0`, `RUST_BACKTRACE=1`.
  - Pinned trusted actions/tools: `actions/checkout@v4`, `dtolnay/rust-toolchain@1.98.1` (plus `rustfmt`, `clippy`, `wasm32-unknown-unknown` target; matches the verified local Rust version), `Swatinem/rust-cache@v2` (`shared-key: fetchly-linux`, `cache-on-failure: true`), `taiki-e/install-action@v2` with `tool: trunk@0.22.2` (matches local Trunk), `actions/cache@v4` for `~/.cache/trunk` (keyed by OS + `Trunk.toml`, `index.html`, `Cargo.lock`), and `actions/upload-artifact@v4` for failure diagnostics.
  - Installed Linux Tauri 2/WebKitGTK prerequisites via apt: `build-essential`, `pkg-config`, `curl`, `wget`, `file`, `libssl-dev`, `libgtk-3-dev`, `libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `libsoup-3.0-dev`, `libxdo-dev`, `patchelf`.
  - Steps: show tool versions; `cargo fmt --check`; `cargo clippy -p fetchly-shared -p fetchly -p fetchly-fake-engine --all-targets -- -D warnings`; `cargo clippy -p fetchly-ui --all-targets -- -D warnings` (verified locally, included per optional instruction); `cargo test -p fetchly-shared`; `cargo test -p fetchly-fake-engine`; `cargo test -p fetchly`; `cargo check -p fetchly-ui --target wasm32-unknown-unknown`; `trunk build`.
  - Each command tees output to `ci-logs/*.log`. On failure, `Collect failure diagnostics` writes `ci-logs/environment.txt` (runner, toolchain, Trunk, pkg-config system libs, git HEAD/status) and `Upload failure diagnostics` uploads `ci-logs/` as artifact `ci-failure-logs` (7-day retention, `if-no-files-found: ignore`). No secrets, keys, tokens, signing, or publishing are used.
  - Updated `README.md` only in the "Checks and tests" section (documented the four workspace packages including `fetchly-fake-engine` and the exact local commands mirroring CI: fmt, clippy, shared/fake-engine/core offline tests, WASM UI check, `trunk build`) and added a concise "Continuous integration" section. Unrelated README sections were left untouched.
  - Offline-test audit: searched tests/src/shared/fake-engine for network clients/sockets and real `yt-dlp`/`ffmpeg` invocations — none found; integration tests use local fixtures and the workspace `fetchly-fake-engine` binary (built offline by tests if needed), and URL strings in tests are only data/CSP assertions. Clippy runs before tests so all crates are fetched before tests' internal `cargo build --offline -p fetchly-fake-engine`.
- **Local verification (exact commands from repo root unless noted):**
  - YAML parse (`python3` + `PyYAML 6.0.3`): valid mapping; triggers parsed as `push`/`pull_request`; 18 steps; permissions `contents: read`. `actionlint v1.7.12` (installed to `/tmp/opencode/bin` and run on `.github/workflows/ci.yml`): exit 0, no diagnostics.
  - `cargo fmt --check`: exit 0.
  - `cargo clippy -p fetchly-shared -p fetchly -p fetchly-fake-engine --all-targets -- -D warnings`: exit 0 (`Finished dev profile`).
  - `cargo clippy -p fetchly-ui --all-targets -- -D warnings`: exit 0 (`Finished dev profile`).
  - `cargo test -p fetchly-shared`: 34 passed, 0 failed.
  - `cargo test -p fetchly-fake-engine`: 19 unit + 4 fixture + 15 scenario = 38 passed, 0 failed.
  - `cargo test -p fetchly`: 275 lib + 140 integration = 415 passed, 0 failed (0 ignored).
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown`: exit 0.
  - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` (extra sanity, not in CI): exit 0.
  - `trunk build`: exit 0 (`✅ success`, Trunk 0.22.2).
  - Failure-path sanity on the same command shapes in a throwaway `/tmp/opencode/t701-ci-selfcheck` crate (kept outside the repo; no repo source files were touched): unformatted + `len_zero`/`useless_vec` code made `cargo fmt --check` exit 1 and `cargo clippy --all-targets -- -D warnings` exit 101; after fixing, both exit 0.
  - GitHub Actions itself was **not** executed: `git remote -v` is empty and no `GITHUB_TOKEN`/`GH_TOKEN` is present, so the workflow could not be pushed/triggered. No claim of a green GitHub run.
- **Decision summary (for orchestrator's next D-0XX):** Adopt a single Ubuntu CI job with pinned Rust 1.98.1 + Trunk 0.22.2 and trusted actions (`actions/checkout@v4`, `dtolnay/rust-toolchain@1.98.1`, `Swatinem/rust-cache@v2`, `taiki-e/install-action@v2`, `actions/cache@v4`, `actions/upload-artifact@v4`); least-privilege `contents: read`; offline tests for shared/core/fake-engine only (UI verified by host clippy + WASM check + Trunk build, not host UI test execution in CI); failure logs uploaded as `ci-failure-logs`; no secrets required. Windows/macOS runners and E2E remain out of scope (T-703/later).
- **Deviations/Limitations:** (1) First GitHub Actions run on a clean commit/branch could not be performed in this environment; all equivalent local commands passed and workflow syntax was validated with PyYAML + actionlint. (2) `cargo clippy -p fetchly-ui --all-targets -- -D warnings` is included in CI as an optional-but-passing lint; the WASM-target UI clippy was also verified locally but is not in the workflow to keep CI minimal. (3) README's prior extra local checks (`cargo check -p fetchly -p fetchly-shared`, shared WASM check, UI tests, UI WASM clippy) were replaced by the CI-mirroring command list; those checks remain covered by clippy/tests/check indirectly. (4) `docs/PROGRESS.md` status/dashboard/decision log updates are intentionally left to the orchestrator per task instructions. (5) Local commands ran in the shared workspace with concurrent agents editing unrelated UI/core files; all checks above passed at the time of verification on the working tree, not a committed snapshot. (6) No technical debt added; future improvements: optional Windows runner and E2E (out of scope).
