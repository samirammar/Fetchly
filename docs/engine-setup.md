# Engine Setup: yt-dlp and FFmpeg

Fetchly does not bundle, install, or update its download engines. It uses two
external, user-installed tools:

- **yt-dlp** — required for YouTube search, video/playlist metadata, and all
  downloads (single videos and playlist entries).
- **FFmpeg** — required to merge separate video and audio streams for video
  downloads. **Audio only (M4A)** downloads do not need FFmpeg.

Fetchly **never** installs tools, runs package-manager commands, or executes
setup scripts on your behalf. The commands below are for you to run in your own
terminal. They were reviewed in a headless Linux environment; the Windows steps
were **not executed** there, so verify them on a clean Windows system and
check the official project pages if a package name or option differs.

> **Platform verification note:** The authoring environment for this guide was
> headless Linux (Fedora 44 development machine; `yt-dlp 2026.12.12`,
> `FFmpeg 8.1.3`). Real Windows and packaged Linux verification is part of
> manual release QA (tracked in [`docs/PROGRESS.md`](PROGRESS.md)). Commands
> use the official upstream distribution channels; always prefer official
> sources and verify checksums/signatures where provided.

## JavaScript runtime for yt-dlp (Deno, Node, Bun, or QuickJS)

Recent `yt-dlp` versions warn that no supported JavaScript runtime was found:

```text
WARNING: [youtube] No supported JavaScript runtime could be found. Only deno
is enabled by default. YouTube extraction without a JS runtime has been
deprecated, and some formats may be missing.
```

Public videos often still work without a runtime. **Authenticated YouTube
extraction (private/unlisted content after sign-in) requires both a supported
JavaScript runtime and `yt-dlp`'s challenge-solver script.** `yt-dlp` 2026.12.12
separates the solver script from the main binary; without it, signed-in
extraction fails with `n challenge solving failed` / `No video formats found!`.

Fetchly handles this automatically on authenticated runs only:

- It passes `--js-runtimes node --js-runtimes bun --js-runtimes deno
  --js-runtimes quickjs`, so any of those runtimes installed on the app's
  `PATH` can solve challenges. Missing runtimes are ignored by `yt-dlp`.
- It passes `--remote-components ejs:github`, allowing `yt-dlp` to download
  its official, version/hash-verified challenge-solver script from
  [`yt-dlp/ejs` GitHub Releases](https://github.com/yt-dlp/ejs/releases) and
  cache it in the user's `yt-dlp` cache directory. If `yt-dlp-ejs` is already
  installed locally, `yt-dlp` uses that instead.
- Public/no-cookie attempts do not receive session cookies or solver flags,
  and Fetchly retries without cookies first so signed-in public downloads keep
  working even when no JavaScript runtime is installed.

**Recommendation:** install **Deno** (or Node/Bun/QuickJS) and make sure it is
on the `PATH` that Fetchly inherits. Fetchly never installs or updates engines
or runtimes and does not separately detect/display the JS-runtime warning in
Settings/About; if private metadata/download fails with “The download engine
stopped unexpectedly”, verify `yt-dlp --version` and `deno --version` (or
`node --version`) in a terminal, update `yt-dlp`, ensure the runtime is on the
app's `PATH`, and confirm GitHub Releases is reachable for the one-time solver
download. See the troubleshooting table below.

---

## Windows 10/11 (PowerShell)

> These steps are documented and reviewed, but were not executed in the Linux
> headless authoring environment. Verify them on Windows before publishing a
> release (see known limitations in the README and [`docs/PROGRESS.md`](PROGRESS.md)).

### Option A — Package managers (recommended)

Install `winget` packages if available:

```powershell
winget install --id yt-dlp.yt-dlp -e
winget install --id Gyan.FFmpeg -e
winget install --id DenoLand.Deno -e
```

Package IDs can change; if an ID is not found, search with
`winget search yt-dlp`, `winget search ffmpeg`, or `winget search deno`, or
use Scoop/Chocolatey (`scoop install yt-dlp ffmpeg deno`,
`choco install yt-dlp ffmpeg deno`) if you already use them.

### Option B — Manual official releases

1. **yt-dlp:** download the standalone `yt-dlp.exe` from the official
   [yt-dlp releases](https://github.com/yt-dlp/yt-dlp/releases/latest).
2. **FFmpeg:** download a Windows build from an official FFmpeg-linked source
   such as [gyan.dev builds](https://www.gyan.dev/ffmpeg/builds/) or
   [BtbN builds](https://github.com/BtbN/FFmpeg-Builds/releases), and extract
   `ffmpeg.exe` (and optionally `ffprobe.exe`).
3. **Deno (optional):** follow the official
   [Deno installation instructions](https://docs.deno.com/runtime/getting_started/installation/)
   (for example `irm https://deno.land/install.ps1 | iex` in PowerShell).

Put the executables in a stable folder, for example
`%LOCALAPPDATA%\Programs\fetchly-tools\`, and either add that folder to your
user `PATH` or point Fetchly at the files directly in Settings (see below).

### Verify on Windows

Open a **new** terminal after changing `PATH`:

```powershell
where.exe yt-dlp
yt-dlp --version

where.exe ffmpeg
ffmpeg -version | Select-Object -First 1

deno --version   # optional JS runtime
```

If `where.exe` cannot find a command, it is not visible on `PATH`; either fix
`PATH`, restart Fetchly so it inherits the updated environment, or set an
explicit executable path in Fetchly Settings.

---

## Ubuntu 22.04+ (and Debian-family Linux)

> These commands were documented and reviewed in a headless Linux environment,
> not walked through step-by-step in a fresh Ubuntu VM. Verify on your
> distribution during manual release QA. Exact package versions vary by
> release.

### Install FFmpeg

```bash
sudo apt update
sudo apt install -y ffmpeg
```

This installs `/usr/bin/ffmpeg` and its shared libraries. Verify with:

```bash
command -v ffmpeg && ffmpeg -version | head -n 1
```

### Install yt-dlp

Prefer a current upstream build over the distribution package, which can lag
behind YouTube changes. Choose one method:

**Standalone binary (system-wide):**

```bash
sudo curl -fL https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp \
  -o /usr/local/bin/yt-dlp
sudo chmod a+rx /usr/local/bin/yt-dlp
```

**pipx (per-user):**

```bash
sudo apt install -y pipx
pipx ensurepath
pipx install yt-dlp
```

**pip user install (if pip is available):**

```bash
python3 -m pip install --user -U yt-dlp
```

Using `python3 -m pip install --user -U yt-dlp` requires `python3-pip` and may
be blocked by externally-managed-environment policies on newer distributions;
use a standalone binary or pipx there. A distro package such as
`sudo apt install yt-dlp` also works, but older versions trigger Fetchly's
"old yt-dlp" warning and may break more often.

Verify with:

```bash
command -v yt-dlp && yt-dlp --version
```

### Install Deno (optional JavaScript runtime)

Follow the official [Deno installation instructions](https://docs.deno.com/runtime/getting_started/installation/),
for example:

```bash
curl -fsSL https://deno.land/install.sh | sh
```

This installs `deno` under `~/.deno/bin`. Add it to `PATH` (for example
`export PATH="$HOME/.deno/bin:$PATH"` in your shell profile) and restart
Fetchly if it is already open. Verify with:

```bash
command -v deno && deno --version
```

### Verify all engines on Linux

```bash
command -v yt-dlp && yt-dlp --version
command -v ffmpeg && ffmpeg -version | head -n 1
command -v deno && deno --version   # optional
```

---

## Pointing Fetchly at the engines

1. Open **Settings → Engines** in Fetchly.
2. Leave both path fields **empty** to let Fetchly discover `yt-dlp` and
   `ffmpeg` on `PATH`. On Windows, discovery checks for `yt-dlp.exe` and
   `ffmpeg.exe` (as well as the extensionless names) in each absolute `PATH`
   directory.
3. Or set an explicit executable path:
   - Type the full path, or use **Choose file…** to select the executable
     itself — not its folder. On Windows, select `yt-dlp.exe` and
     `ffmpeg.exe`.
   - The path must be an absolute path to a file and must not be the
     filesystem root, contain control characters, or have leading/trailing
     whitespace.
   - A saved custom path is used **exclusively**. Fetchly does not silently
     fall back to `PATH` when a custom path is wrong, missing, or
     non-executable; the status card explains the problem instead. Use
     **Clear** to return to auto-detection.
4. Click **Save changes**. The status cards check the **saved** paths, so save
   before refreshing after editing a path.
5. Click **Refresh engines** to force a fresh version probe. You can also see
   the cached engine status on the **About** page.

Engine cards show one of these states:

| State | Meaning |
|---|---|
| **Available** | The executable was found, ran `--version`/`-version`, and a version was read. The version is shown under the engine name. |
| **Not found** | No executable was found at the configured path or on `PATH`. Install the tool or correct the path. |
| **Not executable** | A file was found but could not be run, or the version probe failed/unrecognized, or the configured custom path is invalid. Check the warning text and the path. |

Possible warnings include:

- **Old yt-dlp version** — dated versions older than `2024.01.01` still show
  as Available with a warning; update `yt-dlp`.
- **Version check failed / unrecognized version** — the executable exists but
  did not run cleanly or did not print a recognizable version. Test it in a
  terminal; choose another path if needed.
- **Invalid custom path** — the configured path is not an absolute file path
  or has an invalid shape; fix it or clear it to use `PATH`.

> **PATH caveat:** Apps launched from a desktop menu or a Windows shortcut may
> inherit a different `PATH` than your terminal. If a tool works in the
> terminal but Fetchly reports **Not found**, either set an explicit path in
> Settings or launch Fetchly in an environment with the updated `PATH`. After
> editing `PATH`, restart Fetchly and click **Refresh engines**.

## What each engine is used for

- **yt-dlp** — search results, video/playlist metadata (Watch and Playlist
  pages), and every download. If `yt-dlp` is missing, search and opening
  videos/playlists fail with a clear "yt-dlp isn't installed or configured"
  message and a Settings link.
- **FFmpeg** — video presets (`Best available`, `Up to 1080p/720p/480p/360p`)
  may merge separate video and audio streams into an MP4. If FFmpeg is
  missing, a video download job fails with an "FFmpeg isn't installed or
  configured" error in **Downloads** and suggests Settings.
- **Audio only (M4A)** — downloads the best M4A/audio stream and does not need
  FFmpeg.

Fetchly invokes both tools directly as external processes with explicit
argument lists (never through a shell), passes `--ignore-config` to `yt-dlp`,
places `--` before URLs, uses short timeouts for metadata probes, supports
cancellation by terminating the process tree, and for authorized signed-in
content passes `--cookies <path>` using a temporary user-private (`0600` on
Unix) cookie jar created by Fetchly from its own WebView session and deleted
after each engine call. Fetchly never imports external browser cookies and
never passes login or bypass flags. Keep your engines updated from their
official sources.

## Updating the engines

Fetchly does not auto-update engines. Update them with the same method you
used to install them:

- **Windows:** re-run `winget upgrade`/Scoop/Chocolatey update commands, or
  replace `yt-dlp.exe` and `ffmpeg.exe` with newer official releases.
- **Linux:** re-run your package manager, `pipx upgrade yt-dlp`,
  `python3 -m pip install --user -U yt-dlp`, or replace the standalone
  `/usr/local/bin/yt-dlp` binary (and run `sudo apt update && sudo apt upgrade`
  for FFmpeg).
- After updating, click **Save changes** if you changed a path and then
  **Refresh engines** so Fetchly re-probes the version. The cached status may
  otherwise show the previous version until refreshed or the app restarts.

If a previously working download starts failing after a YouTube change,
updating `yt-dlp` is usually the first fix.

## Troubleshooting

| Symptom | Likely cause | What to do |
|---|---|---|
| Settings/About show **Not found** for yt-dlp or FFmpeg | Not installed, not on the app's `PATH`, or the custom path was cleared | Verify with `where.exe` (Windows) or `command -v` (Linux); install the tool; set an explicit executable path or fix `PATH`; restart the app; click **Refresh engines**. |
| **Not executable** | Selected a folder or wrong file, wrong architecture, permission problem, or a broken installation | Run the tool's version command in a terminal. On Linux ensure `chmod +x`; on Windows choose the `.exe` file; select the actual executable with **Choose file…**. |
| Version warning says the version check failed or was unrecognized | The tool exists but exits with an error or prints unexpected output | Run `yt-dlp --version` or `ffmpeg -version` manually; reinstall from official sources; choose a different path. |
| yt-dlp shows an **old version** warning | The installed yt-dlp is dated before 2024-01-01 | Update yt-dlp from official sources, then **Refresh engines**. |
| `yt-dlp` warns "No supported JavaScript runtime could be found" | Deno/Node/Bun/QuickJS is not on the app's `PATH` | Install Deno (or Node/Bun/QuickJS), ensure `deno --version` / `node --version` works, restart Fetchly, then retry. See the JavaScript runtime section above. |
| Signed-in/private metadata or download fails with **The download engine stopped unexpectedly** while public videos work | `yt-dlp` authenticated extraction has no supported JavaScript runtime or could not fetch its challenge-solver script | Install Deno (or Node/Bun/QuickJS) on `PATH`, update `yt-dlp`, verify `deno --version` / `node --version`, ensure GitHub Releases is reachable for the one-time `yt-dlp/ejs` solver download, restart Fetchly, then retry. |
| Video downloads fail with an FFmpeg error, but Audio only (M4A) works | FFmpeg is missing or not executable | Install/configure FFmpeg for video presets, or choose **Audio only (M4A)**. |
| Search/watch/playlist metadata fails with a yt-dlp error | Missing/bad yt-dlp or a network/YouTube restriction | Check **Engine status**; read the error message and suggested action; update yt-dlp. Private/restricted/live/sign-in-required content cannot be bypassed. |
| Status card still shows an old version after replacing the binary | Engine status is cached | Click **Refresh engines** in Settings; ensure changes were saved first. |

For download and playback error explanations, see the troubleshooting section
in [docs/user-guide.md](user-guide.md). For local logs and a privacy-safe
diagnostics report, see [docs/logging.md](logging.md).

## Licenses and responsibility

Fetchly does **not** bundle or distribute `yt-dlp`, `FFmpeg`, or Deno. They
remain separate tools under their own licenses (yt-dlp is Unlicense; FFmpeg
builds are LGPL-2.1-or-later or GPL-2.0-or-later depending on build
configuration; Deno is MIT). You are responsible for obtaining them from
official sources and complying with their licenses and with YouTube's terms.
See [THIRD_PARTY_LICENSES.md](../THIRD_PARTY_LICENSES.md) and
[docs/usage-policy.md](usage-policy.md).
