# T-101 — Repository Restructure & Stack Setup

| Field | Value |
|---|---|
| Phase | 1 — Foundation & Architecture |
| Status | ✅ Completed |
| Estimate | 3–4 hours |
| Dependencies | T-004 + G0 |
| Priority | Critical |
| Owner | OpenCode agent |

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
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] `cargo check -p fetchly -p fetchly-shared` succeeds.
- [x] `cargo check -p fetchly-ui --target wasm32-unknown-unknown` and `trunk build` succeed.
- [x] `cargo fmt --check` and `cargo clippy` report no errors.
- [x] No unjustified dependencies or permissions exist.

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
- **Started:** 2026-12-21 (owner: OpenCode agent)
- **Completed:** 2026-12-21 (owner: OpenCode agent)
- **What changed:**
  - Converted the root `Cargo.toml` into a three-package workspace: root `fetchly-ui` (Leptos CSR UI), `crates/shared` (`fetchly-shared`, serde-only), and `src-tauri` (`fetchly`, Tauri 2 core); set `resolver = "3"`, workspace lints (`unsafe_op_in_unsafe_fn`, `unused_must_use`, clippy `all`/`dbg_macro`/`todo`/`undocumented_unsafe_blocks`), and moved `[profile.release]` to the workspace root (removing the non-root profile warning).
  - Added `crates/shared` with serde-only dependency and `#![forbid(unsafe_code)]` placeholder documented for T-102.
  - Created the core module skeleton in `src-tauri/src/{app,domain,services,adapters,repositories,database,errors}` and the UI module skeleton in `src/{app.rs,components,features,state,ipc,i18n}`; kept T-002 `adapters::yt_dlp` and T-003 `features::player` PoC modules (with dead-code allowance for the unmounted PoC view) as the tested basis for T-202/T-205.
  - Baseline core dependencies added: `tokio` (process/time/io-util/macros/rt-multi-thread), `thiserror`, `tracing`, `url`, `uuid` (v4/serde), `sqlx` (runtime-tokio, sqlite, migrate, macros) alongside the existing `serde`, `serde_json`, and Unix `libc` needed by the PoC adapter; UI adds `leptos_router` and drops the unused starter `wasm-bindgen-futures` and `serde-wasm-bindgen`.
  - Removed the starter `greet` command, `tauri-plugin-opener` dependency/plugin, and `opener:default` capability (capabilities now only `core:default`); replaced the starter UI with a minimal Fetchly placeholder screen, simplified `styles.css`, dropped the starter `public/` SVGs and copy-dir, and updated `index.html` title.
  - Updated `.gitignore` to stop ignoring `/Cargo.lock` (now committed for reproducible builds) and rewrote `README.md` with the workspace layout and verified dev/build/check/test/lint commands.
- **Decisions/Deviations:**
  - D-014: workspace layout with resolver 3 and workspace lints; `Cargo.lock` is tracked for application reproducibility; starter opener plugin/permission and greet command removed (least privilege, no unused plugins); T-002/T-003 PoC code retained but unmounted; no production domain/database/IPC logic added (T-102+).
  - Capability test `capabilities_stay_least_privilege` updated to assert only `core:default` remains.
- **Files:** `Cargo.toml`, `Cargo.lock`, `crates/shared/Cargo.toml`, `crates/shared/src/lib.rs`, `src-tauri/Cargo.toml`, `src-tauri/src/lib.rs`, `src-tauri/src/adapters/mod.rs`, `src-tauri/src/{app,domain,services,repositories,database,errors}/mod.rs`, `src-tauri/capabilities/default.json`, `src-tauri/tests/csp_config.rs`, `src/main.rs`, `src/app.rs`, `src/components/mod.rs`, `src/state/mod.rs`, `src/ipc/mod.rs`, `src/i18n/mod.rs`, `src/features/player/{mod.rs,view.rs}`, `index.html`, `styles.css`, `.gitignore`, `README.md`, deleted `public/leptos.svg`, `public/tauri.svg`, and docs updates.
- **Verification:**
  - `cargo fmt --check` — passed.
  - `cargo check -p fetchly -p fetchly-shared` — passed.
  - `cargo check -p fetchly-shared --target wasm32-unknown-unknown` — passed.
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown` — passed.
  - `trunk build` — passed.
  - `cargo clippy --workspace --all-targets -- -D warnings` — passed.
  - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` — passed.
  - `cargo test -p fetchly-shared` — passed (0 tests; skeleton only).
  - `cargo test -p fetchly` — 16 passed (10 yt-dlp PoC unit tests, 3 CSP/capability tests, 3 PoC fixture tests).
  - `cargo test -p fetchly-ui` — 15 passed (player protocol PoC tests).
- **Technical debt / follow-ups:** crate-level domain types/DTOs (T-102), SQLite layer/migrations (T-103), settings/paths (T-104), IPC/errors/events (T-105), UI shell/routing/components (T-106), fake engine/fixtures docs (T-107); T-003 PoC view remains unmounted and carries `#![allow(dead_code)]` until T-205; production Linux player origin (D-012/Open Decision #6) remains open.
