-- Local YouTube authentication state flag (T-806).
--
-- Only a non-secret connection flag and timestamp are stored here. Passwords,
-- cookies, tokens, session credentials, and account identifiers are never
-- stored in SQLite; the WebView keeps its own browsing session data in its
-- protected local data directory.

CREATE TABLE youtube_auth_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    connected INTEGER NOT NULL DEFAULT 0 CHECK (connected IN (0, 1)),
    connected_at TEXT,
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    CHECK (
        (connected = 0 AND connected_at IS NULL)
        OR (connected = 1 AND connected_at IS NOT NULL)
    )
);

INSERT INTO youtube_auth_state (id, connected, connected_at)
VALUES (1, 0, NULL);
