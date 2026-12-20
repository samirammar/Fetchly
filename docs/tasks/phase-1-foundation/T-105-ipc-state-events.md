# T-105 — IPC Bridge, Errors & Events

| Field | Value |
|---|---|
| Phase | 1 — Foundation & Architecture |
| Status | ⬜ Not started |
| Estimate | 4–5 hours |
| Dependencies | T-102, T-103, T-104 |
| Priority | Critical |
| Owner | — |

## Goal
Establish the Tauri bridge between the Leptos UI and the core: application state, unified error mapping, structured events, and basic commands that can be tested without putting business logic in commands.

## Scope
- **In scope:**
  - `AppState` holding the database pool, settings service, and event emitter.
  - Serializable `ApiError` with `code`, `messageKey`, and safe `details` (no raw stderr).
  - Basic commands: `app_info`, `settings_get`, `settings_update`, and a placeholder `engine_status` shape (completed in T-301).
  - Structured event names such as `download://progress`, `download://state`, and `playlist://summary`.
  - UI invoke/error helpers in `src/ipc/`.
  - Tests for validation/conversion logic with command handlers kept thin and testable.
- **Out of scope:**
  - Download logic or URL parsing (delivered in later phases).
  - The full engine error taxonomy (T-405).
  - Adding broad Tauri permissions.

## Implementation Steps
1. Create `AppState`, register it via `tauri::Builder::manage`, and initialize the database/settings at startup.
2. Implement `ApiError` and `From` conversions for internal errors, logging via tracing.
3. Add and register the basic commands in `generate_handler!`.
4. Define event name constants/payloads in the shared crate and add an emission helper.
5. Create `src/ipc/mod.rs` with invoke and error helpers.
6. Write tests for input validation/error conversion and document commands.

## Deliverables
- `src-tauri/src/app/{state.rs,error.rs,events.rs,commands/system.rs}`.
- `src/ipc/mod.rs`.
- Unit tests for validation and error conversion.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] No business logic in Tauri commands; only validation, service calls, and result/error mapping.
- [ ] Errors return codes and message keys, never raw engine output.
- [ ] The UI can read and update settings through IPC.

## Testing & Verification
- Unit tests for error conversion and input validation.
- `cargo test -p fetchly` succeeds.

## Expected Files
- `src-tauri/src/app/state.rs`
- `src-tauri/src/app/error.rs`
- `src-tauri/src/app/events.rs`
- `src-tauri/src/app/commands/system.rs`
- `src/ipc/mod.rs`

## Notes & Risks
- Event names are fixed and documented because the UI and services depend on them.
- Use `tauri::Emitter` to send events from services.
- Verify `invoke` calls from WASM work with Tauri 2's default camelCase argument names.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
