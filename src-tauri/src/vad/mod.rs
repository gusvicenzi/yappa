//! Voice activity detection (M5): is the learner speaking right now?
//!
//! Audio flows like this, on a dedicated thread per listening session:
//! mic chunks (device rate) → `StreamResampler` (16 kHz) → 512-sample frames
//! → `SpeechModel` (Silero, a speech probability per 32 ms frame)
//! → `VadMachine` (thresholds + timers) → `VadEvent::SpeechStart / SpeechEnd`.
//!
//! The model is a plain trait so tests can use `StubVad` (an energy gate)
//! instead of ONNX Runtime.

pub mod silero;
#[cfg(test)]
pub mod stub;

use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::audio::resample::{StreamResampler, WHISPER_SAMPLE_RATE};
use crate::error::AppResult;

/// Silero works on 512-sample frames at 16 kHz (32 ms).
pub const FRAME_SAMPLES: usize = 512;
pub const FRAME_MS: u32 = (FRAME_SAMPLES as u32 * 1000) / WHISPER_SAMPLE_RATE;

/// Model catalog id of the Silero VAD model (`models::registry`).
pub const SILERO_MODEL_ID: &str = "silero-vad";

/// Gives the probability (0..=1) that a frame contains speech. Models keep
/// state between frames (Silero is recurrent), so frames must arrive in order.
///
/// Rust note: only `Send` (movable to another thread), not `Sync`: one
/// thread owns the model, like an object that never leaves its worker.
pub trait SpeechModel: Send {
    fn probability(&mut self, frame: &[f32]) -> AppResult<f32>;
}

/// Tunable thresholds (the `vad` settings section).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct VadSettings {
    /// Probability at which speech may start.
    pub start_threshold: f32,
    /// Probability under which a frame counts as silence while speaking.
    /// Lower than `start_threshold` (hysteresis) so short dips don't end speech.
    pub end_threshold: f32,
    /// Speech must last this long before it counts (filters clicks and coughs).
    pub min_speech_ms: u32,
    /// Silence this long after speech ends the utterance.
    pub end_silence_ms: u32,
    /// An utterance ends after this long even without a pause, so voices
    /// or steady noise in the room can't keep the turn open forever.
    pub max_speech_ms: u32,
    /// Hands-free mode (M5.2): listen continuously and end each turn when
    /// the learner stops talking. Push-to-talk is used when off.
    pub hands_free: bool,
    /// Barge-in (M5.3, hands-free only): talking over the tutor stops its
    /// voice and starts a new turn. Off = the mic ignores the tutor's reply.
    pub barge_in: bool,
    /// Stricter start rule while the tutor is speaking: its own voice
    /// coming back through the mic (echo) must not count as the learner.
    pub barge_in_threshold: f32,
    /// Hold-off: speech must last this long over the tutor to interrupt.
    pub barge_in_ms: u32,
}

impl Default for VadSettings {
    fn default() -> Self {
        Self {
            start_threshold: 0.5,
            end_threshold: 0.35,
            min_speech_ms: 250,
            end_silence_ms: 900,
            max_speech_ms: 30_000,
            hands_free: false,
            barge_in: true,
            barge_in_threshold: 0.85,
            // M7.5: with echo cancellation the leftover echo peaked at 0.75
            // and never passed 0.85 after the warm-up, so the hold-off only
            // costs latency; 320 ms keeps a margin over a single word.
            barge_in_ms: 320,
        }
    }
}

impl VadSettings {
    /// Clamp values from the UI/DB into a usable range.
    pub fn sanitized(&self) -> Self {
        let start = self.start_threshold.clamp(0.05, 0.99);
        Self {
            start_threshold: start,
            end_threshold: self.end_threshold.clamp(0.01, start),
            min_speech_ms: self.min_speech_ms.clamp(FRAME_MS, 2_000),
            end_silence_ms: self.end_silence_ms.clamp(200, 5_000),
            max_speech_ms: self.max_speech_ms.clamp(5_000, 120_000),
            hands_free: self.hands_free,
            barge_in: self.barge_in,
            barge_in_threshold: self.barge_in_threshold.clamp(start, 0.99),
            barge_in_ms: self.barge_in_ms.clamp(FRAME_MS, 2_000),
        }
    }
}

/// How to listen to the next frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listen {
    /// The usual thresholds.
    Normal,
    /// The tutor is talking: speech must pass the barge-in rule.
    OverTutor,
    /// The tutor is talking and barge-in is off: everything is silence.
    Muted,
}

/// How long the tutor's voice still counts after playback ends: the output
/// buffer, the room's reverb and the mic's own buffer all lag behind.
pub const ECHO_TAIL: Duration = Duration::from_millis(500);

/// Picks the `Listen` mode per chunk from whether the tutor is talking.
#[derive(Debug)]
pub struct ListenMode {
    /// What to do while the tutor talks: `OverTutor` (barge-in) or `Muted`.
    over_tutor: Listen,
    last_tutor: Option<Instant>,
}

impl ListenMode {
    /// `barge_in`: the setting. `loud_echo`: the tutor plays through the
    /// computer's own speakers with no echo cancellation (callers pass
    /// `open_speakers && !echo_cancelled`), so the mic hears it as clearly
    /// as the learner and no threshold tells them apart. Barge-in is off
    /// there.
    pub fn new(barge_in: bool, loud_echo: bool) -> Self {
        Self {
            over_tutor: if barge_in && !loud_echo {
                Listen::OverTutor
            } else {
                Listen::Muted
            },
            last_tutor: None,
        }
    }

    /// `next_settling` with nothing to wait for (tests).
    #[cfg(test)]
    pub fn next(&mut self, tutor_speaking: bool, now: Instant) -> Listen {
        self.next_settling(tutor_speaking, true, now)
    }

    /// Like `next`, for an echo canceller that may still be adapting:
    /// until `settled`, the tutor's leftover echo can pass for speech, so
    /// the mic is muted over the tutor instead of using the barge-in rule.
    pub fn next_settling(&mut self, tutor_speaking: bool, settled: bool, now: Instant) -> Listen {
        if tutor_speaking {
            self.last_tutor = Some(now);
        }
        match self.last_tutor {
            Some(t) if now.duration_since(t) < ECHO_TAIL => {
                if settled {
                    self.over_tutor
                } else {
                    Listen::Muted
                }
            }
            _ => Listen::Normal,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum VadEvent {
    SpeechStart,
    SpeechEnd,
}

/// Speech/silence state machine with hysteresis and timers.
#[derive(Debug)]
pub struct VadMachine {
    cfg: VadSettings,
    speaking: bool,
    /// Milliseconds of consecutive frames supporting a state change.
    run_ms: u32,
    /// Milliseconds since the current utterance started.
    speech_ms: u32,
}

impl VadMachine {
    pub fn new(cfg: &VadSettings) -> Self {
        Self {
            cfg: cfg.sanitized(),
            speaking: false,
            run_ms: 0,
            speech_ms: 0,
        }
    }

    #[cfg(test)]
    pub fn speaking(&self) -> bool {
        self.speaking
    }

    /// Feed one frame's probability; returns an event when the state flips.
    pub fn update(&mut self, prob: f32, mode: Listen) -> Option<VadEvent> {
        let prob = if mode == Listen::Muted { 0.0 } else { prob };
        let (start_threshold, min_speech_ms) = match mode {
            Listen::OverTutor => (self.cfg.barge_in_threshold, self.cfg.barge_in_ms),
            _ => (self.cfg.start_threshold, self.cfg.min_speech_ms),
        };
        if self.speaking {
            self.speech_ms += FRAME_MS;
            if self.speech_ms >= self.cfg.max_speech_ms {
                tracing::debug!(ms = self.speech_ms, "utterance cut at the maximum length");
                self.speaking = false;
                self.run_ms = 0;
                return Some(VadEvent::SpeechEnd);
            }
            if prob < self.cfg.end_threshold {
                self.run_ms += FRAME_MS;
                if self.run_ms >= self.cfg.end_silence_ms {
                    self.speaking = false;
                    self.run_ms = 0;
                    return Some(VadEvent::SpeechEnd);
                }
            } else {
                self.run_ms = 0;
            }
        } else if prob >= start_threshold {
            self.run_ms += FRAME_MS;
            if self.run_ms >= min_speech_ms {
                self.speaking = true;
                self.run_ms = 0;
                self.speech_ms = 0;
                return Some(VadEvent::SpeechStart);
            }
        } else {
            self.run_ms = 0;
        }
        None
    }
}

/// Turns a stream of mic chunks at any rate into VAD events.
pub struct Detector {
    model: Box<dyn SpeechModel>,
    resampler: StreamResampler,
    pending: Vec<f32>,
    machine: VadMachine,
}

impl Detector {
    pub fn new(model: Box<dyn SpeechModel>, device_rate: u32, cfg: &VadSettings) -> Self {
        Self {
            model,
            resampler: StreamResampler::new(device_rate, WHISPER_SAMPLE_RATE),
            pending: Vec::with_capacity(FRAME_SAMPLES * 2),
            machine: VadMachine::new(cfg),
        }
    }

    /// Feed mono samples at the device rate; returns events in order. The
    /// model runs in every mode, so its state stays continuous.
    pub fn push(&mut self, samples: &[f32], mode: Listen) -> AppResult<Vec<VadEvent>> {
        self.resampler.process(samples, &mut self.pending);
        let mut events = Vec::new();
        let mut used = 0;
        while self.pending.len() - used >= FRAME_SAMPLES {
            let frame = &self.pending[used..used + FRAME_SAMPLES];
            used += FRAME_SAMPLES;
            let prob = self.model.probability(frame)?;
            events.extend(self.machine.update(prob, mode));
        }
        self.pending.drain(..used);
        Ok(events)
    }
}

/// Run a detector on its own thread until `chunks` closes (the recording
/// stopped). `mode` is checked per chunk; `on_event` is called from that
/// thread.
pub fn spawn_listener(
    make_model: impl FnOnce() -> AppResult<Box<dyn SpeechModel>> + Send + 'static,
    device_rate: u32,
    cfg: VadSettings,
    chunks: mpsc::Receiver<Vec<f32>>,
    mut mode: impl FnMut() -> Listen + Send + 'static,
    mut on_event: impl FnMut(VadEvent) + Send + 'static,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("yappa-vad".into())
        .spawn(move || {
            // Load the model here, off the command's thread (~tens of ms).
            let model = match make_model() {
                Ok(m) => m,
                Err(e) => {
                    tracing::warn!(error = %e, "voice detection unavailable");
                    return;
                }
            };
            let mut detector = Detector::new(model, device_rate, &cfg);
            // `recv` returns Err once every sender is dropped (mic closed).
            while let Ok(chunk) = chunks.recv() {
                match detector.push(&chunk, mode()) {
                    Ok(events) => events.into_iter().for_each(&mut on_event),
                    Err(e) => {
                        tracing::warn!(error = %e, "voice detection failed");
                        return;
                    }
                }
            }
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use stub::StubVad;

    fn feed(m: &mut VadMachine, prob: f32, frames: usize) -> Vec<VadEvent> {
        feed_as(m, prob, frames, Listen::Normal)
    }

    fn feed_as(m: &mut VadMachine, prob: f32, frames: usize, mode: Listen) -> Vec<VadEvent> {
        (0..frames).filter_map(|_| m.update(prob, mode)).collect()
    }

    #[test]
    fn talking_over_the_tutor_needs_the_barge_in_rule() {
        let cfg = VadSettings::default(); // 0.85 for 320 ms over the tutor
        let mut m = VadMachine::new(&cfg);
        // Echo-like 0.7 would start normal speech, but not over the tutor.
        assert!(feed_as(&mut m, 0.7, 50, Listen::OverTutor).is_empty());
        // 9 frames = 288 ms of clear speech: still held off.
        assert!(feed_as(&mut m, 0.95, 9, Listen::OverTutor).is_empty());
        assert_eq!(
            feed_as(&mut m, 0.95, 1, Listen::OverTutor),
            vec![VadEvent::SpeechStart]
        );

        let mut muted = VadMachine::new(&cfg);
        assert!(feed_as(&mut muted, 1.0, 100, Listen::Muted).is_empty());
    }

    #[test]
    fn listen_mode_covers_the_echo_tail() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut m = ListenMode::new(true, false);
        assert_eq!(m.next(false, ms(0)), Listen::Normal);
        assert_eq!(m.next(true, ms(10)), Listen::OverTutor);
        // Playback ended, but its echo is still in the room.
        assert_eq!(m.next(false, ms(400)), Listen::OverTutor);
        assert_eq!(m.next(false, ms(510)), Listen::Normal);
    }

    #[test]
    fn open_speakers_or_no_barge_in_mute_the_tutor() {
        let now = Instant::now();
        assert_eq!(ListenMode::new(true, true).next(true, now), Listen::Muted);
        assert_eq!(ListenMode::new(false, false).next(true, now), Listen::Muted);
        assert_eq!(
            ListenMode::new(false, true).next(false, now),
            Listen::Normal
        );
    }

    #[test]
    fn echo_cancelled_speakers_allow_barge_in() {
        let now = Instant::now();
        let mode = |barge_in, open_speakers: bool, echo_cancelled: bool| {
            ListenMode::new(barge_in, open_speakers && !echo_cancelled).next(true, now)
        };
        assert_eq!(mode(true, true, true), Listen::OverTutor);
        assert_eq!(mode(true, true, false), Listen::Muted, "the fallback");
        assert_eq!(mode(false, true, true), Listen::Muted, "barge-in off");
        assert_eq!(mode(true, false, false), Listen::OverTutor, "headphones");
    }

    #[test]
    fn an_unsettled_canceller_mutes_the_tutor() {
        let now = Instant::now();
        let mut m = ListenMode::new(true, false);
        assert_eq!(m.next_settling(true, false, now), Listen::Muted);
        assert_eq!(m.next_settling(true, true, now), Listen::OverTutor);
        assert_eq!(
            m.next_settling(false, false, now + ECHO_TAIL),
            Listen::Normal,
            "the learner is always heard when the tutor is quiet"
        );
    }

    #[test]
    fn machine_needs_min_speech_and_end_silence() {
        let cfg = VadSettings::default(); // 250 ms start, 900 ms end, 32 ms frames
        let mut m = VadMachine::new(&cfg);
        // 7 frames = 224 ms: not enough.
        assert!(feed(&mut m, 0.9, 7).is_empty());
        assert!(feed(&mut m, 0.1, 1).is_empty(), "a dip resets the run");
        assert!(feed(&mut m, 0.9, 7).is_empty());
        assert_eq!(feed(&mut m, 0.9, 1), vec![VadEvent::SpeechStart]);
        assert!(m.speaking());

        // Hysteresis: 0.4 is below start but above end, so still speech.
        assert!(feed(&mut m, 0.4, 100).is_empty());
        // 28 frames = 896 ms of silence: not yet.
        assert!(feed(&mut m, 0.1, 28).is_empty());
        assert!(
            feed(&mut m, 0.6, 1).is_empty(),
            "speech resets the silence run"
        );
        assert!(feed(&mut m, 0.1, 28).is_empty());
        assert_eq!(feed(&mut m, 0.1, 1), vec![VadEvent::SpeechEnd]);
        assert!(!m.speaking());
    }

    #[test]
    fn endless_noise_still_ends_the_utterance() {
        let cfg = VadSettings::default(); // 30 s maximum, 32 ms frames
        let mut m = VadMachine::new(&cfg);
        assert_eq!(feed(&mut m, 0.9, 8), vec![VadEvent::SpeechStart]);
        // Background voices never dip under the end threshold.
        let frames = cfg.max_speech_ms.div_ceil(FRAME_MS) as usize;
        assert!(feed(&mut m, 0.6, frames - 1).is_empty());
        assert_eq!(feed(&mut m, 0.6, 1), vec![VadEvent::SpeechEnd]);
        // The next utterance gets its own full length.
        assert_eq!(feed(&mut m, 0.9, 8), vec![VadEvent::SpeechStart]);
        assert!(feed(&mut m, 0.6, frames - 1).is_empty());
    }

    #[test]
    fn settings_are_clamped() {
        let s = VadSettings {
            start_threshold: 2.0,
            end_threshold: 0.995,
            min_speech_ms: 0,
            end_silence_ms: 0,
            max_speech_ms: 0,
            hands_free: true,
            barge_in: true,
            barge_in_threshold: 0.1,
            barge_in_ms: 10_000,
        }
        .sanitized();
        assert_eq!(s.start_threshold, 0.99);
        assert!(s.end_threshold <= s.start_threshold);
        assert_eq!(s.min_speech_ms, FRAME_MS);
        assert_eq!(s.end_silence_ms, 200);
        assert_eq!(s.max_speech_ms, 5_000);
        assert_eq!(
            s.barge_in_threshold, s.start_threshold,
            "never laxer than normal"
        );
        assert_eq!(s.barge_in_ms, 2_000);
    }

    #[test]
    fn detector_resamples_frames_and_reports_events() {
        let mut d = Detector::new(
            Box::new(StubVad::default()),
            48_000,
            &VadSettings::default(),
        );
        let loud: Vec<f32> = (0..48_000).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        let quiet = vec![0.0f32; 48_000 * 2];
        let mut events = Vec::new();
        // Feed in odd-sized chunks, like a real audio callback.
        for chunk in loud.chunks(441).chain(quiet.chunks(441)) {
            events.extend(d.push(chunk, Listen::Normal).unwrap());
        }
        assert_eq!(events, vec![VadEvent::SpeechStart, VadEvent::SpeechEnd]);

        // Muted (the tutor is talking, barge-in off): loud audio is ignored.
        for chunk in loud.chunks(441) {
            assert!(d.push(chunk, Listen::Muted).unwrap().is_empty());
        }
    }

    #[test]
    fn listener_runs_until_the_channel_closes() {
        let (tx, rx) = mpsc::channel();
        let (ev_tx, ev_rx) = mpsc::channel();
        spawn_listener(
            || Ok(Box::new(StubVad::default())),
            16_000,
            VadSettings::default(),
            rx,
            || Listen::Normal,
            move |e| ev_tx.send(e).unwrap(),
        )
        .unwrap();
        tx.send(vec![0.5f32; 16_000]).unwrap();
        tx.send(vec![0.0f32; 32_000]).unwrap();
        drop(tx);
        let events: Vec<_> = ev_rx.iter().collect(); // ends when the thread exits
        assert_eq!(events, vec![VadEvent::SpeechStart, VadEvent::SpeechEnd]);
    }
}
