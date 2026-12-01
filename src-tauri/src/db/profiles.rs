//! `learner_profile` repository.

use serde::Serialize;
use sqlx::SqlitePool;

use crate::db::{new_id, now};
use crate::error::AppResult;

#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub display_name: String,
    pub native_lang: String,
    pub target_lang: String,
    pub cefr_level: String,
    pub created_at: String,
}

/// Return the first profile, creating a default one on first run.
/// (Single profile for now; the schema already supports several.)
///
/// Note: sqlx 0.9 only accepts `&'static str` SQL by default (a guard against
/// SQL injection), so queries are plain literals with `?` bind parameters.
pub async fn ensure_default(pool: &SqlitePool) -> AppResult<Profile> {
    let existing = sqlx::query_as::<_, Profile>(
        "SELECT id, display_name, native_lang, target_lang, cefr_level, created_at \
         FROM learner_profile ORDER BY created_at LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;
    if let Some(p) = existing {
        return Ok(p);
    }

    let profile = Profile {
        id: new_id(),
        display_name: "Learner".into(),
        // "und" = BCP-47 "undetermined"; the user sets it in settings.
        native_lang: "und".into(),
        target_lang: "en".into(),
        cefr_level: "B1".into(),
        created_at: now(),
    };
    sqlx::query(
        "INSERT INTO learner_profile \
         (id, display_name, native_lang, target_lang, cefr_level, created_at) \
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&profile.id)
    .bind(&profile.display_name)
    .bind(&profile.native_lang)
    .bind(&profile.target_lang)
    .bind(&profile.cefr_level)
    .bind(&profile.created_at)
    .execute(pool)
    .await?;
    tracing::info!(id = %profile.id, "created default learner profile");
    Ok(profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn ensure_default_is_idempotent() {
        let pool = crate::db::connect_in_memory().await.unwrap();
        let a = ensure_default(&pool).await.unwrap();
        let b = ensure_default(&pool).await.unwrap();
        assert_eq!(a, b);
        assert_eq!(a.target_lang, "en");
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM learner_profile")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 1);
    }
}
