# T-103 — SQLite Layer, Migrations & Repositories

| Field | Value |
|---|---|
| Phase | 1 — Foundation & Architecture |
| Status | ✅ Completed |
| Estimate | 4–6 hours |
| Dependencies | T-102 |
| Priority | Critical |
| Owner | OpenCode agent |

## Goal
Create a safe local SQLite layer with migrations, WAL mode, and initial repositories for settings, downloads, playlists, and the library.

## Scope
- **In scope:**
  - Initialize the database under the Tauri `app_data_dir`.
  - Initial migration: `settings`, `downloads`, `playlists`, `library_items` tables with basic indexes and relations.
  - Repository traits + SQLite implementations with the baseline CRUD needed by later phases.
  - Use runtime sqlx queries (no compile-time `DATABASE_URL` requirement) with `sqlx::migrate!`.
  - Integration tests against a temporary/in-memory database.
- **Out of scope:**
  - Library or download business logic (built on top of repositories later).
  - External file synchronization or advanced search (T-501).
  - Storing secrets, cookies, or tokens.

## Implementation Steps
1. Write the first migration `src-tauri/migrations/0001_init.sql` with status fields and ISO-8601 UTC timestamps.
2. Add the connection layer in `database/mod.rs` with WAL, `foreign_keys=ON`, and startup migrations.
3. Implement repositories: `SettingsRepository`, `DownloadsRepository`, `PlaylistsRepository`, `LibraryRepository`.
4. Add integration tests: fresh database, migration, insert/update/query.
5. Document the schema briefly in comments and record execution progress.

## Deliverables
- `src-tauri/migrations/0001_init.sql`.
- `src-tauri/src/database/` and `src-tauri/src/repositories/`.
- Database integration tests.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] Migrations run on a fresh database and across app restarts without errors.
- [x] WAL and foreign keys are enabled.
- [x] No build-time database dependency exists.

## Testing & Verification
- Integration test with a temporary database covering migration and repository operations.
- Double-initialization/restart test does not fail.

## Expected Files
- `src-tauri/migrations/0001_init.sql`
- `src-tauri/src/database/mod.rs`
- `src-tauri/src/repositories/mod.rs`
- `src-tauri/src/repositories/settings.rs`
- `src-tauri/src/repositories/downloads.rs`
- `src-tauri/src/repositories/playlists.rs`
- `src-tauri/src/repositories/library.rs`
- `src-tauri/tests/database.rs`

## Notes & Risks
- Suggested schema: `downloads(id, video_id, playlist_id, playlist_index, title, channel, duration_sec, preset, audio_only, status, progress, downloaded_bytes, total_bytes, speed_bps, eta_sec, dest_dir, file_path, error_code, error_message, retry_count, created_at, started_at, finished_at)`.
- `library_items` optionally references `download_id` and stores `video_id`, `playlist_id`, `playlist_index`, `file_path`, `file_size_bytes`, and `status` (`available`/`missing`).
- Store timestamps as UTC ISO-8601 text for easy reading and compatibility.

## Execution Log
- **Started:** 2026-12-21 (owner: OpenCode agent)
- **Completed:** 2026-12-21 (owner: OpenCode agent)
- **What changed:**
  - `src-tauri/migrations/0001_init.sql`: initial schema and inline documentation for `settings`, `playlists`, `downloads`, and `library_items` with UTC ISO-8601 text timestamps, status/preset/enum CHECK constraints, non-negative checks, indexes, and foreign keys. `downloads.playlist_id -> playlists(id) ON DELETE SET NULL`, `library_items.download_id -> downloads(id) ON DELETE SET NULL`, and `library_items.playlist_id -> playlists(id) ON DELETE SET NULL`. Library rows keep existing if a job/playlist is removed; a partial unique index on non-null `library_items.download_id` enforces one library record per completed download job. No secrets/cookies/tokens columns.
  - `src-tauri/src/database/mod.rs`: connection/migration layer with embedded `MIGRATOR = sqlx::migrate!("./migrations")`, `DATABASE_FILE_NAME = "fetchly.db"`, `database_path(app_data_dir)`, `connect`, `run_migrations`, `initialize`, `initialize_app_database(app_data_dir)`, and `initialize_in_memory`. File connections enable WAL, `foreign_keys = ON`, `synchronous = NORMAL`, `create_if_missing`, and a 5 s busy timeout; parent directories are created. Internal `DatabaseError` covers I/O, `sqlx::Error`, migration errors, invalid stored values, out-of-range numbers, and invalid input values.
  - `src-tauri/src/repositories/{mod,settings,downloads,playlists,library}.rs`: repository traits (`SettingsRepository`, `DownloadsRepository`, `PlaylistsRepository`, `LibraryRepository`) with `impl Future + Send` methods and `Sqlite*Repository` implementations using runtime `sqlx` queries only (no `DATABASE_URL`). Shared enum values are stored as their `camelCase` JSON wire strings via serde helpers; row mappers convert numeric columns safely and return `DatabaseError` on corrupt stored values.
  - Settings repository: `get`, `get_all`, `set`, atomic transactional `set_many`, and `delete`; `updated_at` is refreshed with SQLite UTC `strftime('%Y-%m-%dT%H:%M:%fZ', 'now')`.
  - Playlists repository: `PlaylistRecord` plus `insert`, `upsert` (preserves original `created_at`), `get`, `list`, and `delete`.
  - Downloads repository: `insert`, `get`, `list` (FIFO by `created_at`, `rowid`), `list_by_status`, `list_by_playlist` (original index order), `update` (all mutable fields; `created_at` and insertion order preserved), throttled `update_progress` (progress/bytes/total/speed/ETA), and `delete`; mirrors `preset = audioM4a` into `audio_only` and validates progress fraction/1-based index.
  - Library repository: `insert`, `get`, `get_by_download_id`, `list` (newest first), `list_by_playlist` (original index order), `update`, targeted `update_status` (`available`/`missing`), and record-only `delete`; empty `downloaded_at` falls back to SQLite UTC time; validates non-empty paths and 1-based index.
  - Tests: 7 integration tests in `src-tauri/tests/database.rs` (fresh migrations/tables/indexes, WAL + foreign keys on multiple connections, double initialization and restart persistence, in-memory DB with FK enforcement, settings CRUD/batch/timestamps, playlists/downloads CRUD/queries/progress/corrupt-value/validation/FK behavior, library CRUD/idempotency/status/record-only delete/ON DELETE SET NULL, and foreign-key relation check) plus 8 new unit tests across `database`/`repositories` (database path, enum and numeric helpers, repository validation/CRUD).
- **Decisions/Deviations:**
  - D-016 (recorded in `docs/PROGRESS.md` Decision Log and `docs/implementation_plan.md`): initial schema and repository contract. Foreign keys use `ON DELETE SET NULL` so playlist/job cleanup never silently deletes jobs/library records; library records are unique per download job (partial unique index); enum-like columns store shared `camelCase` wire strings (`preset` e.g. `720p`/`audioM4a`, `status`, `error_code`, library `status`); `audio_only` mirrors `preset = audioM4a`; timestamps are caller-supplied UTC ISO-8601 text for jobs/playlists with SQLite UTC defaults for `settings.updated_at`, `playlists.created_at`, and empty `library_items.downloaded_at`; repository traits expose `Send` futures via RPITIT for Tokio/Tauri use; `DatabaseError` stays internal until T-105 maps it to `ApiError`.
  - Added `src-tauri/src/repositories/playlists.rs` (already required by the `PlaylistsRepository` deliverable) and `src-tauri/tests/database.rs` to Expected Files. No new Cargo dependencies or Cargo.lock changes (`serde_json` was already a core dependency; shared crate remains serde-only).
  - Tauri's `app_data_dir` resolution belongs to startup wiring (T-104 path helper/T-105 `AppState`); T-103 exposes `initialize_app_database(app_data_dir)` and `database_path` so the caller passes the resolved Tauri directory.
- **Files:** `src-tauri/migrations/0001_init.sql`, `src-tauri/src/database/mod.rs`, `src-tauri/src/repositories/{mod,settings,downloads,playlists,library}.rs`, `src-tauri/tests/database.rs`, `docs/tasks/phase-1-foundation/T-103-database-migrations.md`, `docs/PROGRESS.md`, `docs/implementation_plan.md`, `AGENTS.md`.
- **Verification:**
  - `cargo fmt --check` — passed.
  - `cargo test -p fetchly --test database` — 7 passed (fresh database/WAL/FK, restart, in-memory, settings, playlists/downloads, library, FK relation).
  - `cargo test -p fetchly` — 18 unit + 13 integration tests passed (3 CSP, 7 database, 3 fixtures).
  - `cargo test -p fetchly-shared` — 27 passed; `cargo test -p fetchly-ui` — 15 passed.
  - `cargo clippy --workspace --all-targets -- -D warnings` — passed.
  - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` — passed.
  - `cargo check -p fetchly-shared --target wasm32-unknown-unknown` and `cargo check -p fetchly-ui --target wasm32-unknown-unknown` — passed.
  - `trunk build` — passed.
- **Technical debt / follow-ups:** T-104 implements settings key/value mapping, merge/validation, and app paths on top of `SettingsRepository`; T-105 wires `initialize_app_database` into `AppState`, adds `DatabaseError -> ApiError` mapping, and emits events; T-303/T-402/T-404 build queue queries/transactions/startup reconciliation on the repositories; T-501 extends library search/filter queries and idempotent completion around the unique `download_id` index; playlist summaries with persisted skipped counts may need a later migration if T-402 cannot derive them from `item_count`/jobs; callers must supply valid UTC ISO-8601 strings for job/playlist timestamps.
