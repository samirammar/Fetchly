# T-105 — IPC Bridge, Errors & Events

| Field | Value |
|---|---|
| Phase | 1 — Foundation & Architecture |
| Status | ✅ Completed |
| Estimate | 4–5 hours |
| Dependencies | T-102, T-103, T-104 |
| Priority | Critical |
| Owner | OpenCode agent |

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
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] No business logic in Tauri commands; only validation, service calls, and result/error mapping.
- [x] Errors return codes and message keys, never raw engine output.
- [x] The UI can read and update settings through IPC.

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
- **Started:** 2026-12-21 (owner: OpenCode agent)
- **Completed:** 2026-12-21
- **What changed:**
  - Shared `AppInfo { name, version, identifier }` DTO added in `crates/shared/src/app.rs` (+1 serde test; shared crate is still serde-only runtime, 30 tests total).
  - `src-tauri/src/app/state.rs`: `AppState` holds the SQLite pool, `SettingsService<SqliteSettingsRepository>`, `Arc<dyn EventEmitter>`, `AppPaths`, and `AppInfo`. `AppState::initialize` resolves paths, opens/migrates `<app_data_dir>/fetchly.db`, loads settings once at startup (fail fast), and wires `TauriEventEmitter`; `lib.rs` registers the managed state in `.setup(...)` and the four commands in `generate_handler!`.
  - `src-tauri/src/app/error.rs`: `From<SettingsError|DatabaseError|PathError|EventError|AppInitError> for ApiError`. `SettingsError::InvalidSetting` -> `settingsInvalid` with safe `{field}: {reason}` details; repository `InvalidValue` -> `invalidInput` with safe details; database/path/internal failures -> `databaseError`/`internal` with no raw messages, stored values, or filesystem paths; tracing logs only sanitized keys/error kinds.
  - `src-tauri/src/app/events.rs`: `AppEvent` maps to the fixed shared event names and payload wrappers (`download://progress`, `download://state`, `playlist://summary`); `EventEmitter` trait with typed helpers, `TauriEventEmitter` using `tauri::Emitter`, `NoopEventEmitter`, and `EventError`. The `DownloadState` payload is boxed to satisfy `clippy::large_enum_variant`.
  - `src-tauri/src/app/commands/system.rs`: thin Tauri wrappers for `app_info`, `settings_get`, `settings_update` (`patch: SettingsPatch`), and placeholder `engine_status` (`EngineStatus::default()`, both engines `missing`), delegating to testable free functions.
  - `src/ipc/mod.rs`: command-name constants and typed async wrappers calling `window.__TAURI__.core.invoke` (available via `withGlobalTauri: true`), JSON arg/result conversion, and rejection decoding into `ApiError` by `ErrorCode` (rebuilding stable message/action keys) with a generic `internal` fallback that never exposes raw JS/transport text. Native (non-WASM) stubs return `internal`; pure arg/error helpers are native-tested.
  - Root `Cargo.toml` / `Cargo.lock`: added direct `serde` dependency and wasm32-only `wasm-bindgen-futures` (both already present transitively in the lockfile; no new packages).
  - `src-tauri/src/errors/mod.rs`: doc pointer to `app::error` for IPC mapping (full taxonomy remains T-405).
- **Decisions/Deviations:** Recorded as **D-018** in `docs/PROGRESS.md`: `AppInfo` shape, managed state layout, command names/arg contract (`settings_update` takes `{ "patch": { ...camelCase fields... } }`), error mapping/detail/logging policy, `EventEmitter`/`AppEvent` design with boxed `DownloadState` payload, and UI invoke/error decode fallback. Tauri rejects malformed command arguments at its deserializer before our handler, so those transport-level rejections are not wrapped in `ApiError`; typed UI wrappers only send the tested shapes, and every business error returned by a handler is a shared `ApiError`. No broad Tauri permissions or new capability entries were added.
- **Tests/Verification:**
  - `cargo fmt --check` ✅
  - `cargo clippy --workspace --all-targets -- -D warnings` ✅
  - `cargo check -p fetchly --all-targets` ✅
  - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` ✅
  - `cargo check -p fetchly-shared --target wasm32-unknown-unknown` ✅
  - `cargo test -p fetchly-shared` — 30 passed ✅
  - `cargo test -p fetchly` — 41 unit tests passed (6 error conversion, 3 events, 3 state, 6 commands plus existing) + 3 CSP + 7 database + 3 PoC fixture + 4 settings integration tests ✅
  - `cargo test -p fetchly-ui` — 19 passed (4 new IPC arg/error tests) ✅
  - `trunk build` ✅
- **Technical debt / follow-ups:** The typed IPC wrappers have no UI call site yet (UI shell arrives in T-106), so a live `cargo tauri dev` invoke roundtrip was not manually exercised in T-105; WASM compilation, camelCase arg serialization, error decoding, and the handler/service roundtrips are automated-test covered, and the live settings read/update smoke test lands with T-106. Runtime `engine_status` is intentionally a placeholder until T-301.
