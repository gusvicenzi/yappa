//! Runs correction analysis in the background, one message at a time, and
//! then writes summaries for ended sessions (M4.8).
//!
//! The orchestrator saves every learner message as `pending`. After a turn
//! finishes, the command calls `AnalysisWorker::nudge()`; the worker then
//! analyzes all `pending` messages, oldest first, and reports each result.
//! It is also nudged once at startup, which re-runs anything left `pending`
//! when the app last quit. Analysis waits until the tutor's reply is done,
//! so it doesn't compete with the reply stream for the local model, and a
//! new turn drops it (`begin_turn()`): the local model serves one request at a time,
//! so the tutor would otherwise wait behind it (a hung analysis once froze
//! the chat for 2 minutes). An interrupted message stays `pending` and is
//! redone at the next nudge.
//!
//! Like the orchestrator, this knows nothing about Tauri: engines come from a
//! closure and results go out through a callback.

use std::collections::HashSet;
use std::sync::Arc;

use serde::Serialize;
use sqlx::SqlitePool;
use tokio::sync::Notify;

use crate::db::analysis as repo;
use crate::db::messages::{self, AnalysisStatus};
use crate::db::{profiles, sessions};
use crate::error::AppResult;
use crate::llm::LlmProvider;
use crate::settings;
use crate::tutor::prompt::ANALYSIS_PROMPT_VERSION;
use crate::tutor::{analysis, language, summary};

/// Payload of the global `analysis://ready` event.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisReady {
    pub message_id: String,
    pub session_id: String,
    /// `Done` or `Failed`.
    pub status: AnalysisStatus,
}

/// Payload of the global `session://summary` event.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SummaryReady {
    pub session_id: String,
    pub summary: String,
}

/// Only sessions that ended this recently get an automatic summary.
const SUMMARY_WINDOW_DAYS: i64 = 7;

/// Summarize ended sessions that need it. A session whose summary fails is
/// added to `failed` and skipped until the app restarts (no retry loop).
pub async fn process_summaries(
    db: &SqlitePool,
    llm: &dyn LlmProvider,
    failed: &mut HashSet<String>,
    on_summary: &impl Fn(SummaryReady),
) -> AppResult<usize> {
    let since = (chrono::Utc::now() - chrono::Duration::days(SUMMARY_WINDOW_DAYS))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let mut written = 0;
    for session_id in sessions::needing_summary(db, &since).await? {
        if failed.contains(&session_id) {
            continue;
        }
        match summary::summarize_session(db, llm, &session_id).await {
            Ok(summary) => {
                written += 1;
                on_summary(SummaryReady {
                    session_id,
                    summary,
                });
            }
            Err(e) => {
                tracing::warn!(%session_id, error = %e, "session summary failed");
                failed.insert(session_id);
            }
        }
    }
    Ok(written)
}

/// Analyze one message and save the result (marks it `done`).
pub async fn analyze_message(
    db: &SqlitePool,
    llm: &dyn LlmProvider,
    message_id: &str,
) -> AppResult<()> {
    let input = repo::load_input(db, message_id).await?;
    // Analyze in the session's language and at its level, even if the
    // learner switched the active language since.
    let profile = profiles::for_language(db, &input.profile_id, &input.target_lang).await?;
    let known = repo::known_patterns(db, &input.profile_id, &input.target_lang).await?;
    // Spoken messages carry word confidence, so misheard words are spared.
    let words = messages::words_for_message(db, message_id).await?;
    let learner = analysis::LearnerText::spoken(
        &input.text,
        words.iter().map(|w| (w.word.as_str(), w.confidence as f32)),
    );

    let settings = settings::load(db).await?;
    let req = analysis::analysis_request(
        &profile,
        &input.llm_model,
        &known,
        input.tutor_context.as_deref(),
        &learner,
        settings.analysis.explanation_language,
    )?;
    let lang = language::require(&input.target_lang)?;
    let result = analysis::analyze(llm, req, &learner, &lang).await?;
    repo::save(db, message_id, &result, &settings.patterns).await?;
    tracing::debug!(
        message_id,
        corrections = result.corrections.len(),
        prompt = ANALYSIS_PROMPT_VERSION,
        "analysis saved"
    );
    Ok(())
}

/// Analyze every `pending` message, oldest first, calling `on_ready` after
/// each one. A failure marks that message `failed` and moves on. Returns how
/// many messages were processed.
pub async fn process_pending(
    db: &SqlitePool,
    llm: &dyn LlmProvider,
    on_ready: &impl Fn(AnalysisReady),
) -> AppResult<usize> {
    let mut seen = HashSet::new();
    while let Some(id) = messages::oldest_pending_analysis(db).await? {
        // Safety net: if a message can't leave `pending` (e.g. the DB keeps
        // failing), stop instead of looping forever on it.
        if !seen.insert(id.clone()) {
            tracing::error!(message_id = %id, "message is still pending after analysis; stopping");
            break;
        }
        let status = match analyze_message(db, llm, &id).await {
            Ok(()) => AnalysisStatus::Done,
            Err(e) => {
                tracing::warn!(message_id = %id, error = %e, "analysis failed");
                match messages::set_analysis_status(db, &id, AnalysisStatus::Failed).await {
                    // The learner deleted the chat while it was analyzed.
                    Err(e) if e.kind() == "not_found" => continue,
                    other => other?,
                }
                AnalysisStatus::Failed
            }
        };
        let session_id = match repo::load_input(db, &id).await {
            Ok(input) => input.session_id,
            Err(e) if e.kind() == "not_found" => continue,
            Err(e) => return Err(e),
        };
        on_ready(AnalysisReady {
            message_id: id,
            session_id,
            status,
        });
    }
    Ok(seen.len())
}

/// Handle to the background analysis loop. Cheap to clone.
///
/// Rust note: `Notify` is a wake-up signal between tasks. If `nudge()` is
/// called while the worker is busy, one wake-up is stored, so the worker
/// checks the queue again afterwards and nothing is missed.
#[derive(Clone, Default)]
pub struct AnalysisWorker {
    wake: Arc<Notify>,
    pause: Arc<Notify>,
    turn: Arc<Notify>,
}

impl AnalysisWorker {
    /// Ask the worker to look for pending messages.
    pub fn nudge(&self) {
        self.wake.notify_one();
    }

    /// A turn is starting: drop everything else that's using the model, so
    /// the tutor's reply never waits. `nudge` once the turn is over.
    pub fn begin_turn(&self) {
        self.interrupt();
        self.turn.notify_waiters();
    }

    /// Run a short model request the learner is waiting for (a translation,
    /// M12) ahead of the analysis, which is redone afterwards. A turn still
    /// comes first: if one starts, `request` is dropped and this returns `None`.
    pub async fn run_first<T>(&self, request: impl Future<Output = T>) -> Option<T> {
        // Created before anything else, so a turn at any point counts.
        let turn = self.turn.notified();
        self.interrupt();
        tokio::select! {
            result = request => {
                self.nudge();
                Some(result)
            }
            // No nudge: the turn does that when it's over.
            () = turn => None,
        }
    }

    /// Drop the analysis or summary in progress (which closes its request to
    /// the model). Nothing is lost: the message stays `pending` until the
    /// next `nudge`. Does nothing while idle.
    fn interrupt(&self) {
        // `notify_waiters` only wakes a batch that's running now; unlike
        // `notify_one`, it doesn't store a wake-up for the next batch.
        self.pause.notify_waiters();
    }

    /// The worker loop, to be spawned by the caller (Tauri's runtime in the
    /// app, tokio in tests). It first processes whatever was left pending last
    /// time, then waits for nudges. `llm` is called for each batch so a
    /// provider changed in Settings is picked up.
    ///
    /// Rust note: returning `impl Future + Send + 'static` is like returning an
    /// un-awaited Promise that owns everything it uses, so any executor can run it.
    pub fn run<L, R, S>(
        &self,
        db: SqlitePool,
        llm: L,
        on_ready: R,
        on_summary: S,
    ) -> impl Future<Output = ()> + Send + 'static
    where
        L: Fn() -> Arc<dyn LlmProvider> + Send + 'static,
        R: Fn(AnalysisReady) + Send + Sync + 'static,
        S: Fn(SummaryReady) + Send + Sync + 'static,
    {
        let wake = self.wake.clone();
        let pause = self.pause.clone();
        self.nudge();
        async move {
            let mut failed_summaries = HashSet::new();
            loop {
                wake.notified().await;
                // Created before the batch starts, so an interrupt at any
                // point during it counts.
                let interrupted = pause.notified();
                let provider = llm();
                let batch = async {
                    // Analyses first: a summary waits for its session's last one.
                    if let Err(e) = process_pending(&db, provider.as_ref(), &on_ready).await {
                        tracing::error!(error = %e, "analysis worker error");
                    }
                    if let Err(e) = process_summaries(
                        &db,
                        provider.as_ref(),
                        &mut failed_summaries,
                        &on_summary,
                    )
                    .await
                    {
                        tracing::error!(error = %e, "summary worker error");
                    }
                };
                // Rust note: `select!` races the two futures and drops the
                // loser, like `Promise.race` that also cancels the slower one.
                tokio::select! {
                    () = batch => {}
                    () = interrupted => tracing::debug!("analysis paused: a turn started"),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use async_trait::async_trait;

    use super::*;
    use crate::db::messages::{NewMessage, Role};
    use crate::db::sessions;
    use crate::error::AppError;
    use crate::llm::stub::StubLlm;
    use crate::llm::{ChatRequest, ChatStream, ModelInfo};

    async fn pending_message(pool: &SqlitePool, session_id: &str, text: &str) -> String {
        messages::append(
            pool,
            NewMessage {
                analysis_status: AnalysisStatus::Pending,
                ..NewMessage::text(session_id, Role::User, text)
            },
        )
        .await
        .unwrap()
        .id
    }

    /// Returns a correction for "she don't" and fails on "boom".
    struct FakeLlm;

    #[async_trait]
    impl LlmProvider for FakeLlm {
        fn id(&self) -> &'static str {
            "fake"
        }
        async fn list_models(&self) -> AppResult<Vec<ModelInfo>> {
            Ok(vec![])
        }
        async fn chat_stream(&self, _req: ChatRequest) -> AppResult<ChatStream> {
            unimplemented!()
        }
        async fn chat_json(
            &self,
            req: ChatRequest,
            _schema: serde_json::Value,
        ) -> AppResult<serde_json::Value> {
            let user = &req.messages.last().unwrap().content;
            if user.contains("boom") {
                return Err(AppError::Engine {
                    engine: "fake".into(),
                    message: "model crashed".into(),
                });
            }
            Ok(serde_json::json!({
                "corrections": [{
                    "kind": "grammar", "original": "she don't", "suggestion": "she doesn't",
                    "explanation": "Use 'doesn't' with she.", "severity": 2,
                    "pattern_key": "third_person_s", "pattern_description": "x"
                }]
            }))
        }
    }

    #[tokio::test]
    async fn processes_pending_in_order_and_reports_each() {
        let (pool, s) = sessions::tests::setup().await;
        let a = pending_message(&pool, &s.id, "she don't like it").await;
        let b = pending_message(&pool, &s.id, "boom").await;
        // Not pending: must be left alone.
        messages::append(&pool, NewMessage::text(&s.id, Role::User, "typed"))
            .await
            .unwrap();

        let events = Mutex::new(Vec::new());
        let n = process_pending(&pool, &FakeLlm, &|e| events.lock().unwrap().push(e))
            .await
            .unwrap();
        assert_eq!(n, 2);

        let events = events.into_inner().unwrap();
        assert_eq!(
            events,
            [
                AnalysisReady {
                    message_id: a.clone(),
                    session_id: s.id.clone(),
                    status: AnalysisStatus::Done,
                },
                AnalysisReady {
                    message_id: b.clone(),
                    session_id: s.id.clone(),
                    status: AnalysisStatus::Failed,
                },
            ]
        );
        assert_eq!(
            repo::corrections_for_message(&pool, &a)
                .await
                .unwrap()
                .len(),
            1
        );

        let statuses: Vec<AnalysisStatus> = messages::list(&pool, &s.id)
            .await
            .unwrap()
            .into_iter()
            .map(|m| m.analysis_status)
            .collect();
        assert_eq!(
            statuses,
            [
                AnalysisStatus::Done,
                AnalysisStatus::Failed,
                AnalysisStatus::None
            ]
        );

        // Nothing left to do.
        assert_eq!(process_pending(&pool, &FakeLlm, &|_| {}).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn stub_llm_gives_an_empty_but_done_analysis() {
        let (pool, s) = sessions::tests::setup().await;
        let id = pending_message(&pool, &s.id, "hello").await;
        analyze_message(&pool, &StubLlm, &id).await.unwrap();
        let m = messages::list(&pool, &s.id).await.unwrap().remove(0);
        assert_eq!(m.analysis_status, AnalysisStatus::Done);
    }

    #[tokio::test]
    async fn worker_runs_at_start_and_on_nudge() {
        let (pool, s) = sessions::tests::setup().await;
        let first = pending_message(&pool, &s.id, "she don't").await;

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let worker = AnalysisWorker::default();
        tokio::spawn(worker.run(
            pool.clone(),
            || Arc::new(FakeLlm) as Arc<dyn LlmProvider>,
            move |e| {
                let _ = tx.send(e);
            },
            |_| {},
        ));
        // Startup recovery: the leftover pending message is processed.
        let e = rx.recv().await.unwrap();
        assert_eq!((e.message_id, e.status), (first, AnalysisStatus::Done));

        let second = pending_message(&pool, &s.id, "she don't again").await;
        worker.nudge();
        let e = rx.recv().await.unwrap();
        assert_eq!(e.message_id, second);
    }

    /// Hangs on its first `chat_json` call, then answers like `FakeLlm`.
    #[derive(Default)]
    struct HangsOnceLlm {
        calls: std::sync::atomic::AtomicUsize,
    }

    #[async_trait]
    impl LlmProvider for HangsOnceLlm {
        fn id(&self) -> &'static str {
            "hangs-once"
        }
        async fn list_models(&self) -> AppResult<Vec<ModelInfo>> {
            Ok(vec![])
        }
        async fn chat_stream(&self, _req: ChatRequest) -> AppResult<ChatStream> {
            unimplemented!()
        }
        async fn chat_json(
            &self,
            req: ChatRequest,
            schema: serde_json::Value,
        ) -> AppResult<serde_json::Value> {
            let call = self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if call == 0 {
                std::future::pending::<()>().await;
            }
            FakeLlm.chat_json(req, schema).await
        }
    }

    #[tokio::test]
    async fn a_turn_interrupts_a_stuck_analysis_and_it_is_redone_later() {
        let (pool, s) = sessions::tests::setup().await;
        let id = pending_message(&pool, &s.id, "she don't").await;

        let llm = Arc::new(HangsOnceLlm::default());
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let worker = AnalysisWorker::default();
        let for_worker = llm.clone();
        tokio::spawn(worker.run(
            pool.clone(),
            move || for_worker.clone() as Arc<dyn LlmProvider>,
            move |e| {
                let _ = tx.send(e);
            },
            |_| {},
        ));
        // Wait until the first analysis is stuck inside the model.
        while llm.calls.load(std::sync::atomic::Ordering::SeqCst) == 0 {
            tokio::task::yield_now().await;
        }
        worker.begin_turn(); // the learner's next turn starts
        let m = messages::list(&pool, &s.id).await.unwrap().remove(0);
        assert_eq!(m.analysis_status, AnalysisStatus::Pending, "kept for later");

        worker.nudge(); // the turn finished
        let e = rx.recv().await.unwrap();
        assert_eq!((e.message_id, e.status), (id, AnalysisStatus::Done));
        assert_eq!(llm.calls.load(std::sync::atomic::Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn interrupting_an_idle_worker_does_nothing() {
        let (pool, s) = sessions::tests::setup().await;
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let worker = AnalysisWorker::default();
        tokio::spawn(worker.run(
            pool.clone(),
            || Arc::new(FakeLlm) as Arc<dyn LlmProvider>,
            move |e| {
                let _ = tx.send(e);
            },
            |_| {},
        ));
        worker.begin_turn();
        let id = pending_message(&pool, &s.id, "she don't").await;
        worker.nudge();
        let e = rx.recv().await.unwrap();
        assert_eq!(e.message_id, id, "no stored interrupt cancelled this batch");
    }

    #[tokio::test]
    async fn run_first_pauses_the_analysis_and_it_is_redone_after() {
        let (pool, s) = sessions::tests::setup().await;
        let id = pending_message(&pool, &s.id, "she don't").await;
        let llm = Arc::new(HangsOnceLlm::default());
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let worker = AnalysisWorker::default();
        let for_worker = llm.clone();
        tokio::spawn(worker.run(
            pool.clone(),
            move || for_worker.clone() as Arc<dyn LlmProvider>,
            move |e| {
                let _ = tx.send(e);
            },
            |_| {},
        ));
        while llm.calls.load(std::sync::atomic::Ordering::SeqCst) == 0 {
            tokio::task::yield_now().await;
        }
        assert_eq!(worker.run_first(async { 42 }).await, Some(42));
        // No nudge here: `run_first` restarts the analysis itself.
        let e = rx.recv().await.unwrap();
        assert_eq!((e.message_id, e.status), (id, AnalysisStatus::Done));
    }

    #[tokio::test]
    async fn a_turn_drops_a_run_first_request() {
        let worker = AnalysisWorker::default();
        let turn = worker.clone();
        let (result, ()) =
            tokio::join!(worker.run_first(std::future::pending::<()>()), async move {
                turn.begin_turn()
            });
        assert_eq!(result, None);
        // An earlier turn doesn't cancel the next request.
        assert_eq!(worker.run_first(async { 1 }).await, Some(1));
    }

    /// Full pipeline against local Ollama: pending message → worker → DB rows.
    /// `YAPPA_TEST_MODEL=ornith:9b cargo test live_worker -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_worker() {
        use crate::db::{connect_in_memory, profiles};
        use crate::llm::ollama::OllamaProvider;

        let model = std::env::var("YAPPA_TEST_MODEL").unwrap_or_else(|_| "ornith:9b".into());
        let pool = connect_in_memory().await.unwrap();
        let profile = profiles::ensure_default(&pool).await.unwrap();
        let s = sessions::create(
            &pool,
            sessions::NewSession {
                profile_id: &profile.id,
                target_lang: "en",
                llm_provider: "ollama",
                llm_model: &model,
            },
        )
        .await
        .unwrap();
        messages::append(
            &pool,
            NewMessage::text(&s.id, Role::Tutor, "What did you do yesterday?"),
        )
        .await
        .unwrap();
        let id = pending_message(
            &pool,
            &s.id,
            "Yesterday I go to the cinema and she don't like the film.",
        )
        .await;

        let llm = OllamaProvider::new("http://localhost:11434").unwrap();
        let events = Mutex::new(Vec::new());
        process_pending(&pool, &llm, &|e| events.lock().unwrap().push(e))
            .await
            .unwrap();
        let events = events.into_inner().unwrap();
        assert_eq!(events[0].status, AnalysisStatus::Done, "{events:?}");

        let rows = repo::corrections_for_message(&pool, &id).await.unwrap();
        for r in &rows {
            println!(
                "{:?} {} -> {} [{}] {}",
                r.pattern_key, r.original, r.suggestion, r.severity, r.explanation
            );
        }
        assert!(!rows.is_empty());
        let patterns = repo::known_patterns(&pool, &profile.id, "en")
            .await
            .unwrap();
        println!("patterns: {patterns:?}");
    }
}
