-- Playlist download group metadata (T-402).
--
-- One row per playlist ID started through `download_start_playlist`.
-- `skipped_count` records how many selected entries were skipped during the
-- latest planning pass; per-status counters and totals are aggregated live
-- from `downloads` rows with the same `playlist_id`. `updated_at` is the last
-- metadata update time (UTC ISO-8601).
--
-- Additive migration: existing tables, rows, and playlist metadata records
-- are unchanged. Deleting a playlist record removes its download group row;
-- existing download rows keep their behavior (`playlist_id` set to NULL by
-- the existing foreign key on `downloads`).

CREATE TABLE playlist_download_groups (
    playlist_id TEXT PRIMARY KEY NOT NULL REFERENCES playlists (id) ON DELETE CASCADE,
    skipped_count INTEGER NOT NULL DEFAULT 0 CHECK (skipped_count >= 0),
    updated_at TEXT NOT NULL
);

CREATE INDEX idx_playlist_download_groups_updated_at
    ON playlist_download_groups (updated_at);
