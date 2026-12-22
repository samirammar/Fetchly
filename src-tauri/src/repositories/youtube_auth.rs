//! Local YouTube authentication status persistence (T-806).
//!
//! Only the non-secret connection flag and UTC timestamp live in SQLite.
//! Cookies, tokens, passwords, and account identifiers are never stored here
//! or logged by this layer.

use fetchly_shared::MAX_AUTH_TIMESTAMP_LEN;
use sqlx::SqlitePool;

use crate::database::DatabaseError;

use super::RepositoryResult;

/// Persisted non-secret YouTube authentication flag.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct YouTubeAuthRecord {
    /// Whether the user completed official YouTube sign-in in the app WebView.
    pub connected: bool,
    /// UTC ISO-8601 timestamp of the connection, when connected.
    pub connected_at: Option<String>,
}

fn validate_connected_at(value: &str) -> RepositoryResult<()> {
    if value.is_empty()
        || value.len() > MAX_AUTH_TIMESTAMP_LEN
        || !value
            .chars()
            .all(|ch| ch.is_ascii_digit() || matches!(ch, '-' | ':' | '.' | 'T' | 'Z' | '+'))
    {
        return Err(DatabaseError::InvalidValue {
            field: "connected_at",
            reason: "must be a UTC ISO-8601 timestamp",
        });
    }
    Ok(())
}

/// Reads the persisted YouTube authentication flag. A missing row (for example
/// a partially migrated test database) is treated as disconnected.
pub async fn get_youtube_auth(pool: &SqlitePool) -> RepositoryResult<YouTubeAuthRecord> {
    let row = sqlx::query_as::<_, (i64, Option<String>)>(
        "SELECT connected, connected_at FROM youtube_auth_state WHERE id = 1",
    )
    .fetch_optional(pool)
    .await?;

    let Some((connected, connected_at)) = row else {
        return Ok(YouTubeAuthRecord::default());
    };

    match connected {
        0 => {
            if connected_at.is_some() {
                return Err(DatabaseError::InvalidStoredValue {
                    column: "connected_at",
                    value: "present while disconnected".to_owned(),
                });
            }
            Ok(YouTubeAuthRecord::default())
        }
        1 => {
            let connected_at = connected_at.ok_or(DatabaseError::InvalidStoredValue {
                column: "connected_at",
                value: "missing while connected".to_owned(),
            })?;
            validate_connected_at(&connected_at).map_err(|_| {
                DatabaseError::InvalidStoredValue {
                    column: "connected_at",
                    value: "invalid timestamp".to_owned(),
                }
            })?;
            Ok(YouTubeAuthRecord {
                connected: true,
                connected_at: Some(connected_at),
            })
        }
        _ => Err(DatabaseError::InvalidStoredValue {
            column: "connected",
            value: "expected 0 or 1".to_owned(),
        }),
    }
}

/// Persists the YouTube authentication flag and returns the stored record.
///
/// When `connected` is `true`, `connected_at` must be a UTC ISO-8601 timestamp
/// within [`MAX_AUTH_TIMESTAMP_LEN`] bytes. Disconnecting clears the timestamp.
pub async fn set_youtube_auth(
    pool: &SqlitePool,
    connected: bool,
    connected_at: Option<&str>,
) -> RepositoryResult<YouTubeAuthRecord> {
    let stored_timestamp = if connected {
        let timestamp = connected_at.ok_or(DatabaseError::InvalidValue {
            field: "connected_at",
            reason: "required when connected",
        })?;
        validate_connected_at(timestamp)?;
        Some(timestamp.to_owned())
    } else {
        None
    };

    sqlx::query(
        "INSERT INTO youtube_auth_state (id, connected, connected_at, updated_at) \
         VALUES (1, ?, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now')) \
         ON CONFLICT(id) DO UPDATE SET \
             connected = excluded.connected, \
             connected_at = excluded.connected_at, \
             updated_at = excluded.updated_at",
    )
    .bind(i64::from(connected))
    .bind(stored_timestamp.as_deref())
    .execute(pool)
    .await?;

    Ok(YouTubeAuthRecord {
        connected,
        connected_at: stored_timestamp,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::initialize_in_memory;

    #[tokio::test]
    async fn fresh_database_is_disconnected_and_roundtrips_connected_state() {
        let pool = initialize_in_memory().await.unwrap();
        assert_eq!(
            get_youtube_auth(&pool).await.unwrap(),
            YouTubeAuthRecord::default()
        );

        let timestamp = "2026-12-22T14:00:00.000Z";
        let connected = set_youtube_auth(&pool, true, Some(timestamp))
            .await
            .unwrap();
        assert_eq!(
            connected,
            YouTubeAuthRecord {
                connected: true,
                connected_at: Some(timestamp.to_owned()),
            }
        );
        assert_eq!(get_youtube_auth(&pool).await.unwrap(), connected);

        let disconnected = set_youtube_auth(&pool, false, Some(timestamp))
            .await
            .unwrap();
        assert_eq!(disconnected, YouTubeAuthRecord::default());
        assert_eq!(get_youtube_auth(&pool).await.unwrap(), disconnected);
    }

    #[tokio::test]
    async fn invalid_connected_values_are_rejected_before_write() {
        let pool = initialize_in_memory().await.unwrap();
        let too_long = "2".repeat(MAX_AUTH_TIMESTAMP_LEN + 1);
        for value in [
            None,
            Some(""),
            Some("bad\ntimestamp"),
            Some(too_long.as_str()),
        ] {
            let error = set_youtube_auth(&pool, true, value).await.unwrap_err();
            assert!(matches!(error, DatabaseError::InvalidValue { .. }));
        }
        assert_eq!(
            get_youtube_auth(&pool).await.unwrap(),
            YouTubeAuthRecord::default()
        );
    }
}
