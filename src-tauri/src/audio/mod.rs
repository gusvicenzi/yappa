//! Audio I/O: microphone capture (cpal, dedicated thread, resampled to 16 kHz
//! mono), playback (rodio, M3), and the echo-cancelled mic + speaker used
//! for hands-free on built-in speakers (`voice_io`, M7).

pub mod capture;
pub mod devices;
/// Echo measurement harness (M7.1); test-only, and macOS-only because it
/// speaks through `say` and measures Voice Processing I/O.
#[cfg(all(test, target_os = "macos"))]
pub mod echo;
pub mod playback;
pub mod resample;
pub mod stretch;
// Only macOS has a voice processing unit so far. Elsewhere `VoiceIo::start`
// always fails, so the code that runs behind it is unused.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub mod voice_io;
