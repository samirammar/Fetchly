//! Playlist metadata repository backed by the `playlists` table.
//!
//! This table stores a lightweight record of a playlist (title, uploader,
//! item count, optional source URL), not its entries; entry lists are fetched
//! by the metadata adapter and used by the playlist planner.

use std::future::Future;

use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};

use super::{RepositoryResult, u32_from_db};

/// Persisted playlist metadata row.
///
/// `source_url` is optional informational metadata; `created_at` is a UTC
/// ISO-8601 timestamp supplied by the caller (usually `PlaylistsRepository`
/// callers or SQLite's default if inserted via raw SQL).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistRecord {
    pub id: String,
    pub title: String,
    pub uploader: Option<String>,
    pub item_count: u32,
    pub source_url: Option<String>,
    pub created_at: String,
}

/// Persistence contract for playlist metadata records.
pub trait PlaylistsRepository: Send + Sync {
    /// Inserts a new playlist; fails if the ID already exists.
    fn insert(
        &self,
        playlist: &PlaylistRecord,
    ) -> impl Future<Output = RepositoryResult<()>> + Send;

    /// Inserts or updates metadata for a playlist ID, preserving the original
    /// `created_at` value when the row already exists.
    fn upsert(
        &self,
        playlist: &PlaylistRecord,
    ) -> impl Future<Output = RepositoryResult<()>> + Send;

    /// Returns one playlist by ID.
    fn get(
        &self,
        id: &str,
    ) -> impl Future<Output = RepositoryResult<Option<PlaylistRecord>>> + Send;

    /// Returns all playlists in creation order.
    fn list(&self) -> impl Future<Output = RepositoryResult<Vec<PlaylistRecord>>> + Send;

    /// Deletes a playlist record; linked download/library rows keep existing
    /// with their `playlist_id` cleared by the foreign key. Returns `true` when
    /// a row was removed.
    fn delete(&self, id: &str) -> impl Future<Output = RepositoryResult<bool>> + Send;
}

/// SQLite-backed [`PlaylistsRepository`].
#[derive(Debug, Clone)]
pub struct SqlitePlaylistsRepository {
    pool: SqlitePool,
}

impl SqlitePlaylistsRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }
}

const PLAYLIST_COLUMNS: &str = "id, title, uploader, item_count, source_url, created_at";

fn row_to_playlist(row: &SqliteRow) -> RepositoryResult<PlaylistRecord> {
    let item_count: i64 = row.try_get("item_count")?;
    Ok(PlaylistRecord {
        id: row.try_get("id")?,
        title: row.try_get("title")?,
        uploader: row.try_get("uploader")?,
        item_count: u32_from_db("item_count", item_count)?,
        source_url: row.try_get("source_url")?,
        created_at: row.try_get("created_at")?,
    })
}

impl PlaylistsRepository for SqlitePlaylistsRepository {
    async fn insert(&self, playlist: &PlaylistRecord) -> RepositoryResult<()> {
        sqlx::query(
            "INSERT INTO playlists (id, title, uploader, item_count, source_url, created_at) \
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&playlist.id)
        .bind(&playlist.title)
        .bind(&playlist.uploader)
        .bind(i64::from(playlist.item_count))
        .bind(&playlist.source_url)
        .bind(&playlist.created_at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn upsert(&self, playlist: &PlaylistRecord) -> RepositoryResult<()> {
        sqlx::query(
            "INSERT INTO playlists (id, title, uploader, item_count, source_url, created_at) \
             VALUES (?, ?, ?, ?, ?, ?) \
             ON CONFLICT(id) DO UPDATE SET \
                 title = excluded.title, \
                 uploader = excluded.uploader, \
                 item_count = excluded.item_count, \
                 source_url = excluded.source_url",
        )
        .bind(&playlist.id)
        .bind(&playlist.title)
        .bind(&playlist.uploader)
        .bind(i64::from(playlist.item_count))
        .bind(&playlist.source_url)
        .bind(&playlist.created_at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn get(&self, id: &str) -> RepositoryResult<Option<PlaylistRecord>> {
        let query = format!("SELECT {PLAYLIST_COLUMNS} FROM playlists WHERE id = ?");
        let row = sqlx::query(&query)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(row_to_playlist).transpose()
    }

    async fn list(&self) -> RepositoryResult<Vec<PlaylistRecord>> {
        let query =
            format!("SELECT {PLAYLIST_COLUMNS} FROM playlists ORDER BY created_at ASC, rowid ASC");
        let rows = sqlx::query(&query).fetch_all(&self.pool).await?;
        rows.iter().map(row_to_playlist).collect()
    }

    async fn delete(&self, id: &str) -> RepositoryResult<bool> {
        let result = sqlx::query("DELETE FROM playlists WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::initialize_in_memory;

    fn sample_playlist() -> PlaylistRecord {
        PlaylistRecord {
            id: "PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz".to_owned(),
            title: "Public Domain Short Films".to_owned(),
            uploader: Some("Example uploader".to_owned()),
            item_count: 367,
            source_url: Some(
                "https://www.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz"
                    .to_owned(),
            ),
            created_at: "2026-12-21T00:00:00Z".to_owned(),
        }
    }

    #[tokio::test]
    async fn playlist_repository_crud_and_upsert_preserves_created_at() {
        let pool = initialize_in_memory().await.unwrap();
        let repository = SqlitePlaylistsRepository::new(pool);

        let playlist = sample_playlist();
        repository.insert(&playlist).await.unwrap();
        assert!(repository.insert(&playlist).await.is_err());

        let loaded = repository.get(&playlist.id).await.unwrap().unwrap();
        assert_eq!(loaded, playlist);
        assert_eq!(repository.list().await.unwrap(), vec![playlist.clone()]);

        let mut updated = playlist.clone();
        updated.title = "Updated title".to_owned();
        updated.item_count = 10;
        updated.created_at = "2030-01-01T00:00:00Z".to_owned();
        repository.upsert(&updated).await.unwrap();

        let loaded = repository.get(&playlist.id).await.unwrap().unwrap();
        assert_eq!(loaded.title, "Updated title");
        assert_eq!(loaded.item_count, 10);
        assert_eq!(loaded.created_at, "2026-12-21T00:00:00Z");

        assert!(repository.delete(&playlist.id).await.unwrap());
        assert!(!repository.delete(&playlist.id).await.unwrap());
        assert_eq!(repository.get(&playlist.id).await.unwrap(), None);
    }
}
