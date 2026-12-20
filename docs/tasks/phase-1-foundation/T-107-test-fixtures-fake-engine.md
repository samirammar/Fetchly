# T-107 — Local Test Fixtures & Fake Engine

| Field | Value |
|---|---|
| Phase | 1 — Foundation & Architecture |
| Status | ⬜ Not started |
| Estimate | 3–4 hours |
| Dependencies | T-101, T-102 |
| Priority | Important |
| Owner | — |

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
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Automated tests using these fixtures never touch the network.
- [ ] The fake engine covers at least: success, failure, slow progress, cancellation, and partial playlist failure.
- [ ] Fixtures stay small (under 2 MB total).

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
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
