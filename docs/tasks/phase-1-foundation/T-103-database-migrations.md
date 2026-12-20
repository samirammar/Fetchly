# T-103 — SQLite Layer, Migrations & Repositories

| Field | Value |
|---|---|
| Phase | 1 — Foundation & Architecture |
| Status | ⬜ Not started |
| Estimate | 4–6 hours |
| Dependencies | T-102 |
| Priority | Critical |
| Owner | — |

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
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Migrations run on a fresh database and across app restarts without errors.
- [ ] WAL and foreign keys are enabled.
- [ ] No build-time database dependency exists.

## Testing & Verification
- Integration test with a temporary database covering migration and repository operations.
- Double-initialization/restart test does not fail.

## Expected Files
- `src-tauri/migrations/0001_init.sql`
- `src-tauri/src/database/mod.rs`
- `src-tauri/src/repositories/mod.rs`
- `src-tauri/src/repositories/settings.rs`
- `src-tauri/src/repositories/downloads.rs`
- `src-tauri/src/repositories/library.rs`

## Notes & Risks
- Suggested schema: `downloads(id, video_id, playlist_id, playlist_index, title, channel, duration_sec, preset, audio_only, status, progress, downloaded_bytes, total_bytes, speed_bps, eta_sec, dest_dir, file_path, error_code, error_message, retry_count, created_at, started_at, finished_at)`.
- `library_items` optionally references `download_id` and stores `video_id`, `playlist_id`, `playlist_index`, `file_path`, `file_size_bytes`, and `status` (`available`/`missing`).
- Store timestamps as UTC ISO-8601 text for easy reading and compatibility.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
