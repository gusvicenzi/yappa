//! `learner_profile` repository.

use serde::Serialize;
use sqlx::SqlitePool;

use crate::db::{new_id, now};
use crate::error::{AppError, AppResult};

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

pub async fn get(pool: &SqlitePool, id: &str) -> AppResult<Profile> {
    sqlx::query_as::<_, Profile>(
        "SELECT id, display_name, native_lang, target_lang, cefr_level, created_at \
         FROM learner_profile WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("profile {id}")))
}

pub const CEFR_LEVELS: [&str; 6] = ["A1", "A2", "B1", "B2", "C1", "C2"];

/// Update the learner-editable fields.
pub async fn update(
    pool: &SqlitePool,
    id: &str,
    native_lang: &str,
    cefr_level: &str,
) -> AppResult<Profile> {
    if !CEFR_LEVELS.contains(&cefr_level) {
        return Err(AppError::Invalid(format!(
            "unknown CEFR level '{cefr_level}'"
        )));
    }
    let native_lang = native_lang.trim();
    if native_lang.is_empty() || native_lang.len() > 16 {
        return Err(AppError::Invalid(
            "native language must be a language code".into(),
        ));
    }
    sqlx::query_as::<_, Profile>(
        "UPDATE learner_profile SET native_lang = ?, cefr_level = ? WHERE id = ? \
         RETURNING id, display_name, native_lang, target_lang, cefr_level, created_at",
    )
    .bind(native_lang)
    .bind(cefr_level)
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("profile {id}")))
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

    #[tokio::test]
    async fn update_validates_and_saves() {
        let pool = crate::db::connect_in_memory().await.unwrap();
        let p = ensure_default(&pool).await.unwrap();
        let updated = update(&pool, &p.id, "pt", "A2").await.unwrap();
        assert_eq!(
            (updated.native_lang.as_str(), updated.cefr_level.as_str()),
            ("pt", "A2")
        );
        assert_eq!(
            update(&pool, &p.id, "pt", "Z9").await.unwrap_err().kind(),
            "invalid"
        );
        assert_eq!(
            update(&pool, "nope", "pt", "B1").await.unwrap_err().kind(),
            "not_found"
        );
    }
}
