//! Local library repository backed by the `library_items` table.
//!
//! Only indexes records for files downloaded by Fetchly. Deleting a row here
//! never deletes a file on disk (file operations are handled by T-505).

use std::future::Future;

use fetchly_shared::{LibraryItem, LibraryItemStatus};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};

use super::{RepositoryResult, enum_from_db, enum_to_db, opt_u32, u64_from_db, u64_to_db};
use crate::database::DatabaseError;

/// Persistence contract for local library records.
pub trait LibraryRepository: Send + Sync {
    /// Inserts a new library row; fails if the ID exists or `download_id`
    /// already has a library record (unique per download job).
    fn insert(&self, item: &LibraryItem) -> impl Future<Output = RepositoryResult<()>> + Send;

    /// Returns one library item by ID.
    fn get(&self, id: &str) -> impl Future<Output = RepositoryResult<Option<LibraryItem>>> + Send;

    /// Looks up the library item created for a download job, if any.
    fn get_by_download_id(
        &self,
        download_id: &str,
    ) -> impl Future<Output = RepositoryResult<Option<LibraryItem>>> + Send;

    /// Returns all library items newest first.
    fn list(&self) -> impl Future<Output = RepositoryResult<Vec<LibraryItem>>> + Send;

    /// Searches and/or filters library items newest first.
    ///
    /// `query` matches a case-insensitive substring of the title or channel
    /// (SQLite ASCII `LIKE` semantics; `%`, `_`, and `\` are matched literally
    /// via escaping). `playlist_id` restricts results to one playlist when
    /// present. Both filters are evaluated by SQLite, not in memory.
    fn list_filtered(
        &self,
        query: Option<&str>,
        playlist_id: Option<&str>,
    ) -> impl Future<Output = RepositoryResult<Vec<LibraryItem>>> + Send;

    /// Returns the library items of one playlist ordered by original playlist
    /// index (entries without an index come first, then by download time).
    fn list_by_playlist(
        &self,
        playlist_id: &str,
    ) -> impl Future<Output = RepositoryResult<Vec<LibraryItem>>> + Send;

    /// Updates all mutable fields by ID. Returns `true` when a row was updated.
    fn update(&self, item: &LibraryItem) -> impl Future<Output = RepositoryResult<bool>> + Send;

    /// Updates only the availability status (`available`/`missing`) of one
    /// record. Returns `true` when a row was updated.
    fn update_status(
        &self,
        id: &str,
        status: LibraryItemStatus,
    ) -> impl Future<Output = RepositoryResult<bool>> + Send;

    /// Removes a library record without touching the file on disk. Returns
    /// `true` when a row was removed.
    fn delete(&self, id: &str) -> impl Future<Output = RepositoryResult<bool>> + Send;
}

/// SQLite-backed [`LibraryRepository`].
#[derive(Debug, Clone)]
pub struct SqliteLibraryRepository {
    pool: SqlitePool,
}

impl SqliteLibraryRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }
}

const LIBRARY_COLUMNS: &str = "li.id, li.download_id, li.video_id, li.playlist_id, \
li.playlist_index, li.title, li.channel, li.duration_sec, li.file_path, li.file_size_bytes, \
li.status, li.quality, li.format, li.downloaded_at, p.title AS playlist_title";
const LIBRARY_FROM: &str = "library_items li LEFT JOIN playlists p ON p.id = li.playlist_id";

fn playlist_index_to_db(value: Option<u32>) -> RepositoryResult<Option<i64>> {
    match value {
        Some(0) => Err(DatabaseError::InvalidValue {
            field: "playlist_index",
            reason: "must be 1-based",
        }),
        Some(index) => Ok(Some(i64::from(index))),
        None => Ok(None),
    }
}

fn validate_item(item: &LibraryItem) -> RepositoryResult<()> {
    if item.file_path.trim().is_empty() {
        return Err(DatabaseError::InvalidValue {
            field: "file_path",
            reason: "must not be empty",
        });
    }
    Ok(())
}

/// Escapes SQL `LIKE` wildcard characters and wraps the term in `%...%` so a
/// search term is matched literally (used with `ESCAPE '\'`).
fn escape_like_pattern(term: &str) -> String {
    let mut pattern = String::with_capacity(term.len() + 2);
    pattern.push('%');
    for ch in term.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            pattern.push('\\');
        }
        pattern.push(ch);
    }
    pattern.push('%');
    pattern
}

fn row_to_item(row: &SqliteRow) -> RepositoryResult<LibraryItem> {
    let status_raw: String = row.try_get("status")?;
    let status: LibraryItemStatus = enum_from_db("status", status_raw)?;
    let playlist_index: Option<i64> = row.try_get("playlist_index")?;
    let duration_sec: Option<i64> = row.try_get("duration_sec")?;
    let file_size_bytes: i64 = row.try_get("file_size_bytes")?;

    Ok(LibraryItem {
        id: row.try_get("id")?,
        download_id: row.try_get("download_id")?,
        video_id: row.try_get("video_id")?,
        playlist_id: row.try_get("playlist_id")?,
        playlist_title: row.try_get("playlist_title")?,
        playlist_index: opt_u32("playlist_index", playlist_index)?,
        title: row.try_get("title")?,
        channel: row.try_get("channel")?,
        duration_seconds: opt_u32("duration_sec", duration_sec)?,
        file_path: row.try_get("file_path")?,
        file_size_bytes: u64_from_db("file_size_bytes", file_size_bytes)?,
        status,
        quality: row.try_get("quality")?,
        format: row.try_get("format")?,
        downloaded_at: row.try_get("downloaded_at")?,
    })
}

impl LibraryRepository for SqliteLibraryRepository {
    async fn insert(&self, item: &LibraryItem) -> RepositoryResult<()> {
        validate_item(item)?;
        let playlist_index = playlist_index_to_db(item.playlist_index)?;
        let file_size_bytes = u64_to_db("file_size_bytes", item.file_size_bytes)?;
        let status = enum_to_db(&item.status, "status")?;

        sqlx::query(
            "INSERT INTO library_items (id, download_id, video_id, playlist_id, playlist_index, \
             title, channel, duration_sec, file_path, file_size_bytes, status, quality, format, \
             downloaded_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, \
             COALESCE(NULLIF(?, ''), strftime('%Y-%m-%dT%H:%M:%fZ', 'now')))",
        )
        .bind(&item.id)
        .bind(&item.download_id)
        .bind(&item.video_id)
        .bind(&item.playlist_id)
        .bind(playlist_index)
        .bind(&item.title)
        .bind(&item.channel)
        .bind(item.duration_seconds.map(i64::from))
        .bind(&item.file_path)
        .bind(file_size_bytes)
        .bind(status)
        .bind(&item.quality)
        .bind(&item.format)
        .bind(&item.downloaded_at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn get(&self, id: &str) -> RepositoryResult<Option<LibraryItem>> {
        let query = format!("SELECT {LIBRARY_COLUMNS} FROM {LIBRARY_FROM} WHERE li.id = ?");
        let row = sqlx::query(&query)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(row_to_item).transpose()
    }

    async fn get_by_download_id(&self, download_id: &str) -> RepositoryResult<Option<LibraryItem>> {
        let query =
            format!("SELECT {LIBRARY_COLUMNS} FROM {LIBRARY_FROM} WHERE li.download_id = ?");
        let row = sqlx::query(&query)
            .bind(download_id)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(row_to_item).transpose()
    }

    async fn list(&self) -> RepositoryResult<Vec<LibraryItem>> {
        let query = format!(
            "SELECT {LIBRARY_COLUMNS} FROM {LIBRARY_FROM} \
             ORDER BY li.downloaded_at DESC, li.rowid DESC"
        );
        let rows = sqlx::query(&query).fetch_all(&self.pool).await?;
        rows.iter().map(row_to_item).collect()
    }

    async fn list_filtered(
        &self,
        query: Option<&str>,
        playlist_id: Option<&str>,
    ) -> RepositoryResult<Vec<LibraryItem>> {
        let pattern = query.map(escape_like_pattern);
        let mut sql = format!("SELECT {LIBRARY_COLUMNS} FROM {LIBRARY_FROM}");
        let mut clauses: Vec<&str> = Vec::new();
        if pattern.is_some() {
            clauses.push(
                "(li.title LIKE ? ESCAPE '\\' OR COALESCE(li.channel, '') LIKE ? ESCAPE '\\')",
            );
        }
        if playlist_id.is_some() {
            clauses.push("li.playlist_id = ?");
        }
        if !clauses.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&clauses.join(" AND "));
        }
        sql.push_str(" ORDER BY li.downloaded_at DESC, li.rowid DESC");

        let mut statement = sqlx::query(&sql);
        if let Some(pattern) = &pattern {
            statement = statement.bind(pattern).bind(pattern);
        }
        if let Some(playlist_id) = playlist_id {
            statement = statement.bind(playlist_id);
        }
        let rows = statement.fetch_all(&self.pool).await?;
        rows.iter().map(row_to_item).collect()
    }

    async fn list_by_playlist(&self, playlist_id: &str) -> RepositoryResult<Vec<LibraryItem>> {
        let query = format!(
            "SELECT {LIBRARY_COLUMNS} FROM {LIBRARY_FROM} WHERE li.playlist_id = ? \
             ORDER BY li.playlist_index IS NULL, li.playlist_index ASC, li.downloaded_at ASC, li.rowid ASC"
        );
        let rows = sqlx::query(&query)
            .bind(playlist_id)
            .fetch_all(&self.pool)
            .await?;
        rows.iter().map(row_to_item).collect()
    }

    async fn update(&self, item: &LibraryItem) -> RepositoryResult<bool> {
        validate_item(item)?;
        let playlist_index = playlist_index_to_db(item.playlist_index)?;
        let file_size_bytes = u64_to_db("file_size_bytes", item.file_size_bytes)?;
        let status = enum_to_db(&item.status, "status")?;

        let result = sqlx::query(
            "UPDATE library_items SET \
                 download_id = ?, video_id = ?, playlist_id = ?, playlist_index = ?, title = ?, \
                 channel = ?, duration_sec = ?, file_path = ?, file_size_bytes = ?, status = ?, \
                 quality = ?, format = ?, downloaded_at = ? \
             WHERE id = ?",
        )
        .bind(&item.download_id)
        .bind(&item.video_id)
        .bind(&item.playlist_id)
        .bind(playlist_index)
        .bind(&item.title)
        .bind(&item.channel)
        .bind(item.duration_seconds.map(i64::from))
        .bind(&item.file_path)
        .bind(file_size_bytes)
        .bind(status)
        .bind(&item.quality)
        .bind(&item.format)
        .bind(&item.downloaded_at)
        .bind(&item.id)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    async fn update_status(&self, id: &str, status: LibraryItemStatus) -> RepositoryResult<bool> {
        let status = enum_to_db(&status, "status")?;
        let result = sqlx::query("UPDATE library_items SET status = ? WHERE id = ?")
            .bind(status)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    async fn delete(&self, id: &str) -> RepositoryResult<bool> {
        let result = sqlx::query("DELETE FROM library_items WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_item() -> LibraryItem {
        LibraryItem {
            id: "lib-1".to_owned(),
            download_id: Some("job-1".to_owned()),
            video_id: "dQw4w9WgXcQ".to_owned(),
            playlist_id: None,
            playlist_title: None,
            playlist_index: None,
            title: "Example".to_owned(),
            channel: Some("Channel".to_owned()),
            duration_seconds: Some(213),
            file_path: "/downloads/example.mp4".to_owned(),
            file_size_bytes: 1024,
            status: LibraryItemStatus::Available,
            quality: Some("720p".to_owned()),
            format: Some("mp4".to_owned()),
            downloaded_at: "2026-12-21T00:00:00Z".to_owned(),
        }
    }

    #[test]
    fn like_pattern_escapes_wildcards_and_backslashes() {
        assert_eq!(escape_like_pattern("plain"), "%plain%");
        assert_eq!(escape_like_pattern("100%"), "%100\\%%");
        assert_eq!(escape_like_pattern("a_b"), "%a\\_b%");
        assert_eq!(escape_like_pattern("c\\d"), "%c\\\\d%");
        assert_eq!(escape_like_pattern("%_\\"), "%\\%\\_\\\\%");
        assert_eq!(escape_like_pattern("فيديو"), "%فيديو%");
    }

    #[test]
    fn validation_rejects_empty_paths_and_zero_playlist_index() {
        let item = sample_item();
        assert!(validate_item(&item).is_ok());
        assert_eq!(playlist_index_to_db(Some(2)).unwrap(), Some(2));
        assert!(matches!(
            playlist_index_to_db(Some(0)),
            Err(DatabaseError::InvalidValue {
                field: "playlist_index",
                ..
            })
        ));

        let mut empty = item;
        empty.file_path = "   ".to_owned();
        assert!(matches!(
            validate_item(&empty),
            Err(DatabaseError::InvalidValue {
                field: "file_path",
                ..
            })
        ));
    }
}
