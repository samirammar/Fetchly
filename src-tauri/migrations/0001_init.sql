-- Fetchly initial schema (T-103).
--
-- Conventions:
-- - All timestamps are UTC ISO-8601 text (for example 2026-12-21T12:00:00.000Z).
-- - Enum-like columns store the same strings used by fetchly-shared JSON DTOs.
-- - No secrets, cookies, tokens, or telemetry are stored here.
-- - Deletes never remove local media files; file operations belong to T-505.

-- Key/value application settings. Values are JSON-encoded or plain strings
-- mapped by T-104; this layer only stores text.
CREATE TABLE settings (
    key TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

-- Playlist metadata cache/records. `source_url` is optional because a
-- playlist may be opened by bare ID; it is informational metadata only.
CREATE TABLE playlists (
    id TEXT PRIMARY KEY NOT NULL,
    title TEXT NOT NULL DEFAULT '',
    uploader TEXT,
    item_count INTEGER NOT NULL DEFAULT 0 CHECK (item_count >= 0),
    source_url TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_playlists_created_at ON playlists (created_at);

-- Download queue jobs. `playlist_id` links playlist item jobs to their
-- playlist record; deleting a playlist keeps jobs but clears the link.
-- `audio_only` mirrors `preset = 'audioM4a'` and is kept for schema
-- compatibility and simple filtering.
CREATE TABLE downloads (
    id TEXT PRIMARY KEY NOT NULL,
    video_id TEXT NOT NULL,
    playlist_id TEXT REFERENCES playlists (id) ON DELETE SET NULL,
    playlist_index INTEGER CHECK (playlist_index IS NULL OR playlist_index >= 1),
    title TEXT NOT NULL DEFAULT '',
    channel TEXT,
    duration_sec INTEGER CHECK (duration_sec IS NULL OR duration_sec >= 0),
    preset TEXT NOT NULL DEFAULT 'best'
        CHECK (preset IN ('best', '1080p', '720p', '480p', '360p', 'audioM4a')),
    audio_only INTEGER NOT NULL DEFAULT 0 CHECK (audio_only IN (0, 1)),
    status TEXT NOT NULL DEFAULT 'queued'
        CHECK (status IN ('queued', 'running', 'completed', 'failed', 'paused', 'canceled')),
    progress REAL CHECK (progress IS NULL OR (progress >= 0.0 AND progress <= 1.0)),
    downloaded_bytes INTEGER CHECK (downloaded_bytes IS NULL OR downloaded_bytes >= 0),
    total_bytes INTEGER CHECK (total_bytes IS NULL OR total_bytes >= 0),
    speed_bps INTEGER CHECK (speed_bps IS NULL OR speed_bps >= 0),
    eta_sec INTEGER CHECK (eta_sec IS NULL OR eta_sec >= 0),
    dest_dir TEXT,
    file_path TEXT,
    error_code TEXT,
    error_message TEXT,
    retry_count INTEGER NOT NULL DEFAULT 0 CHECK (retry_count >= 0),
    created_at TEXT NOT NULL,
    started_at TEXT,
    finished_at TEXT
);

CREATE INDEX idx_downloads_status ON downloads (status);
CREATE INDEX idx_downloads_playlist ON downloads (playlist_id, playlist_index);
CREATE INDEX idx_downloads_video ON downloads (video_id);
CREATE INDEX idx_downloads_created_at ON downloads (created_at);

-- Local library records for completed downloads. Rows are kept when a file
-- disappears on disk (`status = 'missing'`) until the user explicitly removes
-- the record or the file operation task handles deletion.
-- A download job can produce at most one library record; re-downloads use a
-- new job ID, so a partial unique index preserves idempotent completion while
-- still allowing legacy/library rows without a download_id.
CREATE TABLE library_items (
    id TEXT PRIMARY KEY NOT NULL,
    download_id TEXT REFERENCES downloads (id) ON DELETE SET NULL,
    video_id TEXT NOT NULL,
    playlist_id TEXT REFERENCES playlists (id) ON DELETE SET NULL,
    playlist_index INTEGER CHECK (playlist_index IS NULL OR playlist_index >= 1),
    title TEXT NOT NULL DEFAULT '',
    channel TEXT,
    duration_sec INTEGER CHECK (duration_sec IS NULL OR duration_sec >= 0),
    file_path TEXT NOT NULL,
    file_size_bytes INTEGER NOT NULL DEFAULT 0 CHECK (file_size_bytes >= 0),
    status TEXT NOT NULL DEFAULT 'available' CHECK (status IN ('available', 'missing')),
    quality TEXT,
    format TEXT,
    downloaded_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE UNIQUE INDEX idx_library_download_id
    ON library_items (download_id)
    WHERE download_id IS NOT NULL;
CREATE INDEX idx_library_playlist ON library_items (playlist_id, playlist_index);
CREATE INDEX idx_library_video ON library_items (video_id);
CREATE INDEX idx_library_downloaded_at ON library_items (downloaded_at DESC);
