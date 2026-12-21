# T-404 — Resume & Startup State Reconciliation

| Field | Value |
|---|---|
| Phase | 4 — Playlist Downloads & Resilience |
| Status | ✅ Completed |
| Estimate | 4–6 hours |
| Dependencies | T-303, T-402 |
| Priority | Critical |
| Owner | OpenCode subagent |

## Goal
Make downloads resumable after pause, failure, or app shutdown without auto-starting: reconcile job states at startup, resume partial files, and clean up partial files on cancel.

## Scope
- **In scope:**
  - Startup reconciliation: any DB job in `running` becomes `paused` with reason “interrupted by app shutdown”; nothing starts automatically.
  - Resume restarts the engine with the same destination path and `--continue` to reuse partial files when supported by the engine/format.
  - If resume is unsupported or a partial file is corrupt, safely restart from scratch without touching completed or unrelated files.
  - Track/clean up job-owned partial artifacts (`*.part`, fragments) on cancel or restart, never deleting other user files.
  - Integration tests simulating an interrupted process, re-initializing the service on the same DB/folder, then resuming.
- **Out of scope:**
  - Auto-starting jobs at startup (explicitly forbidden in v1).
  - Automatic background retry with backoff (manual retry via UI).
  - Resuming downloads created outside the app.

## Implementation Steps
1. Implement startup reconciliation and invoke it during app initialization with tests.
2. Add per-job tracking for temporary artifact paths (inside the job's destination folder or a safe app temp folder).
3. Adjust resume/cancel/retry logic to follow the cleanup rules.
4. Write tests simulating kill → restart → resume and cleanup.

## Deliverables
- Startup reconciliation in `download_manager.rs` or a dedicated module.
- Safe temp cleanup logic with tests.
- Resume integration tests.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] No job starts automatically after app restart.
- [x] Resume keeps partial files where the engine supports it.
- [x] Cleanup never deletes completed files or unrelated user files.

## Testing & Verification
- Unit/integration test for startup state reconciliation.
- Integration flow: start → kill process → reinitialize service → resume → complete.
- Cancel test verifying only job partial files are removed.

## Expected Files
- `src-tauri/src/services/download_manager.rs`
- `src-tauri/src/domain/download_state.rs`
- `src-tauri/tests/resume_reconciliation.rs`

## Notes & Risks
- Some formats/servers do not support true resume; treat it as a safe restart from zero.
- Place temp files in the job destination folder or app temp on the same volume to avoid cross-device moves.
- Document `.part` behavior in developer docs.

## Execution Log
- **Started:** 2026-12-21 (owner: OpenCode subagent)
- **Completed:** 2026-12-21 (owner: OpenCode subagent; pending main-agent review & commit)
- **What changed:**
  - **Pure rules & additive persistence:** new `src-tauri/src/domain/download_artifact.rs` (`ArtifactKind::{Partial,Fragment,Metadata}` wire values; static `ArtifactNameError` + `validate_artifact_file_name` single-component/UTF-8 255-byte/separator/`..`/control/whitespace/Windows-forbidden validation; `classify_job_artifact_name` using the `[<video_id>]` marker or persisted planned-stem prefix and temporary suffixes `.part`, `.f<digits>.*.part`, `.part-Frag*`, `.ytdl`, never final outputs); `domain/download_state.rs` adds `startup_reconcile_status(Running) = Some(Paused)` and `None` for every other status. New additive migration `src-tauri/migrations/0003_download_artifacts.sql` adds `download_artifacts(job_id FK CASCADE, file_name, kind CHECK IN partial/fragment/metadata, created_at, PK(job_id,file_name))` + `idx_download_artifacts_job` and `download_output_plans(job_id PK FK CASCADE, output_template, predicted_stem, conflict_number >= 1, updated_at)`. `repositories/downloads.rs` adds `DownloadArtifactRecord`/`DownloadOutputPlanRecord` and trait/SQLite methods `insert_artifact` (validates file name, idempotent), `list_artifacts`, `delete_artifact`, `delete_artifacts`, `list_protected_artifact_names` (join `downloads.dest_dir` for other jobs), `save_output_plan`/`get_output_plan`/`delete_output_plan`, and transactional `reconcile_running_to_paused` (selects running rows, applies `startup_reconcile_status`, clears speed/ETA/error/finished_at, preserves progress/bytes/started_at/retry_count, updates all in one transaction and returns updated snapshots); shared `update_job_on` helper refactor; `database.rs` tests updated to migration versions `[1,2,3]`, new tables/indexes.
  - **Safe filesystem artifact helpers:** new `src-tauri/src/services/download_artifacts.rs` (`discover_job_artifacts` regular-file-only scan, `verify_artifact_path` canonical direct-child regular-file containment + symlink/traversal rejection, `stem_has_final_conflict` resume path-conflict check ignoring owned partials/artifacts, `cleanup_artifacts_fs` removes tracked + discovered job-owned artifacts plus optional verified cancel-race output while protecting other jobs' tracked names and never touching symlinks/directories/outside destinations/finals) with 4 unit tests.
  - **Download manager contracts (`src-tauri/src/services/download_manager.rs`):** `StartupReconciliation { paused_job_ids }` + `DownloadManager::reconcile_startup_state()` (transition lock + transactional running→paused with `interrupted_by_shutdown` semantics, no events, keeps/discover-tracks artifacts and output plans, logs sanitized count, idempotent empty repeat). `AppState::initialize_with` and in-memory test init call reconciliation before returning state (after pool/settings/manager setup, before any command/scheduler can run). `lib.rs` wires graceful `RunEvent::Exit` to `block_on(state.downloads().shutdown())` (`interrupted_by_shutdown` pause keeps partials, terminates processes; hard crashes covered by startup reconciliation). `prepare_job_output_plan` reuses the persisted conflict-free template for paused/resumed jobs unless the plan is invalid or a new non-artifact entry now conflicts with the planned stem (then cleans owned artifacts and replans fresh, preserving user files); fresh runs persist the plan before spawn. `ArtifactSync` tracks discovered job-owned artifacts at run start, on every throttled progress flush, and once more before finalization; `prepare_resume_artifacts` drops missing/unsafe tracking rows without touching targets and safely removes zero-byte partials so resume starts clean; non-empty partials are kept for the adapter's fixed `--continue`. Cleanup refactored to async managed helper: cancel (queued/paused/running/race), failure, completion (leftover fragments only; final verified file preserved), retry (clean start from scratch), and log/output-plan cleanup; pause keeps artifacts + plan; startup reconciliation keeps them; protected tracked artifacts of other jobs are never removed. `services/mod.rs` declares `download_artifacts` and re-exports `StartupReconciliation`.
  - **Fake engine deterministic resume:** `--continue` is now parsed in `test-support/fake-engine/src/main.rs`; download scenarios append to an existing valid `sample.mp4` prefix, skip already-downloaded progress steps, and discard corrupt/non-prefix `.part` data to restart deterministically from byte zero; without `--continue` behavior is unchanged. Added self-test `continue_resumes_valid_partial_prefix_and_restarts_corrupt_partial` + parse assertion; `test-support/README.md` updated.
  - **Tests (`src-tauri/tests/resume_reconciliation.rs` new, 5 offline fake-engine/SQLite integration tests):** (1) `AppState::initialize_with` startup reconciliation seeded with all 6 statuses: running→paused preserving progress/bytes/started_at/retry_count clearing speed/eta/error/finished_at, other statuses byte-identical, discovered partial tracked + plan kept, zero events/no auto-start/queued untouched/no download dir created, repeated reconcile idempotent empty, newly seeded running reconciled with ID report; (2) active job pause/shutdown keeps `.part` + tracking + plan with `interrupted_by_shutdown` event, re-init on same DB/folder keeps paused with zero events/requests, explicit resume sends same `-P`/`-o` with `--continue`, fake engine continues beyond reused partial bytes, completes verified sample bytes with no `.part` and cleared rows; (3) corrupt non-prefix partial resumes/restarts from scratch, failed resumed run cleans owned partial/rows/plan then manual retry succeeds from scratch, zero-byte tracked partial is discarded before resume, unrelated `.part`/notes/user final files preserved; (4) cancel removes tracked/discovered `.part`, `.f137.mp4.part`/`.f140.m4a.part`, `.part-Frag*`, `.ytdl` only for that job, preserves completed final, other playlist-entry job artifacts/rows/plan, untracked other-video `.part`, notes, and symlink target/symlink itself; artifact tracking roundtrip/idempotency/kinds, traversal/nested name rejection by repository, protected other-job names; (5) `#[cfg(unix)]` hard-crash simulation (stalled old runner + SIGKILL engine) leaves DB running, new manager reconciles to paused with zero events/requests, artifacts/plan intact, explicit resume completes with same template/`--continue` and zero leftover. Unit tests: 3 `download_artifact` + 4 `download_artifacts` + 1 `download_state` + updated cleanup unit test; fake-engine +1 scenario test.
- **Decisions/Deviations:**
  - Recorded as D-040 in `docs/PROGRESS.md`.
  - Startup reconciliation emits **no** `download://state` events and never starts the scheduler: it runs during `AppState` initialization before any UI listener or command exists; the UI reads the normalized snapshots via `downloads_list` (paused rows carry the standard paused state; the reason is documented as `interrupted_by_shutdown`, matching T-303 shutdown pause semantics; no new shared DTO field/schema column was added for a persisted reason).
  - Persisted output plan table (`download_output_plans`) added so a resumed job keeps the exact same conflict-free template/path even if conflicts change while paused, while a new non-artifact file at that path forces safe cleanup + fresh conflict planning (never overwriting user files).
  - Artifact ownership uses persisted per-job rows plus deterministic marker/planned-stem classification for legacy/untracked artifacts; cleanup is limited to validated single-component direct regular files inside the canonical destination, protects tracked names of other jobs sharing the folder, skips symlinks/directories, and never deletes final outputs (except the existing cancel-vs-success race output passed after verification). `.part` files containing another video's `[<id>]` marker are never matched; same-video untracked partials are treated as legacy job-owned artifacts per the existing T-303/T-308 conservative rule.
  - Corrupt/unsupported resume strategy: non-empty partials are kept and `--continue` is always used; zero-byte/unsafe tracked partials are discarded before spawn; the engine handles corrupt data by safe restart (fake engine validates prefix and restarts at zero) or fails safely with job-owned artifact cleanup + plan removal so manual retry starts from scratch. No automatic hidden retry loop/backoff (out of scope).
  - Graceful Tauri `RunEvent::Exit` shutdown wiring added (best-effort `block_on(shutdown)`); hard crashes rely on startup reconciliation. No Tauri capabilities/dependencies/shared DTO/UI changes; no new Tauri commands; `.part` behavior documented in `docs/implementation_plan.md` §3.7 and fake-engine contract in `test-support/README.md`.
- **Files:** `src-tauri/src/domain/download_artifact.rs` (new), `src-tauri/src/domain/download_state.rs`, `src-tauri/src/domain/mod.rs`, `src-tauri/migrations/0003_download_artifacts.sql` (new), `src-tauri/src/repositories/downloads.rs`, `src-tauri/src/repositories/mod.rs`, `src-tauri/src/services/download_artifacts.rs` (new), `src-tauri/src/services/download_manager.rs`, `src-tauri/src/services/mod.rs`, `src-tauri/src/app/state.rs`, `src-tauri/src/lib.rs`, `src-tauri/tests/resume_reconciliation.rs` (new), `src-tauri/tests/database.rs`, `test-support/fake-engine/src/main.rs`, `test-support/fake-engine/tests/scenarios.rs`, `test-support/README.md`, `docs/tasks/phase-4-playlist-resilience/T-404-resume-reconciliation.md`, `docs/PROGRESS.md`, `docs/implementation_plan.md`, `AGENTS.md`, `README.md`.
- **Verification (offline; no internet, no real `yt-dlp`/`FFmpeg`):**
  - `cargo fmt --check` → pass.
  - `cargo clippy --workspace --all-targets -- -D warnings` → pass.
  - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` → pass; `cargo check -p fetchly-ui --target wasm32-unknown-unknown` → pass.
  - `cargo test -p fetchly` → 332 passed (229 lib + 103 integration): 8 new lib tests (3 artifact rules + 4 artifact fs helpers + 1 startup reconcile state rule) + 5 new `resume_reconciliation` integration tests; all existing suites pass unchanged (one isolated rerun of the pre-existing `process_runner` timeout test after a parallel timing flake passed; full suite passed on final run).
  - `cargo test -p fetchly-shared` → 33 passed; `cargo test -p fetchly-ui` → 162 passed; `cargo test -p fetchly-fake-engine` → 38 passed (19 unit + 4 fixtures + 15 scenarios; 1 new scenario + 1 new parse assertion).
  - `trunk build` → pass; no lingering `fetchly-fake-engine` processes.
- **Technical debt / follow-ups:** T-405 owns the unified error taxonomy/user messages and T-602 localization; real `yt-dlp` `--continue`/corrupt-partial behavior and Windows Tauri `RunEvent::Exit`/kill semantics remain real-engine manual QA (T-703/T-704); startup reconciliation scans running jobs' destination folders for artifacts (bounded/regular-file only, no recursion); same-video untracked `.part` files are still treated as legacy job-owned by marker per T-303/T-308; single-video planned-stem conflict prediction still depends on core-known title (engine title authoritative), though persisted template reuse + final path guard remain safe.
- **Notes/Deviations:** Scope stayed within T-404 (startup reconciliation, persisted output plans/artifact tracking + additive migration, resume/cancel/retry/failure/complete cleanup rules, graceful exit wiring, fake-engine `--continue` deterministic support, tests/docs); no T-405/Phase 5 work, no shared DTO/deps/capabilities/CSP/UI changes.
