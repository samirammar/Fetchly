//! SQLite repository traits and implementations (T-103).
//!
//! Repositories contain persistence only: no business rules, file operations,
//! or engine calls. All queries are runtime `sqlx` queries so the app builds
//! without `DATABASE_URL`.

pub mod downloads;
pub mod library;
pub mod playlists;
pub mod settings;
pub mod youtube_auth;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

pub use downloads::{
    DownloadArtifactRecord, DownloadOutputPlanRecord, DownloadsRepository, PlaylistBatchMetadata,
    PlaylistGroupRecord, PlaylistJobAggregate, SqliteDownloadsRepository,
};
pub use library::{LibraryRepository, SqliteLibraryRepository};
pub use playlists::{PlaylistRecord, PlaylistsRepository, SqlitePlaylistsRepository};
pub use settings::{SettingsRepository, SqliteSettingsRepository};
pub use youtube_auth::{
    YouTubeAuthRecord, get_youtube_auth, set_youtube_auth, set_youtube_auth_account_name,
};

use crate::database::DatabaseError;

/// Result type returned by all repository operations.
pub type RepositoryResult<T> = Result<T, DatabaseError>;

/// Serializes an enum using its shared `camelCase` wire value so database text
/// stays identical to the JSON/IPC representation.
pub(crate) fn enum_to_db<T: Serialize>(
    value: &T,
    column: &'static str,
) -> RepositoryResult<String> {
    match serde_json::to_value(value) {
        Ok(Value::String(text)) => Ok(text),
        _ => Err(DatabaseError::InvalidStoredValue {
            column,
            value: "unserializable enum".to_owned(),
        }),
    }
}

/// Parses an enum stored as its shared `camelCase` wire value.
pub(crate) fn enum_from_db<T: DeserializeOwned>(
    column: &'static str,
    raw: String,
) -> RepositoryResult<T> {
    serde_json::from_value(Value::String(raw.clone()))
        .map_err(|_| DatabaseError::InvalidStoredValue { column, value: raw })
}

pub(crate) fn opt_u32(column: &'static str, value: Option<i64>) -> RepositoryResult<Option<u32>> {
    value
        .map(|v| u32::try_from(v).map_err(|_| DatabaseError::NumberOutOfRange { column }))
        .transpose()
}

pub(crate) fn u32_from_db(column: &'static str, value: i64) -> RepositoryResult<u32> {
    u32::try_from(value).map_err(|_| DatabaseError::NumberOutOfRange { column })
}

pub(crate) fn opt_u64(column: &'static str, value: Option<i64>) -> RepositoryResult<Option<u64>> {
    value
        .map(|v| u64::try_from(v).map_err(|_| DatabaseError::NumberOutOfRange { column }))
        .transpose()
}

pub(crate) fn u64_from_db(column: &'static str, value: i64) -> RepositoryResult<u64> {
    u64::try_from(value).map_err(|_| DatabaseError::NumberOutOfRange { column })
}

pub(crate) fn u64_to_db(column: &'static str, value: u64) -> RepositoryResult<i64> {
    i64::try_from(value).map_err(|_| DatabaseError::NumberOutOfRange { column })
}

pub(crate) fn opt_u64_to_db(
    column: &'static str,
    value: Option<u64>,
) -> RepositoryResult<Option<i64>> {
    value.map(|v| u64_to_db(column, v)).transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use fetchly_shared::{DownloadStatus, FormatPreset};

    #[test]
    fn enum_helpers_use_the_shared_wire_values() {
        let preset = enum_to_db(&FormatPreset::P720, "preset").unwrap();
        assert_eq!(preset, "720p");
        let parsed: FormatPreset = enum_from_db("preset", preset).unwrap();
        assert_eq!(parsed, FormatPreset::P720);

        let status = enum_to_db(&DownloadStatus::Running, "status").unwrap();
        assert_eq!(status, "running");
        let parsed: DownloadStatus = enum_from_db("status", status).unwrap();
        assert_eq!(parsed, DownloadStatus::Running);
    }

    #[test]
    fn enum_from_db_rejects_unknown_values_without_panicking() {
        let result = enum_from_db::<DownloadStatus>("status", "mystery".to_owned());
        assert!(matches!(
            result,
            Err(DatabaseError::InvalidStoredValue {
                column: "status",
                ..
            })
        ));
    }

    #[test]
    fn numeric_helpers_reject_out_of_range_values() {
        assert_eq!(opt_u32("duration_sec", Some(42)).unwrap(), Some(42));
        assert!(matches!(
            opt_u32("duration_sec", Some(-1)),
            Err(DatabaseError::NumberOutOfRange {
                column: "duration_sec"
            })
        ));
        assert_eq!(u64_to_db("file_size_bytes", 1024).unwrap(), 1024);
        assert!(matches!(
            opt_u64("total_bytes", Some(-5)),
            Err(DatabaseError::NumberOutOfRange {
                column: "total_bytes"
            })
        ));
    }
}
