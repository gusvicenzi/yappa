//! `sessions` repository: one practice conversation each.

use serde::Serialize;
use sqlx::SqlitePool;

use crate::db::{new_id, now};
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub profile_id: String,
    pub target_lang: String,
    pub scenario: Option<String>,
    pub llm_provider: String,
    pub llm_model: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub summary: Option<String>,
}

/// A row in the sidebar's session list.
#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct SessionListItem {
    pub id: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub llm_model: String,
    pub message_count: i64,
    /// The learner's first message, used as a title. `None` for an empty session.
    pub first_user_text: Option<String>,
}

pub struct NewSession<'a> {
    pub profile_id: &'a str,
    pub target_lang: &'a str,
    pub llm_provider: &'a str,
    pub llm_model: &'a str,
}

pub async fn create(pool: &SqlitePool, new: NewSession<'_>) -> AppResult<Session> {
    let session = sqlx::query_as::<_, Session>(
        "INSERT INTO sessions (id, profile_id, target_lang, llm_provider, llm_model, started_at) \
         VALUES (?, ?, ?, ?, ?, ?) RETURNING *",
    )
    .bind(new_id())
    .bind(new.profile_id)
    .bind(new.target_lang)
    .bind(new.llm_provider)
    .bind(new.llm_model)
    .bind(now())
    .fetch_one(pool)
    .await?;
    Ok(session)
}

pub async fn get(pool: &SqlitePool, id: &str) -> AppResult<Session> {
    sqlx::query_as::<_, Session>("SELECT * FROM sessions WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("session {id}")))
}

/// Mark a session as ended. Ending an already-ended session is a no-op.
pub async fn end(pool: &SqlitePool, id: &str) -> AppResult<Session> {
    sqlx::query("UPDATE sessions SET ended_at = ? WHERE id = ? AND ended_at IS NULL")
        .bind(now())
        .bind(id)
        .execute(pool)
        .await?;
    get(pool, id).await
}

/// Newest first.
pub async fn list(pool: &SqlitePool, profile_id: &str) -> AppResult<Vec<SessionListItem>> {
    let rows = sqlx::query_as::<_, SessionListItem>(
        "SELECT s.id, s.started_at, s.ended_at, s.llm_model, \
           (SELECT COUNT(*) FROM messages m WHERE m.session_id = s.id) AS message_count, \
           (SELECT m.text FROM messages m WHERE m.session_id = s.id AND m.role = 'user' \
              ORDER BY m.seq LIMIT 1) AS first_user_text \
         FROM sessions s WHERE s.profile_id = ? ORDER BY s.started_at DESC",
    )
    .bind(profile_id)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::db::messages::{self, NewMessage, Role};
    use crate::db::{connect_in_memory, profiles};

    pub(crate) async fn setup() -> (SqlitePool, Session) {
        let pool = connect_in_memory().await.unwrap();
        let profile = profiles::ensure_default(&pool).await.unwrap();
        let session = create(
            &pool,
            NewSession {
                profile_id: &profile.id,
                target_lang: "en",
                llm_provider: "stub",
                llm_model: "stub",
            },
        )
        .await
        .unwrap();
        (pool, session)
    }

    #[tokio::test]
    async fn create_get_end() {
        let (pool, s) = setup().await;
        assert_eq!(get(&pool, &s.id).await.unwrap(), s);
        let ended = end(&pool, &s.id).await.unwrap();
        assert!(ended.ended_at.is_some());
        // Second end keeps the first timestamp.
        assert_eq!(end(&pool, &s.id).await.unwrap().ended_at, ended.ended_at);
        assert_eq!(get(&pool, "missing").await.unwrap_err().kind(), "not_found");
    }

    #[tokio::test]
    async fn list_has_count_and_title() {
        let (pool, s) = setup().await;
        for (role, text) in [(Role::User, "I goes home"), (Role::Tutor, "Nice! Why?")] {
            messages::append(&pool, NewMessage::text(&s.id, role, text))
                .await
                .unwrap();
        }
        let items = list(&pool, &s.profile_id).await.unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].message_count, 2);
        assert_eq!(items[0].first_user_text.as_deref(), Some("I goes home"));
    }
}
