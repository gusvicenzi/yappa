//! Speaks the tutor's reply while it streams.
//!
//! ```text
//! LLM deltas ─► SentenceSplitter ─► SpeechTurn::say(sentence)
//!                                        │ unbounded channel
//!                                        ▼
//!                         worker: synthesize(sentence) in order
//!                                        │
//!                                        ▼
//!                         Playback queue (plays while the next
//!                         sentence is being synthesized)
//! ```
//!
//! Each turn has a `CancellationToken`; `Speaker::stop()` (Stop button, or
//! the learner starting to talk) cancels it and silences the speakers.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::audio::playback::{Output, Playback};
use crate::audio::stretch::time_stretch;
use crate::error::AppError;
use crate::tts::{TtsEngine, TtsOptions};
use crate::tutor::sanitize;

/// Where the orchestrator sends finished sentences.
///
/// Rust note: a trait here (instead of the concrete `SpeechTurn`) lets
/// tests pass a simple recorder without any audio.
pub trait SentenceSink: Send + Sync {
    fn say(&self, sentence: &str);
}

pub type ErrorCallback = Arc<dyn Fn(AppError) + Send + Sync>;

/// Owns playback and the speech turn in progress. Lives in `AppState`.
pub struct Speaker {
    playback: Arc<Playback>,
    current: Mutex<Option<CancellationToken>>,
    /// Speech workers still running (they may be synthesizing the next
    /// sentence while nothing plays).
    workers: Arc<AtomicUsize>,
}

impl Speaker {
    pub fn new(playback: Playback) -> Self {
        Self {
            playback: Arc::new(playback),
            current: Mutex::new(None),
            workers: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Start speaking a new reply. Anything still playing from an earlier
    /// turn is stopped first.
    pub fn begin_turn(
        &self,
        tts: Arc<dyn TtsEngine>,
        opts: TtsOptions,
        on_error: ErrorCallback,
    ) -> SpeechTurn {
        self.begin_turn_at_tempo(tts, opts, 1.0, on_error)
    }

    /// Like `begin_turn`, but every synthesized clip is time-stretched to
    /// `tempo` (0.75 = slower, same pitch) before it plays. Used for slow
    /// replays when the engine itself has no speed control.
    pub fn begin_turn_at_tempo(
        &self,
        tts: Arc<dyn TtsEngine>,
        opts: TtsOptions,
        tempo: f32,
        on_error: ErrorCallback,
    ) -> SpeechTurn {
        self.stop();
        let cancel = CancellationToken::new();
        *self.current.lock().unwrap_or_else(|p| p.into_inner()) = Some(cancel.clone());

        let (tx, rx) = mpsc::unbounded_channel::<String>();
        let alive = WorkerAlive::new(self.workers.clone());
        tokio::spawn(speak_worker(
            alive,
            rx,
            Voice { tts, opts, tempo },
            self.playback.clone(),
            cancel,
            on_error,
        ));
        SpeechTurn { tx }
    }

    /// Stop talking now: cancel synthesis and clear queued audio.
    pub fn stop(&self) {
        if let Some(cancel) = self
            .current
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
        {
            cancel.cancel();
        }
        self.playback.stop();
    }

    /// Play through `output` from now on (`None` = back to rodio). Stops
    /// whatever is playing, but not the reply being synthesized: its next
    /// sentences play on the new output.
    pub fn set_output(&self, output: Option<Arc<dyn Output>>) {
        self.playback.set_output(output);
    }

    #[cfg(test)]
    pub fn is_playing(&self) -> bool {
        self.playback.is_playing()
    }

    /// The tutor is talking or about to: audio is queued, or a reply is
    /// still being synthesized (including the gaps between sentences).
    pub fn is_speaking(&self) -> bool {
        self.playback.is_playing() || self.workers.load(Ordering::SeqCst) > 0
    }
}

/// Counts a running speech worker; the count drops when the worker ends,
/// however it ends (Rust's `Drop` runs like a `finally`).
struct WorkerAlive(Arc<AtomicUsize>);

impl WorkerAlive {
    fn new(count: Arc<AtomicUsize>) -> Self {
        count.fetch_add(1, Ordering::SeqCst);
        Self(count)
    }
}

impl Drop for WorkerAlive {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Handle for one reply. Dropping it means "no more sentences"; the worker
/// still finishes speaking what it already received.
pub struct SpeechTurn {
    tx: mpsc::UnboundedSender<String>,
}

impl SentenceSink for SpeechTurn {
    fn say(&self, sentence: &str) {
        let clean = sanitize::plain_text(sentence);
        if !clean.is_empty() {
            let _ = self.tx.send(clean);
        }
    }
}

/// How a speech worker turns text into audio.
struct Voice {
    tts: Arc<dyn TtsEngine>,
    opts: TtsOptions,
    /// Time-stretch applied to each clip (1.0 = none).
    tempo: f32,
}

async fn speak_worker(
    _alive: WorkerAlive,
    mut rx: mpsc::UnboundedReceiver<String>,
    voice: Voice,
    playback: Arc<Playback>,
    cancel: CancellationToken,
    on_error: ErrorCallback,
) {
    let Voice { tts, opts, tempo } = voice;
    loop {
        let sentence = tokio::select! {
            _ = cancel.cancelled() => return,
            next = rx.recv() => match next {
                Some(s) => s,
                None => return, // reply finished and everything was spoken
            },
        };
        let clip = tokio::select! {
            _ = cancel.cancelled() => return,
            clip = tts.synthesize(&sentence, &opts) => clip,
        };
        let clip = match clip {
            // Stretching is plain CPU work, so it runs on the blocking pool
            // (like Whisper) instead of stalling the async runtime.
            Ok(clip) if tempo != 1.0 => {
                tokio::task::spawn_blocking(move || time_stretch(&clip, tempo))
                    .await
                    .map_err(|e| AppError::Engine {
                        engine: "time-stretch".into(),
                        message: e.to_string(),
                    })
            }
            other => other,
        };
        match clip {
            Ok(clip) if !cancel.is_cancelled() => {
                tracing::debug!(
                    audio_ms = clip.duration_ms(),
                    chars = sentence.len(),
                    "sentence synthesized"
                );
                playback.enqueue(clip)
            }
            Ok(_) => return,
            Err(e) => {
                // Report once and give up on this reply; the text is still
                // shown, so a TTS problem never breaks the conversation.
                tracing::warn!(error = %e, "speech synthesis failed");
                on_error(e);
                return;
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::audio::playback::StubOutput;

    /// Collects sentences instead of speaking them.
    #[derive(Default)]
    pub(crate) struct Recorder(pub Mutex<Vec<String>>);

    impl SentenceSink for Recorder {
        fn say(&self, sentence: &str) {
            self.0.lock().unwrap().push(sentence.to_string());
        }
    }

    /// A speaker that plays into a stub, since CI machines may have no audio
    /// device. Queued clips stay "playing" until stopped or finished by hand.
    pub(crate) fn quiet_speaker() -> (Speaker, Arc<StubOutput>) {
        let out = Arc::new(StubOutput::default());
        let playback = Playback::with_output(out.clone(), Arc::new(|_| {}));
        (Speaker::new(playback), out)
    }

    /// Wait until `cond` holds. Fails after 10 s, so slow machines still pass.
    pub(crate) async fn eventually(what: &str, cond: impl Fn() -> bool) {
        for _ in 0..1_000 {
            if cond() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("timed out waiting: {what}");
    }

    #[tokio::test]
    async fn worker_synthesizes_in_order_and_queues_playback() {
        let (speaker, out) = quiet_speaker();
        let errors = Arc::new(Mutex::new(Vec::new()));
        let e2 = errors.clone();
        let turn = speaker.begin_turn(
            Arc::new(crate::tts::stub::StubTts),
            TtsOptions::default(),
            Arc::new(move |e| e2.lock().unwrap().push(e.to_string())),
        );
        turn.say("Hello there.");
        turn.say("How are you?");
        assert!(speaker.is_speaking(), "the worker counts before any audio");
        drop(turn);
        eventually("both clips queued", || out.len() == 2).await;
        assert!(speaker.is_playing());
        speaker.stop();
        assert!(!speaker.is_playing());
        eventually("worker finished", || !speaker.is_speaking()).await;
        assert!(errors.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn worker_reports_the_first_tts_error_once() {
        use crate::tts::{AudioClip, TtsCapabilities, Voice};
        struct Broken;
        #[async_trait::async_trait]
        impl TtsEngine for Broken {
            fn id(&self) -> &'static str {
                "broken"
            }
            fn name(&self) -> &'static str {
                "Broken"
            }
            fn capabilities(&self) -> TtsCapabilities {
                TtsCapabilities { speed: false }
            }
            fn languages(&self) -> &'static [&'static str] {
                &["en"]
            }
            async fn voices(&self, _lang: &str) -> crate::error::AppResult<Vec<Voice>> {
                Ok(vec![])
            }
            async fn synthesize(
                &self,
                _: &str,
                _: &TtsOptions,
            ) -> crate::error::AppResult<AudioClip> {
                Err(AppError::Invalid("no model".into()))
            }
        }
        let (speaker, _out) = quiet_speaker();
        let errors = Arc::new(Mutex::new(Vec::new()));
        let e2 = errors.clone();
        let turn = speaker.begin_turn(
            Arc::new(Broken),
            TtsOptions::default(),
            Arc::new(move |e| e2.lock().unwrap().push(e.to_string())),
        );
        for s in ["One.", "Two.", "Three."] {
            turn.say(s);
        }
        drop(turn);
        eventually("worker finished", || !speaker.is_speaking()).await;
        assert_eq!(errors.lock().unwrap().len(), 1);
        assert!(!speaker.is_playing());
    }

    #[test]
    fn speech_turn_cleans_and_skips_empty_sentences() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let turn = SpeechTurn { tx };
        turn.say("**Great** job! 😄");
        turn.say("  ");
        drop(turn);
        assert_eq!(rx.try_recv().unwrap(), "Great job!");
        assert!(rx.try_recv().is_err());
    }
}
