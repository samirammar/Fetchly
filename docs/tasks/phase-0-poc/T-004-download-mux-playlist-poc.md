# T-004 — Download, Mux, Playlist PoC & G0 Report

| Field | Value |
|---|---|
| Phase | 0 — Technical Proof of Concept (PoC) |
| Status | ✅ Completed |
| Estimate | 5–7 hours |
| Dependencies | T-002, T-003 |
| Priority | Critical |
| Owner | OpenCode agent |

## Goal
Prove downloading a single video as a muxed video+audio file via yt-dlp and FFmpeg with numeric progress, prove playlist inspection, verify safe cancellation, and write the final PoC report with a Go/No-Go recommendation.

## Scope
- **In scope:**
  - Manual 720p test download using an appropriate format selector and muxing to MP4 with FFmpeg.
  - Verify a numeric `--progress-template` that yields bytes/speed/ETA without locale-dependent text.
  - Verify `--print after_move:filepath` to obtain the final output path.
  - Inspect a public playlist via `--flat-playlist --dump-single-json` and save a fixture.
  - Test cancelling a download and confirm no orphan yt-dlp/FFmpeg processes remain.
  - Write the final `docs/poc_report.md` and submit the Go/No-Go recommendation to `docs/PROGRESS.md`.
- **Out of scope:**
  - The download manager and queue (T-303) and downloads UI (T-306).
  - Full playlist downloading inside the app (Phase 4).
  - Any private or login-gated content.

## Implementation Steps
1. Download a short public video at 720p, mux it to MP4, and play the result locally.
2. Confirm the numeric progress-template output and record actual lines and how unavailable values behave.
3. Run `--flat-playlist --dump-single-json` against a public playlist and save the sample.
4. Cancel an in-flight download and document how the process tree is terminated per platform.
5. Write `docs/poc_report.md`: versions, results per track, risks, and the proposed decision.
6. Add the G0 decision (Go or No-Go) with rationale to `docs/PROGRESS.md` and the execution log.

## Deliverables
- Completed `docs/poc_report.md`.
- Progress, playlist, and tiny media fixtures in `test-assets/`.
- G0 decision recorded in `docs/PROGRESS.md`.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] A muxed 720p video is produced and plays locally.
- [x] Progress parsing relies on numeric values, not system language.
- [x] Cancellation leaves no orphan processes.
- [x] The PoC report and G0 decision are written.

## Testing & Verification
- Manual tests documented with commands and results.
- Fixtures saved for later automated tests.

## Expected Files
- `docs/poc_report.md`
- `test-assets/fixtures/playlist.json`
- `test-assets/fixtures/progress-lines.txt`
- `docs/PROGRESS.md`

## Notes & Risks
- FFmpeg must be on PATH or passed via `--ffmpeg-location`.
- Use a very short public video for the test and remove large test outputs before closing the task.
- If muxing or playback fails decisively, re-evaluate scope before opening G0.

## Execution Log
- **Started:** 2026-12-21 (owner: OpenCode agent)
- **Completed:** 2026-12-21 (owner: OpenCode agent)
- **What changed:**
  - Downloaded and muxed `dQw4w9WgXcQ` at 720p with `-f "bv*[height=720][ext=mp4]+ba[ext=m4a]/b[height<=720][ext=mp4]/b[height<=720]" --merge-output-format mp4`: selected `398` (AV1 `av01.0.05M.08`, 1280x720, 25 fps, 17,593,076 bytes) + `140` (M4A AAC stereo, 3,449,447 bytes) -> `21,082,324`-byte MP4, duration `213.09 s`. Verified with `ffprobe`, full decode (`ffmpeg -v error -i ... -f null -`), and local playback (`ffplay -autoexit -ss 209`, exit `0`). Deleted the large output after verification.
  - Verified the numeric progress template `downloaded=%(progress.downloaded_bytes)s total=%(progress.total_bytes)s total_est=%(progress.total_bytes_estimate)s speed=%(progress.speed)s eta=%(progress.eta)s` with `--newline --progress`, and `--print after_move:filepath` (final path on the last stdout line after merge). Captured 42 actual progress lines + normalized filepath in `test-assets/fixtures/progress-lines.txt`; documented `NA` handling, two stream phases (video/audio totals), no merge percentage, and locale independence (also checked under `LC_ALL=ar_EG.utf8` on `_OBlgSz8sSM` 240p).
  - Inspected public playlist `PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz` ("Public Domain Short Films") with `--flat-playlist --dump-single-json`: exit `0`, 3.9 s, 367 entries; saved sanitized `test-assets/fixtures/playlist.json` (removed URLs, thumbnails, channel/uploader IDs, forwarded-IP field).
  - Verified cancellation by spawning yt-dlp in its own process group and sending `SIGKILL` to `-pgid`: (a) mid-download at ~1.05 MB partial -> no yt-dlp left; (b) during the actual FFmpeg merge child (`ffmpeg -y ... -c copy ... sample temp mp4`) -> process group contained yt-dlp + ffmpeg before kill and nothing remained after; no orphan processes, partial/temp files removed. Documented Unix process-group termination vs planned Windows Job Objects (T-301).
  - Generated synthetic tiny media fixture `test-assets/sample.mp4` (2.0 s, 320x180 @ 25 fps H.264 via `libopenh264` + mono AAC 48 kbps, 52,696 bytes) because the host FFmpeg has no `libx264` encoder; verified `ffprobe`, full decode, and `ffplay -autoexit` exit `0`.
  - Added `src-tauri/tests/poc_fixtures.rs` with 3 offline tests (numeric progress lines/NA/two phases/final filepath; sanitized flat playlist shape; tiny MP4 `ftyp`).
  - Completed `docs/poc_report.md` §3 and §4 with the G0 Go recommendation/decision; updated `docs/PROGRESS.md` (dashboard, gates, tracking, Decision Log D-013, Open Decisions #7/#8, execution log, quick notes) and `docs/implementation_plan.md` (D-013 and open decisions #6–#8); updated `AGENTS.md` current-state section to keep agent guidance aligned with G0.
- **Decisions/Deviations:**
  - **G0 decision: Go** (D-013), with tracked follow-ups: Linux production player origin error 153 (D-012/Open Decision #6, resolve in T-205/T-101), Windows WebView2/playback verification, yt-dlp JS runtime warning (Open Decision #7), output codec preference H.264 vs AV1 (Open Decision #8), Windows Job Object cancellation (T-301), multi-phase progress aggregation (T-302/T-303), tolerant flat-playlist resolution (T-203/T-401). G0 Go does not waive release verification.
  - **Test video choice:** used `dQw4w9WgXcQ` (213 s, 21 MB, downloaded in 12.9 s) because the shorter T-002 samples did not offer 720p; large output was removed. Deviation is size/duration only, within PoC scope.
  - **yt-dlp JS runtime warning:** every run warns no supported JavaScript runtime (Deno) was found and that extraction without one is deprecated and may miss formats; runs succeeded, recorded as Open Decision #7 for T-301/T-705 (external engine policy unchanged).
  - **Codec finding:** the selector chose AV1 720p (`398`) over H.264 (`136`); `--simulate` confirmed an AVC-preferring selector picks `136+140`. Recorded as Open Decision #8 for T-302/T-304 (recommended H.264/AAC default for compatibility).
  - **Fixture sanitization:** `progress-lines.txt` normalizes the temporary local path to `filepath=/downloads/sample-720p.mp4`; `playlist.json` removes all URLs/thumbnails/client metadata. Waiting for real download completion before testing merge cancellation required a manual PoC script; production cancellation remains T-301/T-302/T-303 scope.
- **Files:** `docs/poc_report.md`, `docs/PROGRESS.md`, `docs/implementation_plan.md`, `docs/tasks/phase-0-poc/T-004-download-mux-playlist-poc.md`, `test-assets/fixtures/progress-lines.txt`, `test-assets/fixtures/playlist.json`, `test-assets/sample.mp4`, `src-tauri/tests/poc_fixtures.rs`, `AGENTS.md`.
- **Verification:**
  - `cargo fmt --check` — passed.
  - `cargo clippy -p fetchly --all-targets -- -D warnings` — passed.
  - `cargo clippy -p fetchly-ui --all-targets -- -D warnings` — passed.
  - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` — passed.
  - `cargo test -p fetchly` — 10 yt-dlp + 3 CSP config + 3 PoC fixture tests passed (16 total).
  - `cargo test -p fetchly-ui` — 15 protocol tests passed.
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown` — passed.
  - `trunk build` — passed.
  - Manual: 720p download/mux exit `0` (12.9 s; 21,082,324 bytes; AV1 1280x720 + AAC stereo; full decode ok; `ffplay` exit `0`); progress template and `after_move:filepath` verified incl. `NA` and non-English locale run; flat playlist exit `0` (367 entries, 3.9 s); cancellation mid-download and during actual FFmpeg merge left no orphan processes or partial files; synthetic `sample.mp4` ffprobe/decode/`ffplay` passed; `git status` clean after commit; no dev/engine processes left.
- **Technical debt / follow-ups:** production download/progress adapter and safe final-path verification (T-302/T-303/T-304); Windows Job Object process-tree kill and verification (T-301/T-703); production Linux/Windows embedded-player origin verification (T-101/T-205, D-012/#6); yt-dlp JS runtime requirement (Open Decision #7); codec preference selection (Open Decision #8); per-entry playlist validation/partial failure handling (T-203/T-401); no production parser code was added in this PoC (fixtures + offline fixture tests only).
