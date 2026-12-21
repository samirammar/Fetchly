//! SQLite connection layer, WAL/foreign-key setup, and migration runner
//! (T-103).
//!
//! The database file lives under the Tauri `app_data_dir` as `fetchly.db`.
//! Callers resolve the platform directory (Tauri's path resolver / T-104 path
//! helpers) and pass it to [`initialize_app_database`]. No `DATABASE_URL` or
//! build-time database connection is required: all repository queries use
//! runtime `sqlx` queries and the embedded [`MIGRATOR`].
//!
//! Connections always enable `foreign_keys = ON`, a busy timeout, and (for
//! file databases) WAL journal mode with `synchronous = NORMAL`. Migrations
//! are idempotent and safe to run on every app start.

use std::path::{Path, PathBuf};
use std::time::Duration;

use sqlx::migrate::{MigrateError, Migrator};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{SqlitePool, migrate};

/// Name of the SQLite database file inside the app data directory.
pub const DATABASE_FILE_NAME: &str = "fetchly.db";

/// How long SQLite waits for a locked database before returning `SQLITE_BUSY`.
pub const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// Embedded migrations from `src-tauri/migrations/` (compiled into the app, so
/// no network or `DATABASE_URL` is needed at build or run time).
pub static MIGRATOR: Migrator = migrate!("./migrations");

/// Internal storage error shared by the database layer and repositories.
///
/// T-105 maps this into a UI-safe `ApiError` with the `databaseError` code; raw
/// SQLite messages never reach the UI or logs as user-facing text.
#[derive(Debug, thiserror::Error)]
pub enum DatabaseError {
    /// Failed to create the database directory or otherwise touch the file.
    #[error("database I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// A runtime SQLite query failed.
    #[error("database query failed: {0}")]
    Sqlx(#[from] sqlx::Error),
    /// A startup migration failed.
    #[error("database migration failed: {0}")]
    Migration(#[from] MigrateError),
    /// A stored enum/text column contains an unexpected value.
    #[error("invalid stored value for `{column}`: {value}")]
    InvalidStoredValue { column: &'static str, value: String },
    /// A stored or supplied integer does not fit the target Rust type.
    #[error("numeric value out of range for `{column}`")]
    NumberOutOfRange { column: &'static str },
    /// A repository input value failed local validation before touching SQLite.
    #[error("invalid value for `{field}`: {reason}")]
    InvalidValue {
        field: &'static str,
        reason: &'static str,
    },
}

/// Builds the database path inside the resolved app data directory.
pub fn database_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(DATABASE_FILE_NAME)
}

fn file_connect_options(path: &Path) -> SqliteConnectOptions {
    SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(BUSY_TIMEOUT)
}

/// Opens a pool for the file at `path` (creating parent directories and the
/// file if necessary) without running migrations.
///
/// Prefer [`initialize`] or [`initialize_app_database`] at startup so the
/// schema is always up to date.
pub async fn connect(path: &Path) -> Result<SqlitePool, DatabaseError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(10))
        .connect_with(file_connect_options(path))
        .await?;
    Ok(pool)
}

/// Runs all embedded migrations against `pool`.
///
/// `sqlx` records applied migrations in `_sqlx_migrations`; re-running this on
/// every startup is a no-op once the schema is current.
pub async fn run_migrations(pool: &SqlitePool) -> Result<(), DatabaseError> {
    MIGRATOR.run(pool).await?;
    Ok(())
}

/// Connects to the database at `path` and applies startup migrations.
pub async fn initialize(path: &Path) -> Result<SqlitePool, DatabaseError> {
    let pool = connect(path).await?;
    if let Err(error) = run_migrations(&pool).await {
        pool.close().await;
        return Err(error);
    }
    Ok(pool)
}

/// Initializes `<app_data_dir>/fetchly.db` and applies migrations.
///
/// The Tauri layer resolves `app_data_dir` (for example from
/// `app.path().app_data_dir()`).
pub async fn initialize_app_database(app_data_dir: &Path) -> Result<SqlitePool, DatabaseError> {
    initialize(&database_path(app_data_dir)).await
}

/// Creates a single-connection in-memory database with foreign keys enabled
/// and migrations applied. Intended for tests and lightweight local use.
///
/// SQLite does not support WAL for in-memory databases, so this path only
/// enforces foreign keys and busy timeout.
pub async fn initialize_in_memory() -> Result<SqlitePool, DatabaseError> {
    let options = SqliteConnectOptions::new()
        .in_memory(true)
        .foreign_keys(true)
        .busy_timeout(BUSY_TIMEOUT);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(10))
        .connect_with(options)
        .await?;
    if let Err(error) = run_migrations(&pool).await {
        pool.close().await;
        return Err(error);
    }
    Ok(pool)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn database_path_uses_the_app_data_directory_and_fixed_filename() {
        assert_eq!(
            database_path(Path::new("/home/user/.local/share/fetchly")),
            Path::new("/home/user/.local/share/fetchly/fetchly.db")
        );
        assert_eq!(DATABASE_FILE_NAME, "fetchly.db");
    }
}
