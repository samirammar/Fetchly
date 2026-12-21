# T-307 — Quality Picker Dialog & Start Download

| Field | Value |
|---|---|
| Phase | 3 — Download Engine & Queue |
| Status | ✅ Completed |
| Estimate | 3–4 hours |
| Dependencies | T-305, T-206, T-304 |
| Priority | Important |
| Owner | OpenCode subagent |

## Goal
Build the quality dialog shown before downloading from the watch page: list only actually available qualities plus audio-only, explain the destination and possible conflicts, and start or cancel the download.

## Scope
- **In scope:**
  - Accessible modal dialog (focus trap, Esc close, focus restoration).
  - Quality list from `VideoInfo` with unavailable options disabled and briefly explained; default from settings if available, otherwise the best available.
  - “Audio only (M4A)” option and notes explaining that muxed video requires FFmpeg and quality means “up to this height”.
  - Preview of the destination folder/expected filename and a warning if the video is already downloading or exists.
  - A “Download” button calling `download_start_single`, handling errors inline (e.g., missing engine) with a link to Settings, then confirming job start.
- **Out of scope:**
  - Quality selection for a full playlist (T-403).
  - The Settings page (T-601).
  - Starting downloads without explicit user action.

## Implementation Steps
1. Factor quality option/disable logic into a pure, testable function.
2. Build the accessible dialog component (reused later for playlists).
3. Wire confirmation to the command and surface success/errors inside the dialog.
4. Connect the watch page download button to open the dialog.

## Deliverables
- Reusable `src/components/download_dialog.rs` or `src/features/watch/download_dialog.rs`.
- Unit tests for option logic.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] No unavailable quality is shown without a clear disabled explanation.
- [x] The user sees the destination and can cancel without creating a job.
- [x] Start failures are rendered as understandable errors inside the dialog.

## Testing & Verification
- Unit tests for default selection and disabling logic.
- Manual tests: full quality video, limited video, missing FFmpeg, already-downloaded video.

## Expected Files
- `src/features/watch/download_dialog.rs`
- `src/features/watch/page.rs`

## Notes & Risks
- Reuse this dialog in Phase 4 instead of duplicating UI.
- Do not show full system paths in the UI; a folder name/description is enough.

## Execution Log
- **Started:** 2026-12-21 (owner: OpenCode subagent)
- **Completed:** 2026-12-21 (owner: OpenCode subagent; pending main-agent review & commit)
- **What changed:**
  - **Reusable quality dialog (`src/features/watch/download_dialog.rs`, new; exported from `src/features/watch/mod.rs`):** pure, host-testable UI mirror of T-304 core quality semantics: `QualityUnavailableReason` (stable keys/messages/error codes), `QualityAvailability`, `QualityDialogOption`, `preset_availability`/`preset_available`/`quality_options`/`default_preset`/`has_available_quality`, label/note keys, and `requires_ffmpeg` (all video presets). Rules match `domain::quality`: live/scheduled/unavailable gate all presets; audio-only requires `audioOnlyAvailable`; capped video presets mean “up to this height” with effective-height fallback; zero/missing heights never fabricate availability. All six presets are listed in `FormatPreset::ALL` order; unavailable options are disabled with a short reason (`option_detail`), and available options explain effective height, FFmpeg requirement, and audio-only (no FFmpeg). Notes explain height caps, FFmpeg for video vs M4A, and a specific muxing note when `requiresMuxing` is true.
  - **Pure helpers (`src/features/watch/download_dialog.rs`):** `default_preset(preferred, info)` prefers the settings `defaultQuality` when available and otherwise deterministically picks the first available preset in `FormatPreset::ALL` order (`Best` → `1080p` → `720p` → `480p` → `360p` → `Audio only (M4A)`), returning `None` when nothing is selectable. Destination helper `destination_folder_name` shows only the final configured download-folder basename (Linux/Windows separators, trailing slashes/root/blank/invalid handled, control/bidi stripped, bounded to 64 chars) with fallback `Fetchly` — never a full system path. Filename preview `expected_file_name` mirrors T-304 sanitizer/naming basics (`<sanitized title> [<videoId>].mp4`/`.m4a`: bidi/control/forbidden-character handling, reserved Windows device names, Arabic/Unicode/emoji preserved, UTF-8 byte cap 120 with deterministic FNV-1a `_<8hex>` suffix, extension by preset). Duplicate warning helper `find_duplicate_warning` scans `downloads_list` jobs for the same video: priority active `running`→`queued`→`paused` over `completed`; failed/canceled ignored; active warnings block Download (core always rejects), completed warnings allow the attempt because only the core can verify file existence. Safe start-error mapping `start_error_copy` reuses T-306 exhaustive `ErrorCode` title/guidance copy, adds dialog-specific guidance for FFmpeg (mentioning Audio only M4A) and duplicate, sets Settings links for `EngineNotInstalled`/`FfmpegNotInstalled`/`EngineNotExecutable`, and Downloads links for `DuplicateDownload`; never renders raw `details`/paths/stderr. `DownloadStartRequest`/`DownloadStarter` provide an injectable async job-start callback (default calls T-305 `ipc::download_start_single` with only video ID + preset wire value) for Phase 4 reuse.
  - **Accessible dialog component (`DownloadDialog` in `src/features/watch/download_dialog.rs`):** built on the shared `Modal` (role=dialog, aria-modal, focus trap, Escape, focus restoration); shared `Modal` now also closes when the backdrop itself is clicked (`target === currentTarget`, no effect on inner clicks). Dialog stays mounted while a parent toggles `open`; on open it recomputes the default selection from current settings, resets start/error state, increments a session generation, and fetches `downloads_list` with a stale-response/mount guard for duplicate warnings. Body shows video title/channel, a `role="radiogroup"` of native radio rows (accessible keyboard arrow navigation, per-option `aria-describedby`, disabled + explanation), notes, destination folder/filename preview (updates extension on selection, explains non-overwrite conflict numbering), checking/duplicate/lookup-error/settings-fallback notes, inline start error, and inline success confirmation (job ID/status + queued message). Cancel/Esc/backdrop/close close without creating a job and restore focus; while a start is in flight the Download button is loading/disabled, Cancel is disabled, and close/Esc/backdrop are ignored so a just-created job is not hidden. Start success shows “Download started” + `Status: …` + safe success text with `Open Downloads` (`#/downloads`) and `Close`. Failures show inline `role="alert"` safe copy with `Open Settings` (`#/settings`) for missing/non-executable engines and `Open Downloads` for duplicate errors; changing quality clears a previous error. Settings or `downloads_list` load failures never block the dialog (defaults + safe non-blocking notes: settings fallback note; “Couldn't check for existing downloads…” + `data-error-code`).
  - **Watch page wiring (`src/features/watch/page.rs`, `video_info.rs`, `mod.rs`, `src/app/router.rs`):** removed the T-206 `on_download` extension prop and wired the Download button directly: available videos with at least one selectable option open the dialog; live/scheduled/unavailable, no-format/zero-height videos, and loading/error metadata keep the button disabled with the existing visible/aria explanation. `download_disabled_reason` now treats only positive heights (or audio-only availability) as downloadable, matching T-304, with a zero-height regression assertion. `YouTubePlayer` receives the same gated `on_download` handler. Dialog video state derives from `WatchLoadState::Ready`; navigating to another target/route closes it. Updated Watch page/router copy to remove the T-307 placeholder. `DownloadDialog` is always mounted under `WatchPage` so focus restoration works.
  - **Styles (`styles.css`):** RTL-safe logical-property quality dialog section (video summary, option rows/selected/disabled states, notes, destination list/mono filename, warnings, inline error/success panels, footer actions, responsive stacking ≤520px); no inline styles, no CDN assets, local SVG icons only.
  - **Tests:** 13 new UI unit tests in `download_dialog.rs` covering full-availability options/labels/notes, limited-height effective fallback and unsupported cap disabling, status gates, zero/missing heights, default selection preferred/fallback order, FFmpeg/muxing notes, Unicode/forbidden/reserved/byte-limit deterministic filename preview, basename-only destination privacy, duplicate priority/ignore rules, exhaustive safe error copy with Settings/Downloads link flags, success/lookup notes, and injected starter request shape. Extended the existing T-206 download-disabled test for zero-only heights.
- **Decisions/Deviations:**
  - Recorded as **D-035** in `docs/PROGRESS.md`.
  - The UI mirrors T-304 core availability semantics (the UI crate cannot import `src-tauri`); core validation remains authoritative on start. All six presets are shown in `FormatPreset::ALL` order with unavailable options disabled and clearly explained (satisfying the DoD “No unavailable quality is shown without a clear disabled explanation”) rather than hiding them.
  - Default selection: settings `defaultQuality` when available; otherwise first available in `FormatPreset::ALL` order (`Best`, `1080p`, `720p`, `480p`, `360p`, `Audio only (M4A)`). If settings are still loading or failed, `AppSettings::default()` (`Best`) + fallback applies, with a non-blocking dialog note when settings failed to load.
  - Destination shows only the configured folder basename (or `Fetchly` default); filename preview mirrors T-304 sanitizer/naming for preview only — the engine remains authoritative for the actual saved filename and conflict suffixes.
  - Duplicate warning: matching active (`queued`/`running`/`paused`) job disables Download with clear warning + `Open Downloads` link; matching completed job warns but leaves Download enabled because the UI cannot check whether the file still exists — the authoritative core duplicate rule either rejects inline (`DuplicateDownload` + link) or allows re-download. Failed/canceled jobs never warn. `downloads_list` failures are non-blocking and rely on core duplicate checks.
  - Start sends only the validated video ID and closed preset wire value through the T-305 `download_start_single` wrapper; `DownloadStarter` keeps the component reusable for T-403. Pending state ignores close/Esc/backdrop and disables Cancel so a job creation in flight cannot be hidden; errors/success are inline in the dialog, never raw details/paths/stderr. `Open Settings`/`Open Downloads`/`Open Settings` links navigate via hash routes and close the dialog.
  - Shared `Modal` gains backdrop-click dismissal (click only when the backdrop itself is the target); Escape/focus trap/focus restoration behavior is unchanged and T-306’s cancel flow still passes its smoke test.
  - No new dependencies, capabilities, CSP changes, shared DTO changes, or core changes. `docs/implementation_plan.md` updated only in flow §3.2 to describe the dialog contract; the decision itself is recorded in D-035 here.
  - Live real-engine/Tauri manual checks (real full-quality download, limited video, missing FFmpeg, real already-downloaded file) are deferred in this headless/offline environment; covered offline via unit tests and a headless Chrome CDP smoke with mocked IPC/player.
- **Files changed:** `src/features/watch/download_dialog.rs` (new), `src/features/watch/page.rs`, `src/features/watch/video_info.rs`, `src/features/watch/mod.rs`, `src/components/modal.rs`, `src/app/router.rs`, `styles.css`, docs (`docs/tasks/phase-3-download-engine/T-307-format-picker-dialog.md`, `docs/PROGRESS.md`, `AGENTS.md`, `README.md`, `docs/implementation_plan.md`).
- **Verification (offline; no internet):**
  - `cargo fmt --check` → pass.
  - `cargo clippy --workspace --all-targets -- -D warnings` → pass; `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` → pass.
  - `cargo test -p fetchly-ui` → 142 passed (129 existing + 13 new dialog tests), 0 failed.
  - `cargo test -p fetchly` → 285 passed (206 lib + 79 integration), unchanged; `cargo test -p fetchly-shared` → 31 passed; `cargo test -p fetchly-fake-engine` → 37 passed.
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown` → pass; `trunk build` → pass; no lingering `fetchly-fake-engine` processes.
  - Offline headless Chrome CDP smoke (`/tmp/opencode/t307-smoke.mjs`, temporary harness outside the repo, no network; CDP mocks the YouTube embed and `window.__TAURI__` invoke APIs) → **55/55 checks passed**: Watch Download enabled/hint removed; dialog role/aria-modal/initial focus; checking note; 6 options + notes; settings 720p default; full-video FFmpeg/audio details; basename-only destination (`Videos`) and sanitized preview; `.m4a`/`.mp4` extension updates; Cancel/Esc/backdrop/close create no job and focus restores; pending loading/disabled Cancel + Esc ignored; start sends only `{videoIdOrUrl, preset}`; inline success confirmation/job status/Open Downloads link; engine-missing/FFmpeg-missing inline errors with Settings links and no raw details; changing quality clears error; duplicate/generic errors; Settings link navigation; limited/high-only/audio-only options and default fallback; Arabic/forbidden filename preview; Live/Scheduled/Unavailable/no-format disabled Watch button + explanation; active/completed duplicate warnings and blocking behavior; `downloads_list` failure non-blocking note + start still works; `Open Downloads` navigation; native radio ArrowDown + Shift+Tab focus trap; 390px RTL no overflow/no inline styles; settings load failure defaults (Best + Fetchly) and usable start; route change closes dialog. Existing T-306 CDP smoke (`/tmp/opencode/t306-smoke.mjs`) → **46/46** still passes after the shared `Modal` backdrop-click change.
- **Technical debt / follow-ups:** Real WebView/Tauri + real yt-dlp/FFmpeg manual verification of full-quality, limited-height, missing-FFmpeg, and real already-downloaded-file scenarios remains for T-308 manual QA/T-703 in this headless environment; the CDP smoke uses mocked IPC/player. Playlist quality-dialog reuse/bulk flow remains T-403. English placeholder strings and stable label/note keys remain until T-405/T-602. The player error-panel Download action now passes through the same gated handler (it no-ops when metadata is not downloadable; visual disabling for non-downloadable metadata can be refined later). Actual saved filenames/conflict numbering remain engine/core-authoritative; preview mirrors T-304 naming for guidance only.
