//! Energy gate standing in for Silero in tests: loud frames are "speech".

use super::SpeechModel;
use crate::audio::capture::rms;
use crate::error::AppResult;

#[derive(Debug, Clone)]
pub struct StubVad {
    /// RMS level above which a frame counts as speech.
    pub level: f32,
}

impl Default for StubVad {
    fn default() -> Self {
        Self { level: 0.05 }
    }
}

impl SpeechModel for StubVad {
    fn probability(&mut self, frame: &[f32]) -> AppResult<f32> {
        Ok(if rms(frame) >= self.level { 0.95 } else { 0.02 })
    }
}
