# T-107 — Local Test Fixtures & Fake Engine

| Field | Value |
|---|---|
| Phase | 1 — Foundation & Architecture |
| Status | ✅ Completed |
| Estimate | 3–4 hours |
| Dependencies | T-101, T-102 |
| Priority | Important |
| Owner | OpenCode agent |

## Goal
Build a fully offline test setup: YouTube JSON samples, a tiny generated test video, and a fake engine binary that mimics yt-dlp so process handling, progress, failures, and cancellation can be tested without the internet.

## Scope
- **In scope:**
  - Fixtures in `test-assets/fixtures/`: video info, playlist, search results, error stderr samples, numeric progress lines.
  - A tiny generated `test-assets/sample.mp4` (FFmpeg test pattern, a few seconds, small size).
  - Workspace test crate `test-support/fake-engine` producing a binary that emulates yt-dlp scenarios (success, slow, failure, cancel, playlist, partial failure).
  - Document fixture and fake-engine usage in `test-support/README.md`.
- **Out of scope:**
  - Network calls to YouTube or any external site in automated tests.
  - Copyrighted media.
  - Full UI E2E tests (T-702).

## Implementation Steps
1. Collect and sanitize JSON samples from T-002/T-004 results into `test-assets/fixtures/`.
2. Generate a very short `sample.mp4` using FFmpeg (`testsrc` + `sine`) and commit it.
3. Create the `test-support/fake-engine` crate: read a scenario from an environment variable/argument, print JSON/progress lines, and write the output file.
4. Write a self-test for the fake engine and verify it works.
5. Document how to use fixtures and the fake engine in adapter/service tests.

## Deliverables
- `test-assets/fixtures/*.json` and `progress-lines.txt`.
- `test-assets/sample.mp4`.
- `test-support/fake-engine/` and `test-support/README.md`.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] Automated tests using these fixtures never touch the network.
- [x] The fake engine covers at least: success, failure, slow progress, cancellation, and partial playlist failure.
- [x] Fixtures stay small (under 2 MB total).

## Testing & Verification
- Run the fake engine manually and check its output.
- Unit/self test inside the test crate.

## Expected Files
- `test-assets/fixtures/`
- `test-assets/sample.mp4`
- `test-support/fake-engine/Cargo.toml`
- `test-support/fake-engine/src/main.rs`
- `test-support/README.md`

## Notes & Risks
- Add the test crate to the workspace with `publish = false`.
- Keep the fake engine buildable on Linux and Windows (pure Rust is better than shell scripts).
- Tests may also use an injectable `ProcessRunner` trait with an in-memory fake implementation.

## Execution Log
- **Started:** 2026-12-21 (owner: OpenCode agent)
- **Completed:** 2026-12-21 (owner: OpenCode agent)
- **What changed:**
  - **Fixtures:** inspected the existing `test-assets/fixtures/video-info.json`, `video-info-alt.json`, `playlist.json`, `progress-lines.txt`, and `test-assets/sample.mp4` and kept them unchanged (existing T-002/T-004 tests assert their exact shapes/counts). Re-verified `sample.mp4` with `ffprobe`: 2.0 s, 320x180 @ 25 fps H.264 + mono AAC, 52,696 bytes, synthetic `testsrc` + `sine` (no copyrighted media; no regeneration needed). Added `search-results.json` (sanitized flat `ytsearch` sample with 5 entries, including one missing `duration` and one missing channel fields), `playlist-small.json` (sanitized 4-entry playlist `PLfetchlyTestSmall01` derived from the public-domain playlist fixture), `progress-lines-edge-cases.txt` (6 numeric lines covering `downloaded=0`, `total=NA`, `total_est=NA`, `speed=NA`, `eta=NA`, completion), and `errors/` with 8 single-line sanitized stderr samples (`private-video`, `video-unavailable`, `deleted-video`, `sign-in-required`, `network-error`, `invalid-url`, `format-unavailable`, `generic-failure`). Total `test-assets/` is 169,886 bytes (well under 2 MB).
  - **Fake engine crate:** added `test-support/fake-engine` (`package fetchly-fake-engine`, `publish = false`, pure Rust with existing `serde_json` as the only dependency) to the workspace members; it constructs a cross-platform binary that embeds the fixtures and `sample.mp4` via `include_str!`/`include_bytes!` and never touches the network, spawns a shell, or reads stdin. Scenario selection is `--scenario <name>` or `FETCHLY_FAKE_ENGINE_SCENARIO` (argument wins, default `success`). Implemented scenarios `success`, `slow`, `failure`, `cancel`, `playlist`, `partial-playlist`; options `--error <kind>`, `--step-delay-ms`, `--duration-ms`, `--output-file`, `-o/--output`, `-P/--paths`, `--print` (filepath), `--ignore-errors`, `--dump-single-json`, `--flat-playlist`, `--version`/`-V`, and `--` URL separator. Unrecognized yt-dlp flags are ignored so it drops into argument-array process-runner tests. Metadata mode emits `video-info.json`, full `playlist.json`, or `search-results.json` truncated to the `ytsearchN:` limit; `--version` prints `2026.12.21-fetchly-fake`. Download mode streams 6 deterministic numeric progress lines per item, writes bytes incrementally to `<output>.part`, replaces/renames to the final file only on completion, and prints `filepath=<absolute path>` only when `--print` asks for filepath. `failure` writes nothing and emits the selected sanitized stderr sample (exit 1); `cancel` streams progress/`.part` until killed or exits 130 with `ERROR: Interrupted by user` at `--duration-ms` (default 30 s); `playlist` downloads the 4 entries of `playlist-small.json` with the numbered default template; `partial-playlist` fails item 2 with the selected stderr sample, stops or continues with `--ignore-errors`, and exits 1. Output templates support `%(id)s`, `%(title)s`, `%(ext)s`, `%(playlist_index)s`/`0Nd`, `%(autonumber)s`/`0Nd`, preserve unknown placeholders, sanitize titles for Windows/Linux, and append `.mp4` when no extension is rendered.
  - **Tests:** 16 unit tests in `test-support/fake-engine/src/main.rs` (scenario/error parsing, env/arg precedence, yt-dlp-style arg handling, template rendering/preservation, filename sanitization, relative/absolute path resolution, search limits, vector checks); 4 fixture-hygiene tests in `tests/fixtures.rs` (2 MB budget, JSON validity/sanitization, error sample hygiene, numeric progress edge cases); 11 CLI self-tests in `tests/scenarios.rs` (success, env/arg selection, all 8 failure kinds, slow streaming, kill-cancel, self-expiry cancel, playlist, partial playlist with and without `--ignore-errors`, metadata modes, template download, version/usage errors); 2 tests in `src-tauri/tests/offline_fixtures.rs` wiring the sanitized stderr samples to the T-002 `classify_stderr` classifier and validating search/playlist-small fixtures against shared ID validators.
  - **Documentation:** added `test-support/README.md` covering fixture inventory and sanitization rules, fake-engine build/test commands, scenario/option tables, metadata modes, determinism and `.part` semantics, manual examples, and safe adapter/service test usage.
- **Decisions/Deviations:** Recorded as **D-020** in `docs/PROGRESS.md` and `docs/implementation_plan.md` (test-support contract: fixture names/sanitization, fake-engine CLI/env/scenario contract, embedded-fixture metadata modes, deterministic sample output via `.part` + rename, `.part` left on cancel, unknown yt-dlp flags ignored, pure Rust + `serde_json`, offline guarantee). Deviations/notes: existing `sample.mp4` and T-002/T-004 fixtures were reused unchanged after verification instead of being regenerated/rewritten; adding the workspace member only appends `fetchly-fake-engine` to `Cargo.lock` (no new external packages). No production app code, UI code, or Tauri capabilities changed.
- **Files:**
  - `Cargo.toml`, `Cargo.lock`
  - `test-support/fake-engine/Cargo.toml`, `test-support/fake-engine/src/main.rs`, `test-support/fake-engine/tests/scenarios.rs`, `test-support/fake-engine/tests/fixtures.rs`, `test-support/README.md`
  - `test-assets/fixtures/search-results.json`, `test-assets/fixtures/playlist-small.json`, `test-assets/fixtures/progress-lines-edge-cases.txt`, `test-assets/fixtures/errors/*.stderr.txt` (8 files)
  - `src-tauri/tests/offline_fixtures.rs`
  - `docs/tasks/phase-1-foundation/T-107-test-fixtures-fake-engine.md`, `docs/PROGRESS.md`, `docs/implementation_plan.md`, `AGENTS.md`
- **Tests/Verification:**
  - `cargo fmt --check` ✅
  - `cargo clippy --workspace --all-targets -- -D warnings` ✅
  - `cargo test -p fetchly-fake-engine` — 16 unit + 4 fixture + 11 scenario tests = 31 passed ✅
  - `cargo test -p fetchly -p fetchly-shared` — `fetchly`: 41 unit + 3 CSP + 7 database + 2 offline_fixtures + 3 PoC fixtures + 4 settings = 60 passed; `fetchly-shared`: 30 passed ✅
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown` ✅
  - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown --all-targets -- -D warnings` ✅
  - `cargo test -p fetchly-ui` — 39 passed ✅
  - Manual scenario runs (`target/debug/fetchly-fake-engine`): `success` exit 0, 6 progress lines + `filepath=`, 52,696-byte output equal to `sample.mp4`, no `.part`; `slow --step-delay-ms 20` exit 0 with same output; `failure --error private` exit 1, exact sanitized stderr, no stdout/files/dirs created; `cancel --duration-ms 250 --step-delay-ms 40` exit 130, 7 progress lines, only `cancel.mp4.part` (no final file); `playlist` exit 0 with 4 numbered files and 28 stdout lines; `partial-playlist --error unavailable` exit 1 with only `001.mp4`; `partial-playlist --error private --ignore-errors` exit 1 with `001.mp4`, `003.mp4`, `004.mp4`; `FETCHLY_FAKE_ENGINE_SCENARIO=failure --error network` exit 1 with network sample; env `failure` overridden by `--scenario success` wrote the output file; `--version` printed `2026.12.21-fetchly-fake`; metadata dumps returned valid video JSON (5,744 B), playlist JSON (100,507 B), and `ytsearch3:` JSON with 3 entries (739 B) ✅
  - `du -sb test-assets` — 169,886 bytes (< 2 MB) ✅
- **Technical debt / follow-ups:** the fake engine supports only the template placeholders needed by planned adapters (no truncation/conditional format specs); playlist scenarios always use the fixed 4 entries of `playlist-small.json` and metadata mode always returns the full 367-entry playlist fixture for playlist URLs; metadata `cancel` mode has no readiness marker (tests coordinate via a short delay or timeout); Windows process-kill/Job Object and rename behavior uses portable std APIs but awaits a Windows runner (T-301/T-701); T-301 will need a child-process-spawn scenario for process-tree kill tests; stderr samples cover current classifier categories only (geo-blocked/live classification belongs to T-202/T-405).
