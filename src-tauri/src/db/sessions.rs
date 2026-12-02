//! `sessions` repository: one practice conversation each.

use serde::Serialize;
use sqlx::SqlitePool;

use crate::db::{learner_languages, new_id, now};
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
    /// Hidden from the sidebar's main list; still counts toward progress.
    pub archived_at: Option<String>,
}

/// A row in the sidebar's session list.
#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct SessionListItem {
    pub id: String,
    /// The session's language; the sidebar groups sessions by it (M6).
    pub target_lang: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub llm_model: String,
    pub message_count: i64,
    /// The learner's first message, used as a title. `None` for an empty session.
    pub first_user_text: Option<String>,
    /// End-of-session summary (M4.8); `None` until written.
    pub summary: Option<String>,
    pub archived_at: Option<String>,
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

/// Start a session in one of the learner's languages: an unknown language is
/// an `Invalid` error, and a valid one gets its `last_used_at` touched.
pub async fn start(pool: &SqlitePool, new: NewSession<'_>) -> AppResult<Session> {
    learner_languages::require(pool, new.profile_id, new.target_lang).await?;
    let session = create(pool, new).await?;
    learner_languages::touch(pool, &session.profile_id, &session.target_lang).await?;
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

/// Reopen an ended session so the learner can continue it. Its summary is
/// cleared, so a fresh one (covering the new messages) is written the next
/// time it ends, and an archived session comes back to the main list.
/// Reopening an open session is a no-op.
pub async fn reopen(pool: &SqlitePool, id: &str) -> AppResult<Session> {
    sqlx::query(
        "UPDATE sessions SET ended_at = NULL, summary = NULL, archived_at = NULL \
         WHERE id = ? AND ended_at IS NOT NULL",
    )
    .bind(id)
    .execute(pool)
    .await?;
    get(pool, id).await
}

/// Archive or unarchive a session. Archiving also ends it (so it gets its
/// summary); archiving twice keeps the first timestamp.
pub async fn set_archived(pool: &SqlitePool, id: &str, archived: bool) -> AppResult<Session> {
    let stamp = now();
    let res = if archived {
        sqlx::query(
            "UPDATE sessions SET archived_at = COALESCE(archived_at, ?), \
               ended_at = COALESCE(ended_at, ?) WHERE id = ?",
        )
        .bind(&stamp)
        .bind(&stamp)
        .bind(id)
        .execute(pool)
        .await?
    } else {
        sqlx::query("UPDATE sessions SET archived_at = NULL WHERE id = ?")
            .bind(id)
            .execute(pool)
            .await?
    };
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("session {id}")));
    }
    get(pool, id).await
}

/// Delete a session for good. Its messages, words, corrections and topic
/// links go with it (`ON DELETE CASCADE`); vocabulary and error patterns
/// stay, since they describe the learner rather than one chat.
pub async fn delete(pool: &SqlitePool, id: &str) -> AppResult<()> {
    let res = sqlx::query("DELETE FROM sessions WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("session {id}")));
    }
    Ok(())
}

/// Save the end-of-session summary.
pub async fn set_summary(pool: &SqlitePool, id: &str, summary: &str) -> AppResult<()> {
    let res = sqlx::query("UPDATE sessions SET summary = ? WHERE id = ?")
        .bind(summary)
        .bind(id)
        .execute(pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("session {id}")));
    }
    Ok(())
}

/// Ended sessions that still need a summary, oldest first: ended at or
/// after `since` (so old history isn't back-filled all at once), the learner
/// said something, and none of their messages is still waiting for analysis
/// (so the summary can use every correction).
pub async fn needing_summary(pool: &SqlitePool, since: &str) -> AppResult<Vec<String>> {
    let ids = sqlx::query_scalar(
        "SELECT s.id FROM sessions s \
         WHERE s.ended_at IS NOT NULL AND s.ended_at >= ? AND s.summary IS NULL \
           AND EXISTS (SELECT 1 FROM messages m WHERE m.session_id = s.id AND m.role = 'user') \
           AND NOT EXISTS (SELECT 1 FROM messages m WHERE m.session_id = s.id \
                             AND m.analysis_status = 'pending') \
         ORDER BY s.ended_at",
    )
    .bind(since)
    .fetch_all(pool)
    .await?;
    Ok(ids)
}

/// Newest first.
pub async fn list(pool: &SqlitePool, profile_id: &str) -> AppResult<Vec<SessionListItem>> {
    let rows = sqlx::query_as::<_, SessionListItem>(
        "SELECT s.id, s.target_lang, s.started_at, s.ended_at, s.llm_model, \
           (SELECT COUNT(*) FROM messages m WHERE m.session_id = s.id) AS message_count, \
           (SELECT m.text FROM messages m WHERE m.session_id = s.id AND m.role = 'user' \
              ORDER BY m.seq LIMIT 1) AS first_user_text, s.summary, s.archived_at \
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
    async fn reopen_clears_end_and_summary() {
        let (pool, s) = setup().await;
        end(&pool, &s.id).await.unwrap();
        set_summary(&pool, &s.id, "Old summary.").await.unwrap();
        let open = reopen(&pool, &s.id).await.unwrap();
        assert_eq!((open.ended_at, open.summary), (None, None));
        // Reopening an open session changes nothing.
        assert_eq!(reopen(&pool, &s.id).await.unwrap().ended_at, None);
        assert_eq!(
            reopen(&pool, "missing").await.unwrap_err().kind(),
            "not_found"
        );
    }

    #[tokio::test]
    async fn archiving_ends_and_hides_until_reopened() {
        let (pool, s) = setup().await;
        let archived = set_archived(&pool, &s.id, true).await.unwrap();
        assert!(archived.archived_at.is_some());
        assert!(archived.ended_at.is_some(), "archiving ends the session");
        // Archiving again keeps both timestamps.
        assert_eq!(set_archived(&pool, &s.id, true).await.unwrap(), archived);
        assert_eq!(
            list(&pool, &s.profile_id).await.unwrap()[0].archived_at,
            archived.archived_at
        );

        let back = set_archived(&pool, &s.id, false).await.unwrap();
        assert_eq!(back.archived_at, None);
        assert_eq!(
            back.ended_at, archived.ended_at,
            "unarchiving doesn't reopen"
        );

        // Continuing an archived chat brings it back too.
        set_archived(&pool, &s.id, true).await.unwrap();
        let open = reopen(&pool, &s.id).await.unwrap();
        assert_eq!((open.ended_at, open.archived_at), (None, None));
        assert_eq!(
            set_archived(&pool, "missing", true)
                .await
                .unwrap_err()
                .kind(),
            "not_found"
        );
    }

    #[tokio::test]
    async fn delete_removes_the_session_and_its_messages() {
        let (pool, s) = setup().await;
        let m = messages::append(&pool, NewMessage::text(&s.id, Role::User, "hi"))
            .await
            .unwrap();
        delete(&pool, &s.id).await.unwrap();
        assert_eq!(get(&pool, &s.id).await.unwrap_err().kind(), "not_found");
        assert!(messages::list(&pool, &s.id).await.unwrap().is_empty());
        let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM messages WHERE id = ?")
            .bind(&m.id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left, 0);
        assert_eq!(delete(&pool, &s.id).await.unwrap_err().kind(), "not_found");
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
        assert_eq!(items[0].summary, None);
        assert_eq!(items[0].target_lang, "en");
    }

    #[tokio::test]
    async fn start_requires_a_learner_language_and_touches_it() {
        let (pool, s) = setup().await;
        let new = |lang| NewSession {
            profile_id: &s.profile_id,
            target_lang: lang,
            llm_provider: "stub",
            llm_model: "stub",
        };
        assert_eq!(start(&pool, new("es")).await.unwrap_err().kind(), "invalid");
        assert_eq!(list(&pool, &s.profile_id).await.unwrap().len(), 1);

        learner_languages::add(&pool, &s.profile_id, "es", "A1")
            .await
            .unwrap();
        let es = start(&pool, new("es")).await.unwrap();
        assert_eq!(es.target_lang, "es");
        let row = learner_languages::get(&pool, &s.profile_id, "es")
            .await
            .unwrap();
        assert!(row.last_used_at.is_some());

        // The list still has every session, each with its language.
        let mut langs: Vec<String> = list(&pool, &s.profile_id)
            .await
            .unwrap()
            .into_iter()
            .map(|i| i.target_lang)
            .collect();
        langs.sort();
        assert_eq!(langs, ["en", "es"]);
    }

    #[tokio::test]
    async fn needing_summary_waits_for_end_speech_and_analysis() {
        use crate::db::messages::AnalysisStatus;
        let (pool, s) = setup().await;
        assert!(
            needing_summary(&pool, "2000-01-01")
                .await
                .unwrap()
                .is_empty()
        );

        let m = messages::append(
            &pool,
            NewMessage {
                analysis_status: AnalysisStatus::Pending,
                ..NewMessage::text(&s.id, Role::User, "hi")
            },
        )
        .await
        .unwrap();
        assert!(
            needing_summary(&pool, "2000-01-01")
                .await
                .unwrap()
                .is_empty(),
            "not ended"
        );

        end(&pool, &s.id).await.unwrap();
        assert!(
            needing_summary(&pool, "2000-01-01")
                .await
                .unwrap()
                .is_empty(),
            "analysis pending"
        );

        messages::set_analysis_status(&pool, &m.id, AnalysisStatus::Done)
            .await
            .unwrap();
        assert_eq!(
            needing_summary(&pool, "2000-01-01").await.unwrap(),
            std::slice::from_ref(&s.id)
        );

        set_summary(&pool, &s.id, "Great chat.").await.unwrap();
        assert!(
            needing_summary(&pool, "2000-01-01")
                .await
                .unwrap()
                .is_empty(),
            "already summarized"
        );
        assert_eq!(
            get(&pool, &s.id).await.unwrap().summary.as_deref(),
            Some("Great chat.")
        );

        // An ended session where the learner said nothing gets no summary.
        let empty = create(
            &pool,
            NewSession {
                profile_id: &s.profile_id,
                target_lang: "en",
                llm_provider: "stub",
                llm_model: "stub",
            },
        )
        .await
        .unwrap();
        end(&pool, &empty.id).await.unwrap();
        assert!(
            needing_summary(&pool, "2000-01-01")
                .await
                .unwrap()
                .is_empty()
        );

        // Sessions that ended before `since` are left alone.
        sqlx::query("UPDATE sessions SET summary = NULL")
            .execute(&pool)
            .await
            .unwrap();
        assert!(
            needing_summary(&pool, "2999-01-01")
                .await
                .unwrap()
                .is_empty()
        );
    }
}
