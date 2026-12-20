# T-002 — Isolated yt-dlp Engine Proof of Concept

| Field | Value |
|---|---|
| Phase | 0 — Technical Proof of Concept (PoC) |
| Status | ✅ Completed |
| Estimate | 4–6 hours |
| Dependencies | T-001 |
| Priority | Critical |
| Owner | OpenCode agent |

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
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] No shell-string concatenation anywhere; arguments are an explicit array.
- [x] Timeout and cancellation work and are documented.
- [x] `--ignore-config` and `--` before the URL are both applied.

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
- **Started:** 2026-12-21
- **Completed:** 2026-12-21
- **Owner:** OpenCode agent
- **What was done:**
  - Ran `yt-dlp 2026.12.12` manually with `--ignore-config --dump-single-json --no-playlist --skip-download --no-warnings -- <url>` against public videos `jNQXAC9IVRw` ("Me at the zoo", 19 s, 24 formats), `_OBlgSz8sSM` ("Charlie bit my finger - again !", 56 s, 16 formats), and `dQw4w9WgXcQ` (213 s, 48 formats); all exited `0` with empty stderr.
  - Tested failure cases: unavailable `aaaaaaaaaaa` and malformed `not-a-url` both exit `1`, print `null` to stdout, and emit raw stderr messages (kept internal); implemented classification for unavailable, private, deleted, invalid URL, network, bot-check/blocked, timeout, canceled, parse, and process failures.
  - Implemented the Rust PoC under `src-tauri/src/adapters/yt_dlp.rs` (module declared from `adapters/mod.rs` and `lib.rs`): explicit argument array with `--ignore-config` and `--` before the URL; `stdin(null)`; piped stdout/stderr with caps (4 MiB / 64 KiB); 60 s default timeout with 50 ms polling; cooperative `Arc<AtomicBool>` cancellation; kills the Unix process group (`process_group(0)` + `SIGKILL(-pid)`) and awaits pipe closure; tolerant JSON parser for `id`, `title`, `channel`/`uploader`, `duration`, `thumbnail`, and `formats`; minimal YouTube URL validation; stable error codes and UI-safe messages with no raw stderr.
  - Added dependencies `tokio`, `url`, and Unix `libc` in `src-tauri/Cargo.toml`.
  - Added manual runner `src-tauri/examples/yt_dlp_poc.rs`; verified end-to-end against the public video (`exit 0`, expected metadata), unavailable video (`video_unavailable`, `exit 1`), and malformed URL (`invalid_url`, `exit 1`).
  - Saved sanitized metadata fixtures `test-assets/fixtures/video-info.json` and `test-assets/fixtures/video-info-alt.json` (URL/manifest/header/fragment fields and thumbnail query strings removed; core fields kept).
  - Added 10 unit tests covering fixture parsing, optional-field tolerance, invalid JSON, argument construction, URL validation, error classification, timeout, cancellation, and descendant-process termination.
  - Wrote the yt-dlp engine findings section in `docs/poc_report.md` (T-003 and T-004 sections remain pending).
- **Deviations / technical debt:**
  - URL validation is a minimal PoC check; the authoritative URL parser/normalizer is T-201.
  - Windows process-tree termination (Job Objects) is deferred to T-301; the PoC fallback kills the direct child only.
  - The prototype is not wired into Tauri commands/services (out of scope; production adapter is T-202).
  - The `Blocked` (sign-in/bot-check) category is defensive and was not triggered in this environment; no cookies or bypass mechanisms were used.
  - No architecture decision changed; this implements D-003 for the metadata PoC. The pre-existing non-root workspace profile warning remains deferred to T-101.
- **Files changed:** `src-tauri/src/adapters/mod.rs` (new), `src-tauri/src/adapters/yt_dlp.rs` (new), `src-tauri/examples/yt_dlp_poc.rs` (new), `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml`, `test-assets/fixtures/video-info.json` (new), `test-assets/fixtures/video-info-alt.json` (new), `docs/poc_report.md` (new), `docs/tasks/phase-0-poc/T-002-external-engine-poc.md`, `docs/PROGRESS.md`.
- **Tests / commands:** `cargo fmt --check` (pass); `cargo clippy -p fetchly --all-targets -- -D warnings` (pass); `cargo test -p fetchly` (10 passed, 0 failed); manual network PoC runs via `yt-dlp` and `cargo run -p fetchly --example yt_dlp_poc -- <url>` (public, unavailable, malformed cases as expected). Automated tests use fixtures and synthetic stderr only; no internet access.
