//! Audio I/O: microphone capture (cpal, dedicated thread, resampled to 16 kHz
//! mono) and playback (rodio, M3).

pub mod capture;
pub mod devices;
pub mod playback;
pub mod resample;
pub mod stretch;
