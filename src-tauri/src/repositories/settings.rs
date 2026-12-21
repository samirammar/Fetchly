//! Key/value settings repository backed by the `settings` table.
//!
//! Settings keys and value encoding are owned by `SettingsService` (T-104);
//! this layer only persists text values and keeps `updated_at` in UTC
//! ISO-8601 format.

use std::collections::BTreeMap;
use std::future::Future;

use sqlx::SqlitePool;

use super::RepositoryResult;

/// Persistence contract for application settings.
pub trait SettingsRepository: Send + Sync {
    /// Returns the stored value for `key`, or `None` when absent.
    fn get(&self, key: &str) -> impl Future<Output = RepositoryResult<Option<String>>> + Send;

    /// Returns every stored setting sorted by key.
    fn get_all(&self) -> impl Future<Output = RepositoryResult<BTreeMap<String, String>>> + Send;

    /// Inserts or replaces one setting and refreshes `updated_at`.
    fn set(&self, key: &str, value: &str) -> impl Future<Output = RepositoryResult<()>> + Send;

    /// Atomically inserts or replaces multiple settings in one transaction.
    fn set_many(
        &self,
        values: &BTreeMap<String, String>,
    ) -> impl Future<Output = RepositoryResult<()>> + Send;

    /// Atomically upserts `upserts` and deletes `deletes` in one transaction.
    ///
    /// Used by the settings service (T-104) so clearing optional paths and
    /// updating other keys cannot leave partially applied settings behind.
    fn apply_changes(
        &self,
        upserts: &BTreeMap<String, String>,
        deletes: &[String],
    ) -> impl Future<Output = RepositoryResult<()>> + Send;

    /// Deletes one setting; returns `true` when a row was removed.
    fn delete(&self, key: &str) -> impl Future<Output = RepositoryResult<bool>> + Send;
}

/// SQLite-backed [`SettingsRepository`].
#[derive(Debug, Clone)]
pub struct SqliteSettingsRepository {
    pool: SqlitePool,
}

impl SqliteSettingsRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }
}

impl SettingsRepository for SqliteSettingsRepository {
    async fn get(&self, key: &str) -> RepositoryResult<Option<String>> {
        let value = sqlx::query_scalar::<_, String>("SELECT value FROM settings WHERE key = ?")
            .bind(key)
            .fetch_optional(&self.pool)
            .await?;
        Ok(value)
    }

    async fn get_all(&self) -> RepositoryResult<BTreeMap<String, String>> {
        let rows = sqlx::query_as::<_, (String, String)>(
            "SELECT key, value FROM settings ORDER BY key ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }

    async fn set(&self, key: &str, value: &str) -> RepositoryResult<()> {
        sqlx::query(
            "INSERT INTO settings (key, value, updated_at) \
             VALUES (?, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now')) \
             ON CONFLICT(key) DO UPDATE SET \
                 value = excluded.value, \
                 updated_at = excluded.updated_at",
        )
        .bind(key)
        .bind(value)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn set_many(&self, values: &BTreeMap<String, String>) -> RepositoryResult<()> {
        self.apply_changes(values, &[]).await
    }

    async fn apply_changes(
        &self,
        upserts: &BTreeMap<String, String>,
        deletes: &[String],
    ) -> RepositoryResult<()> {
        let mut transaction = self.pool.begin().await?;
        for key in deletes {
            sqlx::query("DELETE FROM settings WHERE key = ?")
                .bind(key)
                .execute(&mut *transaction)
                .await?;
        }
        for (key, value) in upserts {
            sqlx::query(
                "INSERT INTO settings (key, value, updated_at) \
                 VALUES (?, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now')) \
                 ON CONFLICT(key) DO UPDATE SET \
                     value = excluded.value, \
                     updated_at = excluded.updated_at",
            )
            .bind(key)
            .bind(value)
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    async fn delete(&self, key: &str) -> RepositoryResult<bool> {
        let result = sqlx::query("DELETE FROM settings WHERE key = ?")
            .bind(key)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::initialize_in_memory;

    #[tokio::test]
    async fn settings_repository_roundtrips_and_updates_timestamp() {
        let pool = initialize_in_memory().await.unwrap();
        let repository = SqliteSettingsRepository::new(pool.clone());

        assert_eq!(repository.get("language").await.unwrap(), None);
        assert!(repository.get_all().await.unwrap().is_empty());

        repository.set("language", "ar").await.unwrap();
        let first_updated_at: String =
            sqlx::query_scalar("SELECT updated_at FROM settings WHERE key = 'language'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(first_updated_at.ends_with('Z'));
        assert_eq!(
            repository.get("language").await.unwrap().as_deref(),
            Some("ar")
        );

        let mut batch = BTreeMap::new();
        batch.insert("theme".to_owned(), "dark".to_owned());
        batch.insert("language".to_owned(), "en".to_owned());
        repository.set_many(&batch).await.unwrap();

        let all = repository.get_all().await.unwrap();
        assert_eq!(all.get("language").map(String::as_str), Some("en"));
        assert_eq!(all.get("theme").map(String::as_str), Some("dark"));

        assert!(repository.delete("theme").await.unwrap());
        assert!(!repository.delete("theme").await.unwrap());
        assert_eq!(repository.get("theme").await.unwrap(), None);

        // `apply_changes` upserts and deletes atomically.
        let mut upserts = BTreeMap::new();
        upserts.insert("language".to_owned(), "ar".to_owned());
        upserts.insert("theme".to_owned(), "light".to_owned());
        let deletes = vec!["notifications_enabled".to_owned()];
        repository
            .set("notifications_enabled", "false")
            .await
            .unwrap();
        repository.apply_changes(&upserts, &deletes).await.unwrap();
        let all = repository.get_all().await.unwrap();
        assert_eq!(all.get("language").map(String::as_str), Some("ar"));
        assert_eq!(all.get("theme").map(String::as_str), Some("light"));
        assert!(!all.contains_key("notifications_enabled"));
    }
}
