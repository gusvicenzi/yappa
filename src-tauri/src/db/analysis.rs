//! Persistence for correction analysis (M4): `corrections`, `error_patterns`,
//! `topics` / `session_topics`, `vocabulary`, and `messages.analysis_status`.
//!
//! `save` writes everything for one message in a single transaction, so a
//! crash mid-way leaves no half-counted analysis: the message stays
//! `pending` and is simply analyzed again on next startup.

use serde::Serialize;
use sqlx::{FromRow, SqlitePool};

use crate::db::messages::AnalysisStatus;
use crate::db::{new_id, now};
use crate::error::{AppError, AppResult};
use crate::tutor::analysis::{Analysis, KnownPattern};
use crate::tutor::language;
use crate::tutor::patterns::{PatternRule, PatternStatus};

/// Learner patterns passed to the analysis prompt (see `prompt.rs`).
const KNOWN_PATTERNS_LIMIT: i64 = 40;

#[derive(FromRow)]
struct MessageContext {
    session_id: String,
    profile_id: String,
    target_lang: String,
    analysis_status: AnalysisStatus,
    /// The message's own time, used as the pattern's first/last seen, so
    /// a late analysis (e.g. after a restart) doesn't skew the counts.
    created_at: String,
}

/// Everything needed to analyze one user message.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct AnalysisInput {
    pub message_id: String,
    pub session_id: String,
    pub profile_id: String,
    pub target_lang: String,
    /// The session's model; analysis uses the same one as the conversation.
    pub llm_model: String,
    pub text: String,
    /// The tutor message just before this one, as context.
    pub tutor_context: Option<String>,
}

pub async fn load_input(pool: &SqlitePool, message_id: &str) -> AppResult<AnalysisInput> {
    let input = sqlx::query_as::<_, AnalysisInput>(
        "SELECT m.id AS message_id, m.session_id, s.profile_id, s.target_lang, s.llm_model, m.text, \
           (SELECT t.text FROM messages t \
              WHERE t.session_id = m.session_id AND t.seq < m.seq AND t.role = 'tutor' \
              ORDER BY t.seq DESC LIMIT 1) AS tutor_context \
         FROM messages m JOIN sessions s ON s.id = m.session_id WHERE m.id = ?",
    )
    .bind(message_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("message".into()))?;
    Ok(input)
}

/// Save the analysis of a user message and mark it `done`.
///
/// Returns `false` (and writes nothing) if the message was already `done`,
/// so a duplicate run can never double-count patterns or vocabulary.
///
/// Counting rules:
/// - `error_patterns.occurrences` +1 per correction; `last_seen` = now. A new
///   occurrence moves the pattern back to `active` (M4.5 decides when it
///   becomes `improving` / `mastered`). The description is set only when the
///   pattern is first created, from the `LanguagePack` for starter keys,
///   otherwise from the model; the model never renames an existing pattern.
/// - `session_topics.relevance` = how many messages in the session touched
///   the topic (starts at 1).
/// - `vocabulary.times_used` +1 per message using the lemma; `times_misused`
///   +1 if it was misused there.
pub async fn save(
    pool: &SqlitePool,
    message_id: &str,
    analysis: &Analysis,
    rule: &PatternRule,
) -> AppResult<bool> {
    // Rust note: `begin()` returns a transaction that rolls back when dropped
    // unless `commit()` is called, so any `?` early return undoes the writes
    // (like a try/finally that calls ROLLBACK).
    let mut tx = pool.begin().await?;

    let ctx = sqlx::query_as::<_, MessageContext>(
        "SELECT m.session_id, s.profile_id, s.target_lang, m.analysis_status, m.created_at \
         FROM messages m JOIN sessions s ON s.id = m.session_id WHERE m.id = ?",
    )
    .bind(message_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("message".into()))?;
    if ctx.analysis_status == AnalysisStatus::Done {
        return Ok(false);
    }

    let now = now();
    let pack = language::pack(&ctx.target_lang);

    for c in &analysis.corrections {
        let description = pack
            .and_then(|p| p.common_patterns.iter().find(|(k, _)| *k == c.pattern_key))
            .map(|(_, d)| *d)
            .unwrap_or(&c.pattern_description);
        let pattern_id: String = sqlx::query_scalar(
            "INSERT INTO error_patterns \
               (id, profile_id, target_lang, key, description, occurrences, first_seen, last_seen) \
             VALUES (?, ?, ?, ?, ?, 1, ?, ?) \
             ON CONFLICT (profile_id, target_lang, key) DO UPDATE SET \
               occurrences = occurrences + 1, last_seen = excluded.last_seen, status = 'active' \
             RETURNING id",
        )
        .bind(new_id())
        .bind(&ctx.profile_id)
        .bind(&ctx.target_lang)
        .bind(&c.pattern_key)
        .bind(description)
        .bind(&ctx.created_at)
        .bind(&ctx.created_at)
        .fetch_one(&mut *tx)
        .await?;

        sqlx::query(
            "INSERT INTO corrections (id, message_id, kind, original, suggestion, explanation, \
               severity, pattern_id, created_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(new_id())
        .bind(message_id)
        .bind(c.kind.as_str())
        .bind(&c.original)
        .bind(&c.suggestion)
        .bind(&c.explanation)
        .bind(i64::from(c.severity))
        .bind(&pattern_id)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    }

    for t in &analysis.topics {
        // `DO UPDATE` (not `DO NOTHING`) so `RETURNING` also yields the id of
        // an existing topic. A topic keeps its first category.
        let topic_id: String = sqlx::query_scalar(
            "INSERT INTO topics (id, target_lang, name, category) VALUES (?, ?, ?, ?) \
             ON CONFLICT (target_lang, name) DO UPDATE SET \
               category = COALESCE(topics.category, excluded.category) \
             RETURNING id",
        )
        .bind(new_id())
        .bind(&ctx.target_lang)
        .bind(&t.name)
        .bind(t.category.as_str())
        .fetch_one(&mut *tx)
        .await?;

        sqlx::query(
            "INSERT INTO session_topics (session_id, topic_id, relevance) VALUES (?, ?, 1.0) \
             ON CONFLICT (session_id, topic_id) DO UPDATE SET relevance = relevance + 1.0",
        )
        .bind(&ctx.session_id)
        .bind(&topic_id)
        .execute(&mut *tx)
        .await?;
    }

    for v in &analysis.vocabulary {
        sqlx::query(
            "INSERT INTO vocabulary (id, profile_id, target_lang, lemma, first_seen_message_id, \
               times_used, times_misused) \
             VALUES (?, ?, ?, ?, ?, 1, ?) \
             ON CONFLICT (profile_id, target_lang, lemma) DO UPDATE SET \
               times_used = times_used + 1, \
               times_misused = times_misused + excluded.times_misused",
        )
        .bind(new_id())
        .bind(&ctx.profile_id)
        .bind(&ctx.target_lang)
        .bind(&v.lemma)
        .bind(message_id)
        .bind(i64::from(v.misused))
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query("UPDATE messages SET analysis_status = ? WHERE id = ?")
        .bind(AnalysisStatus::Done)
        .bind(message_id)
        .execute(&mut *tx)
        .await?;

    // This message is one more clean turn for every pattern it didn't show.
    refresh_pattern_statuses(&mut tx, &ctx.profile_id, &ctx.target_lang, rule).await?;

    tx.commit().await?;
    Ok(true)
}

#[derive(FromRow)]
struct PatternProgress {
    id: String,
    key: String,
    status: PatternStatus,
    clean_turns: i64,
}

/// Recompute `error_patterns.status` for one learner and language with
/// `rule`. A clean turn is an analyzed user message after the pattern's
/// `last_seen` with at least `rule.min_words` words (words counted by
/// spaces, which is close enough for this purpose).
async fn refresh_pattern_statuses(
    tx: &mut sqlx::SqliteConnection,
    profile_id: &str,
    target_lang: &str,
    rule: &PatternRule,
) -> AppResult<()> {
    let rows = sqlx::query_as::<_, PatternProgress>(
        "SELECT p.id, p.key, p.status, \
           (SELECT COUNT(*) FROM messages m JOIN sessions s ON s.id = m.session_id \
              WHERE s.profile_id = p.profile_id AND s.target_lang = p.target_lang \
                AND m.role = 'user' AND m.analysis_status = 'done' \
                AND m.created_at > p.last_seen \
                AND length(trim(m.text)) - length(replace(trim(m.text), ' ', '')) + 1 >= ? \
           ) AS clean_turns \
         FROM error_patterns p WHERE p.profile_id = ? AND p.target_lang = ?",
    )
    .bind(i64::from(rule.min_words))
    .bind(profile_id)
    .bind(target_lang)
    .fetch_all(&mut *tx)
    .await?;

    for p in rows {
        let status = rule.status_for(u32::try_from(p.clean_turns).unwrap_or(u32::MAX));
        if status != p.status {
            tracing::debug!(key = %p.key, from = ?p.status, to = ?status, clean_turns = p.clean_turns, "pattern status changed");
            sqlx::query("UPDATE error_patterns SET status = ? WHERE id = ?")
                .bind(status)
                .bind(&p.id)
                .execute(&mut *tx)
                .await?;
        }
    }
    Ok(())
}

/// The learner's patterns for the analysis prompt, most frequent first.
pub async fn known_patterns(
    pool: &SqlitePool,
    profile_id: &str,
    target_lang: &str,
) -> AppResult<Vec<KnownPattern>> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT key, description FROM error_patterns \
         WHERE profile_id = ? AND target_lang = ? \
         ORDER BY occurrences DESC, last_seen DESC LIMIT ?",
    )
    .bind(profile_id)
    .bind(target_lang)
    .bind(KNOWN_PATTERNS_LIMIT)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(key, description)| KnownPattern { key, description })
        .collect())
}

/// A saved correction, for the corrections panel (M4.6).
#[derive(Debug, Clone, PartialEq, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct CorrectionRow {
    pub id: String,
    pub message_id: String,
    pub kind: String,
    pub original: String,
    pub suggestion: String,
    pub explanation: String,
    pub severity: i64,
    pub pattern_key: Option<String>,
    pub created_at: String,
}

/// All corrections in a session: by message, then in the order the model
/// gave them. Feeds the corrections panel.
pub async fn corrections_for_session(
    pool: &SqlitePool,
    session_id: &str,
) -> AppResult<Vec<CorrectionRow>> {
    let rows = sqlx::query_as::<_, CorrectionRow>(
        "SELECT c.id, c.message_id, c.kind, c.original, c.suggestion, c.explanation, \
           c.severity, p.key AS pattern_key, c.created_at \
         FROM corrections c \
         JOIN messages m ON m.id = c.message_id \
         LEFT JOIN error_patterns p ON p.id = c.pattern_id \
         WHERE m.session_id = ? ORDER BY m.seq, c.rowid",
    )
    .bind(session_id)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// Corrections of one message, in the order the model gave them.
#[cfg(test)]
pub async fn corrections_for_message(
    pool: &SqlitePool,
    message_id: &str,
) -> AppResult<Vec<CorrectionRow>> {
    // `rowid` keeps insertion order (ids are UUIDv7 but share a millisecond).
    let rows = sqlx::query_as::<_, CorrectionRow>(
        "SELECT c.id, c.message_id, c.kind, c.original, c.suggestion, c.explanation, \
           c.severity, p.key AS pattern_key, c.created_at \
         FROM corrections c LEFT JOIN error_patterns p ON p.id = c.pattern_id \
         WHERE c.message_id = ? ORDER BY c.rowid",
    )
    .bind(message_id)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::messages::{self, NewMessage, Role};
    use crate::db::sessions::{self, Session};
    use crate::tutor::analysis::{Correction, CorrectionKind, Topic, TopicCategory, VocabItem};

    fn correction(original: &str, key: &str, description: &str) -> Correction {
        Correction {
            kind: CorrectionKind::Grammar,
            original: original.into(),
            suggestion: "fixed".into(),
            explanation: "why".into(),
            severity: 2,
            pattern_key: key.into(),
            pattern_description: description.into(),
        }
    }

    fn vocab(lemma: &str, misused: bool) -> VocabItem {
        VocabItem {
            word: lemma.into(),
            lemma: lemma.into(),
            misused,
        }
    }

    fn sample() -> Analysis {
        Analysis {
            corrections: vec![
                correction("she don't", "third_person_s", "model's own wording"),
                correction("I am agree", "be_agree", "Using 'be' with agree"),
            ],
            topics: vec![Topic {
                name: "movies".into(),
                category: TopicCategory::Hobbies,
            }],
            vocabulary: vec![vocab("movie", false), vocab("agree", true)],
        }
    }

    async fn user_message(pool: &SqlitePool, s: &Session, text: &str) -> String {
        messages::append(pool, NewMessage::text(&s.id, Role::User, text))
            .await
            .unwrap()
            .id
    }

    #[derive(FromRow, Debug, PartialEq)]
    struct PatternRow {
        key: String,
        description: String,
        occurrences: i64,
        status: String,
    }

    async fn patterns(pool: &SqlitePool) -> Vec<PatternRow> {
        sqlx::query_as(
            "SELECT key, description, occurrences, status FROM error_patterns ORDER BY key",
        )
        .fetch_all(pool)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn saves_everything_and_marks_done() {
        let (pool, s) = sessions::tests::setup().await;
        let m = user_message(&pool, &s, "she don't like the movie, I am agree").await;

        assert!(
            save(&pool, &m, &sample(), &PatternRule::default())
                .await
                .unwrap()
        );

        let rows = corrections_for_message(&pool, &m).await.unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].original, "she don't");
        assert_eq!(rows[0].kind, "grammar");
        assert_eq!(rows[0].pattern_key.as_deref(), Some("third_person_s"));

        let p = patterns(&pool).await;
        assert_eq!(p[0].key, "be_agree");
        assert_eq!(
            p[0].description, "Using 'be' with agree",
            "new key: model's text"
        );
        assert!(
            p[1].description.starts_with("Third-person -s"),
            "starter key: LanguagePack text, got {:?}",
            p[1].description
        );

        let (name, relevance): (String, f64) = sqlx::query_as(
            "SELECT t.name, st.relevance FROM session_topics st JOIN topics t ON t.id = st.topic_id",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((name.as_str(), relevance), ("movies", 1.0));

        let vocab: Vec<(String, i64, i64, Option<String>)> = sqlx::query_as(
            "SELECT lemma, times_used, times_misused, first_seen_message_id FROM vocabulary ORDER BY lemma",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(vocab[0], ("agree".into(), 1, 1, Some(m.clone())));
        assert_eq!(vocab[1], ("movie".into(), 1, 0, Some(m.clone())));

        let msgs = messages::list(&pool, &s.id).await.unwrap();
        assert_eq!(msgs[0].analysis_status, AnalysisStatus::Done);
    }

    #[tokio::test]
    async fn second_save_of_same_message_is_a_no_op() {
        let (pool, s) = sessions::tests::setup().await;
        let m = user_message(&pool, &s, "x").await;
        assert!(
            save(&pool, &m, &sample(), &PatternRule::default())
                .await
                .unwrap()
        );
        assert!(
            !save(&pool, &m, &sample(), &PatternRule::default())
                .await
                .unwrap()
        );
        assert_eq!(corrections_for_message(&pool, &m).await.unwrap().len(), 2);
        assert!(patterns(&pool).await.iter().all(|p| p.occurrences == 1));
    }

    #[tokio::test]
    async fn accumulates_across_messages() {
        let (pool, s) = sessions::tests::setup().await;
        let m1 = user_message(&pool, &s, "one").await;
        let m2 = user_message(&pool, &s, "two").await;
        save(&pool, &m1, &sample(), &PatternRule::default())
            .await
            .unwrap();

        // Pretend the pattern had been mastered; a new occurrence reactivates it.
        sqlx::query("UPDATE error_patterns SET status = 'mastered'")
            .execute(&pool)
            .await
            .unwrap();
        let mut second = sample();
        second.corrections[1].pattern_description = "a different wording".into();
        second.vocabulary = vec![vocab("movie", true)];
        save(&pool, &m2, &second, &PatternRule::default())
            .await
            .unwrap();

        let p = patterns(&pool).await;
        assert_eq!(
            p[0],
            PatternRow {
                key: "be_agree".into(),
                description: "Using 'be' with agree".into(),
                occurrences: 2,
                status: "active".into(),
            },
            "description kept, count and status updated"
        );

        let relevance: f64 = sqlx::query_scalar("SELECT relevance FROM session_topics")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(relevance, 2.0);
        let topics: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM topics")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(topics, 1);

        let (used, misused, first): (i64, i64, String) = sqlx::query_as(
            "SELECT times_used, times_misused, first_seen_message_id FROM vocabulary WHERE lemma = 'movie'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((used, misused, first), (2, 1, m1));
    }

    #[tokio::test]
    async fn empty_analysis_still_marks_done() {
        let (pool, s) = sessions::tests::setup().await;
        let m = user_message(&pool, &s, "All good.").await;
        assert!(
            save(&pool, &m, &Analysis::default(), &PatternRule::default())
                .await
                .unwrap()
        );
        let msgs = messages::list(&pool, &s.id).await.unwrap();
        assert_eq!(msgs[0].analysis_status, AnalysisStatus::Done);
    }

    #[tokio::test]
    async fn failure_rolls_back_everything() {
        let (pool, s) = sessions::tests::setup().await;
        let m = user_message(&pool, &s, "x").await;
        let mut bad = sample();
        // Violates CHECK (severity BETWEEN 1 AND 3) on the second correction,
        // after the first correction and both patterns were written.
        bad.corrections[1].severity = 9;
        assert!(
            save(&pool, &m, &bad, &PatternRule::default())
                .await
                .is_err()
        );

        assert!(patterns(&pool).await.is_empty());
        assert!(corrections_for_message(&pool, &m).await.unwrap().is_empty());
        let msgs = messages::list(&pool, &s.id).await.unwrap();
        assert_eq!(msgs[0].analysis_status, AnalysisStatus::None);
    }

    #[tokio::test]
    async fn load_input_includes_previous_tutor_message() {
        let (pool, s) = sessions::tests::setup().await;
        let first = user_message(&pool, &s, "hello").await;
        messages::append(
            &pool,
            NewMessage::text(&s.id, Role::Tutor, "Hi! How was your day?"),
        )
        .await
        .unwrap();
        let second = user_message(&pool, &s, "It was good").await;

        let a = load_input(&pool, &first).await.unwrap();
        assert_eq!((a.text.as_str(), a.tutor_context), ("hello", None));
        let b = load_input(&pool, &second).await.unwrap();
        assert_eq!(b.tutor_context.as_deref(), Some("Hi! How was your day?"));
        assert_eq!(
            (b.target_lang.as_str(), b.llm_model.as_str()),
            ("en", "stub")
        );
    }

    #[tokio::test]
    async fn status_follows_clean_turns() {
        let (pool, s) = sessions::tests::setup().await;
        let rule = PatternRule {
            improving_after: 2,
            mastered_after: 3,
            min_words: 3,
        };
        let one = Analysis {
            corrections: vec![correction("x", "articles", "")],
            ..Analysis::default()
        };
        // Each message is analyzed right after it's said, like in the app.
        // The short sleep keeps `created_at` strictly increasing.
        let say = |text: &'static str, analysis: Analysis| {
            let pool = pool.clone();
            let s = s.clone();
            let rule = rule.clone();
            async move {
                tokio::time::sleep(std::time::Duration::from_millis(3)).await;
                let m = user_message(&pool, &s, text).await;
                save(&pool, &m, &analysis, &rule).await.unwrap();
                patterns(&pool).await.remove(0).status
            }
        };

        assert_eq!(say("I saw a cat today", one.clone()).await, "active");
        assert_eq!(
            say("ok", Analysis::default()).await,
            "active",
            "too short to count"
        );
        assert_eq!(
            say("we went to the park", Analysis::default()).await,
            "active"
        );
        assert_eq!(
            say("it was really sunny", Analysis::default()).await,
            "improving"
        );
        assert_eq!(
            say("then we had some lunch", Analysis::default()).await,
            "mastered"
        );
        assert_eq!(
            say("I bought car yesterday", one).await,
            "active",
            "mistake is back"
        );
    }

    #[tokio::test]
    async fn corrections_for_session_in_message_order() {
        let (pool, s) = sessions::tests::setup().await;
        let m1 = user_message(&pool, &s, "one").await;
        let m2 = user_message(&pool, &s, "two").await;
        // Analyzed out of order: the list still follows the conversation.
        let mut second = sample();
        second.corrections.truncate(1);
        save(&pool, &m2, &second, &PatternRule::default())
            .await
            .unwrap();
        save(&pool, &m1, &sample(), &PatternRule::default())
            .await
            .unwrap();

        let rows = corrections_for_session(&pool, &s.id).await.unwrap();
        let ids: Vec<(&str, &str)> = rows
            .iter()
            .map(|r| (r.message_id.as_str(), r.original.as_str()))
            .collect();
        assert_eq!(
            ids,
            [
                (m1.as_str(), "she don't"),
                (m1.as_str(), "I am agree"),
                (m2.as_str(), "she don't")
            ]
        );
        assert!(
            corrections_for_session(&pool, "other")
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn unknown_message_is_not_found() {
        let (pool, _) = sessions::tests::setup().await;
        let err = save(&pool, "nope", &sample(), &PatternRule::default())
            .await
            .unwrap_err();
        assert_eq!(err.kind(), "not_found");
    }

    #[tokio::test]
    async fn known_patterns_most_frequent_first() {
        let (pool, s) = sessions::tests::setup().await;
        for text in ["a", "b"] {
            let m = user_message(&pool, &s, text).await;
            let a = Analysis {
                corrections: vec![correction("x", "articles", "")],
                ..Analysis::default()
            };
            save(&pool, &m, &a, &PatternRule::default()).await.unwrap();
        }
        let m = user_message(&pool, &s, "c").await;
        save(&pool, &m, &sample(), &PatternRule::default())
            .await
            .unwrap();

        let known = known_patterns(&pool, &s.profile_id, "en").await.unwrap();
        let keys: Vec<&str> = known.iter().map(|k| k.key.as_str()).collect();
        assert_eq!(keys[0], "articles");
        assert_eq!(keys.len(), 3);
        assert!(
            known_patterns(&pool, &s.profile_id, "fr")
                .await
                .unwrap()
                .is_empty()
        );
    }
}
