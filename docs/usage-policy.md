## 1. Public and Authorized Content

Fetchly is intended for publicly available YouTube content and content that the authenticated user is authorized to access.

Fetchly may support access to:

- Public videos and playlists.
- Private videos owned by the authenticated user or explicitly shared with their account.
- Unlisted videos accessible to the authenticated user.
- Channel-membership and YouTube Premium content available under the authenticated account's active paid entitlement.
- Other account-specific content that the authenticated user is legitimately authorized to access.

Access to members-only, subscriber-only, paid, rented, or premium content is limited to content the authenticated account is legitimately entitled to access through an active membership/subscription; Fetchly never bypasses payment, subscription, rental, or other access restrictions.

Fetchly respects YouTube's access controls and never attempts to bypass:

- DRM-protected streams or technological protection measures.
- Geographic restrictions.
- Payment or subscription requirements.
- Age restrictions or other account eligibility requirements.
- CAPTCHA, bot-check, or security verification mechanisms.

When YouTube or `yt-dlp` reports that content is unavailable, private without authorization, deleted, restricted, or inaccessible to the authenticated account, Fetchly displays a clear error and does not attempt to circumvent the restriction.

## 2. Authentication, Cookies, Sessions, and Account Security

Fetchly supports user authentication to enable access to YouTube content and features that require an authenticated account.

Authentication is intended exclusively for accounts owned or legitimately controlled by the user.

Fetchly may:

- Allow users to authenticate with their Google/YouTube accounts.
- Maintain authenticated sessions for the user's convenience.
- Use authentication credentials or session data when required by supported features, including fetching the signed-in account's basic YouTube display name for the in-app account card through one bounded HTTPS request to YouTube using only the app's own session cookies in memory.
- Store only the sanitized YouTube display name alongside the non-secret connection flag/time in local SQLite; email addresses, channel handles, avatars, cookies, and tokens are never stored or logged.
- View and download private, unlisted, channel-membership, or YouTube Premium content the authenticated user owns or is explicitly authorized/entitled to access (and where permitted by applicable YouTube terms and law), using the user's official authenticated session.
- For authorized private-content downloads, pass only the app's own official session to the locally spawned `yt-dlp` child process for that job through a temporary user-private (`0600`) cookie file or equivalent protected local mechanism, deleting it immediately after the job.
- Allow users to disconnect their accounts and clear locally stored authentication data.

Fetchly must:

- Never collect or store Google account passwords directly.
- Never access accounts without the user's authorization.
- Never use stolen, shared, or unauthorized credentials.
- Never extract or import cookies/sessions from external browsers or other apps.
- Never download content the authenticated user is not authorized to access.
- Never place session cookies/tokens in logs, diagnostic reports, UI, SQLite, or process arguments/command lines.
- Protect locally stored authentication data using appropriate security mechanisms.
- Never use authentication credentials to bypass DRM, payment restrictions, geographic restrictions, or other platform protections.

Authentication credentials and session data must remain local to the user's device and must not be transmitted to Fetchly-operated servers.

Users are responsible for maintaining the security of their accounts and granting only permissions they understand and authorize.

## 3. Playback Is Through the Official Embedded Player

Online viewing inside Fetchly uses YouTube's official IFrame embed (`https://www.youtube.com/embed/...`), loaded directly from YouTube in a restricted webview/frame.

Fetchly:

- Does not extract stream URLs or manifests for online viewing.
- Does not proxy, re-host, or otherwise serve YouTube video streams itself.
- Does not block, skip, or modify advertisements, sponsorships, or YouTube's monetization.
- Does not bypass embedding restrictions.
- May support authenticated playback where permitted by YouTube and supported by the official player.
- Allows viewing and downloading authorized private/unlisted content after official authentication, limited to content the signed-in user owns or is explicitly authorized to access; authenticated downloads use only the app's own official session and are subject to YouTube's Terms of Service and applicable law.

If an owner disables embedding or YouTube refuses playback in the app webview, Fetchly explains the error and offers Open on YouTube instead of working around it.

The Open on YouTube button opens the canonical YouTube watch page in the user's default browser for validated video links.

Downloading separately through `yt-dlp` remains subject to YouTube's Terms of Service, content ownership, authorization, and applicable law.

## 6. Local Data and Privacy

Fetchly is local-first by design:

- **No telemetry or analytics:** Fetchly has no analytics, crash reporting, cloud sync, or remote logging service operated by the project.
- **Local authentication data:** Account information, authentication tokens, session data, and related credentials are stored locally and protected using appropriate operating system security facilities where available. The only account profile data stored locally is the sanitized YouTube display name shown in the account card (never email, channel handle, avatar, or account ID). Session data may be written to a temporary `0600` cookie file solely to hand the app's own session to its locally spawned `yt-dlp` process for an authorized job; it is deleted immediately after that job and is never logged, stored in SQLite, or sent to project servers.
- **Local application data:** Settings, download queues, playlist metadata, the library index, and the non-secret YouTube connection flag/time plus sanitized account display name are stored in a local SQLite database (`fetchly.db` under the app data directory).
- **Local logs:** Rolling sanitized logs are written under the app logs directory. They must never contain passwords, access tokens, refresh tokens, cookies, session credentials, or authentication headers.
- **Network traffic:** Network requests may include:
  (a) The official YouTube embedded player and YouTube-hosted thumbnails.
  (b) YouTube requests made by `yt-dlp` when searching, opening videos/playlists, or downloading, and—when authenticated private/unlisted extraction requires it—`yt-dlp`'s download of its official, hash-verified `yt-dlp/ejs` JavaScript challenge-solver component from GitHub Releases (cached locally by `yt-dlp`).
  (c) Authentication requests to Google/YouTube services when the user signs in or refreshes an authorized session, and one authenticated HTTPS request to YouTube's fixed account menu endpoint using the app's own session cookies in memory to read the display name shown in the account card (cookies/response are never logged; redirects are refused and timeout/size are bounded).
  (d) The user's default browser when explicitly choosing Open on YouTube.
  (e) GitHub Releases HTTPS requests for application updates.

Fetchly does not upload the user's local library, download history, or authentication credentials to a Fetchly-operated server.

Users can disconnect their accounts and remove locally stored authentication data.

Deleting downloaded files is permanent and requires explicit confirmation in the Library. Fetchly never overwrites existing user files and generates conflict-free filenames like `name (2).mp4`.

## 9. Changes and Compliance

This policy reflects the features implemented in the applicable Fetchly release.

Fetchly supports authenticated access and downloads where implemented and where the user has legitimate authorization.

Authentication does not override YouTube's access restrictions, copyright requirements, or applicable platform policies.

Features designed to bypass DRM, security measures, payment restrictions, or unauthorized access controls remain outside the scope of this project.