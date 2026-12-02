//! Audio I/O: microphone capture (cpal, dedicated thread, resampled to 16 kHz
//! mono) and playback (rodio, M3).

pub mod capture;
pub mod devices;
/// Echo measurement harness (M7.1); test-only.
#[cfg(test)]
pub mod echo;
pub mod playback;
pub mod resample;
pub mod stretch;
#[allow(dead_code)] // M7.3: engine ahead of use; wired into hands-free in M7.4
pub mod voice_io;
