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
    /// Hands-free mode (M5.2): listen continuously and end each turn when
    /// the learner stops talking. Push-to-talk is used when off.
    pub hands_free: bool,
}

impl Default for VadSettings {
    fn default() -> Self {
        Self {
            start_threshold: 0.5,
            end_threshold: 0.35,
            min_speech_ms: 250,
            end_silence_ms: 900,
            hands_free: false,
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
            hands_free: self.hands_free,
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
}

impl VadMachine {
    pub fn new(cfg: &VadSettings) -> Self {
        Self {
            cfg: cfg.sanitized(),
            speaking: false,
            run_ms: 0,
        }
    }

    #[cfg(test)]
    pub fn speaking(&self) -> bool {
        self.speaking
    }

    /// Feed one frame's probability; returns an event when the state flips.
    pub fn update(&mut self, prob: f32) -> Option<VadEvent> {
        if self.speaking {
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
        } else if prob >= self.cfg.start_threshold {
            self.run_ms += FRAME_MS;
            if self.run_ms >= self.cfg.min_speech_ms {
                self.speaking = true;
                self.run_ms = 0;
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

    /// Feed mono samples at the device rate; returns events in order.
    /// While `muted` (e.g. the tutor is talking), every frame counts as
    /// silence, but the model still runs so its state stays continuous.
    pub fn push(&mut self, samples: &[f32], muted: bool) -> AppResult<Vec<VadEvent>> {
        self.resampler.process(samples, &mut self.pending);
        let mut events = Vec::new();
        let mut used = 0;
        while self.pending.len() - used >= FRAME_SAMPLES {
            let frame = &self.pending[used..used + FRAME_SAMPLES];
            used += FRAME_SAMPLES;
            let prob = self.model.probability(frame)?;
            events.extend(self.machine.update(if muted { 0.0 } else { prob }));
        }
        self.pending.drain(..used);
        Ok(events)
    }
}

/// Run a detector on its own thread until `chunks` closes (the recording
/// stopped). `muted` is checked per chunk; `on_event` is called from that
/// thread.
pub fn spawn_listener(
    make_model: impl FnOnce() -> AppResult<Box<dyn SpeechModel>> + Send + 'static,
    device_rate: u32,
    cfg: VadSettings,
    chunks: mpsc::Receiver<Vec<f32>>,
    muted: impl Fn() -> bool + Send + 'static,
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
                match detector.push(&chunk, muted()) {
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
        (0..frames).filter_map(|_| m.update(prob)).collect()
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
    fn settings_are_clamped() {
        let s = VadSettings {
            start_threshold: 2.0,
            end_threshold: 0.995,
            min_speech_ms: 0,
            end_silence_ms: 0,
            hands_free: true,
        }
        .sanitized();
        assert_eq!(s.start_threshold, 0.99);
        assert!(s.end_threshold <= s.start_threshold);
        assert_eq!(s.min_speech_ms, FRAME_MS);
        assert_eq!(s.end_silence_ms, 200);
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
            events.extend(d.push(chunk, false).unwrap());
        }
        assert_eq!(events, vec![VadEvent::SpeechStart, VadEvent::SpeechEnd]);

        // Muted (the tutor is talking): loud audio is ignored.
        for chunk in loud.chunks(441) {
            assert!(d.push(chunk, true).unwrap().is_empty());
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
            || false,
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
