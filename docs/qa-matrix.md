# Fetchly QA Matrix (T-702)

**Last updated:** 2026-12-22  
**Scope:** v1.0 critical user flows across Windows 10/11 and Linux (Ubuntu 22.04+):
Watch/embed playback, search, single and playlist downloads, partial failure/retry,
pause/resume/cancel, library + local playback, delete, settings, embed-disabled video,
missing engines, plus supporting product flows (restart reconciliation, duplicates/naming,
RTL/Arabic, accessibility/shortcuts, notifications, About/diagnostics, logging, error
taxonomy, performance, security/CSP).

> **Status key**
>
> - **AUTO PASS** — verified by committed offline automated tests (Rust core/UI unit and
>   integration tests, fixtures/fake engine). No network access.
> - **REAL-ENGINE PASS** — actually executed in this T-702 run on Linux at service level
>   with real `yt-dlp` + `FFmpeg` (see [§4](#4-real-engine-manual-check-service-level)).
>   This is **not** a GUI/WebView check.
> - **GUI NOT RUN** — real Tauri/WebView/manual desktop GUI check was not executed in this
>   headless environment; deferred to **T-703** (Windows packaging/manual), **T-704**
>   (Linux packaging), **T-706** (final release verification) or manual QA.
> - **WIN NOT RUN** — no Windows environment was available for T-702; all Windows manual
>   checks are deferred to T-703/T-706.
> - **PACKAGE BUILD PASS** — Linux package build + static content inspection only
>   (T-704, see [§8](#8-linux-packaging-verification-t-704)); not a clean-machine install
>   or GUI check.
> - **WIN CONFIG PASS** — Windows packaging configuration/documentation validated
>   statically only (T-703, see [§9](#9-windows-packaging-configuration--verification-status-t-703));
>   no Windows NSIS/MSI installer was built and no Windows install/launch/runtime test
>   was performed. Windows runtime statuses remain **WIN NOT RUN**.
> - **NOT RUN** — explicitly not performed; see notes/blockers for why.

**T-702 verification environment:** Fedora Linux 44 (headless automation environment),
Rust/Cargo 1.98.1, Node v24.13.0, Google Chrome 158.0.8127.88, `WebKitWebDriver` present,
`tauri-driver` **not installed**, no Windows host. Real-engine check used `yt-dlp 2026.12.12`
and `FFmpeg 8.1.3` from `PATH`. No real Tauri/WebView window check was performed.

**T-703 environment note:** Windows packaging configuration/docs were prepared and
validated on the same headless Linux Fedora 44 host with no Windows host/VM, no MSVC
Windows toolchain, no NSIS/WiX tooling, and no code-signing certificate; see
[§9](#9-windows-packaging-configuration--verification-status-t-703).

**Release publication update (2026-12-22):** v1.0.0 was tagged (`v1.0.0` →
`d17f6fe`) and published at <https://github.com/samirammar/Fetchly/releases/tag/v1.0.0>
by `.github/workflows/release.yml` run `50962508337` (**success**): Linux job on
`ubuntu-22.04` (glibc 2.35 baseline) and Windows job on `windows-latest` built
signed updater artifacts + `.sig` files + live `latest.json` (verified manifest
3,898 B, SHA-256 `ce2ae746…200c`, all 6 platform entries). CI runs `50950108391`
(`ebc5f2f`), `50956926159` (`d17f6fe`), and `50962428971` (`7a119fe`) are green.
Sizes/SHA-256 are in [release-notes-1.0.md](release-notes-1.0.md); the first
release attempt failed on a password-secret trailing newline and was fixed by
normalizing CR/LF in workflow commit `7a119fe`. **Statuses below remain
unchanged unless actual manual evidence exists:** Windows clean-machine/GUI and
Ubuntu packaged GUI/OS manual checks are still **NOT RUN**, and Windows
installers are **unsigned Authenticode**.

**Patch update (`1.0.1`, published 2026-12-22):** version `1.0.1` fixes two
Linux package defects reported from the installed `v1.0.0` package: Linux
production embedded-player origin error 153 (resolved by serving the embedded
frontend over a real loopback HTTP origin `http://127.0.0.1:<ephemeral port>`
via `tauri-plugin-localhost` 2.4.0 — **Open Decision #6 resolved by
implementation**) and the AppImage inherited environment breaking external
`yt-dlp`/`FFmpeg` (`process_runner::sanitized_engine_env` strips AppImage
runtime variables/mount `PATH` entries for external engine child processes).
Automated evidence: `loopback_config` 6/6, `csp_config` 4/4, `updater_config`
5/5, 19 `process_runner` unit tests, player-bridge loopback-origin test, local
production-mode debug HTTP server smoke (`127.0.0.1:39841`, strict production
CSP, WASM 200), and captured-AppImage-environment reproduction (bound
`yt-dlp`/`ffmpeg` fail then pass after sanitization). **Published 2026-12-22:**
GitHub Release <https://github.com/samirammar/Fetchly/releases/tag/v1.0.1>
(published `2026-12-22T13:51:00Z`, not draft/prerelease; annotated tag `v1.0.1`
tag object `61780e4b…` → commit `d7564c34cb6b0a4b94fcee4b835dab4ee256ed26`).
Release workflow run `51072104013` completed **success** (Linux job on
`ubuntu-22.04` 13:40:47→13:51:25 UTC; Windows job on `windows-latest`
13:51:28→13:57:32 UTC); CI runs on `d7564c3` (`51072104157`, `51072092479`)
both success (prior `b81cc8b` `51055441692` success). Live `latest.json` reports
`version: "1.0.1"`, `pub_date: "2026-12-22T13:57:03.833Z"`, 3,898 B, SHA-256
`5230afc3f122642e6b75aa766fdcb25bbab00399ac1ed3df819f7cc0c7a826b1`, all six
platform entries; all nine asset sizes/SHA-256 are in
[release-notes-1.0.md](release-notes-1.0.md#install). The **published**
`Fetchly_1.0.1_amd64.AppImage` passed a packaged loopback HTTP server smoke
(sha256 matched; listener `127.0.0.1:33619`, `GET /` 200 strict-CSP HTML, WASM
`200 application/wasm` 106,839,798 B, logging initialized; test process
stopped/temp cleaned, existing v1.0.0 app untouched). Real packaged Linux
WebView playback retest, real `1.0.1` AppImage UI download, clean-machine
Windows/Ubuntu QA, and installed updater e2e `1.0.0` → `1.0.1` remain **NOT
RUN** until actually executed (T-706 `🔄 In progress`, Gate G7 open).

---

## 1. Critical Flow Matrix

| # | Scenario | Steps / expected result | Automated evidence (offline) | Windows status | Linux status | Notes / defects |
|---|---|---|---|---|---|---|
| C1 | **Play a video (Watch / official embed)** | Open `#/watch/jNQXAC9IVRw` (or paste a YouTube watch URL). Metadata loads (title/channel/duration/status); the official `https://www.youtube.com/embed/...` iframe is embedded via the postMessage bridge; play/pause/seek/mute update the UI; no stream URLs are extracted; "Open on YouTube" uses the validated opener scope; invalid/unavailable/live/scheduled states are explained. | `src-tauri/tests/youtube_metadata.rs` (7); `src-tauri/src/app/commands/youtube.rs` tests; UI `src/features/player/bridge.rs` (`decode_incoming_message_rejects_untrusted_origins_and_sources`, `session_load_transitions_reset_state_and_validate_ids`, `session_applies_playback_state_and_info_events`, `session_surfaces_embed_errors_and_gates_controls_until_reload`); `src/features/watch/video_info.rs` state-machine tests; `src-tauri/tests/csp_config.rs::production_csp_is_strict_and_allows_the_official_embed`; `src-tauri/tests/loopback_config.rs` (6: strict `127.0.0.1` origin, ephemeral port, runtime app URL/window config, capability permission parity, exact-origin URL scope); UI `src/features/player/bridge.rs::linux_loopback_http_origin_is_passed_to_the_embed_and_url_encoded`; local production-mode debug HTTP server smoke 2026-12-22 (`127.0.0.1:39841`, strict production CSP, WASM `200 application/wasm`); CDP mock smoke `/tmp/opencode/t205-smoke.mjs` (prior task record 38/38, local only). | **WIN NOT RUN** (T-703/T-706) | **AUTO PASS** (metadata/player bridge/state/CSP); **REAL-ENGINE PASS** (metadata); **GUI NOT RUN** (T-703/T-706) | Real metadata check (`jNQXAC9IVRw`, Available, heights `[240, 144]`, audio-only available) passed — see §4. Live YouTube playback in the real packaged Linux WebView **not run** yet: `1.0.0` Linux used `tauri://localhost`, rejected by YouTube with error 153 (D-012); published `1.0.1` implements a genuine loopback HTTP origin (`http://127.0.0.1:<port>`, `tauri-plugin-localhost` 2.4.0, resolving Open Decision #6) with automated config tests, local debug-server smoke, and a packaged `1.0.1` AppImage loopback HTTP server smoke (200 strict-CSP HTML + WASM 200) passing, but the real packaged Linux playback retest (and Windows WebView2 playback) remains **NOT RUN** manual QA. Error 153 still has a dedicated understandable error state (no spoofing). |
| C2 | **Search** | Home page: enter a non-URL query (e.g. `me at the zoo`) → loading skeleton → results grid (`youtube_search`, limit default 10) with title/channel/duration and strict `i.ytimg.com` thumbnails; empty query inline validation; Cancel/Retry/stale-response ignore; invalid IDs dropped; pasted URLs route to Watch/Playlist, invalid URL shows inline error and never falls back to search. | `src-tauri/tests/search.rs` (8: fake engine results/limit/validation/failure/timeout/cancel); `crates/shared` media/search DTO tests; UI `src/features/home/state.rs` tests (`start_trims_rejects_empty_and_supersedes_previous_requests`, `stale_results_never_overwrite_a_newer_search`, `cancel_invalidates_the_in_flight_request_and_ignores_late_results`, `invalid_video_ids_are_dropped_before_rendering_results`, `error_then_retry_uses_a_new_generation_and_ignores_old_responses`, `search_error_copy_is_search_specific`); `src/app/router.rs` tests; `src-tauri/src/adapters/process_runner.rs` 19 unit tests (`sanitized_engine_env` AppImage env/PATH sanitization + non-AppImage pass-through); CDP mock `/tmp/opencode/t208-smoke.mjs` (prior task record 63/63, local only). | **WIN NOT RUN** (T-703/T-706) | **AUTO PASS**; **REAL-ENGINE PASS** (search); **GUI NOT RUN** | Real search `me at the zoo` with limit 3 returned 3 results, first `jNQXAC9IVRw` — see §4 (host environment, not AppImage). Search UI against live network in a real WebView remains manual T-703/T-706. The `1.0.1` AppImage environment sanitization fixes external engine startup under AppImage (`engine_process_failed` from inherited `PYTHONHOME`/`LD_LIBRARY_PATH`/mount `PATH`); real AppImage search/download retest on the packaged `1.0.1` remains **NOT RUN**. |
| C3 | **Single download** | Watch page → Download dialog (six presets with availability/reasons, safe destination basename + filename preview, duplicate warning) → Start sends only `{ videoIdOrUrl, preset }` → job `Queued → Running (progress/muxing) → Completed`; final file exists inside configured root with exact bytes and no `.part`; completed job persists and is listed; duplicate active/completed-with-file blocked; safe error codes + Settings/Downloads links on failures. | `src-tauri/tests/single_download_flow.rs` (6); `src-tauri/tests/e2e_flows.rs::single_download_library_media_streaming_and_delete_flow`; `src-tauri/tests/download_ipc.rs` (4); `src-tauri/tests/download_manager.rs` (15); `src-tauri/tests/download_engine.rs` (7); `src-tauri/tests/output_planner.rs` (4); UI `src/features/watch/download_dialog.rs` tests (`injected_starter_receives_video_id_and_preset_only`, `duplicate_warning_prioritizes_active_jobs_and_ignores_failed_or_canceled`, `start_error_copy_maps_engine_missing_duplicate_and_generic_errors_safely`, `expected_file_name_*`, `destination_folder_name_never_exposes_full_paths`); `src/features/downloads/{store,format}.rs` tests; `src-tauri/src/adapters/process_runner.rs` 19 unit tests (AppImage env sanitization); captured AppImage env reproduction (`yt-dlp --version`/`ffmpeg -version` exit 1 before, exit 0 after sanitization, 2026-12-22); adapted CDP smokes `/tmp/opencode/t607-t308-smoke.mjs` 13/13 and `/tmp/opencode/t607-t306-smoke.mjs` 46/46 (current run). | **WIN NOT RUN** (T-703/T-706) | **AUTO PASS**; **REAL-ENGINE PASS** (service-level 360p single download); **GUI NOT RUN** | Real-engine service check on host env: `jNQXAC9IVRw` 360p Completed in 3.03 s, `Me at the zoo [jNQXAC9IVRw].mp4` 744,378 B, no `.part`, indexed in library, duplicate/UI not clicked — see §4. `1.0.0` AppImage failed external engine probes/downloads as `engine_process_failed` (“download engine stopped unexpectedly”) due to inherited AppImage env; `1.0.1` sanitizes engine child env and reproduction passes (published 2026-12-22), but a real `1.0.1` AppImage UI download remains **NOT RUN**. Real dialog/UI clicks in Tauri/WebView remain manual. |
| C4 | **Full playlist download** | Open `#/playlist/PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz` (or playlist/watch+list URL); panel shows entries/current highlight; "Download all" opens preview with quality selection; `playlist_plan` dry-run shows planned/skipped counts + all skip reasons (unavailable/deleted/active/library/completed/duplicate) without writes; Start calls `download_start_playlist` with only playlist ID/URL + preset; jobs are grouped, numbered `NNN - Title [id]` inside `<Playlist title> [<playlist_id>]`; group summary counters/progress update; completed entries index into library; all-skipped groups persist metadata/emit summary without jobs. | `src-tauri/tests/playlist_download.rs` (12: `five_item_playlist_with_one_failure_completes_others_and_skips_unavailable`, `transaction_integrity_rolls_back_partial_batches_and_metadata`, `all_skipped_selection_persists_group_metadata_and_emits_summary_without_jobs`, `summary_events_throttle_progress_and_end_with_real_counts`, `app_state_command_helpers_run_playlist_flow_with_fake_engine_metadata`); `src-tauri/tests/playlist_planner.rs` (1); UI `src/features/watch/playlist_start_dialog.rs` (9), `src/features/downloads/playlist_group.rs` (5), `src/features/playlist/selection.rs` tests; CDP `/tmp/opencode/t403-smoke.mjs` 33/33 (current run); prior `/tmp/opencode/t207-smoke.mjs` 64/64 (local only). | **WIN NOT RUN** (T-703/T-706) | **AUTO PASS**; **REAL-ENGINE PASS** (real playlist metadata 367 entries); real full-playlist download **NOT RUN**; **GUI NOT RUN** | Real metadata fetch for `PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz` returned "Public Domain Short Films", 367 entries — see §4. Full real playlist download was skipped intentionally (size/time); partial-selection real check passed (C5). |
| C5 | **Partial playlist download** | Select a subset of entries (original 1-based indexes preserved even with gaps) or "Download selected"; preview reflects selection; Start creates jobs only for selected available entries with original numbering; active/library/completed duplicates, unavailable entries and duplicates inside the selection are skipped with reasons; `playlist_plan` is read-only; files land inside the playlist folder; library query preserves playlist ID/index; conflict-safe numbering/alternation preserves existing files. | `src-tauri/tests/playlist_download.rs::partial_selection_keeps_gaps_and_skips_active_completed_library_duplicate_unavailable`, `playlist_job_conflict_planning_uses_numbered_template_and_preserves_existing_files`; `src-tauri/tests/playlist_planner.rs::playlist_plan_preview_skips_duplicates_existing_items_and_never_modifies_state`; `src-tauri/tests/library_service.rs::playlist_completion_preserves_metadata_and_supports_search_filter_and_order`; UI `playlist/selection.rs::download_requests_preserve_order_and_exclude_unavailable_entries`, `playlist_start_dialog.rs::preview_selection_validation_handles_empty_zero_invalid_playlist_and_all`, `start_targets_map_panel_modes_to_original_indexes_or_whole_playlist`; CDP `/tmp/opencode/t403-smoke.mjs` 33/33. | **WIN NOT RUN** (T-703/T-706) | **AUTO PASS**; **REAL-ENGINE PASS** (partial selection index 259); **GUI NOT RUN** | Real check: selected playlist index 259 (`blMZYwvzACY`, 1906 short film, 30 s) at 360p → Completed in 7.95 s, `259 - L'Anarchie chez Guignol (1906) [blMZYwvzACY].mp4` 1,292,309 B, summary `total=1 completed=1 failed=0 skipped=0 progress=1.0`, library row retained playlist ID/index 259 — see §4. |
| C6 | **Partial failure + retry** | One playlist item or single job fails (private/network/etc.) → safe `ErrorCode` persisted/emitted with no raw stderr/paths, failing item leaves no final file or `.part`, other playlist items still complete, summary shows partial counts/progress; "Retry failed" retries only failed items while `retryCount < 3`, recovering without re-running completed items, and updates summary/final files; retry beyond bound is rejected/tolerated safely; single failed job retry recovers. | `src-tauri/tests/playlist_download.rs::five_item_playlist_with_one_failure_completes_others_and_skips_unavailable`, `group_retry_failed_retries_only_failed_items_within_the_retry_bound`; `src-tauri/tests/e2e_flows.rs::playlist_partial_failure_retry_failed_recovers_to_complete_summary`; `src-tauri/tests/single_download_flow.rs::failure_is_persisted_safely_cleans_partials_and_retry_recovers`, `retries_are_bounded_and_persist_safe_failure_state`; `src-tauri/tests/error_taxonomy.rs` (4); UI `src/features/downloads/format.rs` error-copy tests, `playlist_group.rs` retry availability tests. | **WIN NOT RUN** (T-703/T-706) | **AUTO PASS**; real-engine failure injection **NOT RUN**; **GUI NOT RUN** | Offline fake-engine coverage includes partial failure + recovery, partial `.part` cleanup, safe error codes and bounded retry. No real failing video/network fault was injected in the live check (non-destructive constraint). |
| C7 | **Cancel / resume (and pause / startup reconciliation)** | Pause running job → process tree terminated, `.part` kept, job Paused with safe reason; Resume → same destination/template with `--continue`, completes and removes `.part`. Cancel running/queued/paused → process tree killed, job-owned `.part`/fragments/sidecars removed, unrelated files/other jobs preserved, no later progress events, Canceled with safe reason; retry/recancel semantics. Restart/graceful shutdown → running jobs reconciled to Paused with no events/auto-start; queued/paused preserved; explicit resume works; corrupt/zero-byte partial handled safely. | `src-tauri/tests/single_download_flow.rs::cancel_kills_process_tree_removes_job_partials_and_can_retry`; `src-tauri/tests/download_manager.rs` (15, incl. `pause_keeps_partial_files_and_resume_continues_to_completion`, `cancel_running_job_kills_process_removes_job_partials_and_is_idempotent`, `cancel_from_queued_and_paused_states_removes_partial_files`, `retry_is_bounded_and_recovers_failed_and_canceled_jobs`, `shutdown_pauses_active_jobs_and_terminates_processes_without_auto_starting_queued`); `src-tauri/tests/resume_reconciliation.rs` (5 incl. hard-crash SIGKILL + `--continue`); `src-tauri/tests/e2e_flows.rs::pause_resume_and_cancel_flows_through_download_command_helpers`; `src-tauri/tests/playlist_download.rs::group_pause_and_resume_control_running_and_queued_items`, `group_cancel_cancels_running_queued_and_paused_items_without_orphans`; UI downloads store/action tests; adapted CDP T-306 46/46 and T-308 13/13. | **WIN NOT RUN** (T-703/T-706) | **AUTO PASS**; real-engine pause/resume/cancel **NOT RUN** in T-702; **GUI NOT RUN** | Bootless fake-engine PID checks verify process-tree termination on Linux. Real `yt-dlp`/FFmpeg cancellation was verified in the T-003/T-004 PoC and fault-path harnesses; real packaged app cancel/resume UI remains T-703/T-706 manual. |
| C8 | **Library + local playback (record-ID media, Range)** | After completion, Library lists/search/filters indexed item with safe metadata (no paths), shows stored playlist titles (ID fallback) in the filter and card/player badges, and wraps long badges inside cards; Play resolves the URL via core `library_media_url`: Linux `http://127.0.0.1:<port>/media/<token>/item/<id>` loopback HTTP, Windows `http://fetchly-media.localhost/item/<id>`, other Unix `fetchly-media://localhost/item/<id>`; GET/HEAD and single `Range` requests return 200/206 (416 for invalid ranges) with correct MIME/length; seeking works; missing/error states explained; player keyboard shortcuts work; CSP allows only local media sources (including `http://127.0.0.1:*` for the Linux media endpoint); tampered/outside/symlink paths rejected without leaks. | `src-tauri/tests/library_service.rs` (6); `src-tauri/tests/media_protocol.rs` (13: `get_and_head_serve_exact_bytes_with_safe_headers`, `range_requests_return_partial_content_with_exact_headers`, `invalid_or_unsatisfiable_ranges_return_416`, `content_type_is_derived_from_extension`, `tampered_or_outside_paths_are_forbidden_without_leaking_paths`, `unknown_missing_and_removed_items_return_404`, `non_get_head_methods_return_405_with_allow_header`, `large_file_range_reads_only_requested_bytes`, ...); `src-tauri/tests/e2e_flows.rs::single_download_library_media_streaming_and_delete_flow`; UI `src/features/library/filter.rs` tests, `src/features/library/player.rs` tests (`resolve_player_item_handles_ready_missing_not_found_and_invalid_id`, `playback_state_reducer_tracks_metadata_time_events_and_seek`, `rejected_play_promise_clears_playing_and_recovers_on_play_event`, `playback_state_and_error_variants_do_not_leak_paths_or_raw_details`); CDP `/tmp/opencode/t504-smoke.mjs` 23/23; D-072 library CDP `/tmp/opencode/library-fix-smoke.mjs` 10/10 (Arabic RTL, select height 40px, playlist titles, badge inside card, `library_media_url` video src); D-073 lib tests 11 `media_protocol` (including real loopback HTTP wire Range/HEAD/host rejection) + WebKitGTK Python probe playing H.264 over cross-origin loopback HTTP with `media-src 'self' http://127.0.0.1:*`. | **WIN NOT RUN** (Windows protocol mapping unit-tested only; T-703/T-706) | **AUTO PASS** (service + media protocol + UI logic); **REAL-ENGINE PASS** (media GET/HEAD path service-level); **GUI NOT RUN** (WebKitGTK HTTP `<video>` probe passed; full packaged GUI remains T-703/T-706) | Real check: library row 744,378 B; media GET 200 exact 744,378 bytes; `Range: bytes=0-15` → 206 `bytes 0-15/744378` len 16; delete made media URL 404 — see §4. Actual packaged `<video>` playback/seeking/fullscreen/MP4/M4A/WebM in Tauri WebView remains T-703/T-706 manual; D-073 verified WebKitGTK HTTP media playback in isolation. |
| C9 | **Delete (library record / file)** | Library Delete opens a confirmation modal distinguishing "delete file + record" vs cancel, permanent-deletion warning, missing-file copy; confirm calls `library_delete(itemId, deleteFile=true)`; verified file+record removed; record-only deletion keeps file; missing file removes record; outside-root/tampered/symlink/directory targets rejected without deletion; permission/database failures keep record consistent; local media URL returns 404 afterwards; no paths leaked in errors/logs. | `src-tauri/tests/library_files.rs` (10: `delete_with_file_removes_only_verified_file_and_record`, `delete_without_file_removes_only_record_and_keeps_file`, `delete_missing_file_or_missing_root_removes_record_and_succeeds`, `delete_rejects_outside_tampered_and_symlink_paths_keeping_targets_and_records`, `delete_permission_denied_keeps_file_and_record`, `delete_database_failure_after_file_removal_marks_record_missing`, ...); `src-tauri/tests/e2e_flows.rs::single_download_library_media_streaming_and_delete_flow`; UI `src/features/library/filter.rs::delete_dialog_copy_distinguishes_available_and_missing_items`, `pending_actions_track_reveal_and_delete_per_item`; library service verify/removal tests. | **WIN NOT RUN** (T-703/T-706) | **AUTO PASS**; **REAL-ENGINE PASS** (delete service-level); **GUI NOT RUN** | Real check deleted verified file + record via `library_delete` helper and confirmed library empty — see §4. Confirmation modal UI/click and OS-level permission behavior remain manual. |
| C10 | **Settings changes (quality, concurrency, language, theme, paths, notifications)** | Open Settings: General (language EN/AR, theme system/light/dark), Downloads (folder picker/reset, default quality 6 presets, concurrency 1–3, notifications toggle), Engines (custom yt-dlp/FFmpeg paths, engine status cards, refresh). Invalid values rejected atomically with safe field errors; Save sends only changed fields, applies theme/language/RTL/concurrency immediately, persists across restart; download root drives new jobs; engine status reflects custom paths; notifications off suppresses OS notifications while toasts remain; picker uses minimal dialog capability. | `src-tauri/tests/settings_service.rs` (4); `src-tauri/tests/e2e_flows.rs::settings_update_persists_and_drives_engines_notifications_and_paths`; `src-tauri/tests/e2e_flows.rs::missing_engines_fail_safely_and_audio_only_works_without_ffmpeg` (engine status Available/Missing); `src-tauri/tests/engine_manager.rs` (7); `src-tauri/tests/notification_service.rs` (1) + notification unit tests; `src-tauri/tests/playlist_download.rs::playlist_jobs_honor_the_global_concurrency_limit_from_settings`; `src-tauri/tests/download_manager.rs::active_downloads_never_exceed_the_configured_concurrency_limit`, `uses_effective_download_root_when_dest_dir_is_omitted_and_creates_it_lazily`; UI `src/features/settings/form.rs` tests, `page.rs` 2 tests; `src/ipc` settings tests; adapted CDP `/tmp/opencode/t607-t602-smoke.mjs` 50/50 (Settings EN/AR + persistence); legacy T-601 CDP script 32/32 recorded in T-601 (its old English-notice assertion is superseded by live Arabic switch in T-602). | **WIN NOT RUN** (T-703/T-706) | **AUTO PASS**; **REAL-ENGINE PASS** (engine status + download root); **GUI NOT RUN** | Real check: engine cards data (yt-dlp 2026.12.12 Available, FFmpeg 8.1.3 Available) and configured download root used — see §4. Real Tauri folder/file pickers (`dialog:allow-open`), OS notifications toggle, instant theme/language repaint and settings page clicks remain T-703/T-706 manual. |
| C11 | **Embed-disabled video** | Open Watch for a video whose owner disabled embedding (YouTube player error 101/150): player shows an understandable embed-error state with "Open on YouTube" action; no playback bypass; switching to a playable video clears the error; Download availability still follows metadata rules (live/scheduled/unavailable/zero-format disabled with explanation). | UI `src/features/player/bridge.rs` (`maps_player_error_codes_to_kinds_keys_and_actions`, `session_surfaces_embed_errors_and_gates_controls_until_reload`, `session_handles_timeout_and_ignores_events_without_active_video`, `decode_incoming_message_rejects_untrusted_origins_and_sources`); `src/features/watch/video_info.rs::download_button_explains_every_disabled_state`; `src-tauri/tests/csp_config.rs::opener_url_scope_matches_only_canonical_youtube_watch_urls`; CDP mock `/tmp/opencode/t205-smoke.mjs` (prior task record 38/38 including error 150 + actions), `/tmp/opencode/t307-smoke.mjs` (prior record 55/55). | **WIN NOT RUN** (T-703/T-706) | **AUTO PASS** (bridge/state/CSP/mock); real embed-disabled video GUI **NOT RUN**; **GUI NOT RUN** | No real YouTube embed-disabled video was exercised in a real WebView here. Error 150/101 maps to `EmbeddingDisabled`; error 153 maps to a distinct origin-configuration error, not conflated. Linux production `1.0.1` uses a genuine loopback HTTP origin (resolving Open Decision #6 by implementation; automated config/bridge tests + local debug-server smoke pass); real packaged playback retest remains **NOT RUN**. |
| C12 | **Missing engine** | Fresh machine without yt-dlp/FFmpeg: Settings engine cards show Missing with guidance/Settings link; starting a download still creates a safely failed job (`EngineNotInstalled`, or `FfmpegNotInstalled` for video presets when FFmpeg is missing) with no final/partial file, no raw paths/stderr, and retry/settings guidance; audio-only M4A works without FFmpeg when yt-dlp is available; engine refresh probes versions safely. | `src-tauri/tests/e2e_flows.rs::missing_engines_fail_safely_and_audio_only_works_without_ffmpeg`; `src-tauri/tests/download_manager.rs::missing_yt_dlp_fails_job_with_safe_code_without_spawning_engine`; `src-tauri/tests/engine_manager.rs` (7); `src-tauri/tests/error_taxonomy.rs` (4); UI `src/features/watch/download_dialog.rs::start_error_copy_maps_engine_missing_duplicate_and_generic_errors_safely`; `src/features/settings/form.rs::engine_cards_cover_states_versions_warnings_and_never_echo_unknown_keys`. | **WIN NOT RUN** (T-703/T-706) | **AUTO PASS** (missing paths/offline); **REAL-ENGINE** missing-install manual **NOT RUN**; **GUI NOT RUN** | Offline test simulates missing `yt-dlp`/`FFmpeg` via absolute nonexistent custom paths. Real packaged Windows/Linux missing-engine installation check is an explicit T-703/T-704/T-706 manual step. |

---

## 2. Supplementary Product Flow Matrix

| # | Scenario | Steps / expected result | Automated evidence (offline) | Windows status | Linux status | Notes / defects |
|---|---|---|---|---|---|---|
| S1 | **Startup/restart reconciliation & no auto-start** | Persisted `running` job becomes `paused` at startup with no events and no engine spawn; queued/paused/completed/failed/canceled preserved; app never auto-starts downloads; graceful exit interrupts active jobs to paused keeping `.part`/plan; explicit resume continues; queue/concurrency persisted across `AppState` restart. | `src-tauri/tests/resume_reconciliation.rs` (5: `startup_reconciliation_pauses_running_jobs_without_events_or_auto_start`, `shutdown_then_reinit_keeps_partial_paused_and_explicit_resume_completes_same_plan`, `corrupt_partial_resume_and_failed_resume_restart_safely_without_touching_unrelated_files`, `cancel_cleanup_removes_tracked_fragments_and_preserves_other_jobs_and_playlist_peers`, `hard_crash_running_job_reconciles_paused_and_explicit_resume_uses_continue`); `src-tauri/tests/single_download_flow.rs::completed_flow_persists_across_restart_without_auto_start`; `src-tauri/tests/download_manager.rs` shutdown/restart tests; `src-tauri/tests/e2e_flows.rs::settings_update_persists_and_drives_engines_notifications_and_paths` restart check. | **WIN NOT RUN** (T-703/T-706) | **AUTO PASS**; **GUI NOT RUN** | Tauri `RunEvent::Exit` shutdown wiring is compiled but real window-close/exit flow is manual. |
| S2 | **Duplicate prevention, conflict-safe naming & path safety** | Active duplicate rejected (`video: already has an active download`); completed duplicate with existing file rejected (`video: already in library`); missing completed file allows re-download; user existing files preserved via `(2)` alternation; Windows/Linux sanitization (forbidden chars, reserved names, bidi/controls, Unicode/emoji, length hash); paths confined inside download root; `.part` ignored for conflicts; planner never overwrites user files. | `src-tauri/tests/single_download_flow.rs::duplicate_prevention_blocks_active_and_completed_but_allows_missing_file_redownload`; `src-tauri/tests/output_planner.rs` (4: `duplicate_check_reads_repositories_and_existing_files`, `planner_and_fake_engine_avoid_conflicts_and_write_inside_planned_folders`, `download_manager_blocks_duplicates_and_allows_redownload_when_file_is_missing`, `download_manager_avoids_overwriting_existing_user_file`); `src-tauri/tests/playlist_download.rs::playlist_job_conflict_planning_uses_numbered_template_and_preserves_existing_files`; `src-tauri/src/services/output_planner.rs` unit tests; UI `watch/download_dialog.rs` expected-name/destination tests. | **WIN NOT RUN** (Windows-specific reserved name rules unit-tested only; real FS/Tauri manual T-703/T-706) | **AUTO PASS**; **GUI NOT RUN** | Windows path sanitization is unit-tested but actual NTFS/long-path behavior remains Windows manual QA. |
| S3 | **URL routing, watch URL bar & playlist navigation** | Hash routes `#/`, `#/watch/<id>?list=`, `#/playlist/<id>`, `#/downloads`, `#/library`, `#/settings`, `#/about` parse/tolerate aliases; pasted URLs validate via `parse_youtube_url` and navigate reload-free; invalid URLs show inline errors; playlist selection/current highlight/prev-next link to Watch and preserve list context. | `src/app/router.rs` tests; `src/features/watch/video_info.rs` URL formatting tests; `src/features/home/state.rs` tests; `src/features/playlist/selection.rs` tests (`selection_is_keyed_by_playlist_id_and_prunes_stale_entries`, `first_playable_entry_skips_unavailable_and_invalid_ids`, `entry_navigation_requires_playable_entry_and_valid_playlist_id`); `src/features/playlist/panel.rs` tests; `src-tauri/tests/playlist_metadata.rs` (7); CDP prior T-206/T-207/T-208 records (local only). | **WIN NOT RUN** (T-703/T-706) | **AUTO PASS**; **REAL-ENGINE PASS** (video + playlist metadata); **GUI NOT RUN** | Real playlist metadata fetch and video metadata fetch passed — see §4. |
| S4 | **Arabic/English i18n, RTL & themes** | UI defaults Arabic RTL and switches EN/AR live; all 545 dictionary keys exist in both languages; error codes/actions localized; locale-aware bytes/speed/ETA/date formatting; logical CSS properties mirror layout; light/dark/system themes applied immediately and persisted; no inline styles. | `src/i18n/mod.rs` (7 tests incl. exhaustive key coverage, error catalog, locale formatting); `src/features/library/filter.rs` locale tests; `src/features/downloads/format.rs::formatting_helpers_are_locale_aware_for_arabic`; `src/features/settings/page.rs` tests; adapted CDP `/tmp/opencode/t607-t602-smoke.mjs` 50/50; `/tmp/opencode/t603-smoke.mjs` 65/65 (RTL/contrast/focus); `/tmp/opencode/t607-t306-smoke.mjs` 46/46. | **WIN NOT RUN** (T-703/T-706) | **AUTO PASS**; **GUI NOT RUN** | Visual Arabic typography/RTL rendering and theme contrast on real WebKitGTK/WebView2 remain manual T-703/T-706. |
| S5 | **Keyboard shortcuts & accessibility** | Watch and Library players: Space play/pause, ArrowLeft/Right ±5 s, M mute, ignored in editable/control/modifier/IME contexts and when not ready; dialogs trap focus, close on Escape, restore focus, backdrop click closes when allowed; ARIA labels/roles/tabs/progressbar; `prefers-reduced-motion` respected; visible focus rings. | UI `src/features/player/shortcuts.rs` (5 tests: `maps_all_shortcut_keys_and_ignores_unrelated_keys`, `ignores_editable_targets_modifiers_and_ime_composition`, `readiness_gates_each_action_for_active_ready_players_only`, `seek_helpers_clamp_to_known_duration_and_handle_invalid_values`, `shortcut_metadata_has_stable_ids_actions_and_scopes`); `src/features/library/player.rs` tests; modal/dialog tests; `/tmp/opencode/t603-smoke.mjs` 65/65. | **WIN NOT RUN** (T-703/T-706) | **AUTO PASS**; **GUI NOT RUN** | Real WebView keyboard/IME/screen-reader behavior remains T-703/T-706 manual. See `docs/keyboard-shortcuts.md`. |
| S6 | **Notifications & completion status** | Single-video started (toast only), completed/failed produce toast + system notification (when enabled), no per-progress notifications, dedupe/stateful terminal suppression; playlist items suppressed and one aggregated summary per cycle (partial/failure/success); `notificationsEnabled=false` suppresses OS only while toasts remain; titles/IDs/error codes sanitized; permission denial non-fatal; taps navigate safely. | `src-tauri/src/services/notification_service.rs` unit tests + `src-tauri/tests/notification_service.rs` (1 integration); UI `src/components/toast.rs` tests (6); `src/ipc` notification payload tests; CDP `/tmp/opencode/t604-smoke.mjs` 17/17 (current run). | **WIN NOT RUN** (T-703/T-706) | **AUTO PASS**; **GUI NOT RUN** | Real OS notification permission prompt, display, click-to-open navigation and denied-permission OS behavior remain T-703/T-706 manual (no real OS notification dispatch executed here). |
| S7 | **About & diagnostics** | About page shows app/version/description/engine cards (paths dropped)/system info/safe diagnostics report; Copy diagnostics uses Clipboard API with manual fallback; Open logs folder and five allowlisted local documents only; paths/usernames/secrets/URLs/control chars scrubbed; bounded report ≤4096 chars. | `src-tauri/src/app/commands/diagnostics.rs` unit tests (sanitize/bound/allowlist/report/open helpers, `collect_diagnostics_uses_injected_platform_and_omits_engine_paths`); `crates/shared/src/diagnostics.rs` tests; UI `src/features/about/logic.rs` tests; `src/ipc` diagnostics tests; CDP `/tmp/opencode/t605-smoke.mjs` 19/19 (current run). | **WIN NOT RUN** (T-703/T-706) | **AUTO PASS**; **GUI NOT RUN** | Real clipboard write, OS file-manager logs open and document opener interactions remain T-703/T-706 manual. |
| S8 | **Rotating local logging & sanitized logs** | Logs stored under app logs dir as `fetchly.log`/`.1`/`.2`, bounded 3 × 1 MiB, synchronous rotation, oversized records truncated; startup logging initialized before `AppState`, fallback to stderr when unwritable without path leak; default info filter + bounded `RUST_LOG`; structured sanitized fields only, no raw stderr/paths/secrets. | `src-tauri/tests/logging.rs` (4: file subscriber structured/safe, rotation bounds, unwritable fallback, idempotent init); `src-tauri/src/app/logging.rs` unit tests; `src-tauri/tests/error_taxonomy.rs::sanitized_log_summaries_contain_no_raw_stderr`; documentation in `docs/logging.md`. | **WIN NOT RUN** (T-703/T-706) | **AUTO PASS**; real logs-dir manual **NOT RUN** | Real app log directory/rotation during long packaged sessions and Open logs folder remain manual T-703/T-706. |
| S9 | **Error taxonomy & user-facing safe messages** | Unified context-aware classifier maps all 20 sanitized stderr fixtures, exit code 130 → Canceled, IO/process errors safely; `ApiError` JSON unchanged; `ErrorCode` metadata/retryable/action keys stable; EN/AR catalog covers all 29 codes + 12 actions; restricted/private/sign-in copy states unsupported/no bypass; UI never shows raw stderr/paths/details. | `src-tauri/src/errors/classify.rs` unit tests (9); `src-tauri/tests/error_taxonomy.rs` (4: all fixtures per context, sanitized fixtures, API metadata completeness, safe log summaries); `crates/shared/src/error.rs` tests; UI `src/i18n/mod.rs` error tests; `src/features/downloads/format.rs` error copy tests; dialog error-copy tests. | **WIN NOT RUN** (T-703/T-706) | **AUTO PASS**; **GUI NOT RUN** | Real failure UI/notification copy in Tauri WebView + RTL Arabic error rendering remains T-703/T-706 manual. |
| S10 | **Performance & responsiveness** | Progress coalescing (50 ms) and immediate state/summary ordering; per-job entry signals avoid full-list re-renders; 50-item incremental rendering for Library/playlist panel/group entries; lightweight filtering; documented CDP before/after benchmarks. | T-607 UI store/model tests (progress coalescing/ordering, chunk window math, signal lazy sync); `src/features/downloads/store.rs`, `playlist_group.rs`, `library/filter.rs` tests; docs/performance.md benchmarks; adapted CDP smokes `t607-t306` 46/46, `t607-t308` 13/13, `t607-t602` 50/50. | **WIN NOT RUN** (T-703/T-706) | **AUTO PASS**; real low-end device perf **NOT RUN** | Benchmarks are headless Chrome/CDP against mocked IPC on this Linux host; real WebView2/WebKitGTK performance remains manual. |
| S11 | **Security, CSP, capabilities & path containment** | Production CSP allows only official YouTube frame (`frame-src https://www.youtube.com`), `i.ytimg.com` images, local `fetchly-media` media plus `http://127.0.0.1:*` for the Linux loopback media endpoint (no broad wildcard), self scripts/WASM; no wildcard/unsafe-eval; least-privilege capabilities (`core:default`, dialog open only, five notification permissions, scoped YouTube opener only); no UI paths/raw engine options; local media only library records (custom protocol or tokenized loopback HTTP with exact Host header); planner/preview no side effects. | `src-tauri/tests/csp_config.rs` (4: production CSP, dev CSP, least-privilege capability test, opener URL scope glob); `src-tauri/tests/media_protocol.rs` (13); `src-tauri/tests/library_files.rs` (10); `src-tauri/tests/playlist_planner.rs::playlist_plan_preview_skips_duplicates_existing_items_and_never_modifies_state`; `src-tauri/tests/download_ipc.rs::invalid_start_inputs_and_job_ids_are_rejected_before_side_effects`; `src/ipc/mod.rs::decode_error_json_never_leaks_transport_or_unknown_error_text`. | **WIN NOT RUN** (T-703/T-706) | **AUTO PASS** | Validated statically/unit/integration; real Tauri capability enforcement in packaged builds is part of T-703/T-704 smoke. |
| S12 | **Packaging install / launch / uninstall** | Build and install Windows/Linux package on a clean environment; launch app; verify version/metadata, missing/present engine handling, playback, short download, library, settings, uninstall/cleanup; record signing/SmartScreen notes. | **T-704:** `.deb` and AppImage built with `cargo tauri build --bundles deb` / `--bundles appimage --ci` and inspected (`ar`/`tar`/`--appimage-extract`/`desktop-file-validate` + bundled-doc resource resolution); exact artifacts/sizes/SHA-256 and findings in §8. Clean-machine install/GUI not automated. **T-703:** `bundle.windows` config (WebView2 `downloadBootstrapper`, NSIS `currentUser` English/Arabic + icons, WiX `en-US` + pinned upgradeCode) parsed and validated against the Tauri config JSON schema, `cargo check`/`csp_config`/fmt/clippy/core tests, icon/resource checks, `cargo tauri inspect wix-upgrade-code` (§9). **v1.0.0 release:** `.github/workflows/release.yml` run `50962508337` success built/published signed Linux `.deb`/AppImage (Ubuntu 22.04 runner) + Windows NSIS/MSI (`windows-latest`, unsigned Authenticode) + live `latest.json`; exact sizes/SHA-256 in [release-notes-1.0.md](release-notes-1.0.md) and §8/§9. **v1.0.1 patch (published 2026-12-22):** local verification `loopback_config` 6/6, `process_runner` 19, `csp_config` 4/4, `updater_config` 5/5, local production-mode debug server smoke (`127.0.0.1:39841`, strict CSP/WASM 200), captured AppImage env reproduction (sanitized `yt-dlp`/`ffmpeg` pass); published via release workflow run `51072104013` success (Linux `ubuntu-22.04` 13:40:47→13:51:25 UTC, Windows `windows-latest` 13:51:28→13:57:32 UTC), GitHub Release https://github.com/samirammar/Fetchly/releases/tag/v1.0.1 (published `2026-12-22T13:51:00Z`, annotated tag `v1.0.1` → `d7564c34`), live `latest.json` `version: "1.0.1"` (`pub_date` `2026-12-22T13:57:03.833Z`, 3,898 B, SHA-256 `5230afc3…826b1`, 6 platform entries), all 9 asset sizes/SHA-256 in [release-notes-1.0.md](release-notes-1.0.md); packaged AppImage loopback HTTP server smoke PASS (sha256 matched, listener `127.0.0.1:33619`, 200 strict-CSP HTML, WASM 200 106,839,798 B); see §8. | **WIN PACKAGE PUBLISHED** — Windows v1.0.1 NSIS/MSI built/published 2026-12-22 via release workflow run `51072104013` (unsigned Authenticode) plus historical v1.0.0; clean install/launch/uninstall **NOT RUN** (§9) | **PACKAGE PUBLISHED** — Linux v1.0.1 `.deb` + AppImage built on Ubuntu 22.04 runner and published (supersedes historical v1.0.0 Linux packages with the loopback origin + AppImage env fixes); packaged AppImage loopback HTTP server smoke PASS; clean Ubuntu install/launch/real playback/core flow **NOT RUN** (§8) | T-704 local Fedora 44 `0.1.0` artifacts require glibc 2.39; published v1.0.0/v1.0.1 Linux packages were built on Ubuntu 22.04 (glibc 2.35) resolving that caveat, and v1.0.1 includes the two Linux defect fixes. Windows config validated statically (T-703) and v1.0.0/v1.0.1 installers built/published unsigned; Windows runtime/clean-machine QA, real packaged Linux WebView playback/UI download retest, installed updater e2e `1.0.0` → `1.0.1`, and Authenticode signing decision still pending before T-706/G7 closure (§9). See §8/§9. |

---

## 3. E2E Automation Attempt & Headless Smoke Notes

- **WebDriver/tauri-driver attempt:** `WebKitWebDriver` is present on the host, but
  `tauri-driver` is **not installed** (`which tauri-driver` failed;
  `cargo tauri-driver --version` → `error: no such command: tauri-driver`; no cached
  `tauri-driver` crate). Installing/building and driving a real Tauri WebView was judged
  too heavy/fragile for this headless environment and is not required by T-702's notes
  when setup is too heavy. **Conclusion:** no committed `e2e/` or `tests/e2e/` harness was
  added; real Tauri/WebView driver QA remains deferred to T-703/T-706/manual QA.
- **New offline end-to-end service/command tests (committed):**
  `src-tauri/tests/e2e_flows.rs` (5 tests) adds cross-task coverage:
  1. `single_download_library_media_streaming_and_delete_flow` — URL → single download →
     library indexing/search → `fetchly-media` GET/HEAD/Range 206 → delete file+record →
     media 404. 
  2. `playlist_partial_failure_retry_failed_recovers_to_complete_summary` — playlist URL →
     full playlist with one unavailable entry + one failing item → partial summary →
     `retry_failed_playlist` only failed item recovers → 3 final files/indexed library rows
     → summary progress 1.0.
  3. `pause_resume_and_cancel_flows_through_download_command_helpers` — pause keeps
     `.part`/kills PID, resume completes; cancel kills PID/removes job-owned partials/
     preserves unrelated files; retry completes.
  4. `settings_update_persists_and_drives_engines_notifications_and_paths` — validation
     rejection + settings persistence across `AppState` restart + notification toggle +
     download root change driving output location.
  5. `missing_engines_fail_safely_and_audio_only_works_without_ffmpeg` — missing
     yt-dlp/FFmpeg status + safe job failure (no paths/files) + `FfmpegNotInstalled`
     for video + audio-only success without FFmpeg.
- **Headless Chrome CDP mock smokes (not committed, local `/tmp/opencode`):** fresh runs
  on 2026-12-22 against the built `dist/` with mocked `window.__TAURI__`/YouTube iframe:
  - PASS: `t607-t306-smoke.mjs` 46/46, `t607-t308-smoke.mjs` 13/13,
    `t607-t602-smoke.mjs` 50/50 (T-607-adapted current flows),
    `t403-smoke.mjs` 33/33, `t504-smoke.mjs` 23/23, `t603-smoke.mjs` 65/65,
    `t604-smoke.mjs` 17/17, `t605-smoke.mjs` 19/19.
  - Legacy `t601-smoke.mjs` (written before T-602) fails at its old English-only
    success-notice assertion after the test switches the language to Arabic — an outdated
    script expectation, not a product defect (the run stops at that assertion). Older
    `t205..t208` scripts could not be
    re-run in this pass because their persistent Chrome profiles were singleton-locked;
    their UI components are covered by committed UI unit tests and prior task records.
  - These CDP smokes mock Tauri IPC/YouTube iframe; they are **not** a substitute for
    real Tauri/WebView playback/OS integration.
- **Process hygiene:** no lingering `fetchly-fake-engine`, `yt-dlp`, `ffmpeg` or
  test-launched Chrome processes after the runs. Temp directories were cleaned up.

---

## 4. Real-Engine Manual Check (Service-Level)

**Date:** 2026-12-22  
**Environment:** Linux Fedora 44, network reachable to YouTube, `yt-dlp 2026.12.12`,
`FFmpeg 8.1.3` discovered from `PATH`.  
**Method:** temporary ignored integration harness (deleted after the run; **no
internet-dependent test committed**) using the real `AppState` command/service helpers
(`read_engine_status`, `youtube_video_info`, `youtube_search`, `download_start_single`,
`download_start_playlist`, `list_library`, `handle_media_request`,
`delete_library_item`) with a temporary download root under `/tmp/opencode`
(cleaned up afterwards). Log kept locally at `/tmp/opencode/t702-real-engine.log`.

**Exact results:**

| Step | Result |
|---|---|
| Engine status | `yt-dlp` Available `2026.12.12`; `FFmpeg` Available `8.1.3`. |
| Video metadata (`jNQXAC9IVRw`) | `id=jNQXAC9IVRw`, title `"Me at the zoo"`, channel `jawed`, status `Available`, heights `[240, 144]`, `audio_only_available=true`. |
| Search (`me at the zoo`, limit 3) | 3 results; first `jNQXAC9IVRw` "Me at the zoo"; also `GhdweJXazLk`, `A1qrLO8KQiI`. |
| Single download (`jNQXAC9IVRw`, `360p`) | Completed in **3.03 s**; final file `Me at the zoo [jNQXAC9IVRw].mp4` **744,378 B** (240p effective-height fallback), inside download root, no `.part`. |
| Library indexing | 1 row: title fallback `jNQXAC9IVRw`, preset `360p`, format `mp4`, file size **744,378 B**, status `Available`. |
| Local media protocol | GET `fetchly-media://localhost/item/<id>` → **200 OK**, body length **744,378 B** (exact file bytes); `Range: bytes=0-15` → **206 Partial Content**, `Content-Range: bytes 0-15/744378`, 16 bytes matching file prefix. |
| Delete (file + record) | `library_delete(itemId, true)` removed file and record; library list empty. |
| Playlist metadata (`PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz`) | id matches, title `"Public Domain Short Films"`, **367 entries** (fetched with real `yt-dlp --flat-playlist`). |
| Partial playlist download (selected original index 259, `360p`) | Start summary `total=1 queued=1 skipped=0`; job Completed in **7.95 s**, video `blMZYwvzACY`, playlist index `259`, preset `360p`; file `Public Domain Short Films [PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz]/259 - L'Anarchie chez Guignol (1906) [blMZYwvzACY].mp4`, **1,292,309 B**, inside root, no `.part`; summary `total=1 completed=1 failed=0 skipped=0 progress=1.0`; library row retained `playlist_id` + `playlist_index=259`. |
| Cleanup | Temporary output root removed; no lingering `yt-dlp`/`FFmpeg`/fake-engine processes. |

**Not covered by this real check:** real full-playlist download of all entries, forced
real-engine failures/network faults, real pause/resume/cancel against `yt-dlp`/FFmpeg
(covered offline with fake engine; cancellation PoC in T-003/T-004), actual embedded
YouTube playback and any GUI/WebView interaction.

---

## 5. Known Limitations, Blockers & Deferred QA

1. **Production Linux embedded-player origin (resolved in published `1.0.1`):**
   `1.0.0` Linux packages used `tauri://localhost`, which YouTube rejects with
   player error 153. **Open Decision #6 is resolved 2026-12-22** by a real
   loopback HTTP origin (`http://127.0.0.1:<ephemeral port>` via
   `tauri-plugin-localhost` 2.4.0 bound strictly to `127.0.0.1`, runtime app
   URL/window/capability wiring, no origin spoofing; automated `loopback_config`
   tests + local debug-server smoke). `v1.0.1` was published 2026-12-22
   (release workflow run `51072104013` success; live `latest.json` reports
   `version: "1.0.1"`), and the published `Fetchly_1.0.1_amd64.AppImage` passed
   a packaged loopback HTTP server smoke (sha256 matched; `127.0.0.1:33619`,
   `GET /` 200 strict-CSP HTML, WASM `200 application/wasm` 106,839,798 B,
   logging initialized; test process stopped/temp cleaned, existing v1.0.0 app
   untouched). Real packaged Linux WebView YouTube playback retest is still
   **NOT RUN** (T-706 `🔄 In progress`, Gate G7 open). The same patch fixes the
   `1.0.0` AppImage inherited-environment defect that broke external
   `yt-dlp`/`FFmpeg` (captured-env reproduction passes; real packaged AppImage
   UI download retest NOT RUN).
2. **Windows QA not executed:** Windows 10/11 clean-machine install/launch,
   WebView2 playback, Job Object process-tree cancellation, Windows path
   sanitization on NTFS, Windows media protocol mapping and OS integrations
   (notifications, picker, opener, reveal) are all **deferred to manual release
   QA**. The `v1.0.0` NSIS/MSI installers were built on GitHub Actions
   `windows-latest` by release workflow run `50962508337` and published at
   <https://github.com/samirammar/Fetchly/releases/tag/v1.0.0> (unsigned
   Authenticode; sizes/SHA-256 in [release-notes-1.0.md](release-notes-1.0.md)),
   and the `1.0.1` Windows packages were built/published by release workflow
   run `51072104013` at
   <https://github.com/samirammar/Fetchly/releases/tag/v1.0.1> (same config
   unless signing changes; unsigned Authenticode). Windows runtime statuses in
   this matrix remain `WIN NOT RUN`; running the clean-machine checklist in
   [windows-packaging.md](windows-packaging.md) §8 on a real Windows host/VM and
   deciding on Authenticode signing remain **release blockers for T-706/G7**.
3. **Linux packaged GUI/OS QA not executed:** T-704 built and inspected the
   local Fedora 44 `0.1.0` `.deb`/AppImage in the headless authoring environment
   (§8) and verified package metadata, desktop entry, icons, and bundled About
   documentation resources. The `1.0.0` and `1.0.1` `.deb`/AppImage were built
   on GitHub Actions `ubuntu-22.04` (glibc 2.35 baseline) by release workflow
   runs `50962508337` and `51072104013` (resolving the Fedora 44 GLIBC_2.39
   limitation) and published in `v1.0.0`/`v1.0.1`; local ignored `0.1.0` Fedora
   bundles remain stale. The installed `v1.0.0` Linux package exposed the
   embedded-origin error 153 and AppImage engine-environment defects fixed in
   published `1.0.1`; the published `1.0.1` AppImage passed the loopback HTTP
   server smoke, but real packaged `1.0.1` WebKitGTK embedded playback, real
   AppImage download with system `yt-dlp`/`FFmpeg`, clean-machine Ubuntu 22.04+
   install/launch, local `<video>` playback/seeking/fullscreen/M4A/WebM, real
   OS notifications + permission/tap, clipboard diagnostics, folder picker
   dialog, reveal in file manager, external browser opener, window-close
   shutdown, real updater flow (`1.0.0` → `1.0.1` via the live manifest), and
   visual RTL/theme checks remain **NOT RUN** and deferred to manual release QA.
   Linux automated status covers service/UI logic, mocked CDP,
   loopback-config/process-runner tests, local debug-server smoke, packaged
   AppImage loopback HTTP server smoke, and the real-engine service-level check
   above.
4. **Offline automated tests unchanged:** all committed tests remain offline using
   fixtures/fake engine/temporary SQLite; no internet-dependent test was added. Real
   network was used only for the manually run and deleted harness.
5. **Defects found:** none blocking in T-702 scope; no production source changes were
   required. One test-side race in the new `e2e_flows` test (terminal DB row observable
   before the corresponding state event) was fixed in the test by waiting for the state
   event, matching the existing `single_download_flow` pattern.
6. **Verification caveat (concurrent work):** during T-702 verification, `cargo fmt
   --check` reported a formatting diff only in `src/i18n/en.rs` — a concurrent edit outside
   T-702 ownership. T-702's new test file passes `rustfmt --check`; `cargo clippy
   --workspace --all-targets --offline -- -D warnings` passed; all test suites passed.
   Re-run `cargo fmt --check` after concurrent work settles.

---

## 6. Verification Summary (2026-12-22)

Run from repo root on Linux (offline flags, fixture/fake engine only):

| Command | Result |
|---|---|
| `cargo test -p fetchly-shared --offline` | **PASS** — 37 passed |
| `cargo test -p fetchly-fake-engine --offline` | **PASS** — 38 passed (19 unit + 4 fixtures + 15 scenarios) |
| `cargo test -p fetchly-ui --offline` | **PASS** — 258 passed |
| `cargo test -p fetchly --offline` | **PASS** — 445 passed = 299 lib/unit + 146 integration (24 binaries; includes new `e2e_flows` 5/5) |
| `cargo test -p fetchly --test e2e_flows --offline` | **PASS** — 5/5 (repeated 5× for stability) |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | **PASS** (36 s rebuild/check) |
| `rustfmt --edition 2024 --check src-tauri/tests/e2e_flows.rs` | **PASS** |
| `cargo fmt --check` | **FAIL (not T-702)** — diff only in concurrently edited `src/i18n/en.rs:209`; see §5.6 |
| Real-engine service check (§4) | **PASS** — metadata/search/single 360p/library+media/delete/playlist partial 360p |

**Overall:** all critical scenarios have recorded automated evidence and honest manual
deferral statuses; on Linux headless the service-level flows pass including real
`yt-dlp`/`FFmpeg`. v1.0.0 was published on 2026-12-22 with signed Linux (Ubuntu 22.04
baseline) and Windows artifacts + live `latest.json` (release workflow run `50962508337`;
CI green on `50950108391`, `50956926159`, `50962428971`). `1.0.1` fixes the two Linux
`1.0.0` package defects in code (loopback HTTP origin resolving Open Decision #6;
AppImage external-engine env sanitization) and was **published 2026-12-22** as
`v1.0.1` via release workflow run `51072104013` **success** (GitHub Release
<https://github.com/samirammar/Fetchly/releases/tag/v1.0.1>; annotated tag `v1.0.1` →
`d7564c34`; live `latest.json` reports `version: "1.0.1"`, all six platform entries;
CI runs `51072104157`/`51072092479` on `d7564c3` green). The published
`Fetchly_1.0.1_amd64.AppImage` passed a packaged loopback HTTP server smoke. Windows and
real GUI/WebView/OS manual checks (including real packaged Linux `1.0.1` WebView
playback/AppImage UI download retest, clean-machine QA, installed-app updater e2e from
`1.0.0` to `1.0.1` via the live manifest, and Windows signing decision) remain **NOT
RUN**; Gate **G7** remains open until that manual evidence is recorded.

### `1.0.1` patch verification (2026-12-22; published)

| Check | Result |
|---|---|
| Version consistency | `1.0.1` in all four workspace crates, `Cargo.lock`, and `src-tauri/tauri.conf.json` |
| `cargo test -p fetchly-shared --offline` | **PASS** — 40 passed |
| `cargo test -p fetchly --offline` | **PASS** — 477 passed (320 lib + 157 integration) |
| `cargo test -p fetchly-ui --offline` | **PASS** — 267 passed |
| `cargo test -p fetchly-fake-engine --offline` | **PASS** — 38 passed |
| Targeted config tests | `loopback_config` 6/6, `csp_config` 4/4, `updater_config` 5/5, `process_runner` 19 unit tests, player-bridge loopback-origin test **PASS** |
| fmt / clippy / wasm / build | `cargo fmt --check`; native/shared/fake-engine clippy; UI host/WASM clippy; WASM check; `trunk build`; `cargo check -p fetchly --features tauri/custom-protocol`; Tauri config schema validation (0 errors) **PASS** |
| Local production-mode debug server smoke | **PASS** — `cargo tauri build --debug --no-bundle --ci` (custom-protocol), isolated XDG dirs, listener `127.0.0.1:39841`; `GET /` = index.html with strict production CSP + hashed assets; WASM `200 application/wasm`; loopback connections maintained |
| AppImage env reproduction | **PASS (reproduction/sanitizer)** — inherited AppImage env made `yt-dlp --version`/`ffmpeg -version` exit 1; sanitized env made both exit 0 (`yt-dlp 2026.12.12`, `ffmpeg 8.1.3`) |
| Release publication & assets | **PASS** — run `51072104013` success; GitHub Release `v1.0.1` published `2026-12-22T13:51:00Z`; 9 assets verified (e.g. `Fetchly_1.0.1_amd64.deb` 9,434,988 B sha256 `c221f6d5…ec374`; `Fetchly_1.0.1_amd64.AppImage` 87,431,672 B sha256 `6a205b72…6a86`; `Fetchly_1.0.1_x64-setup.exe` 6,410,279 B sha256 `3cbf4285…5392e`; `Fetchly_1.0.1_x64_en-US.msi` 7,888,896 B sha256 `f97f93ad…d2500`); live `latest.json` `version: "1.0.1"`, `pub_date` `2026-12-22T13:57:03.833Z`, 3,898 B, sha256 `5230afc3…26b1`, six platform entries; exact table in [release-notes-1.0.md](release-notes-1.0.md#install) |
| Packaged AppImage loopback HTTP server smoke | **PASS** — published `Fetchly_1.0.1_amd64.AppImage` sha256 matched; launched on Fedora desktop with isolated XDG dirs; listener `127.0.0.1:33619`; `GET /` 200 `text/html` with strict production CSP + hashed JS/CSS; WASM `200 application/wasm` (106,839,798 B); logging initialized; test process stopped/temp cleaned; existing v1.0.0 app untouched |
| Packaged `1.0.1` real WebView playback / AppImage UI download / updater e2e | **NOT RUN** — published `1.0.1` packages exist, but real packaged Linux WebView YouTube playback, real AppImage UI download with system `yt-dlp`/`FFmpeg`, clean-machine Windows/Ubuntu QA, and `1.0.0` → `1.0.1` installed update via live `latest.json` remain manual QA |

---

## 7. Manual QA Procedure (for T-703 / T-704 / T-706)

Use the published **v1.0.1** artifacts from
<https://github.com/samirammar/Fetchly/releases/tag/v1.0.1>
(`Fetchly_1.0.1_amd64.deb` 9,434,988 B, `Fetchly_1.0.1_amd64.AppImage`
87,431,672 B, `Fetchly_1.0.1_x64-setup.exe` 6,410,279 B,
`Fetchly_1.0.1_x64_en-US.msi` 7,888,896 B; exact SHA-256 in
[release-notes-1.0.md](release-notes-1.0.md#install)), or the historical
published v1.0.0 artifacts from
<https://github.com/samirammar/Fetchly/releases/tag/v1.0.0> (or a clean build of
the exact release tag `v1.0.0` → `d17f6fe`) for non-Linux-fix flows; record OS
version, package filename/hash, and date. Linux `1.0.0` packages have the two
defects fixed in published `1.0.1`, so retest Linux on `1.0.1`:

1. Start from a clean profile; verify **missing engines** cards, then install/configure
   `yt-dlp` and `FFmpeg` in Settings and refresh engine cards (C10, C12).
2. Search for a short public video (`me at the zoo`), open `jNQXAC9IVRw` and verify
   official embed playback/controls + Open on YouTube; also open a video with embedding
   disabled (error 101/150) and verify the error fallback (C1, C2, C11). Check both Linux
   and Windows; on Linux `1.0.1` verify the production loopback HTTP origin
   (`http://127.0.0.1:<port>`) avoids error 153 (still report actual results; Windows
   playback remains unverified).
3. Download `jNQXAC9IVRw` at 360p through the Watch dialog; verify progress, final file,
   no `.part`, download history and Settings folder behavior (C3, C10). On Linux
   AppImage `1.0.1`, verify external `yt-dlp`/`FFmpeg` probes and download work (no
   inherited `PYTHONHOME`/`LD_LIBRARY_PATH` failure).
4. Open `PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz`; preview Download all and Download selected
   (try a short entry such as original index 259); verify grouped cards/entries, summary
   counts/progress and library playlist filter (C4, C5). Use only short public items.
5. Force/observe a safe failure and retry (or use an unavailable playlist entry), then
   test pause/resume and cancel on a longer short item; verify process exits, `.part`
   cleanup and retry behavior (C6, C7).
6. In Library, play the downloaded file via local player (play/pause/seek/fullscreen,
   Space/Arrows/M shortcuts), verify missing-file badge, record-only delete vs file+record
   delete with confirmation (C8, C9, S5).
7. Test Settings changes: language EN↔AR live + RTL layout, theme system/light/dark,
   default quality, concurrency 1–3 with multiple downloads, notifications on/off, folder
   picker, custom engine paths + invalid path messages; restart app and verify persistence
   and no auto-start of downloads (C10, S1, S4).
8. Check About & Diagnostics (copy report, open logs folder, local docs), OS notification
   display/tap with permission grant and denial, logging rotation, and RTL/accessibility
   focus/keyboard checks (S6–S9).
9. Record results in this matrix's Windows/Linux status columns with exact build/date; do
   not mark a manual row passed based only on automated tests. Clean up downloaded test
   files and verify no leftover engine/chrome processes.
10. With published `1.0.1` live in `latest.json`, verify the installed updater flow
    from a signed installed `1.0.0` build: startup/manual check shows `1.0.1` with
    release notes, Cancel/Escape/backdrop never install, **Install update** verifies
    signature/signed version and installs after confirmation, restart shows `1.0.1`;
    a tampered manifest/package is rejected without replacing the app (NOT RUN).

---

## 8. Linux Packaging Verification (T-704)

**1.0.1 patch update (2026-12-22; published):** version `1.0.1` adds Linux
production loopback HTTP origin serving via `tauri-plugin-localhost` 2.4.0
(with `src-tauri/src/loopback.rs`, runtime app URL/window/capability wiring,
and `app.windows[0].create: false` in `tauri.conf.json`) and AppImage
external-engine environment sanitization (`process_runner::sanitized_engine_env`).
Local automated evidence: `loopback_config` 6/6, `process_runner` 19 unit
tests, player-bridge loopback-origin test, `csp_config` 4/4, `updater_config`
5/5; local production-mode debug HTTP server smoke (`127.0.0.1:39841`, strict
production CSP, WASM `200 application/wasm`); captured AppImage environment
reproduction (`yt-dlp --version`/`ffmpeg -version` exit 1 before, exit 0 after
sanitization). **Published 2026-12-22** via release workflow run `51072104013`
**success** (Linux `ubuntu-22.04` 13:40:47→13:51:25 UTC; Windows `windows-latest`
13:51:28→13:57:32 UTC): GitHub Release
<https://github.com/samirammar/Fetchly/releases/tag/v1.0.1> (published
`2026-12-22T13:51:00Z`, annotated tag `v1.0.1` tag object `61780e4b…` → commit
`d7564c34`), live `latest.json` `version: "1.0.1"` (`pub_date`
`2026-12-22T13:57:03.833Z`, 3,898 B, SHA-256
`5230afc3f122642e6b75aa766fdcb25bbab00399ac1ed3df819f7cc0c7a826b1`, all six
platform entries); all 9 asset sizes/SHA-256 are in
[release-notes-1.0.md](release-notes-1.0.md#install). The published
`Fetchly_1.0.1_amd64.AppImage` passed a packaged loopback HTTP server smoke
(sha256 matched; listener `127.0.0.1:33619`; `GET /` 200 strict-CSP HTML + WASM
`200 application/wasm` 106,839,798 B; logging initialized; test process
stopped/temp cleaned; existing v1.0.0 app untouched). See §6 for full `1.0.1`
verification and `docs/linux-packaging.md` §5 for details. **Clean-machine
Ubuntu install/GUI/real WebView playback/real AppImage UI download/updater-e2e
checks remain NOT RUN.**

**Date:** 2026-12-22  
**Environment:** Fedora Linux 44 Workstation (headless, x86_64), `rustc`/`cargo`
1.98.1, Trunk 0.22.2, `tauri-cli` 2.13.1, WebKitGTK 4.1 2.54.3, GTK 3.24.52,
libsoup 3.6.6, GStreamer 1.28.9, `desktop-file-validate` present; `dpkg-deb`
and `rpmbuild` not installed; no X/Wayland display or Xvfb; host glibc 2.43. No
system packages were installed and the host was not modified; package
inspection used temporary directories under `/tmp/opencode`.

**Configuration (`src-tauri/tauri.conf.json`):** product name `Fetchly` (UI and
packaging consistency; Linux resource dir becomes `/usr/lib/Fetchly`), version
`0.1.0` at T-704 verification (T-706 bumped it to `1.0.0`; `1.0.1` patch
2026-12-22), identifier `com.samirammar.fetchly` unchanged,
window title `Fetchly`, CSP/devCsp and capabilities untouched (the `1.0.1`
patch sets `app.windows[0].create: false` so setup creates the same `main`
window at the loopback origin on Linux production / `index.html` elsewhere,
and adds the Linux-target localhost dependency and runtime capability; see
§6 and `docs/linux-packaging.md` §1), category `Video`,
short/long descriptions, copyright, MIT license + `../LICENSE` license file,
publisher, `bundle.resources` mapping the five About documents to their exact
resource paths (`docs/user-guide.md`, `docs/usage-policy.md`,
`docs/engine-setup.md`, `docs/keyboard-shortcuts.md`,
`THIRD_PARTY_LICENSES.md`) plus `LICENSE`; `bundle.targets: "all"` retained for
cross-platform (future Windows) packaging with `--bundles` selecting Linux
formats; deb `section: video`, `priority: optional`, `depends: ["xdg-utils"]`
(Tauri auto-adds `libwebkit2gtk-4.1-0` and `libgtk-3-0`), and `recommends` for
GStreamer local-playback plugins (`gstreamer1.0-plugins-base`,
`gstreamer1.0-plugins-good`, `gstreamer1.0-gtk3`, `gstreamer1.0-libav`). All
referenced icons exist and were validated (32/128/256 PNG + `.ico`/`.icns`; no
icon files changed).

**Build results (stale pre-release `0.1.0` verification artifacts):**

> These packages were built while the workspace version was `0.1.0`. T-706
> bumped the version to `1.0.0`; the published `1.0.1` patch (2026-12-22) fixes
> Linux loopback origin + AppImage environment defects. The ignored local
> `target/` copies of these `0.1.0` bundles are stale, not release artifacts,
> and must not be published. Final `1.0.0` `.deb`/AppImage packages were later
> built on GitHub Actions `ubuntu-22.04` by release workflow run `50962508337`
> and published in the v1.0.0 GitHub Release (historical/superseded for Linux by
> published `1.0.1`) — see
> [Final 1.0.0 release artifacts](#final-100-release-artifacts-github-actions-2026-12-22)
> and [Final 1.0.1 release artifacts](#final-101-release-artifacts-github-actions-2026-12-22).

| Command | Result | Artifact | Size | SHA-256 |
|---|---|---|---|---|
| `cargo tauri build --bundles deb --ci` | **PASS** — cold LTO release build 10m 50s incl. `trunk build` | `target/release/bundle/deb/Fetchly_0.1.0_amd64.deb` | 7,872,572 B (7.51 MiB) | `13d26f3a009e3e1a2b99db68f21a5bc068a8291ed929ee00e043283cf1bff12d` |
| `cargo tauri build --bundles appimage --ci` | **PASS** — release rebuild 3m 52s; linuxdeploy tools downloaded to `~/.cache/tauri` | `target/release/bundle/appimage/Fetchly_0.1.0_amd64.AppImage` | 109,660,664 B (104.58 MiB) | `b9ed2e8f5d13f0baf4c4a6d820ccafe50ae979bef82c7d93599ef9efb2579330` |

#### Final 1.0.1 release artifacts (GitHub Actions, 2026-12-22)

Published by `.github/workflows/release.yml` run `51072104013` (**success**;
Linux job `Signed Linux packages (Ubuntu 22.04)` 13:40:47→13:51:25 UTC; Windows
job `Signed Windows packages (NSIS/MSI)` 13:51:28→13:57:32 UTC) in
[v1.0.1](https://github.com/samirammar/Fetchly/releases/tag/v1.0.1) (published
`2026-12-22T13:51:00Z`, annotated tag `v1.0.1` tag object `61780e4b…` → commit
`d7564c34`). CI runs `51072104157`/`51072092479` on `d7564c3` and prior
`51055441692` on `b81cc8b` are green. Linux `.deb`/AppImage were built on
`ubuntu-22.04` (glibc 2.35 baseline); Windows installers on `windows-latest`
remain **unsigned Authenticode**. All 9 asset sizes/SHA-256:

| Asset | Bytes | SHA-256 | Notes |
|---|---:|---|---|
| `Fetchly_1.0.1_amd64.deb` | 9,434,988 | `c221f6d5da1febe2788ec5d0cc57341aed641eb3f044245a00daf20cdb0ec374` | Built on `ubuntu-22.04` |
| `Fetchly_1.0.1_amd64.deb.sig` | 432 | `be7873c4869b82f5de32af4995d593e7e054dfcc4664bf6e7224d4ea65e87306` | Updater minisign signature |
| `Fetchly_1.0.1_amd64.AppImage` | 87,431,672 | `6a205b72dfaa06fdb68f4801c6a13bf8ae7e333e24836848833e6574280c6a86` | Built on `ubuntu-22.04`; AppImage not code-signed |
| `Fetchly_1.0.1_amd64.AppImage.sig` | 436 | `9729ae9437ad2c932db73d26d933cce9ecd4a2ce8139fa058c44e3e2ed100dfe` | Updater minisign signature |
| `Fetchly_1.0.1_x64-setup.exe` | 6,410,279 | `3cbf428568a148541bf930ae086282eea6d8a9b4d3381bab4d4c500c5605392e` | Built on `windows-latest`; unsigned Authenticode |
| `Fetchly_1.0.1_x64-setup.exe.sig` | 436 | `5e3bd0ea27273adb8105b3d58b4e077ed8ef71b8ea2753723ea7d583e073d826` | Updater minisign signature |
| `Fetchly_1.0.1_x64_en-US.msi` | 7,888,896 | `f97f93ad741efcfa2ff8ec50d5c6295e8ea69b8862ff10cba488e845785d2500` | Built on `windows-latest`; unsigned Authenticode |
| `Fetchly_1.0.1_x64_en-US.msi.sig` | 436 | `f85815e2cb48ffbaa0e464017e9adc91eba8c8c1d2e9465f21ddace65ef5fca3` | Updater minisign signature |
| `latest.json` | 3,898 | `5230afc3f122642e6b75aa766fdcb25bbab00399ac1ed3df819f7cc0c7a826b1` | Live manifest `version: "1.0.1"`, `pub_date` `2026-12-22T13:57:03.833Z`, all 6 platform entries |

The published `Fetchly_1.0.1_amd64.AppImage` passed a packaged loopback HTTP
server smoke (sha256 matched; listener `127.0.0.1:33619`; `GET /` 200
strict-CSP HTML + WASM `200 application/wasm` 106,839,798 B; logging
initialized; test process stopped/temp cleaned; existing v1.0.0 app untouched).
Clean-machine install/GUI checks remain **NOT RUN**.

#### Final 1.0.0 release artifacts (GitHub Actions, 2026-12-22)

> **Historical Linux 1.0.0 artifacts (superseded for Linux by published 1.0.1):**
> the sizes/SHA-256 below remain published release evidence, but the Linux
> `1.0.0` `.deb`/AppImage contain the two defects fixed in `1.0.1` (production
> origin error 153 and AppImage engine environment inheritance). The published
> `1.0.1` artifacts/checksums are in the subsection above.

Built and published by `.github/workflows/release.yml` run `50962508337`
(**success**; Linux job `Signed Linux packages (Ubuntu 22.04)` 03:22:46→03:38:42
UTC; Windows job 03:38:45→04:04:09 UTC) in
[v1.0.0](https://github.com/samirammar/Fetchly/releases/tag/v1.0.0). Artifacts
were not independently unpacked/inspected here beyond size/SHA-256 and live
manifest verification (T-704's 0.1.0 inspection above validated the package
configuration/resources); clean-machine install/GUI checks remain NOT RUN.

| Asset | Bytes | SHA-256 | Notes |
|---|---:|---|---|
| `Fetchly_1.0.0_amd64.deb` | 8,976,754 | `21d6f794c1e2e05e9cf4487acb7ac787a56c8af1452cc0993f55245702236804` | Built on `ubuntu-22.04` (glibc 2.35 baseline) |
| `Fetchly_1.0.0_amd64.deb.sig` | 432 | `748d0f0a54d8bcf1112863afead57d40789845b757a36b012fe18950e494673b` | Updater minisign signature |
| `Fetchly_1.0.0_amd64.AppImage` | 87,022,072 | `3138044e8a98afd81000a54da9a87e760ead28377cac2448a4bdbfa73fde6bb5` | Built on `ubuntu-22.04`; AppImage itself not code-signed |
| `Fetchly_1.0.0_amd64.AppImage.sig` | 436 | `b95a74d1f89b1e0f5ef9bb5ce384f92bf6a622cc3897f7ec0da051d469c7cfac` | Updater minisign signature |
| `latest.json` | 3,898 | `ce2ae746a48f39017d0185fc5feb379d8fc7d44c089ceeab330560d59172200c` | Live manifest, all 6 platform entries; `pub_date` `2026-12-22T04:03:34.528Z` |

First release attempt run `50958117223` failed after the Linux bundles were built
with `failed to decode secret key: incorrect updater private key password: Wrong
password for that key` because the password secret contained a trailing newline;
workflow commit `7a119fe` added a normalization step trimming CR/LF before build
and the rerun succeeded.

**Package inspection (no system install):**

- **`.deb`** (`ar x` + `tar` in `/tmp/opencode`): `debian-binary` = `2.0`;
  `control` — Package `fetchly`, Version `0.1.0`, Architecture `amd64`,
  Installed-Size `14916`, Maintainer `Fetchly contributors`, Section `video`,
  Priority `optional`, Depends `xdg-utils, libwebkit2gtk-4.1-0, libgtk-3-0`,
  Recommends four GStreamer packages, short + long descriptions present;
  `md5sums` covers 12 files. Data contains `/usr/bin/fetchly` (14,993,480 B,
  mode 755, bundle marker `..._DEB`), `/usr/share/applications/Fetchly.desktop`
  (`desktop-file-validate` exit 0: Name `Fetchly`, Exec/Icon `fetchly`,
  Categories `AudioVideo;Video;`, Comment = short description, `Terminal=false`,
  `Type=Application`), valid hicolor icons `32x32`, `128x128`, `256x256@2`
  (`128x128@2x.png`), and bundled resources at
  `/usr/lib/Fetchly/{docs/user-guide.md,docs/usage-policy.md,docs/engine-setup.md,docs/keyboard-shortcuts.md,THIRD_PARTY_LICENSES.md,LICENSE}`.
  All six resources match repository SHA-256 and resolve under the exact
  `DocumentationId` relative paths from resource root `/usr/lib/Fetchly`
  (canonical containment check passes). `ldd` showed no missing libraries on
  the build host.
- **AppImage** (`--appimage-extract`, no FUSE): exit 0; AppDir contains
  `AppRun`/`AppRun.wrapped`, `apprun-hooks/linuxdeploy-plugin-gtk.sh`,
  `.DirIcon`/`Fetchly.desktop`/`fetchly.png` symlinks, `Fetchly.png`,
  `usr/bin/fetchly` (15,031,233 B, mode 755, marker `..._APP`), the same
  validated `.desktop`, GTK/WebKitGTK 4.1/GStreamer core libraries plus WebKit
  process/injected-bundle files and typelibs, and the same bundled resources at
  `usr/lib/Fetchly/` matching repo bytes (551 files, 294 MB extracted). No
  GStreamer plugin modules (`libgst*.so`) or `xdg-utils` are bundled;
  `bundleMediaFramework` remains disabled, so local playback still relies on
  host GStreamer plugins and `xdg-utils` is still a host runtime dependency.
- **glibc baseline finding (resolved for published 1.0.0):** the T-704 release
  binary built locally on Fedora 44 references `GLIBC_2.39` symbols (host
  glibc 2.43), so those `0.1.0` artifacts were not runnable on Ubuntu 22.04
  (glibc 2.35). The published `1.0.1` and historical `1.0.0` `.deb`/AppImage
  were built by the release workflow on GitHub Actions `ubuntu-22.04` (glibc
  2.35 baseline), resolving that build-host limitation; the `1.0.1` packages
  were published 2026-12-22 via run `51072104013`; clean-machine Ubuntu
  22.04/24.04 install/GUI smoke tests remain **NOT RUN**. (Deb `Maintainer`
  lacks a contact email because Cargo `authors` is `Fetchly contributors`;
  non-blocking metadata follow-up outside T-704 ownership.)

**Automated verification:** `cargo test -p fetchly --test csp_config --offline`
PASS 4/4; `cargo check -p fetchly --offline` PASS; `cargo clippy -p fetchly
--all-targets --offline -- -D warnings` PASS; `cargo fmt --check` PASS;
`cargo test -p fetchly --offline` PASS 445 (299 lib + 146 integration) on clean
rerun. Test-flake note: one earlier full-suite run concurrent with another
cargo process failed `download_manager::active_downloads_never_exceed_the_configured_concurrency_limit`
at `assert!(active.is_empty())` (trailing state event not yet recorded when
status completed under load); the isolated test passed 3/3 reruns and the
clean full rerun passed 445/445. No Rust source changed in T-704; this is a
pre-existing timing race and a follow-up test-hardening item.

**Manual checks NOT RUN (deferred to manual release QA):** clean-machine Ubuntu
22.04/24.04 install of the published `Fetchly_1.0.1_amd64.deb`
(historical `Fetchly_1.0.0_amd64.deb` also exists) or run of the published
`Fetchly_1.0.1_amd64.AppImage`, desktop launch, packaged About documentation
buttons in a real Tauri window, real WebKitGTK embedded YouTube playback (the
published `1.0.1` loopback HTTP origin resolves Open Decision #6 in
implementation, and the packaged AppImage loopback HTTP server smoke passed,
but real packaged WebView playback retest is **NOT RUN**), real `1.0.1`
AppImage UI download with system `yt-dlp`/`FFmpeg` (environment sanitization
fix; real packaged retest **NOT RUN**), local `<video>`/M4A
playback/seeking/fullscreen, OS notifications/clipboard/pickers/opener/reveal,
installed-app updater e2e from published `1.0.0` to `1.0.1` via the live
manifest, and uninstall cleanup. Windows install/runtime checks remain §9. No
clean-machine or GUI pass is claimed.

---

## 9. Windows Packaging Configuration & Verification Status (T-703)

**Date:** 2026-12-22

**Environment:** same headless Linux host (Fedora 44, x86_64, kernel
`7.3.6-200.fc44.x86_64`), `rustc`/`cargo` 1.98.1, Trunk 0.22.2, `tauri-cli`
2.13.1. Installed Rust targets: `wasm32-unknown-unknown`,
`x86_64-unknown-linux-gnu` (no `x86_64-pc-windows-msvc`). Missing:
`cargo-xwin`, `makensis`, `light`, `candle`, `wix`, `wine`,
`x86_64-w64-mingw32-gcc`; no Windows host/VM; no code-signing certificate; no
GitHub credentials. No system packages/toolchains were installed and no host
changes were made.

**Configuration (`src-tauri/tauri.conf.json`, shared T-704 metadata preserved):**
`bundle.windows` adds:

- `webviewInstallMode`: `{ "type": "downloadBootstrapper", "silent": true }` —
  Tauri installer checks for the Evergreen WebView2 runtime and only downloads
  and silently runs Microsoft's official bootstrapper when it is missing
  (internet required during installation only in that case). Chosen over
  `embedBootstrapper` (~1.8 MB larger) / `offlineInstaller` (~127 MB larger) to
  keep the installer small while covering Windows 10/11 machines without
  WebView2.
- `nsis`: `installMode: "currentUser"` (per-user install under
  `%LOCALAPPDATA%\Fetchly`, no admin/UAC prompt), `languages: ["English",
  "Arabic"]` (both valid built-in Tauri/NSIS language names; OS language
  selected automatically, fallback English), `displayLanguageSelector: false`,
  `installerIcon`/`uninstallerIcon: "icons/icon.ico"`.
- `wix`: `language: "en-US"` (single per-machine MSI), `upgradeCode:
  "7724b0cd-c870-58ea-a6aa-6e49e0b684da"` (Tauri default UUID v5 for
  `Fetchly.exe.app.x64`, pinned for stable major-upgrade identity; confirmed
  with `cargo tauri inspect wix-upgrade-code`).
- **Signing:** no certificate thumbprint, timestamp URL, or `signCommand`
  configured — packages are **unsigned**; SmartScreen warning must be expected
  and never described as signed. Signing steps (real certificate on a Windows
  host, or custom `signCommand`) are documented in `docs/windows-packaging.md`
  §6.
- `bundle.targets` remains `"all"`; Windows builds select formats with
  `cargo tauri build --bundles nsis,msi` on a Windows host. Product name
  `Fetchly`, version `0.1.0` at T-703 validation (T-706 bumped it to `1.0.0`;
  `1.0.1` patch published 2026-12-22), identifier
  `com.samirammar.fetchly`, publisher/descriptions/copyright/MIT license +
  `../LICENSE`, CSP/capabilities, and the six bundled About resources
  (`docs/user-guide.md`, `docs/usage-policy.md`, `docs/engine-setup.md`,
  `docs/keyboard-shortcuts.md`, `THIRD_PARTY_LICENSES.md`, `LICENSE`) are
  unchanged; no sidecars (`externalBin` unset) — external `yt-dlp`/`FFmpeg`/
  optional Deno remain unbundled. Icons validated (`32x32.png`,
  `128x128.png`, `128x128@2x.png` 256 px, `icon.ico` 6 entries
  16/24/32/48/64/256 px; `icon.png` 512 px; no icon files changed).

**Static validation evidence (Linux):**

| Check | Result |
|---|---|
| JSON parse of `src-tauri/tauri.conf.json` | **PASS** |
| Tauri CLI 2.13.1 `config.schema.json` validation (Python `jsonschema` Draft 7) | **PASS** — 0 errors; `cargo tauri info` loaded/validated config through the CLI schema validator too |
| `cargo check -p fetchly --offline` | **PASS** (Tauri build script/`generate_context` parses config) |
| `cargo test -p fetchly --test csp_config --offline` | **PASS** — 4/4 (CSP/capabilities unchanged) |
| `cargo fmt --check` | **PASS** |
| `cargo clippy -p fetchly --all-targets --offline -- -D warnings` | **PASS** |
| `cargo test -p fetchly --offline` | **PASS** — 445 (299 lib + 146 integration) on clean standalone rerun; an earlier run concurrent with another command hit two timing-sensitive `yt_dlp` timeout-test assertions, which passed 2/2 in isolation (see §9 notes) |
| `cargo tauri inspect wix-upgrade-code` | **PASS** — default and configured override both `7724b0cd-c870-58ea-a6aa-6e49e0b684da` |
| Icon/resource/schema review | **PASS** — icons valid; all 6 resource source paths exist; keys checked against `tauri-utils` 2.11.1 `WindowsConfig`/`NsisConfig`/`WixConfig`/`WebviewInstallMode` (all `deny_unknown_fields`) |

Test-timing note: a first full `cargo test -p fetchly --offline` run launched
concurrently with a lightweight status command failed
`adapters::yt_dlp::tests::timeout_kills_the_child` and
`adapters::yt_dlp::tests::timeout_kills_descendant_processes_in_the_group`
(`started.elapsed() < 5s`); both passed 2/2 in isolation and the standalone full
rerun passed 445/445. No Rust source changed in T-703; pre-existing timing
sensitivity, follow-up test hardening outside T-703 scope.

T-703 static validation did not build any installer. The Windows release
artifacts were later built and published by release workflow run `50962508337`
(`v1.0.0`) and run `51072104013` (`v1.0.1`) on `windows-latest` (2026-12-22)
and are **unsigned Authenticode**:

| Asset | Bytes | SHA-256 |
|---|---:|---|
| `Fetchly_1.0.1_x64-setup.exe` (NSIS, current) | 6,410,279 | `3cbf428568a148541bf930ae086282eea6d8a9b4d3381bab4d4c500c5605392e` |
| `Fetchly_1.0.1_x64-setup.exe.sig` | 436 | `5e3bd0ea27273adb8105b3d58b4e077ed8ef71b8ea2753723ea7d583e073d826` |
| `Fetchly_1.0.1_x64_en-US.msi` (MSI, current) | 7,888,896 | `f97f93ad741efcfa2ff8ec50d5c6295e8ea69b8862ff10cba488e845785d2500` |
| `Fetchly_1.0.1_x64_en-US.msi.sig` | 436 | `f85815e2cb48ffbaa0e464017e9adc91eba8c8c1d2e9465f21ddace65ef5fca3` |
| `Fetchly_1.0.0_x64-setup.exe` (NSIS, historical) | 6,397,269 | `04f1ff0dc4c9c90820b844933602a94e4230798711001cb6706989674977768a` |
| `Fetchly_1.0.0_x64-setup.exe.sig` | 436 | `d6bb58474bcdc9893768a9e63e382c94c68ac3f9f19a922390d61f563a21c256` |
| `Fetchly_1.0.0_x64_en-US.msi` (MSI, historical) | 7,868,416 | `dec93be4c4e15433cb8453ef987d24b5619541bd7b1c5d32ccb5033695960913` |
| `Fetchly_1.0.0_x64_en-US.msi.sig` | 436 | `6f93a5ed5085c8b55108e9f372986e65f4cc08835c91f6680b6b4eccd87d78e1` |

The live `latest.json` reports `version: "1.0.1"` (`pub_date`
`2026-12-22T13:57:03.833Z`, 3,898 B, SHA-256
`5230afc3f122642e6b75aa766fdcb25bbab00399ac1ed3df819f7cc0c7a826b1`, all six
platform entries).

Source builds produce them under `target/release/bundle/{nsis,msi}/` in this
workspace (or `src-tauri/target/release/bundle/{nsis,msi}/` in a standalone
Tauri layout). Updater `.sig` files are minisign signatures, not Authenticode.

**Windows checks NOT RUN (no Windows desktop host/VM used; all Windows runtime
statuses remain `WIN NOT RUN`):**

- NSIS/MSI bundling was performed in the release workflow on `windows-latest`
  (run `50962508337`), producing the sizes/SHA-256 above; local T-703 on
  headless Linux could not run `makensis`/`candle`/`light`.
- Clean Windows 10 (1903+)/Windows 11 install/launch/uninstall for both NSIS
  per-user and MSI per-machine packages; UAC behavior; Start Menu/app icon,
  version and Apps & Features metadata; bundled About docs opening; uninstall
  cleanup (user data remains).
- WebView2 `downloadBootstrapper` on a machine without runtime (online and
  offline behavior) and SmartScreen/signature status (unsigned = `NotSigned`).
- Official embedded YouTube playback on WebView2 and **Open on YouTube**;
  `http://tauri.localhost` is the expected production origin but is unverified
  on real Windows. (The published Linux `1.0.1` uses a genuine loopback HTTP
  origin, resolving Open Decision #6 in implementation, and its packaged
  AppImage passed a loopback HTTP server smoke; real packaged Linux WebView
  playback retest remains NOT RUN.) Embed-disabled fallback behavior.
- Missing-engine UI and present-engine flows on Windows; search; single and
  playlist downloads; pause/resume/cancel process-tree termination (Windows
  `taskkill /T /F` path / Job Object note); local playback via
  `http://fetchly-media.localhost` with Range/seeking/fullscreen; notifications,
  pickers, clipboard, logs opener, File Explorer reveal/delete; RTL/Arabic and
  themes; Windows NTFS path sanitization.
- Real installed-app updater e2e from an older signed release (`v1.0.0` and
  `v1.0.1` are published; live `latest.json` reports `1.0.1`, so `1.0.0` →
  `1.0.1` is testable, but remains NOT RUN) and clean-machine updater
  verification.

**Remaining release blocker for T-706/G7:** the Windows `v1.0.0` and `v1.0.1`
packages are built and published (unsigned Authenticode), so the earlier
installer-build and `1.0.1` publication blockers are resolved. Still required
before T-706/G7 closure: run the clean-machine checklist in
`docs/windows-packaging.md` §8 on a real Windows host/VM (install/launch/
uninstall both formats, verify metadata/icons/bundled docs, missing/present
engines, WebView2 embed playback and actual origin behavior, short
downloads/local playback/pause-resume-cancel/OS integrations/RTL), plus the
published Linux `1.0.1` real WebView playback/AppImage UI download retest and
installed updater e2e `1.0.0` → `1.0.1`; decide and apply Authenticode signing
(real certificate) or explicitly accept/document unsigned SmartScreen warning,
and update the Windows columns/statuses of this matrix only with actual
evidence. Do not claim Windows support or signed status verified before then.
