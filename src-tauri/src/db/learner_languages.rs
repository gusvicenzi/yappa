//! `learner_languages` repository: the languages a learner studies, each with
//! its own CEFR level (M6, migration 0002).

use serde::Serialize;
use sqlx::SqlitePool;

use crate::db::now;
use crate::db::profiles::CEFR_LEVELS;
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct LearnerLanguage {
    pub profile_id: String,
    pub target_lang: String,
    pub cefr_level: String,
    pub added_at: String,
    pub last_used_at: Option<String>,
}

pub(crate) fn validate_cefr(cefr_level: &str) -> AppResult<()> {
    if CEFR_LEVELS.contains(&cefr_level) {
        Ok(())
    } else {
        Err(AppError::Invalid(format!(
            "unknown CEFR level '{cefr_level}'"
        )))
    }
}

pub(crate) fn validate_lang(lang: &str) -> AppResult<()> {
    if lang.is_empty() || lang.len() > 16 || lang.trim() != lang {
        return Err(AppError::Invalid(format!(
            "'{lang}' is not a language code"
        )));
    }
    Ok(())
}

/// The learner's languages, oldest first (the order they were added).
pub async fn list(pool: &SqlitePool, profile_id: &str) -> AppResult<Vec<LearnerLanguage>> {
    Ok(sqlx::query_as::<_, LearnerLanguage>(
        "SELECT profile_id, target_lang, cefr_level, added_at, last_used_at \
         FROM learner_languages WHERE profile_id = ? ORDER BY added_at, target_lang",
    )
    .bind(profile_id)
    .fetch_all(pool)
    .await?)
}

pub async fn get(pool: &SqlitePool, profile_id: &str, lang: &str) -> AppResult<LearnerLanguage> {
    sqlx::query_as::<_, LearnerLanguage>(
        "SELECT profile_id, target_lang, cefr_level, added_at, last_used_at \
         FROM learner_languages WHERE profile_id = ? AND target_lang = ?",
    )
    .bind(profile_id)
    .bind(lang)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("language '{lang}' for profile {profile_id}")))
}

/// Like [`get`], but a missing row is an `Invalid` error with a message the
/// UI can show: used where the caller names a language (start a session,
/// switch the active language) and it must be one the learner has added.
pub async fn require(
    pool: &SqlitePool,
    profile_id: &str,
    lang: &str,
) -> AppResult<LearnerLanguage> {
    match get(pool, profile_id, lang).await {
        Err(AppError::NotFound(_)) => Err(AppError::Invalid(format!(
            "'{lang}' is not one of your languages. Add it first."
        ))),
        other => other,
    }
}

/// Add a language. Adding one the learner already has is an `Invalid` error
/// (not a silent no-op), so a caller can never overwrite an existing level by
/// accident; use [`update_level`] to change it.
pub async fn add(
    pool: &SqlitePool,
    profile_id: &str,
    lang: &str,
    cefr_level: &str,
) -> AppResult<LearnerLanguage> {
    validate_lang(lang)?;
    validate_cefr(cefr_level)?;
    // `ON CONFLICT DO NOTHING RETURNING …` yields no row on a duplicate, which
    // we turn into an error below. An unknown profile_id fails the FK check.
    sqlx::query_as::<_, LearnerLanguage>(
        "INSERT INTO learner_languages (profile_id, target_lang, cefr_level, added_at) \
         VALUES (?, ?, ?, ?) ON CONFLICT (profile_id, target_lang) DO NOTHING \
         RETURNING profile_id, target_lang, cefr_level, added_at, last_used_at",
    )
    .bind(profile_id)
    .bind(lang)
    .bind(cefr_level)
    .bind(now())
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::Invalid(format!("language '{lang}' was already added")))
}

pub async fn update_level(
    pool: &SqlitePool,
    profile_id: &str,
    lang: &str,
    cefr_level: &str,
) -> AppResult<LearnerLanguage> {
    validate_cefr(cefr_level)?;
    sqlx::query_as::<_, LearnerLanguage>(
        "UPDATE learner_languages SET cefr_level = ? WHERE profile_id = ? AND target_lang = ? \
         RETURNING profile_id, target_lang, cefr_level, added_at, last_used_at",
    )
    .bind(cefr_level)
    .bind(profile_id)
    .bind(lang)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("language '{lang}' for profile {profile_id}")))
}

/// Record that the learner just used this language (sets `last_used_at`).
pub async fn touch(pool: &SqlitePool, profile_id: &str, lang: &str) -> AppResult<LearnerLanguage> {
    sqlx::query_as::<_, LearnerLanguage>(
        "UPDATE learner_languages SET last_used_at = ? WHERE profile_id = ? AND target_lang = ? \
         RETURNING profile_id, target_lang, cefr_level, added_at, last_used_at",
    )
    .bind(now())
    .bind(profile_id)
    .bind(lang)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("language '{lang}' for profile {profile_id}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::profiles;

    #[tokio::test]
    async fn migration_copies_existing_profile_level() {
        // Build the pre-M6 schema by hand (0001 only), add a profile, then
        // apply 0002 and check the seed. `include_str!` embeds the file at
        // compile time as a `&'static str`, which sqlx 0.9 accepts.
        use sqlx::sqlite::SqlitePoolOptions;
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::raw_sql(include_str!("../../migrations/0001_init.sql"))
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO learner_profile \
             (id, display_name, native_lang, target_lang, cefr_level, created_at) \
             VALUES ('p1', 'Learner', 'pt', 'en', 'C1', '2026-01-02T03:04:05.000Z')",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::raw_sql(include_str!("../../migrations/0002_learner_languages.sql"))
            .execute(&pool)
            .await
            .unwrap();

        let rows = list(&pool, "p1").await.unwrap();
        assert_eq!(
            rows,
            [LearnerLanguage {
                profile_id: "p1".into(),
                target_lang: "en".into(),
                cefr_level: "C1".into(),
                added_at: "2026-01-02T03:04:05.000Z".into(),
                last_used_at: None,
            }]
        );
        let p = profiles::get(&pool, "p1").await.unwrap();
        assert_eq!(p.cefr_level, "C1");
    }

    #[tokio::test]
    async fn fresh_profile_gets_an_english_row() {
        let pool = crate::db::connect_in_memory().await.unwrap();
        let p = profiles::ensure_default(&pool).await.unwrap();
        let rows = list(&pool, &p.id).await.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(
            (rows[0].target_lang.as_str(), rows[0].cefr_level.as_str()),
            ("en", "B1")
        );
        assert_eq!(rows[0].last_used_at, None);
    }

    #[tokio::test]
    async fn add_list_update_touch() {
        let pool = crate::db::connect_in_memory().await.unwrap();
        let p = profiles::ensure_default(&pool).await.unwrap();

        let es = add(&pool, &p.id, "es", "A2").await.unwrap();
        assert_eq!(
            (es.target_lang.as_str(), es.cefr_level.as_str()),
            ("es", "A2")
        );
        add(&pool, &p.id, "pt-BR", "A1").await.unwrap();

        let langs: Vec<String> = list(&pool, &p.id)
            .await
            .unwrap()
            .into_iter()
            .map(|l| l.target_lang)
            .collect();
        assert_eq!(langs, ["en", "es", "pt-BR"]);

        let es = update_level(&pool, &p.id, "es", "B2").await.unwrap();
        assert_eq!(es.cefr_level, "B2");
        assert_eq!(get(&pool, &p.id, "es").await.unwrap().cefr_level, "B2");
        // Other languages are untouched.
        assert_eq!(get(&pool, &p.id, "en").await.unwrap().cefr_level, "B1");

        let touched = touch(&pool, &p.id, "es").await.unwrap();
        assert!(touched.last_used_at.is_some());
        assert_eq!(get(&pool, &p.id, "pt-BR").await.unwrap().last_used_at, None);

        assert_eq!(
            touch(&pool, &p.id, "it").await.unwrap_err().kind(),
            "not_found"
        );
        assert_eq!(
            update_level(&pool, &p.id, "it", "B1")
                .await
                .unwrap_err()
                .kind(),
            "not_found"
        );
        assert_eq!(
            get(&pool, &p.id, "it").await.unwrap_err().kind(),
            "not_found"
        );
    }

    #[tokio::test]
    async fn invalid_input_is_rejected() {
        let pool = crate::db::connect_in_memory().await.unwrap();
        let p = profiles::ensure_default(&pool).await.unwrap();
        assert_eq!(
            add(&pool, &p.id, "es", "Z9").await.unwrap_err().kind(),
            "invalid"
        );
        assert_eq!(
            add(&pool, &p.id, "", "B1").await.unwrap_err().kind(),
            "invalid"
        );
        assert_eq!(
            update_level(&pool, &p.id, "en", "b1")
                .await
                .unwrap_err()
                .kind(),
            "invalid"
        );
        // Unknown profile: the foreign key rejects it.
        assert_eq!(
            add(&pool, "missing", "es", "B1").await.unwrap_err().kind(),
            "db"
        );
    }

    #[tokio::test]
    async fn duplicate_add_is_an_error_and_keeps_the_level() {
        let pool = crate::db::connect_in_memory().await.unwrap();
        let p = profiles::ensure_default(&pool).await.unwrap();
        add(&pool, &p.id, "es", "A2").await.unwrap();
        assert_eq!(
            add(&pool, &p.id, "es", "C2").await.unwrap_err().kind(),
            "invalid"
        );
        assert_eq!(get(&pool, &p.id, "es").await.unwrap().cefr_level, "A2");
    }
}
