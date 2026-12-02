//! Echo-cancelled mic + speaker on macOS (M7): Apple's Voice Processing I/O
//! audio unit, the same echo canceller FaceTime uses.
//!
//! One unit owns both directions. It plays what we give it, and the mic
//! audio it hands back has that playback removed. That's why the tutor's
//! voice must go through this unit, not rodio, while it's on: the canceller
//! can only remove sound it knows about.
//!
//! Rust note: an `AudioUnit` holds raw CoreAudio pointers and isn't `Send`,
//! so (like cpal and rodio streams) it lives on one thread; see `Engine`.
//! The callbacks run on CoreAudio's real-time thread and only touch the
//! `Arc<Shared>` below.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use coreaudio::audio_unit::audio_format::LinearPcmFlags;
use coreaudio::audio_unit::render_callback::{self, data};
use coreaudio::audio_unit::{AudioUnit, Element, IOType, SampleFormat, Scope, StreamFormat};
use objc2_audio_toolbox::{
    AUVoiceIOOtherAudioDuckingConfiguration, AUVoiceIOOtherAudioDuckingLevel,
    kAUVoiceIOProperty_OtherAudioDuckingConfiguration, kAudioOutputUnitProperty_EnableIO,
    kAudioUnitProperty_StreamFormat,
};

use crate::error::{AppError, AppResult};

/// The rate we exchange audio with the unit at, both ways. It converts to
/// the hardware's own rate internally.
pub const RATE: u32 = 48_000;

/// Called from the real-time thread with each block of echo-cancelled mic
/// audio (mono, `RATE`). Keep it short: no locks held for long, no IO.
pub type MicCallback = Box<dyn FnMut(&[f32]) + Send + 'static>;

/// Shared between the owner and the render callback.
#[derive(Default)]
struct Shared {
    /// Samples still to play, at `RATE`.
    queue: Mutex<VecDeque<f32>>,
}

/// A running voice-processing unit. Drop it to stop.
pub struct VoiceIo {
    /// Never read: kept so the unit runs until dropped.
    _unit: AudioUnit,
    shared: Arc<Shared>,
}

impl VoiceIo {
    /// Open the default mic and speakers through the voice-processing unit.
    pub fn start(mut on_mic: MicCallback) -> AppResult<Self> {
        let mut unit = AudioUnit::new_uninitialized(IOType::VoiceProcessingIO).map_err(ca)?;
        // Element 1 is the mic side, element 0 the speaker side; output
        // is on by default, input has to be switched on.
        let on: u32 = 1;
        unit.set_property(
            kAudioOutputUnitProperty_EnableIO,
            Scope::Input,
            Element::Input,
            Some(&on),
        )
        .map_err(ca)?;
        let format = StreamFormat {
            sample_rate: RATE as f64,
            sample_format: SampleFormat::F32,
            flags: LinearPcmFlags::IS_FLOAT
                | LinearPcmFlags::IS_PACKED
                | LinearPcmFlags::IS_NON_INTERLEAVED,
            channels: 1,
        }
        .to_asbd();
        // What we read from the mic side, and what we feed the speaker side.
        unit.set_property(
            kAudioUnitProperty_StreamFormat,
            Scope::Output,
            Element::Input,
            Some(&format),
        )
        .map_err(ca)?;
        unit.set_property(
            kAudioUnitProperty_StreamFormat,
            Scope::Input,
            Element::Output,
            Some(&format),
        )
        .map_err(ca)?;
        // By default the unit turns every other app's audio way down while
        // it runs. Ask for the least ducking (macOS 14+; older systems
        // reject the property, which only costs the ducking).
        let ducking = AUVoiceIOOtherAudioDuckingConfiguration {
            mEnableAdvancedDucking: 0,
            mDuckingLevel: AUVoiceIOOtherAudioDuckingLevel::Min,
        };
        if let Err(e) = unit.set_property(
            kAUVoiceIOProperty_OtherAudioDuckingConfiguration,
            Scope::Global,
            Element::Output,
            Some(&ducking),
        ) {
            tracing::debug!(error = %e, "could not lower voice-processing ducking");
        }

        type Args = render_callback::Args<data::NonInterleaved<f32>>;
        unit.set_input_callback(move |args: Args| {
            let Args { mut data, .. } = args;
            if let Some(mic) = data.channels_mut().next() {
                on_mic(mic);
            }
            Ok(())
        })
        .map_err(ca)?;

        let shared = Arc::new(Shared::default());
        let render = shared.clone();
        unit.set_render_callback(move |args: Args| {
            let Args { mut data, .. } = args;
            let mut queue = render.queue.lock().unwrap_or_else(|p| p.into_inner());
            for channel in data.channels_mut() {
                for out in channel.iter_mut() {
                    *out = queue.pop_front().unwrap_or(0.0);
                }
            }
            Ok(())
        })
        .map_err(ca)?;

        unit.initialize().map_err(ca)?;
        unit.start().map_err(ca)?;
        Ok(Self {
            _unit: unit,
            shared,
        })
    }

    /// Queue mono samples at `RATE` after whatever is playing.
    pub fn play(&self, samples: &[f32]) {
        self.queue().extend(samples);
    }

    /// Samples still waiting to be played.
    pub fn queued(&self) -> usize {
        self.queue().len()
    }

    /// Drop everything queued (the speaker goes quiet within one block).
    pub fn clear(&self) {
        self.queue().clear();
    }

    fn queue(&self) -> std::sync::MutexGuard<'_, VecDeque<f32>> {
        self.shared.queue.lock().unwrap_or_else(|p| p.into_inner())
    }
}

fn ca(e: coreaudio::Error) -> AppError {
    AppError::Engine {
        engine: "voice processing".into(),
        message: e.to_string(),
    }
}
