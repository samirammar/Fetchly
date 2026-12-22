# Fetchly User Guide

Fetchly is a lightweight desktop app for **YouTube only**. It lets you search
YouTube or paste a link, watch videos through YouTube's official embedded
player, optionally sign in with an authorized Google/YouTube account to view
and download private, unlisted, channel-membership, or YouTube Premium content,
download public single videos or full/partial playlists with `yt-dlp` and
`FFmpeg`, manage the download queue, and play your downloaded files from a
local library. Authorized private/authenticated/membership content works
through the normal player, quality dialog, queue, and library flows when your
account is entitled to access it.

- **Bilingual UI:** the interface is available in **English** and **العربية**
  with full right-to-left (RTL) layout. These documentation files are in
  English.
- **Local-first:** no telemetry, no cloud sync, no remote logging. The optional
  YouTube account session stays only in the app's protected local WebView data
  store; authorized downloads hand only that app session to local `yt-dlp`
  through a temporary private cookie file deleted after each job. See
  [Privacy and local data](#13-privacy-and-local-data).
- **Public and authorized content:** Fetchly never bypasses DRM, paywalls,
  login walls, age, or geo restrictions, and never uses streaming-URL
  extraction for viewing. Official Google/YouTube sign-in enables authorized
  private/unlisted content — and channel-membership or YouTube Premium content
  under an active entitlement — to be viewed **and downloaded** through the
  normal flow; external browser cookies are never imported. See
  [Usage policy](usage-policy.md).
- **External tools required:** Fetchly does not bundle `yt-dlp`, `FFmpeg`, or
  a JavaScript runtime. Install and configure them first — see
  [Engine setup](engine-setup.md). A supported runtime (Deno recommended, or
  Node/Bun/QuickJS on `PATH`) is needed for authenticated private/unlisted
  extraction; public downloads work without one.

---

## 1. Getting started

### Before you launch

1. **Install the build prerequisites** (Rust stable with the
   `wasm32-unknown-unknown` target, Trunk, Tauri CLI v2, and the platform
   WebView/build dependencies). See the [README](../README.md) and
   [dev-environment.md](dev-environment.md).
2. **Install `yt-dlp` and `FFmpeg`** as described in
   [docs/engine-setup.md](engine-setup.md). Fetchly never installs or updates
   them for you. Without `yt-dlp`, search, metadata, and downloads cannot run.
   Without `FFmpeg`, video downloads fail; **Audio only (M4A)** still works.
3. **Launch the app from source:**

   ```bash
   cargo tauri dev
   ```

   Tauri starts `trunk serve` for the UI at `http://localhost:1420` and opens
   the desktop window. Version **1.0.1** is the current published patch release
   (2026-12-22; two Linux package fixes: production loopback HTTP origin for
   the embedded player and AppImage external-engine environment sanitization).
   It is published at the
   [v1.0.1 GitHub Release](https://github.com/samirammar/Fetchly/releases/tag/v1.0.1)
   (built by release workflow run `51072104013`: Ubuntu 22.04 `.deb`/AppImage
   and Windows NSIS/MSI; Windows installers are unsigned Authenticode, so
   expect a SmartScreen warning). The live updater manifest reports
   `version: "1.0.1"`, and the published `1.0.1` AppImage passed a loopback
   HTTP server smoke; real packaged WebView playback/download retests and
   clean-machine manual QA remain **NOT RUN**. The previously published `1.0.0`
   release remains historical; its Linux `.deb`/AppImage have the two defects
   fixed in `1.0.1` (embedded origin error 153 and AppImage engine environment
   inheritance). Use the published `1.0.1` packages or build from source; see
   [Known limitations](#15-known-limitations-and-verification-notes).

### First check: engine status

Open **Settings → Engines** (or the **About** page) and confirm `yt-dlp` and
`FFmpeg` show **Available** with a version. If they show **Not found** or
**Not executable**, set their executable paths in Settings or fix `PATH` — see
[Engine setup](engine-setup.md).

---

## 2. Finding your way around

The top bar has the Fetchly brand/home link, quick **theme** buttons
(System / Light / Dark), and a **language** switch (English / العربية).

The left sidebar (right side in Arabic RTL layout) has seven pages:

| Page | What it does |
|---|---|
| **Home** (`#/`) | Search YouTube or paste a YouTube link |
| **Watch** (`#/watch`) | Play a video in the official embedded player and download it |
| **Playlist** (`#/playlist`) | Browse a playlist's entries and download all or selected items |
| **Downloads** (`#/downloads`) | Follow progress and control single/playlist download jobs |
| **Library** (`#/library`) | Browse completed downloads and play/open/delete local files |
| **Settings** (`#/settings`) | Configure YouTube account sign-in, folders, quality, concurrency, notifications, engines, language, theme |
| **About** (`#/about`) | Versions, engine status, updates, diagnostics, logs, shortcuts, local docs |

Navigation is instant and reload-free. At the bottom of the sidebar, a YouTube
account card shows either **Sign in with YouTube** when disconnected or, when
signed in, the account's YouTube display name (with a generic "YouTube account"
fallback if unavailable), connection status/time, and **Sign out**. Only the
sanitized display name and non-secret connection state are stored locally; no
Google email, channel handle, avatar, password, cookies, or tokens are
stored or displayed. The app also accepts hash links such
as `#/watch/<videoId>?list=<playlistId>` and `#/playlist/<playlistId>`; an
unknown link falls back to Home. The Watch page also accepts the
`#/watch?v=<videoId>` alias.

---

## 3. Home: search or open a link

The Home page has one input box that decides between a **YouTube link** and a
**search query** as you type:

- **Paste a YouTube link** (detected by `://`, `www.`, or a known YouTube host)
  and press **Go** / **Open**. Supported links:
  - `https://www.youtube.com/watch?v=<id>` (optionally with `&list=<playlistId>`)
  - `https://youtu.be/<id>`
  - `https://www.youtube.com/shorts/<id>`
  - `https://www.youtube.com/embed/<id>`
  - `https://www.youtube.com/live/<id>` (opens Watch; live streams are not downloadable)
  - `https://www.youtube.com/playlist?list=<playlistId>`
  - Equivalent `http://`, `m.youtube.com`, and `music.youtube.com` hosts are
    accepted.
  - Extra tracking parameters/fragments are ignored. Invalid or non-YouTube
    links are rejected with an inline message and are **never** treated as a
    search.
- **Type keywords** and press **Search** to search YouTube through `yt-dlp`.
  Queries are trimmed, control characters are stripped, and queries up to 200
  characters are accepted. The page shows a loading state with **Cancel
  search**, up to 10 result cards (title, channel, duration, thumbnail when
  available, and **Watch**), a no-results state, or an error with **Retry**.
  Starting a new search supersedes an older pending one; stale responses are
  ignored.

Results open the **Watch** page when you press **Watch**. Video links open
Watch (keeping any `list` context), and playlist links open the Playlist page.
The Home page also has quick links to **Downloads** and **Library**.

If `yt-dlp` is missing or the network fails, the page shows a clear message
with a suggested action (for example, install/configure `yt-dlp` or check your
connection).

---

## 4. Watching a video

### Open a video

Use the URL bar on the Watch page (“YouTube video or playlist link”) or arrive
from Home/search/playlist. Video links load the Watch page; playlist-only
links open the Playlist page. The page shows a loading skeleton while metadata
is fetched, then the video info card:

- thumbnail (only from `https://i.ytimg.com` for the validated video ID),
- title, channel, duration, status badge (**Available**, **Live now**,
  **Scheduled**, **Unavailable**),
- reported video qualities (available heights) and whether **Audio only
  (M4A)** is available,
- a muxing note when some video qualities require merging separate streams
  with FFmpeg.

If metadata loading fails, an error card shows a safe message, suggested
action, and **Retry**.

### Playback

- Online playback uses **only YouTube's official embedded player** inside the
  app webview. Fetchly never extracts stream URLs for viewing.
- The player provides custom accessible controls: **Play/Pause**,
  **Mute/Unmute**, a seek slider, a volume slider, time display, and connection
  status. They are disabled until the embed handshake is ready and whenever an
  embed error is active.
- Keyboard shortcuts work when the player is ready: `Space` (play/pause),
  `ArrowLeft` / `ArrowRight` (seek ±5 seconds), and `M` (mute/unmute). See
  [Keyboard shortcuts](#keyboard-shortcuts).
- **Open on YouTube** opens the validated canonical watch page in your default
  browser. Fetchly only opens canonical YouTube watch URLs.
- Live streams can be watched in the player (if YouTube allows embedding), but
  **cannot be downloaded** in v1. Scheduled premieres and unavailable videos are
  not downloadable; authorized private videos are downloadable after signing in.
- **Private, membership, or authorized content:** open **Settings → YouTube account** and
  click **Sign in with YouTube**. Fetchly opens a separate window with only
  official HTTPS Google/YouTube pages. After you sign in with an account that
  owns or was invited to view the video — or whose active channel membership
  or YouTube Premium entitlement grants access — the window closes, the embedded player
  reloads with that session, and private/sign-in metadata is retried
  automatically. The Watch error card offers the same sign-in action for
  `VideoPrivate` / sign-in-required errors. Once the private or membership video's metadata
  loads it behaves like any other available video: the normal **Download**
  button/quality dialog, queue, resume, cancel, retry, and Library flows work
  (including members-only playlists such as a channel's “Members-only videos”
  playlist). Content outside your account's entitlement still fails safely
  without bypassing the membership/payment restriction.
  For authorized private downloads the app tries public/no-cookie access first
  (so signed-in public downloads keep working without a JavaScript runtime) and
  only when authentication is required hands its own YouTube session to the
  locally spawned `yt-dlp` process via a temporary private cookie file that is
  deleted immediately after that engine run; `--cookies-from-browser` is never
  used. Authenticated `yt-dlp` extraction requires a supported JavaScript
  runtime (Deno recommended, or Node/Bun/QuickJS) on the app's `PATH` and may
  fetch `yt-dlp`'s official hash-verified `yt-dlp/ejs` challenge-solver script
  from GitHub Releases, cached locally by `yt-dlp`. **Disconnect account** clears the app's local WebView browsing
  data. Fetchly never sees your password and only allows the sign-in window to
  navigate official Google/YouTube HTTPS pages. If Google rejects embedded
  sign-in on your platform, open the video with **Open on YouTube** instead;
  live sign-in/private metadata/download/playback has not been automatically
  verified in this offline environment.

If YouTube refuses playback (embedding disabled, removed video, invalid
request, HTML5/webview error, timeout, or origin error 153), the player shows
an error panel with an explanation and **Open on YouTube**; the Download button
remains disabled for unavailable/live/scheduled content. Fetchly never
attempts to bypass embedding restrictions. On Linux production builds from
`1.0.1` onward, Fetchly serves its embedded UI over a real loopback HTTP origin
(`http://127.0.0.1:<ephemeral port>`) bound only to `127.0.0.1`; the official
embed receives that genuine HTTP origin without spoofing, and CSP is unchanged.
The published `1.0.1` Linux packages include the loopback HTTP origin; the
real packaged WebView playback retest remains **NOT RUN** manual QA (the
packaged AppImage passed a loopback HTTP server smoke). The historical
`1.0.0` Linux packages used `tauri://localhost` and could report error 153 —
see [Known limitations](#15-known-limitations-and-verification-notes).

### Playlist panel on Watch

If the video link includes a playlist (`?list=...`), a playlist panel appears
under the video details. It lists entries in original order with index, title,
channel/duration when available, and a **Now playing** marker for the current
entry. Unavailable entries (deleted, private, missing ID, etc.) are labelled
and disabled. You can:

- click an available entry to switch the video without reloading,
- check individual entries or use **Select all** / **Clear all** (only
  playable entries can be selected),
- use **Download selected** or **Download all** (see
  [Playlist downloads](#6-downloading-playlists)).

Long playlists show the first 50 entries with **Show more (N remaining)**.
The playlist loads up to the first 1,000 entries; if the source playlist is
larger, a notice shows that only the first entries are displayed.

On the standalone **Playlist** page (`#/playlist/<playlistId>`), the first
playable entry opens automatically once the playlist loads.

---

## 5. Downloading a single video

1. On the Watch page, wait for metadata to load and click **Download**. The
   button is disabled with a visible reason for live, scheduled, unavailable,
   or no-downloadable-format videos, while metadata is loading, or if no
   quality option is available.
2. In the **Download video** dialog, choose a **Quality**:

   | Option | Meaning |
   |---|---|
   | **Best available** | Best available video quality |
   | **Up to 1080p / 720p / 480p / 360p** | “Up to this height”: if that height isn't offered, the closest lower height is used |
   | **Audio only (M4A)** | Audio-only M4A file; **does not need FFmpeg** |

   - Unavailable options stay visible but disabled with a short reason (for
     example, no stream at or below the height cap, no audio-only M4A stream,
     or the video has no downloadable formats).
   - The default selection uses your **Default quality** from Settings when
     available; otherwise the first available option is chosen.
   - Video options note when they need FFmpeg. If FFmpeg is missing or
     misconfigured, video jobs fail in Downloads with a clear error and a
     Settings link; **Audio only (M4A)** still works. (The dialog does not
     block starting a video job when FFmpeg is missing — it reports the error
     in Downloads.)
   - Changing the quality clears any previous inline start error.
3. Review the **Destination** preview:
   - **Folder** shows only the configured folder's name (default: `Fetchly`;
     i.e. your system Downloads folder's `Fetchly` subfolder). The full path
     is never shown here.
   - **File name** previews the sanitized expected name:
     `<Title> [<VideoID>].mp4` for video or `.m4a` for audio-only.
     Unsafe characters/control characters/right-to-left override characters
     are removed, Windows-reserved names are escaped, and very long titles are
     shortened with a short deterministic suffix.
   - **Existing files are never overwritten.** If a file with that name
     already exists, Fetchly adds a conflict number such as `(2)`.
4. **Duplicate checks** (from your existing download list):
   - If this video is already **downloading**, **queued**, or **paused**, the
     dialog warns you and disables **Download** (with an **Open Downloads**
     link). Resume, cancel, or finish that job before starting another copy.
   - If the video is already **completed**, the dialog shows a warning but
     leaves **Download** enabled; the core blocks it again if the completed
     file still exists. If the file has been moved or deleted, you can
     download it again.
   - If the download list can't be checked, a non-blocking note says you can
     still start the download; the core re-checks duplicates before starting.
   - Failed and canceled jobs do not block a new download.
5. Click **Download** in the dialog. While the request is pending, the button
   shows a spinner, **Cancel** is disabled, and closing with Escape/backdrop is
   ignored. Canceling before starting creates no job.
6. On success, an inline **Download started** panel shows the job ID, status,
   and a short message with **Open Downloads** and **Close**. On failure, an
   inline alert shows the safe error message and suggested action (with
   **Open Settings** for engine/FFmpeg errors or **Open Downloads** for
   duplicates); raw errors, paths, and engine output are never shown.

The job enters the global FIFO queue and runs according to your
**Simultaneous downloads** limit (1–3). Completed files are verified to be
inside the download folder and are then added to the **Library**.

---

## 6. Downloading playlists

### Open and select entries

Open a playlist from Home (paste a playlist link), the Watch URL bar, or a
`list` context on Watch. On the Playlist page the first playable entry opens
automatically on Watch; the playlist panel stays visible alongside it. Use
checkboxes to choose entries or leave everything unchecked to use **Download
all**.

### Preview and start

**Download selected** (requires at least one selected playable entry) or
**Download all** opens the **Download playlist** dialog:

1. Choose one **quality** for all planned entries (same six options as single
   downloads, defaulting to your Settings default). Flat playlist metadata does
   not include per-entry formats, so all six options are offered with no
   fabricated heights; unavailable/skipped entries are handled by the preview.
2. Review the live **Download preview** produced by the core planner:
   - **Will download**, **Will skip**, and **Selected** counts;
   - a breakdown of **Skipped reasons**:
     - Unavailable (deleted/private/missing ID/unavailable),
     - Live stream,
     - Missing video ID,
     - Duplicate in playlist,
     - Already in library,
     - Already downloading,
     - Already downloaded (completed);
   - up to 5 **Skipped entries** with index/title/reason and a count of any
     remaining skipped entries;
   - the relative **Playlist folder** name (`<Playlist title> [<playlist ID>]`);
   - an all-skipped warning when nothing will be downloaded.
   - Preview loading and error states are shown; errors offer **Retry
     preview** (and Settings when relevant).
3. **Download selected** sends the selected playable entries using their
   original 1-based playlist numbers, preserving gaps. **Download all** sends
   the whole playlist so unavailable entries are reported as skipped in the
   preview instead of being silently ignored.
4. Click **Download** in the dialog. Cancel/Escape/backdrop before starting
   create no jobs. While starting, **Cancel** is disabled and closing is
   ignored. Success shows **Playlist download started** with queued/running/
   skipped counts, a message, and **Open Downloads** / **Close**.

### What gets created

- A playlist folder `<Playlist title> [<playlist_id>]` inside your download
  folder.
- One job per planned entry, named `NNN - <Title> [<id>].<ext>`, where `NNN`
  is the entry's original 1-based playlist index (at least three digits;
  gaps and numbering are kept), and `<ext>` is set by the engine at download
  time. If a file with that name already exists, a conflict number like
  `(2)` is added — existing files are never overwritten.
- Skipped entries create no jobs.
- Each entry runs as its own job through the global queue and concurrency
  limit; one entry failing does not stop the others.

### Playlist group card in Downloads

Jobs from one playlist appear together in a single collapsible group card on
the **Downloads** page:

- **Collapsed by default**, showing the playlist title, ID, total/skipped
  count, aggregate progress bar/percent, and counters for **Running**,
  **Queued**, **Paused**, **Completed**, **Failed**, **Canceled**, and
  **Skipped**.
- **Show entries (N entries)** expands the list (ordered by original playlist
  index) in chunks of 50 with **Show more (N remaining)**; collapsing resets
  the chunk view.
- **Bulk actions:** **Pause**, **Resume**, **Cancel** (opens a confirmation
  dialog explaining how many active entries will be stopped), and **Retry
  failed** (retries failed entries below the retry limit). Buttons appear only
  when the matching jobs exist and are disabled while an action is pending.
  A note appears if failed entries reached the retry limit.
- **Entry rows** show title, index, preset, status, progress/transferred
  bytes/speed/ETA, muxing/processing stage, retry count, and safe error copy.
  Individual entries only offer **Retry** (for failed/canceled entries below
  the retry limit).

> **Note:** A playlist start where *every* selected entry is skipped creates
> no jobs. Its group summary can appear in the current session via the live
> update, but on a fresh app launch a zero-job all-skipped playlist has no
> persistent group card in Downloads.

---

## 7. Managing downloads

The **Downloads** page updates live as jobs progress, pause, finish, or fail;
it does not reload the whole list for every progress update.

### Tabs and ordering

Filter tabs: **All**, **Active** (queued, downloading, paused), **Completed**,
and **Failed** (failed and canceled), each with a live count. Tabs support
keyboard navigation (`ArrowLeft`/`ArrowRight`/`ArrowUp`/`ArrowDown`, `Home`,
`End`, focus movement). Jobs are ordered: running → queued → paused →
finished (most recently finished first). Playlist jobs are grouped into their
playlist card instead of appearing as individual cards.

### Job cards

Depending on state, a job card shows the title (fallback: video ID or
“Untitled download”), channel/duration when known, quality preset, status
badge, progress bar and percent (or an indeterminate bar while running if the
total is unknown), transferred bytes, speed and ETA (running only, hidden when
unknown), **Muxing** / **Processing** stage badge when the engine is merging
or converting, retry count, safe error copy for failed jobs, and status notes.

### Actions

| Status | Available actions |
|---|---|
| **Queued** | **Pause**, **Cancel** |
| **Downloading (Running)** | **Pause**, **Cancel** |
| **Paused** | **Resume**, **Cancel** |
| **Failed** / **Canceled** | **Retry** (while fewer than 3 retries have been used) |
| **Completed** | None (file is in your Library) |

- **Pause** stops the running engine but keeps the partial file and the
  output plan so it can continue later.
- **Resume** re-queues a paused job. Fetchly reuses the same destination and
  filename and passes `--continue` so the engine can continue from the partial
  file. If the partial is empty, missing, or corrupt, Fetchly/`yt-dlp` safely
  restarts or fails cleanly so a retry can start from scratch; existing user
  files are never overwritten. If a new file now occupies the planned name,
  Fetchly plans a conflict-free name before resuming.
- **Cancel** asks for confirmation (Escape/backdrop cancels the dialog without
  canceling the job). Confirming stops the job and removes its `.part`,
  fragment, and metadata temporary files; completed files and unrelated files
  are untouched. Canceling a job that already finished/raced is handled safely.
- **Retry** is manual only. Each failed/canceled job can be retried up to
  **3 times**; after that, the Retry button is hidden/disabled and a note says
  the limit is reached — start a new download from the Watch/Playlist page
  instead. Retry cleans leftover job-owned temporary files and starts fresh.
- All actions are disabled for the job while a request is pending; errors show
  a dismissible, safe error banner (no paths or raw engine output).

### Closing the app and restarting

Fetchly **never starts or resumes downloads automatically on launch**.

- On a normal app exit, active jobs are paused (`interrupted_by_shutdown`) and
  their partial files are kept.
- If the app closes unexpectedly or crashes while a job was downloading, the
  next launch reconciles that job from **Running** to **Paused** (clearing
  speed/ETA/error, preserving progress, bytes, started time, and retry count).
  No events or engine processes start on launch. Open **Downloads** to see the
  paused job, then click **Resume**.
- Jobs that were **Queued** when the app closed remain listed as Queued after
  restart and are **not** auto-started. To schedule one again, **Pause** it and
  then **Resume** it (or cancel it and start a new download).
- Paused jobs keep their partial files and tracked output plans. Resuming uses
  the same output template/path and `--continue` so progress can continue.

---

## 8. Library and system playback

Every verified completed download is added automatically to the **Library**.
The page refreshes automatically when a download completes (or use
**Refresh** to re-check files on disk).

### Browse, search, and filter

- Cards show title, channel (when known), duration, quality/format badges,
  size, downloaded date (UTC), playlist title and index badge when applicable,
  and a **Missing** badge if the file is no longer on disk. Full file paths are
  never displayed.
- **Search** filters locally by title or channel (up to 200 characters,
  case-insensitive for ASCII, Arabic/Unicode supported). **Playlist** filters
  by playlist and lists the stored playlist **titles** as labels (falling back
  to the playlist ID only when no title is known); the filter still matches by
  playlist ID and **Clear filters** resets both. Filtering is instant and does
  not reload the page.
- Long libraries show the first 50 items with **Show more (N remaining)**;
  changing a filter resets the view to the first 50.

### Item actions

- **Play** (available items only) opens the downloaded file in your operating
  system's default video player (for example the default player associated
  with `.mp4`/`.webm`/`.m4a` files). The file is **not** played inside Fetchly.
  Fetchly validates the library record and file path inside the download root
  and asks the OS to launch its default player; the UI sends only the record
  ID, never a filesystem path. **Play** is disabled for missing items.
- **Open folder** reveals the verified downloaded file in your operating
  system's file manager (available items only). Missing items disable it.
- **Delete** opens a confirmation dialog:
  - For an **available** item: **Delete permanently** deletes the file from
    disk and removes the library record. This cannot be undone. The dialog
    shows the item title and warns clearly.
  - For a **missing** item: **Remove record** removes only the library record;
    nothing on disk is touched.
  - Cancel/Escape/backdrop does not delete anything. While pending, buttons
    are disabled and closing is ignored. Errors show a safe dismissible
    message.

Changing the download folder in Settings does **not** move existing files;
the library keeps pointing at existing files until you remove them.

### Playing a library item

Pressing **Play** on an available item launches the **operating system's
default media player** with the verified downloaded file:

- The UI calls `library_play(itemId)` with only the **library record ID** (never
  a filesystem path). The core loads the record, verifies that the recorded
  path is lexically and canonically inside the effective download root and
  resolves to a regular non-symlink file, then opens that validated path with
  the OS default application through the opener plugin's Rust API (no broad
  opener path permission is given to the WebView).
- Playback controls, supported codecs, subtitles, window behavior, and
  fullscreen are provided by your installed system video player, not by
  Fetchly. If no application is associated with the file type, the system
  player refuses to launch, or permissions deny the launch, Fetchly shows a
  safe dismissible error banner instead of raw OS details.
- **Play** is disabled for missing items; if the file disappears after the
  library was loaded, the core returns a safe not-found error and the banner
  explains the failure. Restore or move the file and press **Refresh** in the
  Library, or use **Remove record**.
- The UI shows a brief success notice (for example “Opened 'Title' in the
  system video player.”) and keeps the Library usable. No video is embedded or
  streamed inside the Library page.

---

## 9. Settings

Settings has four cards (General, YouTube account, Downloads, Engines) plus
**Save changes** / **Discard changes**.
Changes validate inline before saving; **Save** stays disabled until something
is changed and valid. Saving applies immediately without restarting the app
(theme/language/RTL update at once; changes to concurrency apply to downloads
started after saving). **Discard changes** reverts the draft to the last saved
values. Setting errors are shown safely and the draft is kept for retry.
Saving shows a confirmation notice (and refreshes engine status).

### General → Appearance & Language

- **Language:** English (left-to-right) or العربية (right-to-left). The
  initial default is العربية (RTL); the interface language and text direction
  update immediately after saving. The top bar also has quick language and
  theme switches that save immediately.
- **Theme:** **System** (follows the OS light/dark preference; default),
  **Light**, or **Dark**.

### YouTube account

- Shows **Connected** or **Not connected**, with **Sign in with YouTube** and
  **Disconnect account**. Sign-in runs in a separate official Google/YouTube
  window; completion is detected only when that window returns to YouTube after
  the Google account flow, and the embed reloads automatically.
- The account card notes that authorized private/authenticated content can be
  viewed and downloaded like public content. After sign-in, Fetchly fetches the
  account's YouTube display name using only this app's own session cookies in
  memory from YouTube's fixed account menu endpoint; the sidebar account card
  shows that sanitized name (generic fallback if unavailable). **Disconnect
  account** marks the account disconnected and clears the app WebView's local
  browsing data (session cookies/cache). If clearing fails, a safe error is
  shown and you can try again.
- Fetchly never collects Google passwords and never imports external browser
  cookies. For authorized private downloads, the core reads this app's own
  YouTube WebView session and writes it only to a temporary `0600` cookie jar
  used via `--cookies <path>` for that local `yt-dlp` run, then deletes it
  immediately (including on failures); cookie values are never logged, stored
  in SQLite, displayed, or placed in process arguments. The non-secret connected
  flag/time and sanitized YouTube display name are stored in the local SQLite
  database; email addresses, channel handles, cookies, and tokens are never
  stored there, and the session itself stays in the WebView's restricted local
  data directory. The display-name request is a single timeout/redirect-bounded
  HTTPS call to YouTube's own account menu endpoint; its cookies and response
  are never logged. If Google blocks embedded sign-in on your platform, use
  **Open on YouTube**.

### Downloads

- **Download folder:** optional absolute path, typed directly or chosen with
  **Choose folder…**. **Reset to default** clears it to the default
  `<user Downloads>/Fetchly` folder. Validation requires an absolute non-root
  path without control characters or leading/trailing whitespace. The field
  shows the last saved value underneath. Changing it does not move existing
  files. The folder is created when needed on the first download.
- **Default quality:** one of the six presets (`Best available` by default,
  `Up to 1080p`, `Up to 720p`, `Up to 480p`, `Up to 360p`,
  `Audio only (M4A)`). It preselects the option in single and playlist
  download dialogs; you can still change it per download.
- **Simultaneous downloads:** whole number **1–3** (default 2). Limits how
  many download jobs run at the same time; takes effect for downloads started
  after saving. Other queued jobs wait in FIFO order.
- **Download notifications:** checkbox (default on). When enabled, Fetchly
  shows an optional desktop notification when a download finishes or fails
  (and aggregate playlist summaries). Turning it off suppresses **desktop**
  notifications only; in-app toasts still appear. See
  [Notifications and toasts](#11-notifications-and-toasts).

### Engines

- Optional **yt-dlp** and **FFmpeg** executable paths, with **Choose file…**
  and **Clear**. Leave empty to auto-detect from `PATH`. A custom path must be
  an absolute path to an executable file (not a folder or the filesystem
  root), with no control characters or leading/trailing whitespace. A saved
  custom path is used exclusively (no silent fallback to `PATH`).
- **Engine status** cards show **Available** (with version), **Not found**, or
  **Not executable**, warnings (invalid custom path, version check failed,
  unrecognized version, old yt-dlp version), and setup guidance.
- **Refresh engines** forces a new version probe. Status checks the **saved**
  paths: click **Save changes** before refreshing after editing a path.
- Fetchly never installs, updates, or runs setup commands for engines. See
  [Engine setup](engine-setup.md) for installation and troubleshooting.

---

## 10. About & Diagnostics

The **About** page (`#/about`) contains:

- **Application:** app name, version, application ID, short description, and
  license (the project is MIT-licensed; see [LICENSE](../LICENSE) — note the
  cosmetic copy caveat in [Known limitations](#15-known-limitations-and-verification-notes)).
- **Download engines:** the cached `yt-dlp`/`FFmpeg` status cards, versions,
  warnings, and setup guidance. Refresh is done from Settings.
- **System:** operating system, OS version (when reported, e.g. Linux kernel
  release), architecture, and WebView version (or **Not reported**).
- **Updates:** shows the current version and checks GitHub Releases over HTTPS
  once non-blockingly at startup (and when you click **Check for updates**).
  When a newer version exists, Fetchly shows the available version, publication
  date if provided, and release notes. **Download & install** opens a
  confirmation dialog with the version and release notes; nothing is downloaded
  or installed until you press **Install update**. **Cancel**, `Escape`, or
  clicking the backdrop closes the dialog without installing, and while an
  install is in progress the controls are disabled and the dialog cannot be
  dismissed. After installation, restart Fetchly to run the new version (on
  Windows the updater launches the installer and the app exits; on Linux the
  AppImage is replaced in place or the `.deb` is installed through the system
  package manager, which may ask for authentication). Updates are verified
  against Fetchly's embedded signing key before installation; invalid or
  tampered packages are rejected. Errors show safe messages with Retry and never
  raw URLs or backend details. Update checks contact only GitHub Releases; see
  [docs/updater.md](updater.md).
- **Diagnostics:**
  - A selectable, read-only **Diagnostics report** in plain text, at most 4,096
    characters. It includes app/engine/OS/WebView details only. Paths,
    usernames, URLs, secret-like tokens, titles, searches, cookies, log
    contents, and raw engine output are scrubbed or never included. Home paths
    become `~`, usernames `<user>`, paths `<path>`, URLs `<url>`, and
    secret-like values `<redacted>`.
  - **Copy diagnostics** copies the sanitized report to the clipboard. If the
    clipboard API is unavailable or rejected, a message tells you to select the
    visible report text and copy it manually.
  - **Open logs folder** opens the local logs directory in your file manager
    (creating it if needed). Opening the folder never uploads anything.
  - Nothing is uploaded or sent automatically. If copying or opening fails,
    safe error messages and Retry/dismiss controls appear.
- **Keyboard shortcuts:** a localized list of the playback shortcuts from the
  active shortcut metadata (Space, arrow keys, M; applies to the Watch
  player).
- **Documentation:** buttons that open local documents in your system's
  default viewer (nothing is fetched from the internet):
  - **User guide** — `docs/user-guide.md` (this page)
  - **Usage policy** — `docs/usage-policy.md`
  - **Third-party licenses** — `THIRD_PARTY_LICENSES.md`
  - **Engine setup** — `docs/engine-setup.md`
  - **Keyboard shortcuts** — `docs/keyboard-shortcuts.md`

  If a document is not present in the build (for example, packaged builds
  must include these files as app resources — release packaging handles this),
  Fetchly shows a safe “not available in this build yet” notice instead of an
  error. No arbitrary paths or URLs can be opened from this page.

---

## 11. Notifications and toasts

Fetchly shows download status via two channels:

### In-app toasts

A small toast stack (up to 4 visible at once) appears for download events:

- **Download started** — toast only (single video). Auto-dismisses after about
  6 seconds; includes an **Open Downloads** action.
- **Download completed** — toast (auto-dismisses); includes an **Open Library**
  action.
- **Download failed** — sticky error toast (stays until dismissed); includes
  an **Open Downloads** action. The message uses the safe error text, never raw
  engine output or paths.
- **Playlist:** a started toast, then **one aggregated summary** when the
  playlist group finishes — completed, finished with issues (partial), or
  failed. Individual playlist entries do not generate a toast flood, and
  progress updates never generate notifications.

Every toast has a dismiss button. Scroll/hover behavior and stacking are
available at all times; toasts are accessible status/alert regions.

### Desktop (OS) notifications

- Controlled by **Settings → Download notifications** and your OS permission.
  When enabled, Fetchly asks for notification permission if needed (permission
  denial or display failures are non-fatal).
- Sent for single-video **completed** and **failed** jobs and for one
  aggregate playlist summary (completed/partial/failed). Single-video
  “started” and queued/paused/canceled events do not trigger desktop
  notifications.
- Turning the toggle off suppresses desktop notifications only; in-app toasts
  remain.
- Clicking/tapping a desktop notification navigates to **Library** (for a
  successful single completion) or **Downloads** where the operating system
  supports notification actions. This is best-effort: Windows reports clicks
  while the notification is on screen, and some Linux desktop environments may
  not report clicks at all; otherwise the click safely does nothing.
- Fetchly has no system tray and does not run in the background. When you
  close the app, active jobs are paused and no further notifications occur
  until you reopen it.

---

## 12. Language, RTL, themes, and accessibility

- **English / العربية:** switch in the top bar or in Settings → General;
  changes apply immediately (or after Save in Settings) without restarting.
  The initial default is العربية (RTL). Arabic sets the document to
  `dir="rtl"` and mirrors layout with logical CSS
  properties (`margin-inline`, `inset-inline`, etc.); icons/text follow the
  reading direction. Dates, byte sizes, speeds, ETA, and counts use
  locale-aware formatting (Arabic unit names/months; Western digits).
- **Themes:** System follows the operating system's light/dark preference in
  real time; Light and Dark are fixed. Both themes use WCAG AA text contrast,
  stronger control borders, and visible `:focus-visible` rings for keyboard
  navigation.
- **Reduced motion:** Fetchly respects the system “reduce motion” preference;
  animations, spinners, progress shimmer, and smooth scrolling are minimized
  or disabled.
- **Dialogs** trap `Tab`/`Shift+Tab` focus, close with `Escape` without
  triggering the primary action, restore focus to the control that opened
  them, and ignore close attempts while a start action is pending.
- **Tabs** on Downloads support arrow/Home/End keyboard navigation. Form
  controls have associated labels, hints, and `aria-invalid` error messages.
  Screen-reader status/alert regions announce loading, errors, and toasts.

### Keyboard shortcuts

See [docs/keyboard-shortcuts.md](keyboard-shortcuts.md) for the full
reference. Summary:

| Action | Keys | Works on |
|---|---|---|
| Play / Pause | `Space` | Watch player |
| Seek backward 5 seconds | `ArrowLeft` | Watch player |
| Seek forward 5 seconds | `ArrowRight` | Watch player |
| Mute / Unmute | `M` | Watch player |

Shortcuts are ignored while typing in inputs/textareas/selects/contenteditable
elements or when focus is on a button/link, when `Ctrl`/`Alt`/`Meta` is held
(including AltGr), and during IME composition. In the embedded YouTube iframe,
YouTube handles its own keyboard controls. The About page also lists the
shortcuts.

---

## 13. Privacy and local data

Fetchly is designed to keep your data on your computer:

- **No telemetry, no analytics, no crash reporting, no cloud sync, no remote
  logging, and no silent updates.** Optional YouTube sign-in is local and
  enables authorized private content viewing/downloading; the sidebar account
  card shows the signed-in account's YouTube display name plus connection
  status/time and sign-in/sign-out controls, while the privacy and
  never-bypass policy remains documented in Settings/About and
  `docs/usage-policy.md`. Update checks contact GitHub Releases only (see
  Network below); nothing is installed without your explicit approval.
- **Local database:** settings, playlist metadata, download jobs, tracked
  temporary artifacts/output plans, the library index, and the non-secret
  YouTube connection flag/timestamp plus sanitized account display name are
  stored in `fetchly.db` under the Tauri app data directory (for example
  `~/.local/share/com.samirammar.fetchly/fetchly.db` on Linux; on Windows under
  your app data directory for the same identifier). It contains no email
  addresses, channel handles, cookies, tokens, passwords, or secrets.
- **Downloaded files:** saved in your chosen download folder (default
  `<user Downloads>/Fetchly`). Partial files (`.part`, fragments, metadata
  sidecars) are job-owned and cleaned on cancel/failure/retry/completion;
  pause and app shutdown keep them for resume.
- **Local logs:** rolling, size-bounded logs are written under the app logs
  directory (`fetchly.log` plus up to two rotated files: 3 files × 1 MiB
  default). Logs contain timestamps, levels, stable IDs, and sanitized error
  keys — never raw engine stderr, cookies, tokens, or full titles/search
  queries. `RUST_LOG` can raise/lower detail locally (clamped to `debug` max).
  See [docs/logging.md](logging.md) for exact locations, fields, fallback
  behavior, and how to collect logs.
- **Diagnostics report:** generated locally from app/engine/OS/WebView info
  with paths/usernames/URLs/secrets scrubbed; only copied to your clipboard
  when you click **Copy diagnostics**. Fetchly never uploads it.
- **Network:** YouTube (official embedded player and `i.ytimg.com` thumbnails
  displayed in the Watch UI), official Google/YouTube authentication pages in
  the sign-in window when you choose to connect, one authenticated HTTPS
  request to YouTube's account menu endpoint using this app's own session
  cookies in memory when fetching the account display name, `yt-dlp` requests
  to YouTube for public and authorized authenticated content when you
  search/open/download
  (plus, only when authenticated extraction requires it, `yt-dlp`'s download
  of its official hash-verified `yt-dlp/ejs` challenge-solver script from
  GitHub Releases, cached locally by `yt-dlp`), the browser opened by
  **Open on YouTube**, and the built-in updater's HTTPS requests to GitHub
  Releases (`latest.json` on startup/manual check, and a signed package
  download only after you confirm). The sign-in window allows only HTTPS
  Google/YouTube hosts. No telemetry or personal data is sent to project
  servers; the local media protocol serves library files only inside the app.
  Temporary session cookie jars are local, mode `0600` on Unix, and deleted
  after each engine call.
- **File safety:** Fetchly validates output paths stay inside the download
  root and never overwrites existing files; cancel/failure cleanup only
  removes files owned by that download job. Deleting a library file requires
  explicit confirmation and is permanent.

---

## 14. Troubleshooting

Fetchly translates engine and OS errors into stable, user-facing messages and
suggested actions. Raw `stderr`, paths, and command lines are never shown.
Common cases:

### Engines and FFmpeg

| Message / symptom | What to do |
|---|---|
| **yt-dlp isn't installed or configured** | Install `yt-dlp` or set its executable path in Settings, save, and click **Refresh engines**. See [engine-setup.md](engine-setup.md). |
| **FFmpeg isn't installed or configured** | Video presets need FFmpeg to merge streams. Install/configure FFmpeg, or choose **Audio only (M4A)**, which doesn't need it. |
| **The download engine couldn't be run** | The configured file exists but isn't executable/failed to start, or the custom path is invalid. Check the path/permissions and the engine card warning. |
| **The download engine stopped unexpectedly / couldn't be started / output couldn't be read** | Retry once; update `yt-dlp` from official sources; check the logs/About diagnostics if it persists. |
| **The download engine stopped unexpectedly** only for signed-in/private videos while public videos work | Authenticated `yt-dlp` extraction needs a JavaScript runtime and its official `yt-dlp/ejs` solver script. Install Deno (recommended) or Node/Bun/QuickJS on the app's `PATH`, update `yt-dlp`, ensure GitHub Releases is reachable for the one-time hash-verified solver download, restart Fetchly, and retry. |
| **The download engine stopped unexpectedly** on Linux AppImage `1.0.0` | The `1.0.0` AppImage passed AppImage runtime variables (`PYTHONHOME`, `LD_LIBRARY_PATH`, `APPDIR`, etc.) and mount `PATH` entries to external engines, breaking system `yt-dlp`/`FFmpeg`. Fetchly `1.0.1` (published 2026-12-22) strips those for engine child processes; update to `1.0.1` (or use the `.deb`/source build), then click **Refresh engines**. |
| Engine status stuck on an old version | Click **Save changes** then **Refresh engines** in Settings. |
| `yt-dlp` manually warns about a missing JavaScript runtime | Install Deno (recommended) or Node/Bun/QuickJS and ensure it is on `PATH`; restart Fetchly. See [engine-setup.md](engine-setup.md#javascript-runtime-for-yt-dlp-deno-node-bun-or-quickjs). |

### Network, content, and timeouts

| Message / symptom | What to do |
|---|---|
| **Couldn't reach YouTube** | Check your internet connection/proxy/firewall and retry. |
| **The download took too long** / **YouTube search took too long** | Retry. Metadata/search probes time out after about 30–45 seconds and a single download job after 60 minutes; update `yt-dlp` if it hangs on a specific video. |
| **This video is private / was deleted / isn't available in your region / isn't available** | Fetchly can't download or bypass restricted content you aren't authorized to access. For private content you're authorized to access, use **Sign in to view or download private video** on the Watch error card or **Settings → YouTube account**; after sign-in metadata reloads and normal Download/queue/Library flows work. Try another public video for unavailable content. |
| **YouTube requires sign-in or a bot check for this video** | Sign in with the authorized account that owns or was invited to access private content, or try public content / **Open on YouTube**. Fetchly never bypasses bot, age, or login checks. |
| **Live streams can't be downloaded in v1** | You can watch live content in the player; downloading live streams/scheduled premieres is not supported. Wait until a normal video is available. |
| **This playlist has no entries / isn't available** | The playlist is empty, private, or unavailable. Check the link and try a public playlist. |
| **That link isn't a supported YouTube URL** | Use a YouTube video/playlist link (`youtube.com`/`youtu.be`) on Home or Watch, not a non-YouTube link or malformed text. |

### Downloads and files

| Message / symptom | What to do |
|---|---|
| **This video is already downloading or saved** | Check **Downloads** / **Library**. Active (running/queued/paused) duplicates must finish, be canceled, or be resumed; completed duplicates are allowed again only if the existing file is gone. Existing files are never overwritten — filenames get `(2)` on conflict. |
| **There isn't enough disk space** | Free up space on the drive containing your download folder and retry. |
| **Access to the file or folder was denied** | Check permissions on the download folder; choose a writable folder in Settings (not a system-protected directory) and retry. On Linux check directory ownership; on Windows avoid folders requiring administrator rights. |
| **The destination path isn't allowed** | The download folder setting is invalid or points at an unsafe location. Choose an absolute, non-root folder in Settings. |
| **A file with that name already exists** | Fetchly normally adds `(2)` automatically; if it still reports this, choose another destination or remove the conflicting read-only file manually and retry. |
| **That action isn't allowed for this job** | The job changed state (for example it finished) before the action was applied. The list updates automatically; click the action valid for the new state. |
| **The download list/settings couldn't be updated** or **Something went wrong** | Retry the action. If it repeats, open **About → Copy diagnostics** and logs. |
| **The settings aren't valid** | Fix the inline field errors: concurrency must be a whole number 1–3; paths must be absolute, non-root, without control characters or leading/trailing whitespace. |
| Download completed but not in Library | Press **Refresh** in Library to re-verify files; completed downloads are indexed automatically on completion. |

### Library and playback

| Message / symptom | What to do |
|---|---|
| Item shows **Missing** | The file was moved/deleted outside Fetchly. **Open folder** and **Play** are disabled; use **Remove record** to clean the library entry. |
| **Play** doesn't open anything / no video player appears | Fetchly hands the verified file to the operating system's default application. Check that a default video player is associated with the file type (for example `.mp4`) and try **Open folder** to open it manually. |
| **Play** shows a permission/not-found error | The file may have disappeared or the system denied launching the player. Press **Refresh** in the Library, restore the file, or check file permissions; errors never include raw paths. |
| The system player can't play the codec | Codec support is determined by the external player you have installed, not by Fetchly. Try another player or codec support; Fetchly does not transcode library files. |
| **Delete** seems to do nothing / fails | Check permissions on the file and folder; missing files can only be removed from the library record, not deleted again. |
| **Open folder** fails | The OS file manager/opener refused; check permissions or open the download folder manually. |

### Updates

| Message / symptom | What to do |
|---|---|
| **Couldn't check for updates** | Fetchly couldn't reach GitHub Releases (offline, blocked, or no release published yet). Check your connection and click **Retry** / **Check for updates** in About. |
| **Couldn't install the update** | The download was interrupted, the update changed, or the package failed verification/installation. Fetchly does not apply unverified packages; check your connection, retry from About, and allow the installer/authentication prompt on Linux `.deb` installs. |
| **You're up to date** | The running version is equal to or newer than the latest published release, or no newer release is available yet. |
| No update appears after a release | Confirm the release is published as the latest GitHub Release and its `latest.json` contains a signed entry for your platform (Linux AppImage/`.deb` or Windows NSIS/MSI). |
| Update installed but version unchanged | Restart Fetchly after installation. On Windows finish the launched installer and relaunch; on Linux restart the app. |

### Player and UI

| Message / symptom | What to do |
|---|---|
| Video cannot be played because embedding is disabled (error 101/150) | Fetchly does not bypass embedding restrictions. Use **Open on YouTube** in your browser, or download the public video where allowed. |
| **YouTube rejected the embed because the app origin is not an acceptable HTTP(S) web origin (error 153)** | Linux production builds from `1.0.1` onward serve the embedded UI over a loopback HTTP origin (`http://127.0.0.1:<port>`); `1.0.0` Linux packages used `tauri://localhost` and could show this error. Use **Open on YouTube**, update to published `1.0.1`, or run from source. No origin spoofing is attempted. See known limitations. |
| Player did not respond / connection timeout / bridge unavailable | Check your connection, reload the page/relaunch the app, and try another video. |
| Arabic text or layout looks wrong | Switch language in the top bar to refresh the UI direction; report any remaining RTL issue with screenshots. |
| Diagnostics or document button fails | Check file permissions/openers; if a documentation file is missing in a packaged build, the build must bundle the docs as resources. |

### Getting help

If you report a problem, include:

1. The exact error message and any stable error code shown in the UI (for
   example a code like `engine_not_installed` or `network_error`) — these map
   to local log entries.
2. The **About → Copy diagnostics** report (already scrubbed of paths,
   usernames, URLs, tokens, and titles).
3. Relevant local log lines from `fetchly.log` after checking them for
   personal information — see [docs/logging.md](logging.md). Nothing is
   uploaded automatically.

---

## 15. Known limitations and verification notes

Fetchly **`1.0.1` is the current published patch release** (2026-12-22),
fixing two Linux packaging defects: Linux production embedded-player origin
error 153 (now served from a real loopback HTTP origin via
`tauri-plugin-localhost`, resolving Open Decision #6) and the Linux AppImage
inherited environment breaking external `yt-dlp`/`FFmpeg` (sanitized
external-engine child environment). It is published at the
[v1.0.1 GitHub Release](https://github.com/samirammar/Fetchly/releases/tag/v1.0.1)
with signed updater Linux `.deb`/AppImage and Windows NSIS/MSI installers
(Windows installers are unsigned Authenticode; SmartScreen warning applies)
and the live updater manifest
`https://github.com/samirammar/Fetchly/releases/latest/download/latest.json`
(`version: "1.0.1"`, `pub_date` `2026-12-22T13:57:03.833Z`, 3,898 B, SHA-256
`5230afc3f122642e6b75aa766fdcb25bbab00399ac1ed3df819f7cc0c7a826b1`, all six
platform entries); release workflow run `51072104013` succeeded. The published
`1.0.1` AppImage passed a loopback HTTP server smoke (200 strict-CSP HTML +
WASM 200). The historical `1.0.0` release remains published at
<https://github.com/samirammar/Fetchly/releases/tag/v1.0.0> (superseded for
Linux by published `1.0.1`). The following limitations are intentional,
deferred, or pending manual verification:

- **External engines are not bundled.** `yt-dlp` and `FFmpeg` (and supported
  JavaScript runtimes such as Deno/Node/Bun/QuickJS) must be installed
  separately; Fetchly never installs or updates them automatically. In-app
  engine installation/update is a future backlog idea.
  The historical `1.0.0` Linux AppImage passed AppImage runtime variables
  (`APPDIR`, `PYTHONHOME`, `LD_LIBRARY_PATH`, mount `PATH` entries, etc.) to
  external engines, breaking system `yt-dlp`/`FFmpeg`; published `1.0.1`
  strips them for engine child processes while preserving unrelated environment
  and non-AppImage environments. Real packaged AppImage UI download retest on
  `1.0.1` remains **NOT RUN**.
- **Linux production embedded player origin (resolved and published in
  `1.0.1`).** `1.0.0` Linux production builds used `tauri://localhost`, which
  YouTube rejects with error 153. From `1.0.1`, Linux production builds serve
  the embedded Trunk frontend over a real loopback HTTP origin
  (`http://127.0.0.1:<ephemeral port>`) using `tauri-plugin-localhost` 2.4.0
  bound strictly to `127.0.0.1`, with the window created in setup
  (`"create": false` in config) at that URL and the runtime app
  URL/capability declared for the exact origin. CSP is unchanged; no origin
  spoofing/bypass is used. Security caveat: the loopback server is
  unauthenticated but serves only embedded public frontend assets, binds only
  `127.0.0.1`, and IPC remains ACL-gated. Open Decision #6 is resolved by this
  implementation; the published `1.0.1` AppImage passed a loopback HTTP server
  smoke, but real packaged Linux WebView playback retest on `1.0.1` is still
  **NOT RUN** manual QA. Windows production WebView2 playback
  (`http://tauri.localhost` expected) also awaits manual verification.
- **Manual platform/GUI QA is pending.** Automated verification runs offline
  with fixtures, the fake engine, and headless browser checks. Real desktop
  Tauri/WebView checks on the published `1.0.1` Windows and Ubuntu 22.04
  packages — real YouTube playback, native file pickers, clipboard copy, OS
  file-manager reveal/delete, OS notification delivery and clicks, packaged
  resource docs, installed-app updater e2e (`1.0.0` → `1.0.1` via the live
  `latest.json`), and local video/audio decoding, seeking, fullscreen, and
  codec support — are part of manual release QA and are not yet claimed
  verified. Windows installers are unsigned Authenticode (SmartScreen warning)
  and the signing decision remains pending.
- **Engine setup on Windows was not executed during authoring.** The Windows
  and Ubuntu instructions in [docs/engine-setup.md](engine-setup.md) were
  documented and reviewed in a headless Linux environment; verify them on each
  platform during release QA.
- **yt-dlp JavaScript runtime requirement is documented, not bundled or
  separately detected.** Authenticated `yt-dlp` extraction requires a supported
  runtime (Deno recommended; Node, Bun, or QuickJS also recognized on `PATH`)
  and its official `yt-dlp/ejs` challenge-solver script, which `yt-dlp` may
  fetch from GitHub Releases and cache locally. Fetchly enables available
  runtimes and permits that official solver download only on authenticated
  attempts; public/no-cookie downloads are tried first and work without it.
  Fetchly does not parse/display a separate JS-runtime warning. See
  [docs/engine-setup.md](engine-setup.md).
- **Persisted queued jobs do not auto-start after a restart.** Interrupted
  running jobs become Paused and can be resumed directly; queued jobs from a
  previous session stay Queued until you Pause and Resume them (or cancel and
  start again). No job ever auto-starts on launch.
- **Download scale and long lists.** Search returns up to 10 results per
  query. Playlists are capped at the first 1,000 loaded entries. Library and
  playlist panels render 50 items at a time with **Show more**; playlist group
  entries render 50 at a time when expanded. Downloads renders all single-job
  cards at once (progress updates are coalesced and isolated for
  responsiveness; see [docs/performance.md](performance.md)).
- **All-skipped playlist starts have no persistent group card.** They create
  no jobs; the summary appears only during the live session.
- **Platform media codecs.** Local playback relies on the platform webview's
  decoders; MP4 (H.264/AAC) is preferred, and WebM/other formats may not play
  on every system. Fetchly does not transcode.
- **Desktop notification limits.** Notifications and click actions depend on
  OS support; Fetchly has no background/tray mode, so notifications only occur
  while the app is running. Some Linux desktop environments may not report
  notification clicks.
- **Built-in updates are published; installed-app update still needs manual
  QA.** The signed `v1.0.0` and `v1.0.1` releases and live `latest.json`
  manifest (now `version: "1.0.1"`) are published; About → Updates checks
  GitHub Releases over HTTPS and can install the signed `1.0.1` release only
  after explicit confirmation and signature/signed-version verification. The
  real installed-app update from `1.0.0` to `1.0.1` on Windows 10/11 and Ubuntu
  22.04+ remains **NOT RUN** manual release QA; see
  [docs/updater.md](updater.md). The updater does not update `yt-dlp`/`FFmpeg`.
- **Scope exclusions:** no live-stream downloads, no downloading of content you
  aren't authorized to access (including members-only/premium content without
  a legitimate entitlement), no DRM/paywall/login-wall/external-cookie
  bypass, no MP3 conversion, no subtitle downloads, no custom filename
  templates, no proxies, no cloud sync, no macOS build, and no silent updates
  without user approval. Optional official YouTube sign-in allows authorized
  private/unlisted, channel-membership, and Premium content to be viewed and
  downloaded through the normal flow using a temporary local cookie jar handed
  to `yt-dlp`. Live sign-in and real private/membership-content
  download/playback in the packaged app remains manual QA (Google may block
  embedded sign-in).
- **Packaged docs:** the five About documentation buttons resolve local files
  from trusted roots. Packaged installers must bundle these documents as app
  resources (tracked by the release packaging tasks); when a document is
  absent, About shows a safe “not available in this build yet” notice.
- **Cosmetic pre-release copy:** a couple of UI strings still carry older
  pre-1.0 wording — the About license line and the note shown on completed
  single-download cards. They do not affect behavior; the authoritative
  license is [LICENSE](../LICENSE). Engine status on About is cached; use
  Settings → **Refresh engines** to re-probe.

For architecture and project status, see [docs/PROGRESS.md](PROGRESS.md) and
[docs/implementation_plan.md](implementation_plan.md). For usage rules, see
[docs/usage-policy.md](usage-policy.md). For licenses, see
[LICENSE](../LICENSE) and [THIRD_PARTY_LICENSES.md](../THIRD_PARTY_LICENSES.md).
