# T-002 — Isolated yt-dlp Engine Proof of Concept

| Field | Value |
|---|---|
| Phase | 0 — Technical Proof of Concept (PoC) |
| Status | ⬜ Not started |
| Estimate | 4–6 hours |
| Dependencies | T-001 |
| Priority | Critical |
| Owner | — |

## Goal
Prove that yt-dlp can be invoked as an isolated external process with explicit argument arrays (no shell) to fetch public YouTube video metadata as JSON, with timeout, cancellation, and basic error classification.

## Scope
- **In scope:**
  - A Rust prototype invoking `yt-dlp --ignore-config --dump-single-json --no-playlist --skip-download --no-warnings -- <url>` with separate arguments.
  - Parse the core fields: `id`, `title`, `channel`/`uploader`, `duration`, `thumbnail`, and `formats`.
  - Apply a timeout and cancellation, kill the process tree, and capture stderr without exposing it to the UI.
  - Initial error classification: video unavailable, private, deleted, invalid URL, network failure.
  - Save sanitized real JSON samples in `test-assets/fixtures/` for later reuse.
- **Out of scope:**
  - The production adapter and services (T-202).
  - Search and playlist inspection (T-203, T-204).
  - Any use of cookies, accounts, or restricted content.

## Implementation Steps
1. Run the command manually against 2–3 short public YouTube videos and record which fields are actually present and the yt-dlp version.
2. Implement the Rust PoC prototype that builds the argument array and spawns the process via `tokio::process::Command` with `stdin(null)`.
3. Add timeout and cancellation (kill the process and make sure no children remain) and verify the behavior.
4. Test an unavailable video and a malformed URL, record stderr and exit codes, and draft the error classifier.
5. Save sanitized JSON fixtures and add the “yt-dlp engine” section to `docs/poc_report.md`.

## Deliverables
- A reusable PoC prototype under `src-tauri/src/adapters/` (or a temporary experiments folder to be moved later).
- JSON samples in `test-assets/fixtures/`.
- Engine findings section in `docs/poc_report.md`.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] No shell-string concatenation anywhere; arguments are an explicit array.
- [ ] Timeout and cancellation work and are documented.
- [ ] `--ignore-config` and `--` before the URL are both applied.

## Testing & Verification
- Manual run against a public YouTube video and an unavailable one.
- Unit test parsing a saved JSON fixture.
- Test cancelling an in-flight process.

## Expected Files
- `src-tauri/src/adapters/` (PoC prototype)
- `test-assets/fixtures/video-info.json`
- `docs/poc_report.md`

## Notes & Risks
- yt-dlp output shifts between versions; keep parsing tolerant of missing fields.
- `--ignore-config` prevents user configuration from affecting app behavior.
- Never add download, exec, or cookie-file options.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
