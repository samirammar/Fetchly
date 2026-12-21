# T-405 — Error Taxonomy & User-Facing Messages

| Field | Value |
|---|---|
| Phase | 4 — Playlist Downloads & Resilience |
| Status | ✅ Completed |
| Estimate | 3–4 hours |
| Dependencies | T-302, T-305, T-306 |
| Priority | Important |
| Owner | OpenCode subagent |

## Goal
Unify classification of engine/network/file errors and map them to understandable, translatable messages with a suggested action (retry/open settings/change quality), without exposing raw stderr.

## Scope
- **In scope:**
  - Error classifier mapping stderr/exit codes/OS errors to `ErrorCode`: missing engine, missing FFmpeg, unavailable/private/deleted/geo-blocked/live video, empty playlist, network, timeout, disk space, permissions, file exists, canceled, unknown.
  - Metadata per code: message key, suggested action, whether retrying is useful.
  - Sanitize logs and messages: raw yt-dlp output never reaches the UI; a safe summary goes to local logs.
  - Update the UI error display component to show message + action using i18n keys prepared for T-602.
  - Unit tests on diverse stderr samples across versions.
- **Out of scope:**
  - Supporting or bypassing restricted content (forbidden).
  - The final translation dictionary (T-602) and log viewer page (T-605).
  - Unlimited automatic retries.

## Implementation Steps
1. Collect real stderr samples from T-302/PoC and classify them.
2. Implement the classification module with most-specific rules first.
3. Add initial AR/EN message keys and wire them into download/watch/settings error rendering.
4. Test known cases and unknown-error fallback.

## Deliverables
- `src-tauri/src/errors/classify.rs` or equivalent.
- Initial UI message keys.
- Samples and tests.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] Every known error shows a clear message and suggested action.
- [x] Raw engine output is never shown to the user.
- [x] Unknown errors neither hide the problem nor crash the app.

## Testing & Verification
- Unit tests classifying stderr fixtures.
- Manual/unit test of error rendering in the Downloads UI.

## Expected Files
- `src-tauri/src/errors/mod.rs`
- `src-tauri/src/errors/classify.rs`
- `test-assets/fixtures/stderr-*.txt`
- `src/components/error_banner.rs` or error display module

## Notes & Risks
- Messages for private/restricted content must state it is unsupported and never attempt a bypass.
- Update rules when real new errors appear instead of guessing.
- Keep codes stable because the UI and logs depend on them.

## Execution Log
- **Started:** 2026-12-21 (owner: OpenCode subagent)
- **Completed:** 2026-12-21 (owner: OpenCode subagent)
- **What changed:**
  - Added `src-tauri/src/errors/classify.rs` (exported via `errors/mod.rs`) as the single pure/deterministic classifier: context-aware `StderrContext::{Metadata, Playlist, Search, Download}` keyword tables with most-specific-first ordering, ASCII case-insensitive + whitespace/newline normalization, shared operational rules (canceled, missing engine, missing FFmpeg, disk full, permissions, file exists, explicit timeout) and context-specific video/playlist/search rules; exit code `130 → Canceled` in every context; `classify_io_error`/`classify_io_error_in` (`IoErrorContext::{FileSystem, EngineSpawn}`) for OS errors (permissions/read-only → `PermissionDenied`, already exists → `FileExists`, not found → `NotFound`/`EngineNotInstalled`, storage full/quota → `DiskFull`, timeout → `EngineTimeout`, network kinds → `Network`, interrupted → `Canceled`, unknown → `EngineIoError`); `classify_process_error` shared by IPC/engine mapping; safe log summary helpers `failure_summary`/`log_classified_failure` (context, message/action keys, retryability, exit code only — never raw stderr/paths/secrets).
  - Unified duplicated adapter classifiers by delegation: `classify_metadata_stderr` (Metadata), `classify_playlist_stderr` (Playlist), `classify_search_stderr` (Search), `classify_download_stderr` (Download), plus the T-002 PoC `yt_dlp::classify_stderr`; non-zero exits classify via `classify_engine_failure` and log only sanitized summaries. `app/error.rs` maps `ProcessError`/engine probe failures through `classify_process_error`; `services/download_manager.rs` destination-dir creation and `services/output_planner.rs` IO error mapping use shared `classify_io_error`.
  - Shared `ErrorCode` kept all 29 wire values/message keys/suggested-action keys stable; added additive `ErrorCode::ALL`, `ErrorMetadata`, `is_retryable()`, and `metadata()` (retryable: Network, EngineTimeout, Canceled, EngineProcessFailed, EngineParseError, EngineIoError, DatabaseError, Internal; all input/restricted/settings/storage/permission/duplicate/state codes non-retryable). `ApiError` wire shape unchanged; re-exported `ErrorMetadata` from `fetchly_shared`.
  - Added 7 sanitized stderr fixtures (`test-assets/fixtures/errors/{engine-missing,ffmpeg-missing,disk-full,permission-denied,file-exists,canceled,timeout}.stderr.txt`; 20 total, `test-assets` 407,792 B ≈ 398 KiB < 2 MB), updated `test-support/README.md` and fake-engine fixture-list expectation; added 9 classifier unit tests + 4 offline integration tests in `src-tauri/tests/error_taxonomy.rs`.
  - Added initial EN/AR error catalog in `src/i18n/mod.rs`: localized message copy for all 29 `ErrorCode`s + 12 suggested-action keys (restricted/private/sign-in copy explicitly states unsupported and never bypasses; unknown key fallback to internal message/retry action) with `error_copy`, `error_message`, `error_action`, `error_message_key`, `error_action_key`, `error_retryable`, `translate_message_key`, `translate_action_key`, `error_summary`; 3 new i18n unit tests covering completeness/translation/fallback/retryability/restricted wording.
  - Wired localized error rendering (message + suggested action, reactive to `Settings` language via `state::settings::language_signal`): shared `ErrorBanner` accepts `code` and renders catalog message+action with `data-error-code`/`data-message-key`/`data-action-key`/`data-retryable` (plus `error_banner_message_text` tested); Downloads page load errors, action banner, failed job cards and playlist group card/summary/entry rows; Watch page/URL errors + playlist panel error cards; Download/Playlist start dialogs (`start_error_copy_in`/`preview_error_copy_in`, Settings/Downloads links preserved); Settings shell load/save banners; Home URL-check errors. Downloads `format.rs` helpers delegate to the catalog and add localized `job_error_message_in`/`job_error_action_in`; `watch::video_info::{error_title, error_guidance}` delegate to EN catalog. Search-specific copy remains compatible (English placeholder) for T-602; added CSS for error action hint lines. 4 new UI tests (i18n ×3, error banner ×1) + updated/extended format/dialog tests; existing UI tests pass.
  - Recorded Decision **D-041** in `docs/PROGRESS.md`; updated `docs/implementation_plan.md` §3.8 + D-008; Gate G4 evidence recorded/closes 2026-12-21; updated `AGENTS.md`, `README.md`, and `PROGRESS.md` (dashboard/tracking/execution log/gates/notes).
- **Decisions/Deviations:**
  - **D-041:** unified T-405 taxonomy contract (contexts/exit 130/IO/process classification, retryability metadata additive, safe log summaries, EN/AR initial error catalog + reactive wiring, fixtures/tests). Existing shared codes/keys wire contract preserved; no new dependencies/capabilities/CSP/schema changes.
  - New stderr fixtures follow the existing `test-assets/fixtures/errors/*.stderr.txt` convention instead of the task's illustrative `test-assets/fixtures/stderr-*.txt` path.
  - `Search` context preserves T-204 behavior (private fixture's "Sign in if allowed" → `YoutubeSignInRequired`; generic video/playlist/geo markers not reinterpreted); `Playlist` context preserves T-203 behavior (generic video unavailable → `PlaylistUnavailable`, playlist rules before sign-in/network); download/metadata preserve T-202/T-302 ordering plus the new shared operational categories.
  - Search error card/grid still uses its existing search-specific English copy (message+guidance) to preserve T-208 behavior/tests; all ErrorCode catalog translations and core error rendering are ready for T-602 to centralize the full dictionary.
  - Retryability is metadata/policy only (no automatic retry loop added; T-303/T-306 bounded retries unchanged).
  - Theme/setting static banner titles remain English placeholders until T-602; error code/message/action text is localized.
- **Files:** `src-tauri/src/errors/classify.rs` (new), `src-tauri/src/errors/mod.rs`, `src-tauri/src/adapters/{youtube_metadata,playlist_metadata,search,download_engine,yt_dlp}.rs`, `src-tauri/src/app/error.rs`, `src-tauri/src/services/{download_manager,output_planner}.rs`, `src-tauri/tests/error_taxonomy.rs` (new), `test-assets/fixtures/errors/{engine-missing,ffmpeg-missing,disk-full,permission-denied,file-exists,canceled,timeout}.stderr.txt` (new), `test-support/fake-engine/tests/fixtures.rs`, `test-support/README.md`, `crates/shared/src/{error.rs,lib.rs}`, `src/i18n/mod.rs`, `src/state/settings.rs`, `src/components/error_banner.rs`, `src/app/shell.rs`, `src/features/downloads/{format.rs,page.rs,playlist_group.rs}`, `src/features/home/page.rs`, `src/features/playlist/panel.rs`, `src/features/watch/{page.rs,video_info.rs,download_dialog.rs,playlist_start_dialog.rs}`, `styles.css`, `docs/tasks/phase-4-playlist-resilience/T-405-error-taxonomy-messages.md`, `docs/PROGRESS.md`, `docs/implementation_plan.md`, `AGENTS.md`, `README.md`.
- **Verification:**
  - `cargo fmt --check` — pass.
  - `cargo clippy --workspace --all-targets -- -D warnings` — pass.
  - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` and `cargo check -p fetchly-ui --target wasm32-unknown-unknown` — pass.
  - `trunk build` — pass.
  - `cargo test -p fetchly-shared` — 34 passed.
  - `cargo test -p fetchly` — 345 passed (238 lib + 107 integration across 19 integration crates; includes 9 new classifier unit tests + 4 new `error_taxonomy` integration tests; all existing adapter/app/manager/planner tests pass unchanged).
  - `cargo test -p fetchly-ui` — 166 passed (was 162; +4 new tests, existing T-306/T-307/T-403 etc. pass).
  - `cargo test -p fetchly-fake-engine` — 38 passed (19 unit + 4 fixtures + 15 scenarios; fixture-list test updated for 20 stderr samples).
  - Offline CDP regression smokes (rebuilt `dist/`): T-306 Downloads 46/46, T-307 dialog 55/55, T-403 playlist UI 33/33 passed (English copy/selectors preserved; build includes new localized error actions/data attributes). No lingering `fetchly-fake-engine` processes.
  - **Gate G4 acceptance evidence:** all T-401..T-405 complete; T-405 delivered unified classifier (contexts/exit codes/OS/process), additive retryability metadata on stable codes, sanitized log summaries/audit (no raw stderr/paths/secrets), initial EN/AR catalog covering all 29 codes + 12 action keys, localized error message+action rendering wired into shared `ErrorBanner`, downloads/watch/playlist/dialogs/settings, and 20 fixture samples + unit/integration/catalog tests; existing download/playlist/resume flows and UI smokes remain green. Gate G4 closed 2026-12-21; Phase 5 (T-501) unblocked.
- **Technical debt / follow-ups:** Full UI string dictionary centralization and search-specific copy localization remain T-602; log viewer/diagnostics page remains T-605/T-606; real engine stderr samples from future yt-dlp/FFmpeg versions should extend the classifier keyword tables when discovered (rules deliberately avoid localized text); real Tauri/WebView + real-engine manual error-path QA (Linux/Windows, RTL/Arabic rendering) remains T-703/manual QA; T-405 CDP smoke is covered via existing regression suites rather than a new consolidated T-405 smoke script.
- **Notes/Deviations:** Scope stayed within T-405 (unified error classification, metadata/retryability, log/message sanitization, initial UI EN/AR error keys + wiring, fixtures/tests/docs/G4 closure); no T-501+/Phase 5 work, no new dependencies/capabilities/CSP/schema changes, shared ErrorCode wire values/keys stable (only additive `ALL`/`ErrorMetadata`/`is_retryable`/`metadata`), and `ApiError` JSON shape unchanged.
