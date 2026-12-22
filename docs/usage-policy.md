# Fetchly Usage Policy

Fetchly is a local desktop client for **public YouTube content**. It plays
videos through YouTube's official embedded player and downloads public single
videos or playlists using externally installed tools (`yt-dlp` and `FFmpeg`).
This policy describes what Fetchly supports, what it deliberately does not
do, and the responsibilities that remain with you as the user.

> This document is a plain-language product policy, not legal advice. Your use
> of YouTube and of third-party tools is also governed by YouTube's Terms of
> Service, copyright law, and the laws of your jurisdiction.

## 1. Public content only

Fetchly is intended only for content that is publicly available without
signing in. Fetchly does not support, and must not be used to attempt,
access to:

- private, members-only, subscriber-only, or unlisted-by-permission content;
- paid, rented, or premium content, or paywalls;
- DRM-protected streams or any protection/technological measure bypass;
- age-restricted content;
- content geo-blocked in your region;
- content that requires a YouTube sign-in, account, or bot-check
  verification.

When YouTube or `yt-dlp` reports that content is private, unavailable,
deleted, geo-blocked, age-restricted, or requires sign-in, Fetchly shows a
clear error and suggested action. **Fetchly never bypasses those
restrictions**, and there is no setting to do so. If a video is unavailable in
your region or requires sign-in, use another public video or access YouTube
directly where it is legitimately available to you.

## 2. No cookies, sessions, accounts, or unofficial login

Fetchly has no account system and no login. It does **not**:

- extract, import, or use browser cookies, session tokens, or YouTube
  credentials;
- accept cookies or headers from the user or send them to `yt-dlp`;
- use unofficial login flows, stolen/shared accounts, or authentication
  workarounds.

`yt-dlp` is invoked with `--ignore-config` so your personal `yt-dlp`
configuration files (which might contain cookies or login options) are not
loaded. Do not modify or replace the engine with wrappers that inject
credentials; that is outside Fetchly's supported and intended use.

## 3. Playback is only through the official embedded player

Online viewing inside Fetchly uses **only** YouTube's official IFrame embed
(`https://www.youtube.com/embed/...`), loaded directly from YouTube in a
restricted webview/frame. Fetchly:

- does **not** extract stream URLs or manifests for viewing;
- does **not** proxy, re-host, or otherwise serve YouTube video streams
  itself;
- does **not** block, skip, or modify ads, sponsorships, or YouTube's
  monetization;
- does **not** bypass embedding restrictions. If an owner disables embedding
  or YouTube refuses playback in the app webview, Fetchly explains the error
  and offers **Open on YouTube** instead of working around it.

The **Open on YouTube** button opens the canonical YouTube watch page in your
default browser for validated video links. Downloading separately from YouTube
via `yt-dlp` is available only where permitted by YouTube and the content
owner (see section 5).

## 4. Live streams and unsupported content

- **Live streams cannot be downloaded in v1.** If a live stream is publicly
  playable in the embedded player, you can watch it there; downloading is
  disabled and live-stream jobs are rejected with a clear message. This also
  applies to scheduled premieres/live events that have not ended or become
  available.
- **No live-stream capture, full-channel downloads, subtitles, or MP3
  conversion** are part of v1. Do not use external scripts to work around
  these limits with Fetchly.
- Fetchly is **YouTube-only**. It does not support other video platforms or
  websites, and links to other services are rejected as invalid URLs.

## 5. Copyright, YouTube Terms, and personal responsibility

Downloading a video does not give you ownership of it or a license to use it.
You are solely responsible for:

- using Fetchly only for content you own, content in the public domain or
  under a license that permits your use, or other uses permitted by YouTube's
  Terms of Service and applicable law (for example, personal/fair use where
  legally recognized);
- complying with **YouTube's Terms of Service**, the YouTube API/embedded
  player terms, copyright and related rights laws, and any local laws that
  apply to you;
- not redistributing, republishing, selling, or publicly performing
  copyrighted material without permission from the rights holder;
- respecting creators' rights and any license terms attached to a video
  (Creative Commons, standard YouTube license, etc.).

Fetchly does not grant any rights to YouTube content, does not verify that a
particular download is lawful in your jurisdiction, and does not provide
legal advice. If you are unsure whether a download is permitted, do not
download it.

### Respect platform limits and avoid abuse

Fetchly is designed for ordinary manual, personal use, not for scraping or
mass collection. Do not use it to:

- bulk-download entire channels or build large automated archives;
- circumvent rate limits, quotas, or access controls;
- run automated loops, bots, or scripts driving Fetchly commands to harvest
  content;
- evade regional restrictions or bypass restrictions through proxies or
  third-party sites.

The application intentionally limits scope: search returns a small set of
results per query (10 by default; the core search adapter caps at 20), the
playlist view loads at most the first 1,000 entries (with a notice when
truncated), and there are no proxy, custom header, cookie, or custom
`yt-dlp` argument settings. Playlist downloads are limited to the loaded
entries and reject live/unavailable items.

## 6. Local data and privacy

Fetchly is local-first by design:

- **No accounts, telemetry, analytics, crash reporting, cloud sync, or remote
  logging.** Fetchly has no analytics or project-operated server. Update checks
  contact only GitHub Releases over HTTPS and nothing is downloaded or installed
  without your explicit approval.
- **Local data only:** settings, the download queue, playlist metadata, and
  the library index are stored in a local SQLite database (`fetchly.db` under
  the app data directory). Downloaded files are saved to your chosen folder
  (default: `Downloads/Fetchly`).
- **Local logs:** rolling sanitized logs are written under the app logs
  directory (see [`docs/logging.md`](logging.md)). They contain stable
  identifiers and error keys, not cookies, tokens, full titles/search queries,
  or raw engine stderr. Logs and the About diagnostics report are only shared
  if you copy them and send them yourself.
- **Network traffic** comes only from: (a) the official YouTube embedded
  player and YouTube-hosted `i.ytimg.com` thumbnails displayed by the
  player/watch UI, (b) `yt-dlp` requests to YouTube when you search, open a
  video/playlist, or start a download, (c) your default browser when you
  explicitly choose **Open on YouTube**, and (d) the built-in updater's HTTPS
  requests to GitHub Releases (`latest.json` metadata on startup/manual check,
  and a signed update package only after you confirm installation). Fetchly
  itself has no analytics or background network service beyond that update
  check.
- **Deleting files is permanent** and requires explicit confirmation in the
  Library. Fetchly never overwrites existing user files; it generates
  conflict-free names like `name (2).mp4`.

## 7. External tools and licenses

Fetchly does not bundle or automatically install `yt-dlp`, `FFmpeg`, or an
optional JavaScript runtime such as Deno. You install and update them
yourself from official sources (see [`docs/engine-setup.md`](engine-setup.md)).
The built-in updater updates only the Fetchly application itself; it does not
update these external engines. See [`docs/updater.md`](updater.md).
They remain under their own licenses (yt-dlp: Unlicense; FFmpeg: LGPL/GPL
depending on build; Deno: MIT) and your use of them is subject to those
licenses and to YouTube's terms. See
[`THIRD_PARTY_LICENSES.md`](../THIRD_PARTY_LICENSES.md).

Fetchly's own source code is licensed under the MIT License (see
[`LICENSE`](../LICENSE)). The MIT License covers Fetchly's code only; it does
not grant rights to YouTube content, YouTube's services, or third-party
tools.

## 8. No affiliation with YouTube

Fetchly is an independent project. It is **not affiliated with, endorsed by,
sponsored by, or connected to YouTube or Google LLC**. "YouTube" is a
trademark of Google LLC and is used only to describe compatibility. Fetchly
does not use YouTube logos or imply endorsement.

## 9. Changes and compliance

This policy reflects the features implemented in Fetchly v1. If you cannot
comply with it or with YouTube's Terms of Service and applicable law, do not
use Fetchly for downloading. Features that would bypass restrictions, add
cookies/logins, block ads, or download live streams are permanently out of
scope for this project.
