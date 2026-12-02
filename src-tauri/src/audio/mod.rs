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
#[cfg(target_os = "macos")]
#[allow(dead_code)] // M7.2 spike: wired into playback in M7.3/M7.4
pub mod voice_io;
