# T-302 — Download Engine Adapter: Arguments & Progress Parsing

| Field | Value |
|---|---|
| Phase | 3 — Download Engine & Queue |
| Status | ✅ Completed |
| Estimate | 5–7 hours |
| Dependencies | T-301, T-107 |
| Priority | Critical |
| Owner | OpenCode subagent |

## Goal
Implement the yt-dlp download adapter: build download arguments per quality/audio-only, direct output to a safe folder, parse numeric progress and events, return the final path, and classify errors initially.

## Scope
- **In scope:**
  - Pure, testable argument builder: `--ignore-config`, `--newline`, numeric `--progress-template`, `--no-playlist` for single videos, `--continue`, `--ffmpeg-location` when needed, `--print after_move:filepath`, and `--` before the URL.
  - Format selectors per quality: best / 1080p / 720p / 480p / 360p (height cap with fallback to lower) and audio-only M4A, with `--merge-output-format mp4`.
  - Fixed output templates that respect the safe destination path from the output planner (`-o` or `-P`).
  - Parse numeric progress lines (downloaded/total/estimated bytes, speed, ETA), tolerating missing values or `NA`, and detect muxing/post-processing where possible.
  - Extract the final path from `--print` and verify it lies inside the download root; initial stderr error classification.
  - Unit tests for arguments/parsing and integration tests with the fake engine.
- **Out of scope:**
  - Queue management and concurrency (T-303).
  - File naming and conflict handling (T-304).
  - Detailed user-facing error mapping (T-405).

## Implementation Steps
1. Define `DownloadRequest` and the adapter result/event types.
2. Implement argument building for every quality and ensure no dangerous or user-controlled options exist.
3. Implement progress/stage parsing and test it with real fixtures and malformed lines.
4. Run the engine through T-301, forward events, and validate the final output path.
5. Add initial error classification and integration tests (success/failure/cancel/missing quality).

## Deliverables
- `src-tauri/src/adapters/download_engine.rs` with argument builder and progress parser.
- Unit and integration tests.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] Parsing does not depend on system language or fragile human-readable text.
- [x] No shell is involved and no exec/extra options are user-controllable.
- [x] The final path is verified to be inside the job's download directory.

## Testing & Verification
- Unit tests for argument building per quality and progress parsing edge cases.
- Integration tests with the fake engine: success, failure, cancellation, slow progress.

## Expected Files
- `src-tauri/src/adapters/download_engine.rs`
- `src-tauri/src/domain/quality.rs` (shared with T-304)
- `test-assets/fixtures/progress-lines.txt`

## Notes & Risks
- The selected quality means “up to this height”; falling back to a lower available height is acceptable and must be explained in the UI.
- v1 requires FFmpeg for video+audio muxing; if missing, reject muxed video qualities with a clear error.
- If progress values are unavailable, report indeterminate progress instead of wrong numbers.

## Execution Log
- **Started:** 2026-12-21 (owner: OpenCode subagent)
- **Completed:** 2026-12-21 (owner: OpenCode subagent; pending main-agent review & commit)
- **What changed:**
  - `src-tauri/src/domain/quality.rs` (new): fixed `FormatPreset` -> `yt-dlp` `-f` selector constants shared with T-304: video presets prefer H.264/AVC (`avc1`) MP4 video + AAC (`mp4a`) M4A audio, with height cap `height<=H` and lower-height/other-codec fallbacks (`bestvideo+bestaudio`, pre-muxed MP4, unknown-height `best[height<=?H]`); `Best` is unconstrained; `AudioM4a` uses `bestaudio[ext=m4a][acodec^=mp4a]/bestaudio[ext=m4a]`; `requires_ffmpeg` is true only for video presets (resolves Open Decision #8).
  - `src-tauri/src/adapters/download_engine.rs` (new): `DownloadRequest` (validated 11-character video ID, closed preset, core-supplied dest dir, core-supplied output template, optional FFmpeg path), `DownloadProgress`/`DownloadEvent`/`DownloadObserver`/`DownloadResult`/`ParsedStdoutLine` types, `DownloadRequestError`/`DownloadEngineError`, pure `download_args`, progress/stage/filepath parsers, path verification, stderr classifier, and `DownloadEngineAdapter` executing through the T-301 `StreamingProcessRunner` with injectable runner/binary/timeout and `CancellationToken`. Argument shape: `--ignore-config --newline --progress --progress-template <numeric template> --print after_move:filepath --no-playlist --continue [--ffmpeg-location <path>] -f <selector> [--merge-output-format mp4] -P <dest_dir> -o <template> -- <T-201 canonical watch URL>`. Destination dir must be absolute, non-root, valid Unicode, control/edge-whitespace-free and is lexically normalized; output template must be a single relative filename using only `%(title)s`/`%(id)s`/`%(ext)s` with `%(ext)s` required and safe literal characters (no separators, `..`, leading dash, forbidden characters, or raw percent signs); video presets require an absolute non-root FFmpeg path (`FfmpegRequired` otherwise). Numeric progress parser tolerates reordered/missing/malformed/`NA` values, rounds speed to whole bytes/s, computes `fraction` in `0.0..=1.0` from `downloaded` vs `total` or `total_est` (indeterminate `None` when unavailable/zero total), and ignores unknown tokens. Stage detection matches stable bracketed engine tags only (`[Merger]`/`[ffmpeg]` -> muxing; `[ExtractAudio]`, `[VideoConvertor]`, `[VideoRemuxer]`, other post-processor tags -> processing), never localized text. Final path is accepted from the `filepath=` prefix (fake engine) or a bare absolute path line (real `yt-dlp --print after_move:filepath`), then verified: absolute, no control chars, no `..`, lexical normalization inside the normalized dest dir, existing regular file, and canonicalized target inside the canonical dest dir (symlink-escape rejection). Failures classify sanitized stderr to stable shared `ErrorCode` values (download-specific interrupted/disk-full/permission/ffmpeg-missing first, then the shared metadata classifier for geo/private/deleted/sign-in/live/network/invalid-url/unavailable/generic); exit code `130` maps to `Process(Canceled)`; no raw stderr appears in errors or logs.
  - `src-tauri/src/adapters/mod.rs` and `src-tauri/src/domain/mod.rs`: export the new modules.
  - `src-tauri/src/app/error.rs`: safe `From<DownloadEngineError> for ApiError` mapping (`InvalidVideoId` -> `InvalidUrl`, `FfmpegRequired` -> `FfmpegNotInstalled`, `InvalidRequest` -> `InvalidInput` with static `field: reason` details, `Process` delegated to existing mapping, `EngineFailed` -> classified code with no details, `MissingFinalPath` -> `EngineParseError`, `PathOutsideRoot` -> `PathOutsideRoot`, `FinalFileInvalid` -> `EngineProcessFailed`) plus an error-mapping unit test; no Tauri commands added (T-303/T-305).
  - `src-tauri/tests/download_engine.rs` (new): 7 offline fake-engine integration tests covering success + final path/bytes verification, dotted dest-dir normalization, slow streaming progress (timestamps prove events arrive during the run), failure matrix (`format-unavailable`/unavailable/private/deleted/sign-in/network/invalid-url/generic -> safe codes, no files, no raw stderr), cancellation (prompt kill, no final file, only `.part` remains), timeout (prompt kill, no final file), and audio selector event check. Tests locate/build `fetchly-fake-engine` offline using the existing pattern.
  - Unit tests: 18 adapter tests (argument building for every preset, forbidden options, FFmpeg/template/dest validation, both progress fixtures, malformed/NA/estimate edge cases, stage/filepath parsing, path verification incl. symlink escape, all 13 stderr fixtures + inline cases, mock-runner streaming/events/fallback/failure/path rejection), 3 quality tests, 1 error-mapping test.
  - `test-support/README.md`: noted the T-302 download adapter integration test coverage.
- **Decisions/Deviations:**
  - Resolved Open Decision #8 (D-030): video presets explicitly prefer H.264/AVC + AAC in MP4, then fall back to best video+audio under the height cap, then pre-muxed MP4, then unknown-height `best`; audio-only M4A does not require FFmpeg.
  - Added the small `domain/quality.rs` per Expected Files to hold the fixed selectors shared with T-304; no other T-304 planning logic was added.
  - Output template is core-supplied with a strict allowlist; default `%(title)s [%(id)s].%(ext)s`. T-304 can pass a validated template (e.g., numbered prefix) without exposing templates to the UI.
  - All video presets require FFmpeg because they prefer separate video+audio streams; missing FFmpeg fails before spawning with `FfmpegRequired` (mapped to `FfmpegNotInstalled`), per Notes & Risks.
  - Progress is reported per line, including resets between separate stream phases; multi-phase aggregation remains T-303's responsibility (per T-004 findings).
  - Used the exact task-specified `--print after_move:filepath`; the parser accepts both the fake engine's unambiguous `filepath=` prefix and real `yt-dlp`'s bare absolute path line. Returning a prefixed `--print` template (T-004 sentinel suggestion) remains an optional follow-up.
  - `verify_final_path` returns the lexically normalized path after using canonicalization only for the symlink-escape check, preserving the caller's dest-dir path representation.
  - Added `From<DownloadEngineError> for ApiError` for consistency with earlier adapters; no shared DTO, fake-engine, dependency, capability, or Tauri command changes.
  - Recorded as D-030 in `docs/PROGRESS.md`.
- **Files:** `src-tauri/src/adapters/download_engine.rs`, `src-tauri/src/adapters/mod.rs`, `src-tauri/src/domain/quality.rs`, `src-tauri/src/domain/mod.rs`, `src-tauri/src/app/error.rs`, `src-tauri/tests/download_engine.rs`, `test-support/README.md`, `docs/tasks/phase-3-download-engine/T-302-download-engine-adapter.md`, `docs/PROGRESS.md`, `docs/implementation_plan.md`, `AGENTS.md`, `README.md`.
- **Verification:** `cargo fmt --check` pass; `cargo clippy --workspace --all-targets -- -D warnings` pass; `cargo test -p fetchly` 219 passed (163 lib + 56 integration, incl. 18 new adapter + 3 quality + 1 error-mapping lib tests and 7 new `download_engine` integration tests); `cargo test -p fetchly-shared` 31 passed; `cargo test -p fetchly-ui` 93 passed; `cargo test -p fetchly-fake-engine` 36 passed (19 unit + 4 fixtures + 13 scenarios); `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` pass; `cargo check -p fetchly-ui --target wasm32-unknown-unknown` pass; `pgrep -af fetchly-fake-engine` showed no lingering processes.
- **Technical debt / follow-ups:** multi-phase progress aggregation and partial-file cleanup on cancel belong to T-303; real `yt-dlp`/FFmpeg selector/template verification and Windows playback QA remain with T-703/T-704/T-306; refined user-facing error mapping remains T-405; optional prefixed `--print` sentinel for real yt-dlp; output-template placeholder allowlist may be extended by T-401 if playlist naming needs it; adapter handles single-video requests only (`--no-playlist`).
