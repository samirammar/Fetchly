# Fetchly Test Support — Offline Fixtures & Fake Engine

This directory contains the offline test infrastructure for Fetchly:

- `test-assets/fixtures/` — sanitized JSON, error stderr, and numeric progress samples.
- `test-assets/sample.mp4` — a tiny synthetic video used by download/library tests.
- `test-support/fake-engine/` — the `fetchly-fake-engine` workspace binary, a pure-Rust
  deterministic stand-in for `yt-dlp`.

Everything here is local-only: **no test may touch the internet**, and no fixture contains
copyrighted media, live stream URLs, signatures, cookies, or personal data.

## Fixtures (`test-assets/`)

| File | Size | Purpose |
|---|---:|---|
| `sample.mp4` | 52,696 B | Synthetic 2.0 s, 320×180 @ 25 fps H.264 + mono AAC clip (generated with FFmpeg `testsrc` + `sine` in T-004). Verified with `ffprobe`; starts with an `ftyp` box. |
| `fixtures/video-info.json` | 5,744 B | Sanitized `yt-dlp --dump-single-json` output for `jNQXAC9IVRw` (24 formats, thumbnail sanitized to `https://i.ytimg.com/vi/<id>/hqdefault.jpg`). |
| `fixtures/video-info-alt.json` | 3,626 B | Second sanitized video sample (`_OBlgSz8sSM`, 16 formats) for parser tolerance tests. |
| `fixtures/video-info-live.json` | 330 B | Sanitized live broadcast metadata (`live_status: is_live`, `is_live: true`, no duration). |
| `fixtures/video-info-scheduled.json` | 342 B | Sanitized upcoming/scheduled premiere metadata (`live_status: is_upcoming`, `is_upcoming: true`). |
| `fixtures/video-info-unavailable.json` | 256 B | Sanitized unavailable/private metadata (`availability: private`). |
| `fixtures/playlist.json` | 100,579 B | Full sanitized flat playlist snapshot (367 entries, no URLs/thumbnails/forwarded-IP fields). |
| `fixtures/playlist-small.json` | 1,419 B | Small 4-entry sanitized playlist (`PLfetchlyTestSmall01`) used by fake-engine playlist downloads and focused tests. |
| `fixtures/playlist-with-unavailable.json` | 1,544 B | 5-entry sanitized playlist (`PLfetchlyTestUnavail`) mixing available entries with `[Private video]`, `[Deleted video]`, and a missing-ID entry for T-203/T-207 tests. |
| `fixtures/playlist-empty.json` | 299 B | Empty sanitized playlist (`PLfetchlyTestEmpty01`, `playlist_count: 0`, `entries: []`) for `PlaylistEmpty` mapping. |
| `fixtures/playlist-large.json` | 233,363 B | 1,005-entry sanitized playlist (`PLfetchlyTestLarge01`) used to verify the T-203 1,000-entry cap and order preservation. |
| `fixtures/search-results.json` | 1,507 B | Sanitized `ytsearch` flat-playlist JSON with 5 entries; mixes complete entries with one missing `duration` and one missing channel fields. |
| `fixtures/search-results-mixed.json` | 1,121 B | 6-entry sanitized search output mixing 2 valid entries with an invalid short ID, missing ID, numeric ID, and `null` entry for T-204 invalid-entry filtering tests. |
| `fixtures/progress-lines.txt` | 3,277 B | 42 real numeric progress lines from T-004 (two download phases, `NA` handling, final `filepath=` line). |
| `fixtures/progress-lines-edge-cases.txt` | 378 B | 6 numeric progress lines covering `downloaded=0`, `total=NA`, `total_est=NA`, `speed=NA`, `eta=NA`, and completion. |
| `fixtures/errors/*.stderr.txt` | 27–131 B each | 20 single-line sanitized `yt-dlp` stderr samples (13 original + 7 T-405 classification samples; see below). |

Total `test-assets/` size: ~398 KiB (well under the 2 MB budget; enforced by
`test-support/fake-engine/tests/fixtures.rs`).

### Error stderr samples (`test-assets/fixtures/errors/`)

| File | Fake-engine `--error` kind | Expected classification (T-002 `EngineError`) |
|---|---|---|
| `private-video.stderr.txt` | `private` | `PrivateVideo` |
| `video-unavailable.stderr.txt` | `unavailable` | `VideoUnavailable` |
| `deleted-video.stderr.txt` | `deleted` | `DeletedVideo` |
| `sign-in-required.stderr.txt` | `sign-in` | `Blocked` |
| `network-error.stderr.txt` | `network` | `Network` |
| `invalid-url.stderr.txt` | `invalid-url` | `InvalidUrl` |
| `format-unavailable.stderr.txt` | `format-unavailable` | `ProcessFailed { exit_code: Some(1) }` |
| `generic-failure.stderr.txt` | `generic` | `ProcessFailed { exit_code: Some(1) }` |
| `geo-blocked.stderr.txt` | — (T-202 fixture) | T-202 adapter: `ErrorCode::GeoBlocked` |
| `live-event.stderr.txt` | — (T-202 fixture) | T-202 adapter: `ErrorCode::LiveUnsupported` |
| `playlist-private.stderr.txt` | — (T-203 fixture) | T-203 adapter: `ErrorCode::PlaylistUnavailable` |
| `playlist-not-found.stderr.txt` | — (T-203 fixture) | T-203 adapter: `ErrorCode::PlaylistUnavailable` |
| `playlist-empty.stderr.txt` | — (T-203 fixture) | T-203 adapter: `ErrorCode::PlaylistEmpty` |
| `engine-missing.stderr.txt` | — (T-405 fixture) | Unified classifier: `ErrorCode::EngineNotInstalled` |
| `ffmpeg-missing.stderr.txt` | — (T-405 fixture) | Unified classifier: `ErrorCode::FfmpegNotInstalled` |
| `disk-full.stderr.txt` | — (T-405 fixture) | Unified classifier: `ErrorCode::DiskFull` |
| `permission-denied.stderr.txt` | — (T-405 fixture) | Unified classifier: `ErrorCode::PermissionDenied` |
| `file-exists.stderr.txt` | — (T-405 fixture) | Unified classifier: `ErrorCode::FileExists` |
| `canceled.stderr.txt` | — (T-405 fixture) | Unified classifier: `ErrorCode::Canceled` |
| `timeout.stderr.txt` | — (T-405 fixture) | Unified classifier: `ErrorCode::EngineTimeout` |

All samples are one line, end with `\n`, and contain no URLs, filesystem paths, cookies,
tokens, or signatures. `src-tauri/tests/offline_fixtures.rs` verifies that
`classify_stderr` maps the original eight samples to the expected T-002 category;
`src-tauri/tests/youtube_metadata.rs` verifies that `classify_metadata_stderr`
maps all ten video samples (including the T-202 geo-blocked and live-event samples);
`src-tauri/tests/playlist_metadata.rs` verifies that `classify_playlist_stderr` maps
the playlist samples and reusable network/sign-in/unavailable samples to the expected
shared `ErrorCode`; `src-tauri/tests/search.rs` verifies that `classify_search_stderr`
maps the reusable network/sign-in/invalid-url/generic samples to the expected shared
`ErrorCode`; `src-tauri/src/errors/classify.rs` and
`src-tauri/tests/error_taxonomy.rs` verify all 20 samples across metadata, playlist,
search, and download contexts through the unified T-405 classifier.

### Fixture sanitization rules

- Keep only core metadata fields; drop `url`, `webpage_url`, `thumbnails`, manifests,
  fragments, headers, cookies, signatures, `__x_forwarded_for_ip`, and query strings.
- The only allowed URL form is the thumbnail in `video-info*.json`
  (`https://i.ytimg.com/vi/<id>/hqdefault.jpg`), without query parameters.
- `search-results.json`, `playlist*.json`, and error stderr samples must contain no
  `http://`, `https://`, or `ytimg` strings.
- Keep the aggregate `test-assets/` directory under 2 MB.

## Fake engine (`fetchly-fake-engine`)

`test-support/fake-engine` is a `publish = false` workspace member producing a pure-Rust,
cross-platform binary (`fetchly-fake-engine` / `fetchly-fake-engine.exe`). It embeds the
fixtures above at compile time, uses no network, spawns no shell, and does not read stdin.

```bash
cargo build -p fetchly-fake-engine
cargo test -p fetchly-fake-engine
# Binary: target/debug/fetchly-fake-engine (add .exe on Windows)
```

### Selecting a scenario

The scenario can be selected by argument or environment variable:

```text
--scenario <name>                          # takes precedence over the environment
FETCHLY_FAKE_ENGINE_SCENARIO=<name>        # used when --scenario is absent
--error <kind>                             # takes precedence over the environment
FETCHLY_FAKE_ENGINE_ERROR=<kind>           # used when --error is absent
--pid-file <path>                          # explicit PID file (wins over the env)
FETCHLY_FAKE_ENGINE_PID_FILE=<path>        # used when --pid-file is absent
```

If neither scenario is set, the default scenario is `success`; if neither error kind is
set, the default error is `unavailable`. Unknown scenario/error names exit with code `2`
and a clear message on stderr. The `--scenario=<name>` and `--error=<kind>` forms are
also accepted. `FETCHLY_FAKE_ENGINE_ERROR` lets adapter tests that use fixed argument
arrays select a sanitized failure sample (for example `network`) without injecting
fake-engine flags into the adapter's arguments.

| Scenario | Download-mode behavior | Exit code |
|---|---|---:|
| `success` | Emits 6 deterministic numeric progress lines per item, writes `sample.mp4` bytes to the output path, prints `filepath=<path>` when `--print` asks for filepath. | `0` |
| `slow` | Same as `success`, with a default 150 ms delay between progress lines (override with `--step-delay-ms`). Lines are flushed immediately so streaming/cancellation tests can observe progress. | `0` |
| `failure` | Writes nothing; prints the sanitized stderr sample selected by `--error` (default `unavailable`). | `1` |
| `cancel` | Download mode: streams progress slowly, creates `<output>.part`, never creates the final file; when killed by the caller the process terminates immediately. If left alive until `--duration-ms` (default 30000 ms), prints `ERROR: Interrupted by user` and exits `130`. Metadata mode (`--dump-single-json`): produces no stdout, waits for `--duration-ms`, then exits `130`. | killed / `130` |
| `playlist` | Downloads all 4 entries of `playlist-small.json` in order with per-item progress and `filepath=` lines. In metadata mode it emits the full 367-entry `playlist.json`. | `0` |
| `partial-playlist` | Downloads the 4 entries of `playlist-small.json`, but item 2 fails with the sanitized `--error` stderr. Without `--ignore-errors` it stops at item 2; with `--ignore-errors` it skips item 2 and downloads items 3 and 4. | `1` |
| `playlist-unavailable` | Metadata-mode fixture: emits `playlist-with-unavailable.json` (5 entries with private/deleted/missing-ID items). Download mode behaves like `playlist`. | `0` |
| `playlist-empty` | Metadata-mode fixture: emits `playlist-empty.json` (`playlist_count: 0`, empty `entries`). Download mode behaves like `playlist`. | `0` |
| `playlist-large` | Metadata-mode fixture: emits the 1,005-entry `playlist-large.json` for the T-203 entry cap. Download mode behaves like `playlist`. | `0` |
| `spawn-child` | Requires `--pid-file <path>`. Spawns `fetchly-fake-engine --scenario sleep-child --pid-file <path> --duration-ms <ms>` (same process group on Unix), writes its own PID to `<path>.parent`, and waits for the child. Used by T-301 process-tree termination tests. | child's / killed |
| `sleep-child` | Writes its own PID to `--pid-file` when given and sleeps for `--duration-ms` (default 30000 ms). Internal helper for `spawn-child`. | `0` |

`--version` / `-V` always prints `2026.12.21-fetchly-fake` and exits `0` (it ignores the
scenario, so version probes work regardless of an ambient scenario variable).

In download mode (`success`, `slow`, `failure`, `cancel`, and playlist scenarios), the binary
writes its own PID to `--pid-file` or `FETCHLY_FAKE_ENGINE_PID_FILE` when configured (the
explicit flag wins). Metadata mode (`--dump-single-json`), `--version`, and the internal
`spawn-child`/`sleep-child` helpers keep their own PID-file behavior. T-303's download manager
tests use this env to verify that pause/cancel/shutdown actually terminate the engine process.

### Options

| Option | Meaning |
|---|---|
| `--scenario <name>` | Scenario from the table above (also `--scenario=<name>`). |
| `--error <kind>` | Error fixture for `failure` and the failing item of `partial-playlist`: `private`, `unavailable`, `deleted`, `sign-in`, `network`, `invalid-url`, `format-unavailable`, `generic` (default `unavailable`; `FETCHLY_FAKE_ENGINE_ERROR` overrides the default when the flag is absent). |
| `--cookies <path>` | Ordinary yt-dlp-compatible flag accepted for authorized-private offline coverage (T-807). When `--scenario failure --error private` is active and `<path>` is an existing non-empty regular file, the run behaves as authorized: metadata mode emits the normal fixture JSON and download mode behaves like `success`. Otherwise it keeps the normal `failure` behavior (prints the private stderr fixture, exit `1`). The file contents are never read or printed; only existence and size are checked. |
| `--step-delay-ms <ms>` | Delay between progress lines. Defaults: `success`/`playlist`/`partial-playlist` `0`, `slow` `150`, `cancel` `200` (cancel clamps to at least 1 ms). |
| `--duration-ms <ms>` | Maximum lifetime of `cancel` before it self-interrupts with exit `130` (default `30000`). |
| `--output-file <path>` | Explicit final output path for single-video scenarios (`success`, `slow`, `cancel`). Rejected with exit `2` for playlist scenarios. |
| `-P <dir>` / `--paths <dir>` | Base output directory for relative `-o` templates (and default filenames). |
| `-o <template>` / `--output <template>` | Output template. Relative paths resolve under `-P` (or the current directory). Defaults: `%(id)s.%(ext)s` for single videos; `%(playlist_index)03d - %(title)s [%(id)s].%(ext)s` for playlists. |
| `--print <spec>` | When `<spec>` contains `filepath` (for example `after_move:filepath`), prints `filepath=<absolute path>` after each completed file. |
| `--ignore-errors` | Continue with remaining playlist items after a failed item in `partial-playlist`. |
| `--continue` | Resume semantics for `success`/`slow`/playlist download scenarios (T-404): if `<output>.part` already exists as a valid non-empty prefix of `sample.mp4`, append the remaining bytes and emit only progress steps beyond the existing prefix; corrupt/non-prefix or zero-byte partial data is discarded and the download restarts deterministically from byte zero. Without `--continue` the `.part` is always rewritten from the start. |
| `--dump-single-json` | Metadata mode: prints fixture JSON instead of downloading (see below). |
| `--flat-playlist` | Accepted for yt-dlp compatibility (combine with `--dump-single-json` for playlist/search JSON). |
| `--pid-file <path>` | PID file written by `sleep-child` and passed through by `spawn-child` for process-tree tests; in download mode the engine writes its own PID here (or to `FETCHLY_FAKE_ENGINE_PID_FILE` when the flag is absent; the flag wins). Also `--pid-file=<path>`. |
| `--` | End of options; the next argument is treated as the URL. |

Unrecognized flags are ignored so the binary can replace `yt-dlp` in argument-array tests.
URL-like positionals (`http://`, `https://`, `ytsearch...`) are recognized even without
`--`. Supported output-template placeholders: `%(id)s`, `%(title)s`, `%(ext)s` (`mp4`),
`%(playlist_index)s`, `%(playlist_index)0Nd`, `%(autonumber)s`, `%(autonumber)0Nd`.
Unknown placeholders are preserved verbatim. Titles are sanitized for Linux and Windows
filename rules (`< > : " / \ | ? *` and control characters become `_`). If a rendered
template has no extension, `.mp4` is appended. `--output-file` is used literally.

### Metadata mode

With `--dump-single-json`, the engine prints fixture JSON and exits `0`:

- URL starting with `ytsearch<limit>:<query>` (case-insensitive prefix, default limit 10):
  `search-results.json`, truncated to `min(limit, 5)` entries with `playlist_count`, `id`,
  and `title` updated deterministically. `ytsearch0:` returns zero entries.
- URL containing `list=` or `/playlist`, or any playlist scenario: the fixture
  selected by the scenario: `playlist` / `partial-playlist` → `playlist.json`
  (367 entries), `playlist-unavailable` → `playlist-with-unavailable.json`,
  `playlist-empty` → `playlist-empty.json`, `playlist-large` →
  `playlist-large.json`.
- Any other URL (or no URL): `video-info.json`; the reported `id` is updated to the
  requested 11-character video ID (defaulting to `jNQXAC9IVRw` when none is present), and
  `_OBlgSz8sSM` uses its download-mode title (`Charlie bit my finger - again !`) so
  metadata ID-match validation and filenames stay consistent for arbitrary offline test IDs.

`failure` overrides metadata mode and prints the selected stderr sample with exit `1`;
`cancel` with `--dump-single-json` waits silently until killed or `--duration-ms` elapses.

### Deterministic output & files

- Progress lines always use stable ASCII keys:
  `downloaded=<bytes> total=<bytes> total_est=NA speed=<bytes/s or NA> eta=<seconds or NA>`.
  For each item the steps are 10/35/65/90/100 % of the 52,696-byte sample (`eta` 5/3/2/1/0)
  followed by a completion line with `eta=NA`.
- Output file contents are exactly `test-assets/sample.mp4` (52,696 bytes).
- While writing, the engine streams bytes into `<output>.part`. On success it replaces any
  existing final path and renames the `.part` file to the final name; the final path never
  exists before completion. `failure` creates no files. `cancel` leaves only
  `<output>.part` (at most 90 % of the sample) and never a final file.
- With `--continue` (always passed by the production download adapter), the engine resumes a
  valid existing `.part` prefix by appending the remaining sample bytes and skipping progress
  steps already covered by the prefix. A corrupt/non-prefix or zero-byte `.part` is discarded
  and restarted from byte zero, modeling a resumable engine's safe restart-from-scratch
  behavior. Without `--continue` the `.part` file is always rewritten from the start.
- `filepath=<path>` is printed only when `--print` contains `filepath`; paths are lexically
  normalized absolute paths (no symlink resolution), so they compare predictably across
  platforms using `Path`/`PathBuf`.
- No timestamps, random values, hostnames, or locale-dependent text appear in stdout,
  stderr, file names, or file contents.

### Manual examples

```bash
# Success: writes the configured file and reports progress + filepath
cargo run -p fetchly-fake-engine -- \
  --scenario success --output-file /tmp/opencode/fake/success.mp4 \
  --print after_move:filepath

# Slow progress (150 ms default per step; override for fast tests)
cargo run -p fetchly-fake-engine -- \
  --scenario slow --step-delay-ms 25 --output-file /tmp/opencode/fake/slow.mp4

# Failure with a specific sanitized stderr sample (exit 1, no files)
cargo run -p fetchly-fake-engine -- --scenario failure --error private

# Cancellation: emits progress, leaves a .part file, exits 130 after 300 ms
cargo run -p fetchly-fake-engine -- \
  --scenario cancel --duration-ms 300 --step-delay-ms 40 \
  --output-file /tmp/opencode/fake/cancel.mp4

# Playlist download (4 numbered files from playlist-small.json)
cargo run -p fetchly-fake-engine -- \
  --scenario playlist -P /tmp/opencode/fake/playlist --print after_move:filepath

# Partial playlist failure (stops at item 2; add --ignore-errors to keep going)
cargo run -p fetchly-fake-engine -- \
  --scenario partial-playlist --error sign-in --ignore-errors \
  -P /tmp/opencode/fake/partial -o "%(playlist_index)03d.%(ext)s" \
  --print after_move:filepath

# Metadata dumps and version
cargo run -p fetchly-fake-engine -- --dump-single-json -- \
  https://www.youtube.com/watch?v=jNQXAC9IVRw
cargo run -p fetchly-fake-engine -- --dump-single-json --flat-playlist -- \
  "ytsearch3:public domain"
cargo run -p fetchly-fake-engine -- --scenario playlist-unavailable \
  --flat-playlist --dump-single-json -- \
  "https://www.youtube.com/playlist?list=PLfetchlyTestUnavail"
cargo run -p fetchly-fake-engine -- --version

# Scenario from the environment
FETCHLY_FAKE_ENGINE_SCENARIO=failure \
  cargo run -p fetchly-fake-engine -- --error network
```

### Using the fake engine in adapter/service tests

- Point the engine binary path at `env!("CARGO_BIN_EXE_fetchly-fake-engine")` from a test in
  the workspace, or at `target/debug/fetchly-fake-engine(.exe)` for manual runs.
- Tests in the `fetchly` package (`src-tauri/tests/youtube_metadata.rs`,
  `src-tauri/tests/playlist_metadata.rs`) cannot use
  `CARGO_BIN_EXE_fetchly-fake-engine`; they locate the binary next to the test executable
  (`<target>/<profile>/fetchly-fake-engine(.exe)`) and, when `cargo test -p fetchly` is run
  without building the fake engine, run `cargo build --offline -p fetchly-fake-engine` once
  into the same target directory. `cargo test --workspace` already builds the binary, so no
  nested build runs.
- Choose the scenario with `--scenario` or by setting `FETCHLY_FAKE_ENGINE_SCENARIO` via
  `Command::env` / `tokio::process::Command::env`. Remember `Command` inherits the parent
  environment by default; clear the variable when a test must not see an ambient value.
- Keep using the production safety rules: spawn with explicit argument arrays (never a
  shell command string), set `stdin(Stdio::null())`, pass `--ignore-config` and `--` before
  the URL, enforce timeouts, and terminate the process tree on cancellation. The fake
  engine ignores those real yt-dlp flags unless they are its own options.
- For cancellation tests, spawn the `cancel` scenario with piped stdout, read the first
  progress line, then trigger cancellation/timeout and assert that the final file is absent
  and the process exits promptly. The `.part` file is intentionally left behind, matching
  real `yt-dlp` behavior.
- Tests using these fixtures must not invoke the real `yt-dlp`/`FFmpeg` or make network
  calls. `sample.mp4` is synthetic and safe to copy into temporary folders.
- See `test-support/fake-engine/tests/scenarios.rs` and `tests/fixtures.rs` for complete
  offline examples, `src-tauri/tests/playlist_metadata.rs` for the T-203 playlist
  metadata integration tests, `src-tauri/tests/search.rs` for the T-204 search
  integration tests (success/limit/failure/timeout/cancel; failure uses
  `FETCHLY_FAKE_ENGINE_ERROR=network`), `src-tauri/tests/engine_manager.rs` for the
  T-301 engine discovery/version-probe and process-tree termination tests,
  `src-tauri/tests/download_engine.rs` for the T-302 download adapter tests
  (success/failure/cancel/timeout/slow-progress plus numeric progress fixture
  and final-path verification), `src-tauri/tests/download_manager.rs` for the
  T-303 queue tests (FIFO/concurrency, pause/resume, cancel cleanup and PID
  termination via `FETCHLY_FAKE_ENGINE_PID_FILE`, bounded retry, failures,
  throttled progress/events, shutdown, and no-auto-start restart checks),
  `src-tauri/tests/output_planner.rs` for the T-304 planner tests
  (safe/conflict-free naming and planned playlist folders with the fake
  engine, repository-backed duplicate checks, manager duplicate blocking and
  overwrite avoidance), `src-tauri/tests/resume_reconciliation.rs` for the
  T-404 resume/startup-reconciliation tests (stale running rows reconciled to
  paused with no auto-start/events, graceful shutdown and hard-crash re-init on
  the same DB/folder, explicit resume reusing the same template with
  `--continue` and deterministic prefix continuation, corrupt/zero-byte
  partial safe restart/cleanup preserving unrelated files, tracked
  fragment/sidecar cancel cleanup with playlist-peer isolation), and
  `src-tauri/tests/offline_fixtures.rs` for classifier fixture tests.
