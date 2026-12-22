-- Local YouTube account display name (D-071).
--
-- Adds an optional display name for the signed-in YouTube account shown in
-- the sidebar account card. Only the sanitized display name provided by
-- YouTube is stored locally; email addresses, channel handles, account IDs,
-- cookies, tokens, and passwords are never stored here.

ALTER TABLE youtube_auth_state ADD COLUMN account_name TEXT;
