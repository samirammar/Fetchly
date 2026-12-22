# Third-Party Licenses

Fetchly itself is licensed under the **MIT License** (see [LICENSE](LICENSE)),
Copyright (c) 2026 Fetchly contributors.

Fetchly is built with third-party Rust crates and system components, and it
works with optional external tools (`yt-dlp` and `FFmpeg`). This document is a
good-faith summary of those components and their license families as of
2026-12-22. It is **not legal advice** and does not replace the full license
texts shipped with each component.

- Exact dependency versions are pinned in [`Cargo.lock`](Cargo.lock).
- Full license texts are included in each crate's source package (for example
  under `~/.cargo/registry/src/...` after `cargo fetch`, or on crates.io). The
  SPDX identifiers below come from crate metadata (`Cargo.toml`) in the locked
  dependency graph.
- The Fetchly project does not modify or redistribute these crates as
  standalone packages; they are compiled into the application binary. When
  building or redistributing Fetchly, preserve the applicable copyright and
  license notices for all dependencies.

## External tools — NOT bundled with Fetchly

Fetchly **does not bundle, install, or automatically update** `yt-dlp` or
`FFmpeg`. They are separate, user-installed external tools invoked by Fetchly
at runtime. They are not covered by Fetchly's MIT license, and their own
licenses and terms apply.

| Tool | Bundled? | License (upstream) | Notes |
|---|---|---|---|
| **yt-dlp** | No | **Unlicense** (public domain dedication) | Used for YouTube search, metadata, and all downloads. Obtain it from the official `yt-dlp` project; the development environment verified `2026.12.12`. See [docs/engine-setup.md](docs/engine-setup.md). |
| **FFmpeg** | No | **LGPL-2.1-or-later** or **GPL-2.0-or-later**, depending on how the build was configured | Used to merge separate video/audio streams for video downloads. Many prebuilt binaries include GPL components or additional libraries; check your build's `-version` output and its `COPYING`/`LICENSE` files. Audio-only M4A downloads do not require FFmpeg. |
| **Deno** (optional JS runtime for yt-dlp) | No | **MIT** | Optional. Recent `yt-dlp` releases warn when no supported JavaScript runtime is available; Deno is enabled by default by `yt-dlp`. Fetchly does not install or bundle it. |

Any other helper tool a user installs alongside `yt-dlp` or `FFmpeg` (for
example an alternative JavaScript runtime or FFmpeg build) is the user's own
choice and responsibility.

## Fetchly workspace packages

The repository contains four Cargo packages, authored by Fetchly contributors
and licensed under the project MIT License: `fetchly-ui` (Leptos UI),
`fetchly-shared` (shared DTOs), `fetchly` (`src-tauri` core), and
`fetchly-fake-engine` (a test-only offline stand-in for `yt-dlp`, not part of
the shipped application).

## Direct Rust dependencies

The following crates are declared directly in the workspace `Cargo.toml` files
and pinned in `Cargo.lock`.

| Crate | Version | License (SPDX from crate metadata) | Used for |
|---|---:|---|---|
| `tauri` | 2.13.1 | Apache-2.0 OR MIT | Desktop runtime, window, IPC, webview host |
| `tauri-build` | 2.8.1 | Apache-2.0 OR MIT | Build-time Tauri code generation (build dependency) |
| `tauri-plugin-dialog` | 2.9.0 | Apache-2.0 OR MIT | Native folder/file picker dialogs |
| `tauri-plugin-notification` | 2.8.1 | Apache-2.0 OR MIT | Optional desktop notifications |
| `tauri-plugin-opener` | 2.7.3 | Apache-2.0 OR MIT | Opening validated YouTube links, folders, logs, and local docs |
| `tauri-plugin-updater` | 2.14.1 | Apache-2.0 OR MIT | Signed, approval-gated app updates through core Rust commands (no JS updater capability) |
| `tauri-plugin-localhost` | 2.4.0 | Apache-2.0 OR MIT | Linux production loopback HTTP origin serving embedded frontend assets (`[target.'cfg(target_os = "linux")'.dependencies]`, added in `1.0.1`; not built on Windows) |
| `tiny_http` | 0.12.0 | MIT OR Apache-2.0 | Linux-only HTTP server used directly for the tokenized loopback local-media endpoint (D-073; already in the lock via `tauri-plugin-localhost`) |
| `leptos` | 0.8.23 | MIT | UI framework (client-side rendering to WASM) |
| `sqlx` | 0.8.6 | MIT OR Apache-2.0 | SQLite access, migrations, and queries |
| `tokio` | 1.55.0 | MIT | Async runtime and child-process management |
| `serde` | 1.0.230 | MIT OR Apache-2.0 | Serialization/deserialization |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | JSON payloads, fixtures, diagnostics |
| `tracing` | 0.1.45 | MIT | Structured local logging |
| `tracing-subscriber` | 0.3.24 | MIT | Log subscriber and level filter |
| `tracing-appender` | 0.2.6 | MIT | Local log support utilities |
| `uuid` | 1.29.3 | Apache-2.0 OR MIT | Job and library identifiers |
| `url` | 2.5.9 | MIT OR Apache-2.0 | URL parsing/validation |
| `thiserror` | 2.0.21 | MIT OR Apache-2.0 | Error type derivation |
| `wasm-bindgen` | 0.2.130 | MIT OR Apache-2.0 | Rust/WASM JavaScript bindings |
| `wasm-bindgen-futures` | 0.4.80 | MIT OR Apache-2.0 | Async Rust/WASM interop (WASM target only) |
| `js-sys` | 0.3.107 | MIT OR Apache-2.0 | JavaScript standard library bindings |
| `web-sys` | 0.3.107 | MIT OR Apache-2.0 | Web API bindings (DOM, player, media, clipboard) |
| `console_error_panic_hook` | 0.1.7 | Apache-2.0/MIT | Reports WASM panics to the browser console |
| `libc` | 0.2.192 | MIT OR Apache-2.0 | Unix process-group signalling (Unix targets only) |
| `glob` | 0.3.4 | MIT OR Apache-2.0 | Test-only development dependency (not shipped) |
| `base64` | 0.23.1 | MIT OR Apache-2.0 | Test-only development dependency for updater signature-fixture decoding (not shipped; also a transitive dependency of `tauri-plugin-updater`) |
| `minisign-verify` | 0.3.2 | MIT | Test-only development dependency for updater invalid-signature tests (not shipped; also a transitive dependency of `tauri-plugin-updater`) |

## Notable transitive dependencies

`Cargo.lock` currently resolves **642 package entries**: the 4 Fetchly workspace
packages plus **638 registry package entries** (including multiple versions of
some crates; **591 unique package names** across all target platforms — Linux
and Windows). The audit was refreshed on 2026-12-22 after T-801 added
`tauri-plugin-updater` 2.14.1 (and dev-only `base64` 0.23.1/`minisign-verify`
0.3.2), and again for the `1.0.1` patch adding `tauri-plugin-localhost` 2.4.0
with its transitive `tiny_http`/`ascii`/`chunked_transfer`/`httpdate` chain
(Linux target only). On 2026-12-23, D-073 reused the existing `tiny_http`
0.12.0 lock entry as a direct Linux dependency for the tokenized loopback
local-media endpoint (no new packages added). Most crates are dual-licensed **MIT OR Apache-2.0** or
**MIT/Apache-2.0**; others include MIT-only, Apache-2.0, BSD-2/3-Clause, ISC,
Zlib, 0BSD, CC0-1.0, Unlicense, Unicode-3.0, and a small number of MPL-2.0
crates. Notable components include:

| Component | Version | License | Notes |
|---|---:|---|---|
| `wry` | 0.58.2 | Apache-2.0 OR MIT | WebView integration used by Tauri |
| `tao` | 0.38.0 | Apache-2.0 | Windowing library used by Tauri |
| `muda` | 0.22.3 | Apache-2.0 OR MIT | Tauri menu support |
| `tray-icon` | 0.27.0 | MIT OR Apache-2.0 | Tauri transitive dependency |
| `sqlx-sqlite` | 0.8.6 | MIT OR Apache-2.0 | SQLite driver for `sqlx` |
| `libsqlite3-sys` | 0.30.1 | MIT | SQLite bindings; SQLite itself is in the public domain |
| `thiserror` | 1.0.69 | MIT OR Apache-2.0 | Transitive error-derive dependency |
| Unicode/ICU data crates (`icu_*`, `litemap`, `tinystr`, `writeable`, `yoke`, `zerofrom`, `zerotrie`, `zerovec`, etc.) | per `Cargo.lock` | Unicode-3.0 (some combined with MIT OR Apache-2.0) | Unicode/IDNA data used by URL/ID handling |
| `cssparser`, `cssparser-macros`, `selectors`, `dtoa-short`, `option-ext` | per `Cargo.lock` | MPL-2.0 | File-level weak copyleft; part of the Tauri build/codegen dependency chain |
| `brotli`, `brotli-decompressor` | 9.1.6 / 6.4.2 | BSD-3-Clause AND MIT / BSD-3-Clause/MIT | Transitive compression dependencies |
| `aho-corasick`, `memchr`, `byteorder`, `walkdir`, `winapi-util` | per `Cargo.lock` | Unlicense OR MIT / Unlicense/MIT | Transitive utility dependencies |
| `adler2`, `libloading`, `subtle`, `base16` | per `Cargo.lock` | 0BSD OR MIT OR Apache-2.0; ISC; BSD-3-Clause; CC0-1.0 | Transitive utility dependencies |
| `minisign-verify`, `semver`, `base64` | 0.3.2 / 1.0.28 / 0.23.1 | MIT; MIT OR Apache-2.0; MIT OR Apache-2.0 | Updater signature verification, version comparison, and encoding (`tauri-plugin-updater`) |
| `reqwest`, `rustls`, `zip`, `tar`, `flate2`, `infer`, `percent-encoding`, `futures-util`, `http` | per `Cargo.lock` | MIT OR Apache-2.0; Apache-2.0 OR ISC OR MIT (rustls); MIT (zip/infer); MIT OR Apache-2.0 (others) | Updater HTTP/TLS download, archive extraction, and verification chain added with `tauri-plugin-updater`; existing `reqwest`/`rustls` crates also power the bounded authenticated YouTube account display-name request (D-071; no new packages) |
| `tauri-plugin-localhost`, `tiny_http`, `ascii`, `chunked_transfer`, `httpdate` | 2.4.0 / 0.12.0 / 1.1.0 / 1.5.0 / 1.0.4 | Apache-2.0 OR MIT (`tauri-plugin-localhost`, `ascii`); MIT OR Apache-2.0 (`tiny_http`, `chunked_transfer`, `httpdate`) | Linux-only loopback HTTP server chain added with `tauri-plugin-localhost` in `1.0.1` for the production embedded-player origin; `tiny_http` is also a direct dependency for the D-073 loopback local-media endpoint |

Fetchly does not vendor or copy full license texts in this file. To review the
exact terms, consult the `LICENSE*`/`COPYING*` files in each crate's source
directory after `cargo fetch`, or the crate pages/metadata on crates.io. For a
machine-readable inventory of the exact versions built on your platform, see
`Cargo.lock` and run `cargo metadata --format-version 1`.

## System and platform components (not bundled by Fetchly)

The application relies on operating-system and webview components that are
provided by the platform or by the user's installation rather than shipped in
the Fetchly source tree:

- **Linux:** WebKitGTK 4.1 (LGPL-2.1-or-later, with BSD-style components in
  WebKit), GTK 3 (LGPL-2.1-or-later), libsoup 3 (LGPL-2.1-or-later), librsvg
  (LGPL-2.1-or-later), and GStreamer runtime packages (LGPL-2.1-or-later) used
  for webview media playback. Distribution packaging (for example AppImage or
  `.deb`) may depend on or bundle additional libraries from the distribution;
  the release packaging tasks are responsible for reviewing bundled files and
  notices.
- **Windows:** Microsoft Edge WebView2 Runtime, subject to Microsoft's license
  terms, and the standard Windows system libraries.
- **YouTube embedded player and thumbnails:** YouTube's IFrame embed is loaded
  directly from `https://www.youtube.com` and thumbnails from
  `https://i.ytimg.com` at runtime, subject to YouTube/Google's terms. No
  YouTube code, logos, or trademarks are bundled with Fetchly.

## Not affiliated with YouTube

Fetchly is an independent project. It is **not affiliated with, endorsed by,
sponsored by, or connected to YouTube or Google LLC**. "YouTube" is a trademark
of Google LLC; the name is used only to describe compatibility. See
[docs/usage-policy.md](docs/usage-policy.md) for usage rules and restrictions.
