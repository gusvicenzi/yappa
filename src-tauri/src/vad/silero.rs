//! Silero VAD (MIT, v6) run with ONNX Runtime through the `ort` crate.
//!
//! Model I/O (checked against the upstream `OnnxWrapper`, v6.3):
//! - `input`: f32 `[1, 64 + 512]`: the last 64 samples of the previous frame
//!   ("context"), then the new 512-sample frame, at 16 kHz.
//! - `state`: f32 `[2, 1, 128]`, the recurrent state (zeros at the start).
//! - `sr`: i64 scalar, the sample rate (16000).
//! - outputs: `output` `[1, 1]` speech probability, `stateN` `[2, 1, 128]`.

use std::path::Path;
use std::sync::OnceLock;

use ort::environment::Environment;
use ort::session::Session;
use ort::value::Tensor;

use super::{FRAME_SAMPLES, SpeechModel};
use crate::audio::resample::WHISPER_SAMPLE_RATE;
use crate::error::{AppError, AppResult};

const CONTEXT: usize = 64;
const STATE_LEN: usize = 2 * 128;

pub struct SileroVad {
    session: Session,
    state: Vec<f32>,
    context: Vec<f32>,
}

/// ONNX Runtime wants one process-wide environment; create it on first use.
///
/// Rust note: `OnceLock` is a lazily initialised global, like a module-level
/// `let env; function getEnv() { return env ??= init(); }` that is also
/// safe when several threads race to call it.
fn environment() -> AppResult<&'static Environment> {
    static ENV: OnceLock<Environment> = OnceLock::new();
    if let Some(env) = ENV.get() {
        return Ok(env);
    }
    let env = ort::init().with_name("yappa").build().map_err(err)?;
    Ok(ENV.get_or_init(|| env))
}

impl SileroVad {
    pub fn load(path: &Path) -> AppResult<Self> {
        // A tiny model on 32 ms frames: one thread is plenty and keeps the
        // CPU free for Whisper.
        let session = Session::builder(environment()?)
            .map_err(err)?
            .with_intra_threads(1)
            .map_err(err)?
            .with_inter_threads(1)
            .map_err(err)?
            .commit_from_file(path)
            .map_err(err)?;
        Ok(Self {
            session,
            state: vec![0.0; STATE_LEN],
            context: vec![0.0; CONTEXT],
        })
    }
}

impl SpeechModel for SileroVad {
    fn probability(&mut self, frame: &[f32]) -> AppResult<f32> {
        if frame.len() != FRAME_SAMPLES {
            return Err(AppError::Invalid(format!(
                "VAD frames must be {FRAME_SAMPLES} samples, got {}",
                frame.len()
            )));
        }
        let mut input = Vec::with_capacity(CONTEXT + FRAME_SAMPLES);
        input.extend_from_slice(&self.context);
        input.extend_from_slice(frame);
        self.context
            .copy_from_slice(&frame[FRAME_SAMPLES - CONTEXT..]);

        let input = Tensor::from_array(([1usize, CONTEXT + FRAME_SAMPLES], input)).map_err(err)?;
        let state = Tensor::from_array(([2usize, 1, 128], self.state.clone())).map_err(err)?;
        let sr = Tensor::from_array(((), vec![WHISPER_SAMPLE_RATE as i64])).map_err(err)?;

        let outputs = self
            .session
            .run(ort::inputs! { "input" => input, "state" => state, "sr" => sr })
            .map_err(err)?;
        // By position (output, stateN) so a renamed output doesn't panic.
        let (_, prob) = outputs[0].try_extract_tensor::<f32>().map_err(err)?;
        let (_, new_state) = outputs[1].try_extract_tensor::<f32>().map_err(err)?;
        if new_state.len() == STATE_LEN {
            self.state.copy_from_slice(new_state);
        }
        Ok(prob.first().copied().unwrap_or(0.0))
    }
}

fn err(e: impl std::fmt::Display) -> AppError {
    AppError::Engine {
        engine: "silero-vad".into(),
        message: e.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vad::{Detector, VadEvent, VadSettings};

    /// Runs Silero on real speech (tests/fixtures/jfk.wav) plus silence.
    /// Needs the model file:
    /// `SILERO_VAD=/path/silero_vad.onnx cargo test live_silero -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_silero() {
        let path = std::env::var("SILERO_VAD").expect("set SILERO_VAD");
        let mut vad = SileroVad::load(Path::new(&path)).unwrap();
        let p_silence = vad.probability(&[0.0; FRAME_SAMPLES]).unwrap();
        assert!(p_silence < 0.2, "silence {p_silence}");

        let mut wav = hound::WavReader::open("tests/fixtures/jfk.wav").unwrap();
        let rate = wav.spec().sample_rate;
        let mut audio: Vec<f32> = wav
            .samples::<i16>()
            .map(|s| s.unwrap() as f32 / i16::MAX as f32)
            .collect();
        audio.extend(vec![0.0; rate as usize * 2]);

        let model = Box::new(SileroVad::load(Path::new(&path)).unwrap());
        let mut d = Detector::new(model, rate, &VadSettings::default());
        let mut events = Vec::new();
        for chunk in audio.chunks(480) {
            events.extend(d.push(chunk, crate::vad::Listen::Normal).unwrap());
        }
        println!("{events:?}");
        assert_eq!(events.first(), Some(&VadEvent::SpeechStart));
        assert_eq!(events.last(), Some(&VadEvent::SpeechEnd));
    }
}
