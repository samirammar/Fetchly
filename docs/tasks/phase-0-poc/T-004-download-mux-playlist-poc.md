# T-004 — Download, Mux, Playlist PoC & G0 Report

| Field | Value |
|---|---|
| Phase | 0 — Technical Proof of Concept (PoC) |
| Status | ⬜ Not started |
| Estimate | 5–7 hours |
| Dependencies | T-002, T-003 |
| Priority | Critical |
| Owner | — |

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
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] A muxed 720p video is produced and plays locally.
- [ ] Progress parsing relies on numeric values, not system language.
- [ ] Cancellation leaves no orphan processes.
- [ ] The PoC report and G0 decision are written.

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
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
