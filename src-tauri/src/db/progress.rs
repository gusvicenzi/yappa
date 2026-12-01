//! Read-only summary for the Progress page (M4.7): recurring mistakes,
//! topics, vocabulary and practice over time, for one learner and language.

use serde::Serialize;
use sqlx::{FromRow, SqlitePool};

use crate::error::AppResult;
use crate::tutor::patterns::PatternStatus;

const TOP_PATTERNS: i64 = 10;
const TOP_TOPICS: i64 = 15;
const RECENT_WORDS: i64 = 40;
/// How far back `recent_sessions` goes (the chart shows days).
const RECENT_DAYS: i64 = 30;

#[derive(Debug, Clone, PartialEq, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    pub sessions: i64,
    /// Learner messages (typed or spoken).
    pub messages: i64,
    pub corrections: i64,
    /// Distinct words (lemmas) the learner has used.
    pub words: i64,
    pub patterns_mastered: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct PatternSummary {
    pub key: String,
    pub description: String,
    pub occurrences: i64,
    pub status: PatternStatus,
    pub last_seen: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct TopicSummary {
    pub name: String,
    pub category: Option<String>,
    /// Sessions that touched the topic.
    pub sessions: i64,
    /// Learner messages about it, across all sessions.
    pub mentions: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct WordSummary {
    pub lemma: String,
    pub times_used: i64,
    pub times_misused: i64,
}

/// One practice session, for the "practice over time" chart. The UI groups
/// these by *local* day, which SQL (UTC) can't do correctly.
#[derive(Debug, Clone, PartialEq, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct SessionPoint {
    pub started_at: String,
    /// Learner messages in the session.
    pub messages: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressSummary {
    pub totals: Totals,
    /// Most frequent first; includes improving/mastered ones.
    pub patterns: Vec<PatternSummary>,
    pub topics: Vec<TopicSummary>,
    /// Newest first.
    pub recent_words: Vec<WordSummary>,
    /// Sessions with at least one learner message in the last 30 days, oldest first.
    pub recent_sessions: Vec<SessionPoint>,
}

pub async fn summary(
    pool: &SqlitePool,
    profile_id: &str,
    target_lang: &str,
) -> AppResult<ProgressSummary> {
    let totals = sqlx::query_as::<_, Totals>(
        "SELECT \
           (SELECT COUNT(*) FROM sessions s WHERE s.profile_id = ?1 AND s.target_lang = ?2 \
              AND EXISTS (SELECT 1 FROM messages m WHERE m.session_id = s.id AND m.role = 'user')) \
             AS sessions, \
           (SELECT COUNT(*) FROM messages m JOIN sessions s ON s.id = m.session_id \
              WHERE s.profile_id = ?1 AND s.target_lang = ?2 AND m.role = 'user') AS messages, \
           (SELECT COUNT(*) FROM corrections c JOIN messages m ON m.id = c.message_id \
              JOIN sessions s ON s.id = m.session_id \
              WHERE s.profile_id = ?1 AND s.target_lang = ?2) AS corrections, \
           (SELECT COUNT(*) FROM vocabulary v WHERE v.profile_id = ?1 AND v.target_lang = ?2) \
             AS words, \
           (SELECT COUNT(*) FROM error_patterns p WHERE p.profile_id = ?1 AND p.target_lang = ?2 \
              AND p.status = 'mastered') AS patterns_mastered",
    )
    .bind(profile_id)
    .bind(target_lang)
    .fetch_one(pool)
    .await?;

    let patterns = sqlx::query_as::<_, PatternSummary>(
        "SELECT key, description, occurrences, status, last_seen FROM error_patterns \
         WHERE profile_id = ? AND target_lang = ? \
         ORDER BY occurrences DESC, last_seen DESC LIMIT ?",
    )
    .bind(profile_id)
    .bind(target_lang)
    .bind(TOP_PATTERNS)
    .fetch_all(pool)
    .await?;

    let topics = sqlx::query_as::<_, TopicSummary>(
        "SELECT t.name, t.category, COUNT(*) AS sessions, \
           CAST(SUM(st.relevance) AS INTEGER) AS mentions \
         FROM session_topics st \
         JOIN topics t ON t.id = st.topic_id \
         JOIN sessions s ON s.id = st.session_id \
         WHERE s.profile_id = ? AND s.target_lang = ? \
         GROUP BY t.id ORDER BY mentions DESC, sessions DESC, t.name LIMIT ?",
    )
    .bind(profile_id)
    .bind(target_lang)
    .bind(TOP_TOPICS)
    .fetch_all(pool)
    .await?;

    // Ids are UUIDv7 (time-ordered), so `id DESC` is "first used most recently".
    let recent_words = sqlx::query_as::<_, WordSummary>(
        "SELECT lemma, times_used, times_misused FROM vocabulary \
         WHERE profile_id = ? AND target_lang = ? ORDER BY id DESC LIMIT ?",
    )
    .bind(profile_id)
    .bind(target_lang)
    .bind(RECENT_WORDS)
    .fetch_all(pool)
    .await?;

    let since = (chrono::Utc::now() - chrono::Duration::days(RECENT_DAYS))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let recent_sessions = sqlx::query_as::<_, SessionPoint>(
        "SELECT s.started_at, COUNT(m.id) AS messages \
         FROM sessions s JOIN messages m ON m.session_id = s.id AND m.role = 'user' \
         WHERE s.profile_id = ? AND s.target_lang = ? AND s.started_at >= ? \
         GROUP BY s.id ORDER BY s.started_at",
    )
    .bind(profile_id)
    .bind(target_lang)
    .bind(since)
    .fetch_all(pool)
    .await?;

    Ok(ProgressSummary {
        totals,
        patterns,
        topics,
        recent_words,
        recent_sessions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::analysis;
    use crate::db::messages::{self, NewMessage, Role};
    use crate::db::sessions;
    use crate::tutor::analysis::{
        Analysis, Correction, CorrectionKind, Topic, TopicCategory, VocabItem,
    };
    use crate::tutor::patterns::PatternRule;

    fn analysis_with(key: &str, topic: &str, lemma: &str) -> Analysis {
        Analysis {
            corrections: vec![Correction {
                kind: CorrectionKind::Grammar,
                original: "x".into(),
                suggestion: "y".into(),
                explanation: "z".into(),
                severity: 2,
                pattern_key: key.into(),
                pattern_description: "d".into(),
            }],
            topics: vec![Topic {
                name: topic.into(),
                category: TopicCategory::Hobbies,
            }],
            vocabulary: vec![VocabItem {
                word: lemma.into(),
                lemma: lemma.into(),
                misused: false,
            }],
        }
    }

    #[tokio::test]
    async fn empty_profile_has_zero_totals() {
        let (pool, s) = sessions::tests::setup().await;
        let p = summary(&pool, &s.profile_id, "en").await.unwrap();
        assert_eq!(
            p.totals.sessions, 0,
            "a session with no messages doesn't count"
        );
        assert!(p.patterns.is_empty() && p.topics.is_empty() && p.recent_sessions.is_empty());
    }

    #[tokio::test]
    async fn summarizes_patterns_topics_words_and_sessions() {
        let (pool, s) = sessions::tests::setup().await;
        let say = |text: &'static str, a: Analysis| {
            let pool = pool.clone();
            let sid = s.id.clone();
            async move {
                let m = messages::append(&pool, NewMessage::text(&sid, Role::User, text))
                    .await
                    .unwrap();
                messages::append(&pool, NewMessage::text(&sid, Role::Tutor, "ok?"))
                    .await
                    .unwrap();
                analysis::save(&pool, &m.id, &a, &PatternRule::default())
                    .await
                    .unwrap();
            }
        };
        say("one", analysis_with("articles", "movies", "film")).await;
        say("two", analysis_with("articles", "movies", "cinema")).await;
        say("three", analysis_with("prepositions", "work", "office")).await;

        let p = summary(&pool, &s.profile_id, "en").await.unwrap();
        assert_eq!(
            p.totals,
            Totals {
                sessions: 1,
                messages: 3,
                corrections: 3,
                words: 3,
                patterns_mastered: 0,
            }
        );
        let keys: Vec<(&str, i64)> = p
            .patterns
            .iter()
            .map(|x| (x.key.as_str(), x.occurrences))
            .collect();
        assert_eq!(keys, [("articles", 2), ("prepositions", 1)]);
        assert_eq!(p.patterns[0].status, PatternStatus::Active);

        assert_eq!(p.topics[0].name, "movies");
        assert_eq!((p.topics[0].sessions, p.topics[0].mentions), (1, 2));
        assert_eq!(p.topics[0].category.as_deref(), Some("hobbies"));

        let words: Vec<&str> = p.recent_words.iter().map(|w| w.lemma.as_str()).collect();
        assert_eq!(words, ["office", "cinema", "film"], "newest first");

        assert_eq!(p.recent_sessions.len(), 1);
        assert_eq!(p.recent_sessions[0].messages, 3, "learner messages only");

        // Another language is separate.
        assert_eq!(
            summary(&pool, &s.profile_id, "fr")
                .await
                .unwrap()
                .totals
                .messages,
            0
        );
    }
}
