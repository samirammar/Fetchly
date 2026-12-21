-- Per-job temporary artifact tracking and persisted output plans (T-404).
--
-- Additive migration: existing tables, rows, and queries are unchanged.
--
-- `download_artifacts` tracks job-owned temporary files inside the job's
-- destination directory (`file_name` is always a validated single path
-- component relative to `downloads.dest_dir`; never an absolute path):
--   - `partial`:  in-progress download data such as `<stem>.mp4.part`
--   - `fragment`: per-format/fragment temporary files such as
--                 `<stem>.f137.mp4.part` or `<stem>.mp4.part-Frag1`
--   - `metadata`: yt-dlp sidecar files such as `<stem>.mp4.ytdl`
-- Completed final output files are never tracked. Rows are removed when a
-- job's artifacts are cleaned up or when the job row is deleted.
--
-- `download_output_plans` stores the conflict-free core-planned output
-- template for a job so pause/restart/resume reuses the same destination path
-- and `--continue` can resume the same partial file even if filesystem
-- conflicts change while the job is paused.

CREATE TABLE download_artifacts (
    job_id TEXT NOT NULL REFERENCES downloads (id) ON DELETE CASCADE,
    file_name TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('partial', 'fragment', 'metadata')),
    created_at TEXT NOT NULL,
    PRIMARY KEY (job_id, file_name)
);

CREATE INDEX idx_download_artifacts_job ON download_artifacts (job_id);

CREATE TABLE download_output_plans (
    job_id TEXT PRIMARY KEY NOT NULL REFERENCES downloads (id) ON DELETE CASCADE,
    output_template TEXT NOT NULL,
    predicted_stem TEXT NOT NULL,
    conflict_number INTEGER NOT NULL CHECK (conflict_number >= 1),
    updated_at TEXT NOT NULL
);
