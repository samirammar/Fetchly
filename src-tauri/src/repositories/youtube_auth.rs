//! Local YouTube authentication status persistence (T-806, D-071).
//!
//! Only the non-secret connection flag, UTC timestamp, and optional sanitized
//! account display name live in SQLite. Cookies, tokens, passwords, email
//! addresses, and other account identifiers are never stored here or logged
//! by this layer.

use fetchly_shared::{MAX_AUTH_TIMESTAMP_LEN, is_valid_auth_account_name};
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
    /// Sanitized display name of the signed-in account, when known.
    pub account_name: Option<String>,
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

fn validate_account_name(value: &str) -> RepositoryResult<()> {
    if !is_valid_auth_account_name(value) {
        return Err(DatabaseError::InvalidValue {
            field: "account_name",
            reason: "must be a sanitized bounded display name",
        });
    }
    Ok(())
}

/// Reads the persisted YouTube authentication flag. A missing row (for example
/// a partially migrated test database) is treated as disconnected.
pub async fn get_youtube_auth(pool: &SqlitePool) -> RepositoryResult<YouTubeAuthRecord> {
    let row = sqlx::query_as::<_, (i64, Option<String>, Option<String>)>(
        "SELECT connected, connected_at, account_name FROM youtube_auth_state WHERE id = 1",
    )
    .fetch_optional(pool)
    .await?;

    let Some((connected, connected_at, account_name)) = row else {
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
            if account_name.is_some() {
                return Err(DatabaseError::InvalidStoredValue {
                    column: "account_name",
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
            if let Some(name) = account_name.as_deref() {
                validate_account_name(name).map_err(|_| DatabaseError::InvalidStoredValue {
                    column: "account_name",
                    value: "invalid display name".to_owned(),
                })?;
            }
            Ok(YouTubeAuthRecord {
                connected: true,
                connected_at: Some(connected_at),
                account_name,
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
/// within [`MAX_AUTH_TIMESTAMP_LEN`] bytes. Any previous display name is
/// cleared on connect/disconnect; fetch and persist the name separately with
/// [`set_youtube_auth_account_name`] only while connected.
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
        "INSERT INTO youtube_auth_state (id, connected, connected_at, account_name, updated_at) \
         VALUES (1, ?, ?, NULL, strftime('%Y-%m-%dT%H:%M:%fZ', 'now')) \
         ON CONFLICT(id) DO UPDATE SET \
             connected = excluded.connected, \
             connected_at = excluded.connected_at, \
             account_name = NULL, \
             updated_at = excluded.updated_at",
    )
    .bind(i64::from(connected))
    .bind(stored_timestamp.as_deref())
    .execute(pool)
    .await?;

    Ok(YouTubeAuthRecord {
        connected,
        connected_at: stored_timestamp,
        account_name: None,
    })
}

/// Updates the stored display name for the connected account.
///
/// Validates `account_name` before writing. When disconnected the database is
/// left unchanged and the current disconnected record is returned.
pub async fn set_youtube_auth_account_name(
    pool: &SqlitePool,
    account_name: Option<&str>,
) -> RepositoryResult<YouTubeAuthRecord> {
    if let Some(name) = account_name {
        validate_account_name(name)?;
    }

    sqlx::query(
        "UPDATE youtube_auth_state \
         SET account_name = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') \
         WHERE id = 1 AND connected = 1",
    )
    .bind(account_name)
    .execute(pool)
    .await?;

    get_youtube_auth(pool).await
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
                account_name: None,
            }
        );
        assert_eq!(get_youtube_auth(&pool).await.unwrap(), connected);

        let with_name = set_youtube_auth_account_name(&pool, Some("Sami Creator"))
            .await
            .unwrap();
        assert_eq!(
            with_name,
            YouTubeAuthRecord {
                connected: true,
                connected_at: Some(timestamp.to_owned()),
                account_name: Some("Sami Creator".to_owned()),
            }
        );
        assert_eq!(get_youtube_auth(&pool).await.unwrap(), with_name);

        let disconnected = set_youtube_auth(&pool, false, Some(timestamp))
            .await
            .unwrap();
        assert_eq!(disconnected, YouTubeAuthRecord::default());
        assert_eq!(get_youtube_auth(&pool).await.unwrap(), disconnected);

        // Names cannot be attached while disconnected.
        assert_eq!(
            set_youtube_auth_account_name(&pool, Some("Sami Creator"))
                .await
                .unwrap(),
            YouTubeAuthRecord::default()
        );
        assert_eq!(
            get_youtube_auth(&pool).await.unwrap(),
            YouTubeAuthRecord::default()
        );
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

        set_youtube_auth(&pool, true, Some("2026-12-22T14:00:00.000Z"))
            .await
            .unwrap();
        for bad_name in ["", " padded", "bad\nname", "bad\u{202E}name"] {
            let error = set_youtube_auth_account_name(&pool, Some(bad_name))
                .await
                .unwrap_err();
            assert!(matches!(
                error,
                DatabaseError::InvalidValue {
                    field: "account_name",
                    ..
                }
            ));
        }
    }

    #[tokio::test]
    async fn tampered_account_names_are_rejected_on_read() {
        let pool = initialize_in_memory().await.unwrap();
        set_youtube_auth(&pool, true, Some("2026-12-22T14:00:00.000Z"))
            .await
            .unwrap();
        sqlx::query("UPDATE youtube_auth_state SET account_name = 'bad\u{202E}name' WHERE id = 1")
            .execute(&pool)
            .await
            .unwrap();
        let error = get_youtube_auth(&pool).await.unwrap_err();
        assert!(matches!(
            error,
            DatabaseError::InvalidStoredValue {
                column: "account_name",
                ..
            }
        ));
    }
}
