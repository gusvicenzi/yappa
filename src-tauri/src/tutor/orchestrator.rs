//! Runs one conversation turn: save the learner's message (typed, or
//! transcribed from speech), stream the tutor's reply, save it. Knows
//! nothing about Tauri; events go out through a plain callback so this can
//! be unit-tested with the stub engines.

use std::time::Instant;

use futures::StreamExt;
use serde::Serialize;
use sqlx::SqlitePool;

use crate::audio::capture::Captured;
use crate::audio::resample::{WHISPER_SAMPLE_RATE, resample_mono};
use crate::db::messages::{self, AnalysisStatus, Message, NewMessage, Role};
use crate::db::profiles;
use crate::db::sessions::{self, Session};
use crate::error::{AppError, AppResult};
use crate::llm::{ChatMessage, ChatRequest, ChatRole, LlmProvider};
use crate::settings;
use crate::stt::{SttEngine, Word};
use crate::tutor::language;
use crate::tutor::sentences::SentenceSplitter;
use crate::tutor::speech::SentenceSink;
use crate::tutor::{prompt, sanitize};

/// Longest learner message we accept (characters).
pub const MAX_USER_TEXT: usize = 2_000;

/// How many past messages we send to the model. Keeps prompts small and fast
/// for local models; older context matters little for small talk.
const HISTORY_LIMIT: usize = 30;

/// Tutor replies are 1–3 sentences (prompt v1); this only stops a runaway.
const TUTOR_MAX_TOKENS: u32 = 400;

/// Streamed to the UI during a turn (a tagged union on the TS side:
/// `{ type: "tutorDelta", text: "..." }`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TurnEvent {
    /// Recording stopped; speech is being transcribed.
    Transcribing,
    /// The recording had no recognizable speech; the turn ends here.
    NothingHeard,
    /// The learner's message was saved. `words` is empty for typed text.
    UserMessage { message: Message, words: Vec<Word> },
    /// A chunk of the tutor's reply.
    TutorDelta { text: String },
    /// The full tutor reply was saved.
    TurnDone { message: Message },
}

/// Run a typed turn. `emit` is called for every event, in order.
///
/// Rust note: `impl Fn(TurnEvent)` accepts any closure with that signature,
/// like a `(e: TurnEvent) => void` callback parameter in TS.
pub async fn text_turn(
    db: &SqlitePool,
    llm: &dyn LlmProvider,
    session_id: &str,
    text: &str,
    speech: Option<&dyn SentenceSink>,
    emit: impl Fn(TurnEvent),
) -> AppResult<Message> {
    let text = text.trim();
    if text.is_empty() {
        return Err(AppError::Invalid("message is empty".into()));
    }
    if text.chars().count() > MAX_USER_TEXT {
        return Err(AppError::Invalid(format!(
            "message is too long (max {MAX_USER_TEXT} characters)"
        )));
    }
    let session = sessions::get(db, session_id).await?;
    resume(db, &session).await?;

    // `Pending` queues it for correction analysis (run after the turn).
    let user_msg = messages::append(
        db,
        NewMessage {
            analysis_status: AnalysisStatus::Pending,
            ..NewMessage::text(session_id, Role::User, text)
        },
    )
    .await?;
    emit(TurnEvent::UserMessage {
        message: user_msg,
        words: vec![],
    });
    stream_reply(db, llm, &session, speech, &emit).await
}

/// The STT engine plus the model it should use for this turn.
///
/// Rust note: `Copy` on a struct of references makes passing it around as
/// cheap and implicit as passing the two references themselves.
#[derive(Clone, Copy)]
pub struct Transcriber<'a> {
    pub engine: &'a dyn SttEngine,
    /// Catalog id from `stt::resolve_model` for the session's language.
    pub model: &'a str,
}

/// Run a spoken turn from a finished recording. Returns `None` when no
/// speech was recognized (nothing is saved in that case).
pub async fn voice_turn(
    db: &SqlitePool,
    llm: &dyn LlmProvider,
    stt: Transcriber<'_>,
    session_id: &str,
    audio: Captured,
    speech: Option<&dyn SentenceSink>,
    emit: impl Fn(TurnEvent),
) -> AppResult<Option<Message>> {
    let session = sessions::get(db, session_id).await?;
    let lang = language::require(&session.target_lang)?;
    emit(TurnEvent::Transcribing);

    let started = Instant::now();
    let pcm = resample_mono(&audio.samples, audio.sample_rate, WHISPER_SAMPLE_RATE)?;
    // Whisper takes "pt", not "pt-BR". The language is always forced:
    // auto-detect hears accented speech as English.
    let transcript = stt
        .engine
        .transcribe(pcm, lang.whisper_lang, stt.model)
        .await?;
    let stt_ms = started.elapsed().as_millis() as i64;
    tracing::debug!(audio_ms = audio.duration_ms(), stt_ms, "speech transcribed");

    let text = transcript.text.trim();
    if text.is_empty() {
        emit(TurnEvent::NothingHeard);
        return Ok(None);
    }

    // Only now that something will be saved: hearing nothing leaves an
    // ended session (and its summary) alone.
    resume(db, &session).await?;

    // For a spoken user message, `latency_ms` is the transcription time.
    let user_msg = messages::append(
        db,
        NewMessage {
            stt_engine: Some(stt.engine.id()),
            stt_avg_confidence: Some(transcript.avg_confidence as f64),
            latency_ms: Some(stt_ms),
            analysis_status: AnalysisStatus::Pending,
            ..NewMessage::text(session_id, Role::User, text)
        },
    )
    .await?;
    messages::add_words(db, &user_msg.id, &transcript.words).await?;
    emit(TurnEvent::UserMessage {
        message: user_msg,
        words: transcript.words,
    });

    stream_reply(db, llm, &session, speech, &emit)
        .await
        .map(Some)
}

/// A new message in an ended session continues it: the session is reopened
/// and its summary is rewritten the next time it ends.
async fn resume(db: &SqlitePool, session: &Session) -> AppResult<()> {
    if session.ended_at.is_some() {
        sessions::reopen(db, &session.id).await?;
    }
    Ok(())
}

/// Send the conversation so far to the LLM, stream the reply to `emit`
/// (and, sentence by sentence, to `speech`), and save it.
async fn stream_reply(
    db: &SqlitePool,
    llm: &dyn LlmProvider,
    session: &Session,
    speech: Option<&dyn SentenceSink>,
    emit: &impl Fn(TurnEvent),
) -> AppResult<Message> {
    // The session's language and its level, even if the learner has since
    // switched the active language.
    let profile = profiles::for_language(db, &session.profile_id, &session.target_lang).await?;
    let history = messages::list(db, &session.id).await?;
    // Read per reply, so a new creativity level applies to open conversations.
    let temperature = settings::load(db).await?.tutor.temperature();
    let mut chat = vec![ChatMessage {
        role: ChatRole::System,
        content: format!(
            "{}\n\n{}",
            prompt::tutor_system_prompt(&profile)?,
            prompt::opening_section(&session.id)
        ),
    }];
    chat.extend(to_chat_history(&history));

    let started = Instant::now();
    let mut first_token_ms: Option<i64> = None;
    let mut reply = String::new();
    let lang = language::require(&session.target_lang)?;
    let mut splitter = SentenceSplitter::new(&lang);

    let mut stream = llm
        .chat_stream(ChatRequest {
            model: session.llm_model.clone(),
            messages: chat,
            temperature: Some(temperature),
            max_tokens: Some(TUTOR_MAX_TOKENS),
        })
        .await?;
    while let Some(delta) = stream.next().await {
        let delta = delta?;
        first_token_ms.get_or_insert_with(|| started.elapsed().as_millis() as i64);
        reply.push_str(&delta.text);
        if let Some(sink) = speech {
            for sentence in splitter.push(&delta.text) {
                sink.say(&sentence);
            }
        }
        emit(TurnEvent::TutorDelta { text: delta.text });
    }
    if let (Some(sink), Some(rest)) = (speech, splitter.finish()) {
        sink.say(&rest);
    }

    // Streamed deltas are shown raw; the saved (and later spoken) reply is
    // cleaned of any markdown/emojis the model added despite the prompt.
    let reply = sanitize::plain_text(&reply);
    if reply.is_empty() {
        return Err(AppError::Engine {
            engine: llm.id().into(),
            message: "the model returned an empty reply".into(),
        });
    }

    // `latency_ms` = time to the first token: what the learner feels as the
    // tutor's reaction time.
    let mut tutor = NewMessage::text(&session.id, Role::Tutor, &reply);
    tutor.latency_ms = first_token_ms;
    let tutor_msg = messages::append(db, tutor).await?;
    tracing::debug!(
        session_id = %session.id,
        first_token_ms,
        total_ms = started.elapsed().as_millis() as u64,
        prompt = prompt::TUTOR_PROMPT_VERSION,
        "tutor reply saved"
    );
    emit(TurnEvent::TurnDone {
        message: tutor_msg.clone(),
    });
    Ok(tutor_msg)
}

/// The last `HISTORY_LIMIT` user/tutor messages as chat messages.
fn to_chat_history(history: &[Message]) -> Vec<ChatMessage> {
    let start = history.len().saturating_sub(HISTORY_LIMIT);
    history[start..]
        .iter()
        .filter_map(|m| {
            let role = match m.role {
                Role::User => ChatRole::User,
                Role::Tutor => ChatRole::Assistant,
                Role::System => return None,
            };
            Some(ChatMessage {
                role,
                content: m.text.clone(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::db::sessions::tests::setup;
    use crate::llm::stub::{STUB_REPLY, StubLlm};

    #[tokio::test]
    async fn saves_both_messages_and_streams_events() {
        let (pool, s) = setup().await;
        let events = Mutex::new(Vec::new());
        let tutor = text_turn(
            &pool,
            &StubLlm,
            &s.id,
            "  I goes to the park  ",
            None,
            |e| events.lock().unwrap().push(e),
        )
        .await
        .unwrap();

        assert_eq!(tutor.text, STUB_REPLY);
        assert_eq!(tutor.role, Role::Tutor);
        assert!(tutor.latency_ms.is_some());

        let events = events.into_inner().unwrap();
        let TurnEvent::UserMessage { message, words } = &events[0] else {
            panic!("first event should be the user message");
        };
        assert_eq!(message.text, "I goes to the park", "input is trimmed");
        assert!(words.is_empty());
        let streamed: String = events
            .iter()
            .filter_map(|e| match e {
                TurnEvent::TutorDelta { text } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(streamed, STUB_REPLY);
        assert_eq!(events.last(), Some(&TurnEvent::TurnDone { message: tutor }));

        let saved = messages::list(&pool, &s.id).await.unwrap();
        assert_eq!(saved.len(), 2);
    }

    /// Records the system prompt of every request, then answers like `StubLlm`.
    #[derive(Default)]
    struct PromptRecorder(Mutex<Vec<String>>);

    // Rust note: `#[async_trait]` lets a trait have `async fn` methods that
    // work behind `dyn LlmProvider` (it boxes the returned future).
    #[async_trait::async_trait]
    impl LlmProvider for PromptRecorder {
        fn id(&self) -> &'static str {
            "recorder"
        }
        async fn list_models(&self) -> AppResult<Vec<crate::llm::ModelInfo>> {
            StubLlm.list_models().await
        }
        async fn chat_stream(&self, req: ChatRequest) -> AppResult<crate::llm::ChatStream> {
            self.0.lock().unwrap().push(req.messages[0].content.clone());
            StubLlm.chat_stream(req).await
        }
        async fn chat_json(
            &self,
            req: ChatRequest,
            schema: serde_json::Value,
        ) -> AppResult<serde_json::Value> {
            StubLlm.chat_json(req, schema).await
        }
    }

    #[tokio::test]
    async fn prompt_uses_the_session_languages_level() {
        use crate::db::learner_languages;
        let (pool, s) = setup().await; // an "en" session
        profiles::update(&pool, &s.profile_id, "pt", "B2")
            .await
            .unwrap(); // en = B2
        // A test-only second language at A1, made active: the en session
        // must still be prompted at B2.
        learner_languages::add(&pool, &s.profile_id, "es", "A1")
            .await
            .unwrap();
        profiles::set_active_language(&pool, &s.profile_id, "es")
            .await
            .unwrap();

        let llm = PromptRecorder::default();
        text_turn(&pool, &llm, &s.id, "hi", None, |_| {})
            .await
            .unwrap();
        let prompts = llm.0.into_inner().unwrap();
        assert!(prompts[0].contains("level is B2"), "{}", prompts[0]);
        assert!(!prompts[0].contains("A1"));
    }

    #[tokio::test]
    async fn reply_sentences_are_sent_to_speech_in_order() {
        let (pool, s) = setup().await;
        let rec = crate::tutor::speech::tests::Recorder::default();
        text_turn(&pool, &StubLlm, &s.id, "hi", Some(&rec), |_| {})
            .await
            .unwrap();
        assert_eq!(
            *rec.0.lock().unwrap(),
            ["That sounds great!", "What did you do next?"]
        );
    }

    #[tokio::test]
    async fn rejects_empty_text() {
        let (pool, s) = setup().await;
        let err = text_turn(&pool, &StubLlm, &s.id, "   ", None, |_| {}).await;
        assert_eq!(err.unwrap_err().kind(), "invalid");
        assert!(messages::list(&pool, &s.id).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_message_in_an_ended_session_reopens_it() {
        let (pool, s) = setup().await;
        text_turn(&pool, &StubLlm, &s.id, "hello", None, |_| {})
            .await
            .unwrap();
        sessions::end(&pool, &s.id).await.unwrap();
        sessions::set_summary(&pool, &s.id, "Old.").await.unwrap();

        text_turn(&pool, &StubLlm, &s.id, "I'm back", None, |_| {})
            .await
            .unwrap();
        let again = sessions::get(&pool, &s.id).await.unwrap();
        assert_eq!((again.ended_at, again.summary), (None, None));
        assert_eq!(messages::list(&pool, &s.id).await.unwrap().len(), 4);
    }

    /// `YAPPA_TEST_MODEL=<model> cargo test live_openings -- --ignored --nocapture`
    /// prints how a few fresh sessions answer the same greeting.
    #[tokio::test]
    #[ignore = "needs a running Ollama"]
    async fn live_openings() {
        let llm = crate::llm::ollama::OllamaProvider::new("http://localhost:11434").unwrap();
        let model = std::env::var("YAPPA_TEST_MODEL").unwrap_or_else(|_| "ornith:9b".into());
        let pool = crate::db::connect_in_memory().await.unwrap();
        let profile = profiles::ensure_default(&pool).await.unwrap();
        for _ in 0..6 {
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
            let reply = text_turn(&pool, &llm, &s.id, "Hi, good morning.", None, |_| {})
                .await
                .unwrap();
            println!("{}", reply.text);
        }
    }

    /// Full turn against a real local Ollama with the real prompt:
    /// `YAPPA_TEST_MODEL=ornith:9b cargo test live_text_turn -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_text_turn() {
        let model = std::env::var("YAPPA_TEST_MODEL").unwrap_or_else(|_| "ornith:9b".into());
        let pool = crate::db::connect_in_memory().await.unwrap();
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
        let llm = crate::llm::ollama::OllamaProvider::new("http://localhost:11434").unwrap();
        for text in [
            "Hi! Yesterday I goes to the park with my dog.",
            "He name is Max, he very happy.",
        ] {
            let reply = text_turn(&pool, &llm, &s.id, text, None, |_| {})
                .await
                .unwrap();
            println!(
                "> {text}\n< {} ({} ms to first token)",
                reply.text,
                reply.latency_ms.unwrap()
            );
            assert!(reply.text.contains('?'), "should end with a question");
        }
    }

    fn one_second_at(rate: u32) -> Captured {
        Captured {
            samples: vec![0.0; rate as usize],
            sample_rate: rate,
        }
    }

    #[tokio::test]
    async fn voice_turn_saves_transcript_words_and_reply() {
        use crate::stt::stub::StubStt;
        let (pool, s) = setup().await;
        let events = Mutex::new(Vec::new());
        let tutor = voice_turn(
            &pool,
            &StubLlm,
            Transcriber {
                engine: &StubStt,
                model: "stub-model",
            },
            &s.id,
            one_second_at(48_000),
            None,
            |e| events.lock().unwrap().push(e),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(tutor.text, STUB_REPLY);

        let events = events.into_inner().unwrap();
        assert_eq!(events[0], TurnEvent::Transcribing);
        let TurnEvent::UserMessage { message, words } = &events[1] else {
            panic!("expected the transcribed user message");
        };
        assert_eq!(message.text, "I goes to the park");
        assert_eq!(message.stt_engine.as_deref(), Some("stub"));
        assert!(message.stt_avg_confidence.unwrap() > 0.0);
        assert_eq!(words.len(), 5);

        let saved = messages::words_for_session(&pool, &s.id).await.unwrap();
        assert_eq!(saved.len(), 5);
        assert_eq!(saved[1].word, "goes");
        assert_eq!(saved[1].message_id, message.id);
    }

    #[tokio::test]
    async fn voice_turn_with_no_speech_saves_nothing() {
        use crate::stt::{SttEngine, Transcript};
        struct Silent;
        #[async_trait::async_trait]
        impl SttEngine for Silent {
            fn id(&self) -> &'static str {
                "silent"
            }
            async fn transcribe(&self, _: Vec<f32>, _: &str, _: &str) -> AppResult<Transcript> {
                Ok(Transcript {
                    text: "  ".into(),
                    words: vec![],
                    avg_confidence: 0.0,
                })
            }
        }
        let (pool, s) = setup().await;
        sessions::end(&pool, &s.id).await.unwrap();
        let events = Mutex::new(Vec::new());
        let out = voice_turn(
            &pool,
            &StubLlm,
            Transcriber {
                engine: &Silent,
                model: "stub-model",
            },
            &s.id,
            one_second_at(16_000),
            None,
            |e| events.lock().unwrap().push(e),
        )
        .await
        .unwrap();
        assert!(out.is_none());
        assert_eq!(
            events.into_inner().unwrap(),
            [TurnEvent::Transcribing, TurnEvent::NothingHeard]
        );
        assert!(messages::list(&pool, &s.id).await.unwrap().is_empty());
        let still = sessions::get(&pool, &s.id).await.unwrap();
        assert!(still.ended_at.is_some(), "nothing heard: stays ended");
    }

    /// The JFK clip through real Whisper + Ollama:
    /// `YAPPA_WHISPER_MODEL=/path/ggml-tiny.en.bin cargo test live_voice_turn -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_voice_turn() {
        let model = std::env::var("YAPPA_WHISPER_MODEL").expect("set YAPPA_WHISPER_MODEL");
        let llm_model = std::env::var("YAPPA_TEST_MODEL").unwrap_or_else(|_| "ornith:9b".into());
        let wav = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/jfk.wav");
        let samples: Vec<f32> = hound::WavReader::open(wav)
            .unwrap()
            .into_samples::<i16>()
            .map(|s| s.unwrap() as f32 / i16::MAX as f32)
            .collect();
        // Pretend it came from a 48 kHz mic to exercise resampling too.
        let audio = Captured {
            samples: crate::audio::resample::resample_mono(&samples, 16_000, 48_000).unwrap(),
            sample_rate: 48_000,
        };

        let pool = crate::db::connect_in_memory().await.unwrap();
        let profile = profiles::ensure_default(&pool).await.unwrap();
        let s = sessions::create(
            &pool,
            sessions::NewSession {
                profile_id: &profile.id,
                target_lang: "en",
                llm_provider: "ollama",
                llm_model: &llm_model,
            },
        )
        .await
        .unwrap();
        let llm = crate::llm::ollama::OllamaProvider::new("http://localhost:11434").unwrap();
        let stt = crate::stt::whisper::WhisperStt::from_path(std::path::PathBuf::from(model));
        let events = Mutex::new(Vec::new());
        let reply = voice_turn(
            &pool,
            &llm,
            Transcriber {
                engine: &stt,
                model: "live",
            },
            &s.id,
            audio,
            None,
            |e| events.lock().unwrap().push(e),
        )
        .await
        .unwrap()
        .unwrap();
        let heard = events
            .into_inner()
            .unwrap()
            .into_iter()
            .find_map(|e| match e {
                TurnEvent::UserMessage { message, .. } => Some(message),
                _ => None,
            });
        let heard = heard.unwrap();
        println!(
            "heard: {} (conf {:.2}, stt {} ms)\ntutor: {}",
            heard.text,
            heard.stt_avg_confidence.unwrap(),
            heard.latency_ms.unwrap(),
            reply.text
        );
        assert!(heard.text.to_lowercase().contains("your country"));
    }

    /// A real spoken reply (Ollama chat + Phonon + speakers), measuring how
    /// soon the tutor starts talking:
    /// `cargo test live_spoken_turn -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_spoken_turn() {
        use std::sync::Arc;
        use std::time::{Duration, Instant};

        use crate::audio::playback::{Playback, PlaybackState};
        use crate::tts::ollama::{DEFAULT_MODEL, OllamaTts};
        use crate::tts::{TtsEngine, TtsOptions};
        use crate::tutor::speech::Speaker;

        let llm_model = std::env::var("YAPPA_TEST_MODEL").unwrap_or_else(|_| "ornith:9b".into());
        let pool = crate::db::connect_in_memory().await.unwrap();
        let profile = profiles::ensure_default(&pool).await.unwrap();
        let s = sessions::create(
            &pool,
            sessions::NewSession {
                profile_id: &profile.id,
                target_lang: "en",
                llm_provider: "ollama",
                llm_model: &llm_model,
            },
        )
        .await
        .unwrap();
        let llm = crate::llm::ollama::OllamaProvider::new("http://localhost:11434").unwrap();
        // Warm both models so we measure steady-state latency.
        text_turn(&pool, &llm, &s.id, "Hi!", None, |_| {})
            .await
            .unwrap();
        let tts = Arc::new(OllamaTts::new("http://localhost:11434", DEFAULT_MODEL).unwrap());
        tts.synthesize("Warm up.", &TtsOptions::default())
            .await
            .unwrap();

        let started = Instant::now();
        let first_audio = Arc::new(Mutex::new(None::<Duration>));
        let fa = first_audio.clone();
        let idle = Arc::new(tokio::sync::Notify::new());
        let idle2 = idle.clone();
        let speaker = Speaker::new(Playback::new(Arc::new(move |st| match st {
            PlaybackState::Playing => {
                fa.lock().unwrap().get_or_insert(started.elapsed());
            }
            PlaybackState::Idle => idle2.notify_one(),
        })));
        let turn = speaker.begin_turn(tts, TtsOptions::default(), Arc::new(|e| panic!("{e}")));
        let first_token = Mutex::new(None::<Duration>);
        let reply = text_turn(
            &pool,
            &llm,
            &s.id,
            "I goes to the beach last weekend with my friends.",
            Some(&turn),
            |e| {
                if matches!(e, TurnEvent::TutorDelta { .. }) {
                    first_token.lock().unwrap().get_or_insert(started.elapsed());
                }
            },
        )
        .await
        .unwrap();
        let text_done = started.elapsed();
        drop(turn);
        tokio::time::timeout(Duration::from_secs(60), idle.notified())
            .await
            .unwrap();
        println!("tutor: {}", reply.text);
        println!(
            "first token {:?}, first audio {:?}, text done {:?}, speech done {:?}",
            first_token.lock().unwrap().unwrap(),
            first_audio.lock().unwrap().unwrap(),
            text_done,
            started.elapsed()
        );
        assert!(first_audio.lock().unwrap().unwrap() < text_done + Duration::from_secs(2));
    }

    #[test]
    fn history_maps_roles_and_is_capped() {
        let mk = |seq: i64, role: Role| Message {
            id: seq.to_string(),
            session_id: "s".into(),
            seq,
            role,
            text: format!("m{seq}"),
            audio_path: None,
            stt_engine: None,
            stt_avg_confidence: None,
            latency_ms: None,
            analysis_status: crate::db::messages::AnalysisStatus::None,
            created_at: String::new(),
        };
        let msgs: Vec<Message> = (1..=40)
            .map(|i| mk(i, if i % 2 == 1 { Role::User } else { Role::Tutor }))
            .collect();
        let chat = to_chat_history(&msgs);
        assert_eq!(chat.len(), HISTORY_LIMIT);
        assert_eq!(chat[0].content, "m11");
        assert_eq!(chat.last().unwrap().role, ChatRole::Assistant);
    }
}
