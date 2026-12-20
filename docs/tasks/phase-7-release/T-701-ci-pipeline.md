# T-701 — Baseline CI Pipeline

| Field | Value |
|---|---|
| Phase | 7 — Testing, Packaging & 1.0 Release |
| Status | ⬜ Not started |
| Estimate | 3–5 hours |
| Dependencies | T-101, T-107 |
| Priority | Important |
| Owner | — |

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
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] The workflow passes on a clean commit with offline tests.
- [ ] Checks cover fmt, clippy, tests, and WASM/Trunk build.
- [ ] No secrets or keys are required for the baseline pipeline.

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
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
