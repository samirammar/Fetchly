## 1. Public and Authorized Content

Fetchly is intended for publicly available YouTube content and content that the authenticated user is authorized to access.

Fetchly may support access to:

- Public videos and playlists.
- Private videos owned by the authenticated user or explicitly shared with their account.
- Unlisted videos accessible to the authenticated user.
- Other account-specific content that the authenticated user is legitimately authorized to access.

Access to members-only, subscriber-only, paid, rented, or premium content remains subject to YouTube's applicable restrictions and terms.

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
- Use authentication credentials or session data when required by supported features.
- Allow users to disconnect their accounts and clear locally stored authentication data.

Fetchly must:

- Never collect or store Google account passwords directly.
- Never access accounts without the user's authorization.
- Never use stolen, shared, or unauthorized credentials.
- Never expose authentication tokens, cookies, or session credentials in logs or diagnostic reports.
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
- Allows viewing authorized private/unlisted content after official authentication, but **never downloads private, members-only, or authenticated-only content**; `yt-dlp` remains public-content only and never receives authentication credentials or session data.

If an owner disables embedding or YouTube refuses playback in the app webview, Fetchly explains the error and offers Open on YouTube instead of working around it.

The Open on YouTube button opens the canonical YouTube watch page in the user's default browser for validated video links.

Downloading separately through `yt-dlp` remains subject to YouTube's Terms of Service, content ownership, authorization, and applicable law.

## 6. Local Data and Privacy

Fetchly is local-first by design:

- **No telemetry or analytics:** Fetchly has no analytics, crash reporting, cloud sync, or remote logging service operated by the project.
- **Local authentication data:** Account information, authentication tokens, session data, and related credentials are stored locally and protected using appropriate operating system security facilities where available.
- **Local application data:** Settings, download queues, playlist metadata, and the library index are stored in a local SQLite database (`fetchly.db` under the app data directory).
- **Local logs:** Rolling sanitized logs are written under the app logs directory. They must never contain passwords, access tokens, refresh tokens, cookies, session credentials, or authentication headers.
- **Network traffic:** Network requests may include:
  (a) The official YouTube embedded player and YouTube-hosted thumbnails.
  (b) YouTube requests made by `yt-dlp` when searching, opening videos/playlists, or downloading.
  (c) Authentication requests to Google/YouTube services when the user signs in or refreshes an authorized session.
  (d) The user's default browser when explicitly choosing Open on YouTube.
  (e) GitHub Releases HTTPS requests for application updates.

Fetchly does not upload the user's local library, download history, or authentication credentials to a Fetchly-operated server.

Users can disconnect their accounts and remove locally stored authentication data.

Deleting downloaded files is permanent and requires explicit confirmation in the Library. Fetchly never overwrites existing user files and generates conflict-free filenames like `name (2).mp4`.

## 9. Changes and Compliance

This policy reflects the features implemented in the applicable Fetchly release.

Fetchly supports authenticated access where implemented and where the user has legitimate authorization.

Authentication does not override YouTube's access restrictions, copyright requirements, or applicable platform policies.

Features designed to bypass DRM, security measures, payment restrictions, or unauthorized access controls remain outside the scope of this project.