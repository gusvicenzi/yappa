//! Audio I/O: microphone capture (cpal, dedicated thread, resampled to 16 kHz
//! mono) and playback (rodio, M3).

pub mod capture;
#[allow(dead_code)] // wired into the TTS pipeline in M3.4
pub mod playback;
pub mod resample;
