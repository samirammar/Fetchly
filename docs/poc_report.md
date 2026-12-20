# Fetchly — Proof of Concept (Gate G0) Report

**Status:** In progress — T-002 engine findings complete; T-003 (embedded player) and T-004 (download/mux/playlist) pending  
**Last updated:** 2026-12-21  
**Owner:** OpenCode agent  
**Target gate:** G0 — PoC Go/No-Go

This report collects the technical findings from the Phase 0 proof-of-concept tasks. Gate G0 remains closed until T-001..T-004 are complete and an explicit **Go** or **No-Go** decision is recorded in [PROGRESS.md](PROGRESS.md).

---

## 1. yt-dlp Engine Findings (T-002)

### Environment

| Component | Version / Value |
|---|---|
| OS | Fedora Linux 44 Workstation (x86_64, Wayland) |
| yt-dlp | `2026.12.12` (`~/.local/bin/yt-dlp`, user install) |
| FFmpeg | `8.1.3` (`/usr/bin/ffmpeg`) |
| Prototype crate | `src-tauri` (`fetchly` / `fetchly_lib`) |

### Invocation contract

The engine is invoked directly as an external process with an explicit argument array. No shell is used, stdin is null, stdout/stderr are captured privately, and `--ignore-config` plus the `--` separator before the URL are always applied:

```text
yt-dlp --ignore-config --dump-single-json --no-playlist --skip-download --no-warnings -- "https://www.youtube.com/watch?v=..."
```

No cookies, browser sessions, accounts, config files, or bypass options are used.

### Manual runs against public YouTube videos

All three runs succeeded with exit code `0` and empty stderr:

| Video URL | Title | Channel | Duration | Formats | Exit | Stderr |
|---|---|---|---:|---:|---:|---|
| `https://www.youtube.com/watch?v=jNQXAC9IVRw` | Me at the zoo | jawed | 19 s | 24 | 0 | empty |
| `https://www.youtube.com/watch?v=_OBlgSz8sSM` | Charlie bit my finger - again ! | HDCYT | 56 s | 16 | 0 | empty |
| `https://www.youtube.com/watch?v=dQw4w9WgXcQ` | Rick Astley - Never Gonna Give You Up (Official Video) (4K Remaster) | Rick Astley | 213 s | 48 | 0 | empty |

Observed top-level fields present in all three responses included `id`, `title`, `channel`, `uploader`, `duration`, `thumbnail`, `formats`, `view_count`, `upload_date`, and `description`.

Format entries vary between videos and entries. Across the three samples:

- `height` / `fps` were present on 12/24, 12/16, and 41/48 formats respectively.
- `filesize` or `filesize_approx` was present on 16/24, 6/16, and 27/48 formats.
- `acodec` was present on 22/24, 14/16, and 46/48 formats.
- Audio-only entries report `vcodec: "none"`; no format in these samples had `has_drm: true`.
- Some format fields (for example `width`, `height`, `fps`) were present but `null`.

The prototype parser therefore treats every field except `id` as optional and tolerates missing or `null` values.

### Error behavior

The unavailable and malformed-URL cases were tested with the same explicit argument array:

| Case | Command target | Exit | stdout | stderr (raw, diagnostic only) | Classification |
|---|---|---:|---|---|---|
| Unavailable video | `https://www.youtube.com/watch?v=aaaaaaaaaaa` | 1 | `null` | `ERROR: [youtube] aaaaaaaaaaa: This video is unavailable` | `VideoUnavailable` (`video_unavailable`) |
| Malformed URL | `not-a-url` | 1 | `null` | `ERROR: [generic] 'not-a-url' is not a valid URL` | `InvalidUrl` (`invalid_url`) |

The Rust prototype validates YouTube URLs before spawning the engine, so `not-a-url` is rejected locally with `InvalidUrl`. The classifier also maps the raw yt-dlp message above to `InvalidUrl` as a fallback.

Draft error categories (stable keys, no raw stderr exposed):

| Category | Stable key | Notes |
|---|---|---|
| `NotInstalled` | `engine_not_installed` | Binary not found on `PATH` |
| `InvalidUrl` | `invalid_url` | Rejected by the Rust validator or classified from stderr |
| `PrivateVideo` | `video_private` | Stderr contains private-video markers |
| `VideoUnavailable` | `video_unavailable` | Unavailable/removed-for-viewing markers |
| `DeletedVideo` | `video_deleted` | Removed/deleted/terminated-account markers |
| `Network` | `network_error` | DNS, connection, timeout, and HTTP error markers |
| `Blocked` | `youtube_sign_in_required` | Sign-in/bot-check markers; Fetchly never attempts to bypass this |
| `Timeout` | `engine_timeout` | Process group killed after the deadline |
| `Canceled` | `canceled` | Cooperative cancellation flag observed |
| `ProcessFailed { exit_code }` | `engine_process_failed` | Fallback for other non-zero exits |
| `Parse` | `engine_parse_error` | Invalid JSON, non-object output, or missing `id` |
| `Io` | `engine_io_error` | Spawn/monitor/pipe failure (details stay internal) |

The public-video runs in this environment did not trigger the bot-check path; the `Blocked` category is a defensive classification only. Fetchly must never add cookies, session extraction, or other workarounds if YouTube demands sign-in.

### Timeout and cancellation

- Default timeout: 60 seconds (`DEFAULT_TIMEOUT`).
- The runner polls the child wait future and a cooperative `Arc<AtomicBool>` cancellation flag every 50 ms.
- `stdin` is `Stdio::null()`; stdout is capped at 4 MiB and stderr at 64 KiB.
- On Unix the child is spawned in its own process group (`process_group(0)`) and termination sends `SIGKILL` to the whole group, with `start_kill()` as a fallback.
- Both timeout and cancellation kill the process tree and await pipe closure before returning. A test using `timeout 30 sleep 30` confirmed that descendants sharing the output pipes are killed and the call returns in under a second rather than waiting 30 seconds.
- Raw stderr is retained only in memory for classification; it is never exposed to the UI.

### Prototype and reusable assets

- `src-tauri/src/adapters/mod.rs` — adapters module.
- `src-tauri/src/adapters/yt_dlp.rs` — `YtDlpEngine`, `fetch_video_metadata`, `parse_video_metadata`, `validate_youtube_url`, and `classify_stderr`, plus unit tests.
- `src-tauri/examples/yt_dlp_poc.rs` — manual runner:
  ```bash
  cargo run -p fetchly --example yt_dlp_poc -- "https://www.youtube.com/watch?v=jNQXAC9IVRw"
  ```
- `test-assets/fixtures/video-info.json` — sanitized metadata sample for `jNQXAC9IVRw`.
- `test-assets/fixtures/video-info-alt.json` — sanitized metadata sample for `_OBlgSz8sSM`.

Sanitization removed URL/manifest/header/fragment fields, stripped thumbnail query parameters, and kept only core metadata and core format fields. Automated tests use these fixtures and synthetic stderr strings only; no automated test touches the internet.

Verification commands run:

```bash
cargo fmt --check
cargo clippy -p fetchly --all-targets -- -D warnings
cargo test -p fetchly
```

All 10 unit tests passed, including fixture parsing, URL validation, argument construction, error classification, timeout, cancellation, and descendant-process termination.

### Limitations and follow-ups

- This is a PoC adapter; the production adapter and service are T-202.
- URL validation is minimal and will be replaced by the authoritative parser in T-201.
- Playlist and search inspection are handled separately in T-203 and T-204.
- Windows process-tree termination via Job Objects is deferred to T-301; the PoC fallback terminates the direct child.
- Download, FFmpeg muxing, and playlist behavior are covered in T-004.

---

## 2. Embedded YouTube Player Findings (T-003)

Pending — to be completed in T-003.

---

## 3. Download, Mux & Playlist Findings (T-004)

Pending — to be completed in T-004.

---

## 4. G0 Decision

Not decided. Gate G0 remains closed until T-001..T-004 are complete and an explicit decision is recorded in [PROGRESS.md](PROGRESS.md).
