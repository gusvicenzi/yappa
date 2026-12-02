//! `learner_profile` repository.

use serde::Serialize;
use sqlx::SqlitePool;

use crate::db::{learner_languages, new_id, now};
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub display_name: String,
    pub native_lang: String,
    /// The active language (the sidebar section the learner last used).
    pub target_lang: String,
    /// The level for the active language, read from `learner_languages`
    /// (M6). The legacy `learner_profile.cefr_level` column is no longer read.
    pub cefr_level: String,
    pub created_at: String,
}

/// A profile joined with its active language's level. Every profile has a
/// `learner_languages` row for its `target_lang` (migration 0002 seeds it and
/// `ensure_default` creates it), so an inner join is enough.
const SELECT_PROFILE: &str = "SELECT p.id, p.display_name, p.native_lang, p.target_lang, \
     l.cefr_level, p.created_at \
     FROM learner_profile p \
     JOIN learner_languages l ON l.profile_id = p.id AND l.target_lang = p.target_lang \
     WHERE p.id = ?";

/// Return the first profile, creating a default one on first run.
/// (Single profile for now; the schema already supports several.)
///
/// Note: sqlx 0.9 only accepts `&'static str` SQL by default (a guard against
/// SQL injection), so queries are plain literals with `?` bind parameters.
pub async fn ensure_default(pool: &SqlitePool) -> AppResult<Profile> {
    let existing: Option<String> =
        sqlx::query_scalar("SELECT id FROM learner_profile ORDER BY created_at LIMIT 1")
            .fetch_optional(pool)
            .await?;
    if let Some(id) = existing {
        return get(pool, &id).await;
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
    // Both rows or neither. Rust note: `pool.begin()` returns a `Transaction`
    // that rolls back when dropped unless `commit()` is called, so an early
    // `?` return can't leave half a profile behind (like a try/finally that
    // always rolls back).
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO learner_profile \
         (id, display_name, native_lang, target_lang, cefr_level, created_at) \
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&profile.id)
    .bind(&profile.display_name)
    .bind(&profile.native_lang)
    .bind(&profile.target_lang)
    // Legacy column: still NOT NULL in 0001, so it gets the same value.
    .bind(&profile.cefr_level)
    .bind(&profile.created_at)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO learner_languages (profile_id, target_lang, cefr_level, added_at) \
         VALUES (?, ?, ?, ?)",
    )
    .bind(&profile.id)
    .bind(&profile.target_lang)
    .bind(&profile.cefr_level)
    .bind(&profile.created_at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    tracing::info!(id = %profile.id, "created default learner profile");
    Ok(profile)
}

pub async fn get(pool: &SqlitePool, id: &str) -> AppResult<Profile> {
    sqlx::query_as::<_, Profile>(SELECT_PROFILE)
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("profile {id}")))
}

pub const CEFR_LEVELS: [&str; 6] = ["A1", "A2", "B1", "B2", "C1", "C2"];

/// Update the learner-editable fields: the native language (global) and the
/// level of the **active** language (stored in `learner_languages`).
pub async fn update(
    pool: &SqlitePool,
    id: &str,
    native_lang: &str,
    cefr_level: &str,
) -> AppResult<Profile> {
    learner_languages::validate_cefr(cefr_level)?;
    let native_lang = native_lang.trim();
    if native_lang.is_empty() || native_lang.len() > 16 {
        return Err(AppError::Invalid(
            "native language must be a language code".into(),
        ));
    }
    let mut tx = pool.begin().await?;
    let active: String = sqlx::query_scalar(
        "UPDATE learner_profile SET native_lang = ? WHERE id = ? RETURNING target_lang",
    )
    .bind(native_lang)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("profile {id}")))?;
    let updated = sqlx::query(
        "UPDATE learner_languages SET cefr_level = ? WHERE profile_id = ? AND target_lang = ?",
    )
    .bind(cefr_level)
    .bind(id)
    .bind(&active)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(AppError::NotFound(format!(
            "language '{active}' for profile {id}"
        )));
    }
    tx.commit().await?;
    get(pool, id).await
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

    #[tokio::test]
    async fn level_round_trips_through_learner_languages() {
        let pool = crate::db::connect_in_memory().await.unwrap();
        let p = ensure_default(&pool).await.unwrap();
        assert_eq!(p.cefr_level, "B1");

        update(&pool, &p.id, "pt", "C1").await.unwrap();
        // The level lives in learner_languages for the active language...
        let en = learner_languages::get(&pool, &p.id, "en").await.unwrap();
        assert_eq!(en.cefr_level, "C1");
        // ...and get_profile reads it back from there.
        let again = get(&pool, &p.id).await.unwrap();
        assert_eq!(
            (again.native_lang.as_str(), again.cefr_level.as_str()),
            ("pt", "C1")
        );
        assert_eq!(ensure_default(&pool).await.unwrap(), again);

        // The legacy column is no longer written.
        let legacy: String = sqlx::query_scalar("SELECT cefr_level FROM learner_profile")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(legacy, "B1");
    }

    #[tokio::test]
    async fn profile_level_follows_the_active_language() {
        let pool = crate::db::connect_in_memory().await.unwrap();
        let p = ensure_default(&pool).await.unwrap();
        learner_languages::add(&pool, &p.id, "es", "A2")
            .await
            .unwrap();
        // Switch the active language by hand (set_active_language is M6.2).
        sqlx::query("UPDATE learner_profile SET target_lang = 'es' WHERE id = ?")
            .bind(&p.id)
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(get(&pool, &p.id).await.unwrap().cefr_level, "A2");

        update(&pool, &p.id, "und", "B2").await.unwrap();
        assert_eq!(
            learner_languages::get(&pool, &p.id, "es")
                .await
                .unwrap()
                .cefr_level,
            "B2"
        );
        assert_eq!(
            learner_languages::get(&pool, &p.id, "en")
                .await
                .unwrap()
                .cefr_level,
            "B1"
        );
    }
}
