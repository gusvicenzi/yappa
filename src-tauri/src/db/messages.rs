//! `messages` repository.

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::db::{new_id, now};
use crate::error::{AppError, AppResult};
use crate::stt::Word;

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

/// Where a user message is in the correction pipeline (M4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "TEXT", rename_all = "lowercase")]
pub enum AnalysisStatus {
    /// Not analyzed (tutor/system messages, or analysis turned off).
    None,
    /// Queued or running; re-run on startup if the app quit mid-way.
    Pending,
    Done,
    Failed,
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
    pub analysis_status: AnalysisStatus,
    pub created_at: String,
}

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
    /// `Pending` queues a user message for correction analysis.
    pub analysis_status: AnalysisStatus,
}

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
            analysis_status: AnalysisStatus::None,
        }
    }
}

/// Insert a message with the next `seq` in its session. Computing `seq`
/// inside the same INSERT keeps it atomic; the UNIQUE(session_id, seq)
/// constraint guards against races.
pub async fn append(pool: &SqlitePool, m: NewMessage<'_>) -> AppResult<Message> {
    let msg = sqlx::query_as::<_, Message>(
        "INSERT INTO messages (id, session_id, seq, role, text, audio_path, stt_engine, \
           stt_avg_confidence, latency_ms, analysis_status, created_at) \
         SELECT ?, ?, COALESCE(MAX(seq), 0) + 1, ?, ?, ?, ?, ?, ?, ?, ? \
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
    .bind(m.analysis_status)
    .bind(now())
    .bind(m.session_id)
    .fetch_one(pool)
    .await?;
    Ok(msg)
}

pub async fn get(pool: &SqlitePool, id: &str) -> AppResult<Message> {
    sqlx::query_as::<_, Message>("SELECT * FROM messages WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("message {id}")))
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

/// Set a message's analysis status (`Done` is set by `db::analysis::save`
/// together with the results).
pub async fn set_analysis_status(
    pool: &SqlitePool,
    message_id: &str,
    status: AnalysisStatus,
) -> AppResult<()> {
    let res = sqlx::query("UPDATE messages SET analysis_status = ? WHERE id = ?")
        .bind(status)
        .bind(message_id)
        .execute(pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("message".into()));
    }
    Ok(())
}

/// The oldest message waiting for analysis, if any.
pub async fn oldest_pending_analysis(pool: &SqlitePool) -> AppResult<Option<String>> {
    let id = sqlx::query_scalar(
        "SELECT id FROM messages WHERE analysis_status = 'pending' ORDER BY created_at, rowid LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;
    Ok(id)
}

/// A recognized word of a spoken message (`message_words` row).
#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct MessageWord {
    pub message_id: String,
    pub idx: i64,
    pub word: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub confidence: f64,
}

/// Save the STT words of a message in one transaction.
pub async fn add_words(pool: &SqlitePool, message_id: &str, words: &[Word]) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    for (idx, w) in words.iter().enumerate() {
        sqlx::query(
            "INSERT INTO message_words (message_id, idx, word, start_ms, end_ms, confidence) \
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(message_id)
        .bind(idx as i64)
        .bind(&w.text)
        .bind(w.start_ms as i64)
        .bind(w.end_ms as i64)
        .bind(w.confidence as f64)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// The STT words of one message, in order (empty for typed messages).
pub async fn words_for_message(pool: &SqlitePool, message_id: &str) -> AppResult<Vec<MessageWord>> {
    let rows = sqlx::query_as::<_, MessageWord>(
        "SELECT message_id, idx, word, start_ms, end_ms, confidence \
         FROM message_words WHERE message_id = ? ORDER BY idx",
    )
    .bind(message_id)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// All words of all spoken messages in a session, in order.
pub async fn words_for_session(pool: &SqlitePool, session_id: &str) -> AppResult<Vec<MessageWord>> {
    let rows = sqlx::query_as::<_, MessageWord>(
        "SELECT w.message_id, w.idx, w.word, w.start_ms, w.end_ms, w.confidence \
         FROM message_words w JOIN messages m ON m.id = w.message_id \
         WHERE m.session_id = ? ORDER BY m.seq, w.idx",
    )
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
        assert_eq!(a.analysis_status, AnalysisStatus::None);

        let all = list(&pool, &s.id).await.unwrap();
        assert_eq!(all, vec![a, b]);
    }

    #[tokio::test]
    async fn sets_analysis_status() {
        let (pool, s) = sessions::tests::setup().await;
        let m = append(&pool, NewMessage::text(&s.id, Role::User, "hi"))
            .await
            .unwrap();
        set_analysis_status(&pool, &m.id, AnalysisStatus::Pending)
            .await
            .unwrap();
        let all = list(&pool, &s.id).await.unwrap();
        assert_eq!(all[0].analysis_status, AnalysisStatus::Pending);
        let err = set_analysis_status(&pool, "nope", AnalysisStatus::Done).await;
        assert_eq!(err.unwrap_err().kind(), "not_found");
    }

    #[tokio::test]
    async fn rejects_unknown_session() {
        let (pool, _) = sessions::tests::setup().await;
        let err = append(&pool, NewMessage::text("nope", Role::User, "hi")).await;
        assert!(err.is_err());
    }
}
