# T-101 — Repository Restructure & Stack Setup

| Field | Value |
|---|---|
| Phase | 1 — Foundation & Architecture |
| Status | ⬜ Not started |
| Estimate | 3–4 hours |
| Dependencies | T-004 + G0 |
| Priority | Critical |
| Owner | — |

## Goal
Reorganize the repository into a clear workspace (Leptos UI, shared types crate, Tauri core), clean up the starter template, and add only the baseline dependencies and lint configuration needed by later phases.

## Scope
- **In scope:**
  - Set up a Cargo workspace containing the root `fetchly-ui` package, `crates/shared` (`fetchly-shared`), and `src-tauri` (`fetchly`).
  - Create the initial module skeleton in `src/` and `src-tauri/src/` following the plan structure.
  - Add baseline dependencies only: `tokio`, `thiserror`, `tracing`, `url`, `uuid`, `sqlx` (SQLite), and `leptos_router` in the UI.
  - Configure `cargo fmt` and `clippy` lints in Cargo.toml and remove unused starter code.
  - Update `README.md` with development, build, and test commands.
- **Out of scope:**
  - Domain types (T-102) or the database schema (T-103).
  - Adding Tauri permissions or plugins before a task needs them.
  - CI setup (T-701).

## Implementation Steps
1. Create `crates/shared`, add it to the workspace, and update the root `Cargo.toml` and `src-tauri/Cargo.toml`.
2. Create initial module folders: `src-tauri/src/{app,domain,services,adapters,repositories,database,errors}` and `src/{app,features,components,state,ipc,i18n}`.
3. Add only justified baseline dependencies and enable sensible workspace lints.
4. Remove unused Leptos starter code and leave a minimal placeholder screen.
5. Update `.gitignore` and `README.md` with `cargo tauri dev`, `trunk build`, `cargo test`, and `cargo clippy` commands.
6. Run the checks and builds, fix issues, and record the result in `docs/PROGRESS.md`.

## Deliverables
- Root `Cargo.toml` configured as a workspace with `crates/shared/Cargo.toml`.
- Clean module skeleton in `src/` and `src-tauri/src/`.
- Updated `README.md` with verified commands.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] `cargo check -p fetchly -p fetchly-shared` succeeds.
- [ ] `cargo check -p fetchly-ui --target wasm32-unknown-unknown` and `trunk build` succeed.
- [ ] `cargo fmt --check` and `cargo clippy` report no errors.
- [ ] No unjustified dependencies or permissions exist.

## Testing & Verification
- Run the build commands: `cargo check` and `trunk build`.
- Run `cargo clippy --workspace --all-targets -- -D warnings` per applicable target.

## Expected Files
- `Cargo.toml`
- `crates/shared/Cargo.toml`
- `crates/shared/src/lib.rs`
- `src-tauri/Cargo.toml`
- `src-tauri/src/lib.rs`
- `src/main.rs`, `src/app.rs`
- `README.md`, `.gitignore`

## Notes & Risks
- The stack is fixed by D-001: Tauri 2 + Leptos 0.8 (CSR) + Trunk + Rust + SQLite (sqlx).
- Do not add Node.js, Vite, or Tailwind; styling uses organized CSS with variables.
- The root UI package is checked for the WASM target while the core is checked natively; document the exact commands.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
