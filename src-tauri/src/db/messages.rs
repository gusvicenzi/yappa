//! `messages` repository.

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::db::{new_id, now};
use crate::error::AppResult;

/// Who wrote a message. Stored as lowercase TEXT (`'user'`, `'tutor'`, `'system'`).
///
/// Rust note: `sqlx::Type` with `type_name = "TEXT"` maps this enum to a
/// TEXT column, so we bind/read `Role` directly instead of raw strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "TEXT", rename_all = "lowercase")]
pub enum Role {
    User,
    Tutor,
    System,
}

#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub session_id: String,
    pub seq: i64,
    pub role: Role,
    pub text: String,
    pub audio_path: Option<String>,
    pub stt_engine: Option<String>,
    pub stt_avg_confidence: Option<f64>,
    pub latency_ms: Option<i64>,
    pub analysis_status: String,
    pub created_at: String,
}

#[allow(dead_code)] // first used by the text turn (M1.5)
/// Fields for a new message; `seq`, `id` and `created_at` are assigned on insert.
#[derive(Debug, Clone)]
pub struct NewMessage<'a> {
    pub session_id: &'a str,
    pub role: Role,
    pub text: &'a str,
    pub audio_path: Option<&'a str>,
    pub stt_engine: Option<&'a str>,
    pub stt_avg_confidence: Option<f64>,
    pub latency_ms: Option<i64>,
}

#[allow(dead_code)] // first used by the text turn (M1.5)
impl<'a> NewMessage<'a> {
    /// A typed (non-voice) message.
    pub fn text(session_id: &'a str, role: Role, text: &'a str) -> Self {
        Self {
            session_id,
            role,
            text,
            audio_path: None,
            stt_engine: None,
            stt_avg_confidence: None,
            latency_ms: None,
        }
    }
}

#[allow(dead_code)] // first used by the text turn (M1.5)
/// Insert a message with the next `seq` in its session. Computing `seq`
/// inside the same INSERT keeps it atomic; the UNIQUE(session_id, seq)
/// constraint guards against races.
pub async fn append(pool: &SqlitePool, m: NewMessage<'_>) -> AppResult<Message> {
    let msg = sqlx::query_as::<_, Message>(
        "INSERT INTO messages (id, session_id, seq, role, text, audio_path, stt_engine, \
           stt_avg_confidence, latency_ms, created_at) \
         SELECT ?, ?, COALESCE(MAX(seq), 0) + 1, ?, ?, ?, ?, ?, ?, ? \
           FROM messages WHERE session_id = ? \
         RETURNING *",
    )
    .bind(new_id())
    .bind(m.session_id)
    .bind(m.role)
    .bind(m.text)
    .bind(m.audio_path)
    .bind(m.stt_engine)
    .bind(m.stt_avg_confidence)
    .bind(m.latency_ms)
    .bind(now())
    .bind(m.session_id)
    .fetch_one(pool)
    .await?;
    Ok(msg)
}

/// All messages of a session in conversation order.
pub async fn list(pool: &SqlitePool, session_id: &str) -> AppResult<Vec<Message>> {
    let rows =
        sqlx::query_as::<_, Message>("SELECT * FROM messages WHERE session_id = ? ORDER BY seq")
            .bind(session_id)
            .fetch_all(pool)
            .await?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::sessions;

    #[tokio::test]
    async fn append_assigns_increasing_seq() {
        let (pool, s) = sessions::tests::setup().await;
        let a = append(&pool, NewMessage::text(&s.id, Role::User, "hi"))
            .await
            .unwrap();
        let mut tutor = NewMessage::text(&s.id, Role::Tutor, "Hello! How are you?");
        tutor.latency_ms = Some(420);
        let b = append(&pool, tutor).await.unwrap();
        assert_eq!((a.seq, b.seq), (1, 2));
        assert_eq!(b.role, Role::Tutor);
        assert_eq!(b.latency_ms, Some(420));
        assert_eq!(a.analysis_status, "none");

        let all = list(&pool, &s.id).await.unwrap();
        assert_eq!(all, vec![a, b]);
    }

    #[tokio::test]
    async fn rejects_unknown_session() {
        let (pool, _) = sessions::tests::setup().await;
        let err = append(&pool, NewMessage::text("nope", Role::User, "hi")).await;
        assert!(err.is_err());
    }
}
