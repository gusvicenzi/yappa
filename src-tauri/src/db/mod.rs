//! SQLite persistence (sqlx): pool setup, migrations and repositories.
//!
//! We use sqlx's runtime query API (`sqlx::query_as::<_, Row>(...)`), not the
//! compile-time `query!` macros, so building the app never needs a live DB.

use std::path::Path;
use std::time::Duration;

use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};

use crate::error::AppResult;

pub mod analysis;
#[allow(dead_code)] // repo defined ahead of use; wired into commands in M6.2
pub mod learner_languages;
pub mod messages;
pub mod profiles;
pub mod progress;
pub mod sessions;

pub const DB_FILE_NAME: &str = "yappa.db";

/// `sqlx::migrate!()` reads `src-tauri/migrations/` at compile time and embeds
/// the SQL in the binary, so the shipped app carries its own migrations.
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!();

/// Open (creating if needed) the app database and apply pending migrations.
pub async fn connect(db_path: &Path) -> AppResult<SqlitePool> {
    let options = SqliteConnectOptions::new()
        .filename(db_path)
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(SqliteJournalMode::Wal)
        .busy_timeout(Duration::from_secs(5));

    let pool = SqlitePoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await?;
    MIGRATOR.run(&pool).await?;
    Ok(pool)
}

/// A fresh, migrated in-memory database for tests.
///
/// Each SQLite in-memory connection is its own database, so the pool is
/// limited to one connection that is never closed.
#[cfg(test)]
pub async fn connect_in_memory() -> AppResult<SqlitePool> {
    use std::str::FromStr;
    let options = SqliteConnectOptions::from_str("sqlite::memory:")?.foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect_with(options)
        .await?;
    MIGRATOR.run(&pool).await?;
    Ok(pool)
}

/// New time-ordered id (UUIDv7) as TEXT.
pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

/// Current time as an ISO-8601 UTC string, e.g. `2026-12-01T13:10:03.108Z`.
pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn migrations_create_all_tables() {
        let pool = connect_in_memory().await.unwrap();
        let tables: Vec<String> = sqlx::query_scalar(
            "SELECT name FROM sqlite_master WHERE type = 'table' \
             AND name NOT LIKE 'sqlite_%' AND name NOT LIKE '_sqlx_%' ORDER BY name",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            tables,
            [
                "corrections",
                "error_patterns",
                "installed_models",
                "learner_languages",
                "learner_profile",
                "message_words",
                "messages",
                "session_topics",
                "sessions",
                "settings",
                "topics",
                "vocabulary",
            ]
        );
    }

    #[tokio::test]
    async fn foreign_keys_are_enforced() {
        let pool = connect_in_memory().await.unwrap();
        let res = sqlx::query(
            "INSERT INTO sessions (id, profile_id, target_lang, llm_provider, llm_model, started_at) \
             VALUES (?, 'missing-profile', 'en', 'stub', 'stub', ?)",
        )
        .bind(new_id())
        .bind(now())
        .execute(&pool)
        .await;
        assert!(res.is_err(), "insert with unknown profile_id must fail");
    }

    #[tokio::test]
    async fn connect_creates_db_file() {
        let dir = std::env::temp_dir().join(format!("yappa-test-{}", new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(DB_FILE_NAME);
        let pool = connect(&path).await.unwrap();
        pool.close().await;
        assert!(path.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
