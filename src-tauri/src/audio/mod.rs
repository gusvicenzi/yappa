//! Audio I/O: microphone capture (cpal, dedicated thread, resampled to 16 kHz
//! mono), playback (rodio, M3), and the echo-cancelled mic + speaker used
//! for hands-free on built-in speakers (`voice_io`, M7).

pub mod capture;
pub mod devices;
/// Echo measurement harness (M7.1); test-only.
#[cfg(test)]
pub mod echo;
pub mod playback;
pub mod resample;
pub mod stretch;
pub mod voice_io;
