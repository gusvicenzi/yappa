//! Echo-cancelled mic + speaker (M7): Apple's Voice Processing I/O audio
//! unit on macOS, the same echo canceller FaceTime uses.
//!
//! One unit owns both directions. It plays what we give it, and the mic
//! audio it hands back has that playback removed (macOS also removes the
//! rest of the Mac's own output). That's why the tutor's voice must go
//! through this unit, not rodio, while it's on: the canceller can only
//! remove sound it knows about.
//!
//! ```text
//!   Playback ──Output::play──► Shared.out (clip queue) ──render──► speakers
//!   mic ──input callback──► capture::feed(Shared.mic) ──► Sink (meter, VAD
//!                                                         tap, gate, buffer)
//!   render: clip finished ──Msg::Finished──► engine thread: drop it, call done
//! ```
//!
//! Rust note: an `AudioUnit` holds raw CoreAudio pointers and isn't `Send`,
//! so (like cpal and rodio streams) it's created, owned and dropped by one
//! engine thread, which we talk to through a channel. The callbacks run on
//! CoreAudio's real-time thread and only touch `Shared`. Finished clips go
//! back to the engine thread, so memory is freed and the app's `done`
//! callbacks run there, not on the real-time thread.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::audio::capture::SinkSlot;
use crate::audio::playback::{Done, Output};
use crate::audio::resample::resample_mono;
use crate::error::{AppError, AppResult};
use crate::tts::AudioClip;

/// The rate we exchange audio with the unit at, both ways. It converts to
/// the hardware's own rate internally.
pub const RATE: u32 = 48_000;

/// How much tutor audio the canceller needs to adapt to the room after it
/// starts. Until then, its leftover echo can pass for speech: the M7.5
/// harness saw one ~1 s burst, 1.4–1.6 s into the first reply, and none
/// after. Barge-in waits this out (the mic is muted over the tutor, as
/// without echo cancellation).
pub const WARMUP: Duration = Duration::from_millis(2_500);

/// Should hands-free run through the echo canceller? Only when barge-in
/// needs it (`barge_in` on and the tutor plays on the built-in speakers,
/// where the mic hears it as loudly as the learner) and the unit would
/// open the mic the learner chose: it always uses the system default input.
/// Elsewhere (headphones, push-to-talk) rodio and cpal keep full quality
/// and never duck other apps.
pub fn wanted(barge_in: bool, open_speakers: bool, mic_is_default: bool) -> bool {
    barge_in && open_speakers && mic_is_default
}

/// A clip waiting to play (samples at `RATE`).
struct Queued {
    samples: Vec<f32>,
    pos: usize,
    done: Done,
}

enum Msg {
    /// A clip finished playing: free it and call its `done`.
    Finished(Queued),
    Shutdown,
}

/// What the real-time callbacks share with everyone else.
struct Shared {
    out: Mutex<VecDeque<Queued>>,
    mic: SinkSlot,
    /// To the engine thread. `mpsc::Sender` is `Sync`, so the render
    /// callback can send through a shared reference.
    events: mpsc::Sender<Msg>,
    /// Clip samples played since the unit started (for `WARMUP`).
    played: AtomicUsize,
}

impl Shared {
    /// Fill `out` from the clip queue (silence when it's empty).
    fn render(&self, out: &mut [f32]) {
        let mut queue = self.out.lock().unwrap_or_else(|p| p.into_inner());
        let mut written = 0;
        while written < out.len() {
            let Some(clip) = queue.front_mut() else {
                break;
            };
            let n = (clip.samples.len() - clip.pos).min(out.len() - written);
            out[written..written + n].copy_from_slice(&clip.samples[clip.pos..clip.pos + n]);
            clip.pos += n;
            written += n;
            if clip.pos == clip.samples.len()
                && let Some(done) = queue.pop_front()
            {
                let _ = self.events.send(Msg::Finished(done));
            }
        }
        out[written..].fill(0.0);
        self.played.fetch_add(written, Ordering::Relaxed);
    }
}

/// Tells whether the canceller has heard enough tutor audio to have
/// adapted (`WARMUP`). Cheap to clone and check per audio chunk.
#[derive(Clone)]
pub struct Settling(Arc<Shared>);

impl Settling {
    pub fn is_settled(&self) -> bool {
        let needed = (RATE as u128 * WARMUP.as_millis() / 1000) as usize;
        self.0.played.load(Ordering::Relaxed) >= needed
    }
}

/// The playback side, handed to `Playback::set_output`.
struct VoiceOutput(Arc<Shared>);

impl Output for VoiceOutput {
    fn play(&self, clip: AudioClip, done: Done) {
        let samples = match resample_mono(&clip.samples, clip.sample_rate, RATE) {
            Ok(s) if !s.is_empty() => s,
            Ok(_) => return done(),
            Err(e) => {
                tracing::warn!(error = %e, "could not resample a clip for voice processing");
                return done();
            }
        };
        self.0
            .out
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push_back(Queued {
                samples,
                pos: 0,
                done,
            });
    }

    fn clear(&self) {
        // Taken out under the lock, freed after it (outside the callback).
        let cleared = std::mem::take(&mut *self.0.out.lock().unwrap_or_else(|p| p.into_inner()));
        drop(cleared);
    }
}

/// A running echo-cancelling engine. Dropping it stops the unit and frees
/// the mic and speakers.
pub struct VoiceIo {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl VoiceIo {
    /// Open the system default mic and speakers through the voice
    /// processing unit. Returns once it runs, or with why it couldn't.
    pub fn start() -> AppResult<Self> {
        let (events, rx) = mpsc::channel();
        let shared = Arc::new(Shared {
            out: Mutex::new(VecDeque::new()),
            mic: SinkSlot::default(),
            events,
            played: AtomicUsize::new(0),
        });
        let (ready_tx, ready_rx) = mpsc::channel::<AppResult<()>>();
        let for_thread = shared.clone();
        let thread = std::thread::Builder::new()
            .name("yappa-voice-io".into())
            .spawn(move || engine_thread(for_thread, rx, ready_tx))?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                shared,
                thread: Some(thread),
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => Err(io_err("the voice processing thread stopped unexpectedly")),
        }
    }

    /// The speaker side, for `Playback::set_output`.
    pub fn output(&self) -> Arc<dyn Output> {
        Arc::new(VoiceOutput(self.shared.clone()))
    }

    /// The mic side, for `capture::start_on` (mono, `RATE`).
    pub fn mic(&self) -> &SinkSlot {
        &self.shared.mic
    }

    /// Whether the canceller has warmed up (see `WARMUP`).
    pub fn settling(&self) -> Settling {
        Settling(self.shared.clone())
    }
}

impl Drop for VoiceIo {
    fn drop(&mut self) {
        let _ = self.shared.events.send(Msg::Shutdown);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn engine_thread(shared: Arc<Shared>, rx: mpsc::Receiver<Msg>, ready: mpsc::Sender<AppResult<()>>) {
    // Held until this function returns; dropping it stops the unit and its
    // callbacks.
    let _unit = match platform::open(shared.clone()) {
        Ok(unit) => {
            let _ = ready.send(Ok(()));
            unit
        }
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    while let Ok(msg) = rx.recv() {
        match msg {
            Msg::Finished(clip) => (clip.done)(),
            Msg::Shutdown => break,
        }
    }
    // Any recording still attached gets no more audio; its owner stops it.
}

#[cfg(target_os = "macos")]
mod platform {
    use std::sync::Arc;

    use coreaudio::audio_unit::audio_format::LinearPcmFlags;
    use coreaudio::audio_unit::render_callback::{self, data};
    use coreaudio::audio_unit::{AudioUnit, Element, IOType, SampleFormat, Scope, StreamFormat};
    use objc2_audio_toolbox::{
        AUVoiceIOOtherAudioDuckingConfiguration, AUVoiceIOOtherAudioDuckingLevel,
        kAUVoiceIOProperty_OtherAudioDuckingConfiguration, kAudioOutputUnitProperty_EnableIO,
        kAudioUnitProperty_StreamFormat,
    };

    use super::{RATE, Shared, io_err};
    use crate::audio::capture;
    use crate::error::{AppError, AppResult};

    /// Create, configure and start the unit. Its callbacks hold `shared`.
    pub fn open(shared: Arc<Shared>) -> AppResult<AudioUnit> {
        let mut unit = AudioUnit::new_uninitialized(IOType::VoiceProcessingIO).map_err(ca)?;
        // Element 1 is the mic side, element 0 the speaker side. Output is
        // on by default; input has to be switched on.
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
        let mic = shared.mic.clone();
        unit.set_input_callback(move |args: Args| {
            let Args { mut data, .. } = args;
            if let Some(samples) = data.channels_mut().next() {
                capture::feed(&mic, samples);
            }
            Ok(())
        })
        .map_err(ca)?;
        unit.set_render_callback(move |args: Args| {
            let Args { mut data, .. } = args;
            if let Some(out) = data.channels_mut().next() {
                shared.render(out);
            }
            Ok(())
        })
        .map_err(ca)?;

        unit.initialize().map_err(ca)?;
        unit.start().map_err(ca)?;
        tracing::debug!("voice processing (echo cancellation) started");
        Ok(unit)
    }

    fn ca(e: coreaudio::Error) -> AppError {
        io_err(e.to_string())
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    use std::sync::Arc;

    use super::{Shared, io_err};
    use crate::error::AppResult;

    /// Stands in for the audio unit; never created.
    pub struct Unit;

    pub fn open(_shared: Arc<Shared>) -> AppResult<Unit> {
        Err(io_err(
            "echo cancellation isn't available on this system yet",
        ))
    }
}

fn io_err(message: impl Into<String>) -> AppError {
    AppError::Engine {
        engine: "voice processing".into(),
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::audio::capture;

    fn shared() -> (Arc<Shared>, mpsc::Receiver<Msg>) {
        let (events, rx) = mpsc::channel();
        let shared = Arc::new(Shared {
            out: Mutex::new(VecDeque::new()),
            mic: SinkSlot::default(),
            events,
            played: AtomicUsize::new(0),
        });
        (shared, rx)
    }

    /// Finish whatever the render callback reported, like the engine thread.
    fn run_finished(rx: &mpsc::Receiver<Msg>) -> usize {
        let mut n = 0;
        while let Ok(Msg::Finished(clip)) = rx.try_recv() {
            (clip.done)();
            n += 1;
        }
        n
    }

    #[test]
    fn only_built_in_speakers_with_the_default_mic_need_it() {
        assert!(wanted(true, true, true));
        assert!(
            !wanted(false, true, true),
            "barge-in off: the mic is muted anyway"
        );
        assert!(!wanted(true, false, true), "headphones: no echo to cancel");
        assert!(
            !wanted(true, true, false),
            "the unit can't open a chosen mic"
        );
    }

    #[test]
    fn render_plays_clips_back_to_back_then_silence() {
        let (shared, rx) = shared();
        let out = VoiceOutput(shared.clone());
        let done = Arc::new(AtomicUsize::new(0));
        for value in [0.25f32, 0.5] {
            let d = done.clone();
            out.play(
                AudioClip {
                    samples: vec![value; 3],
                    sample_rate: RATE,
                },
                Box::new(move || {
                    d.fetch_add(1, Ordering::SeqCst);
                }),
            );
        }
        let mut block = [9.0f32; 4];
        shared.render(&mut block);
        assert_eq!(block, [0.25, 0.25, 0.25, 0.5]);
        assert_eq!(run_finished(&rx), 1, "the first clip ended in this block");
        shared.render(&mut block);
        assert_eq!(block, [0.5, 0.5, 0.0, 0.0]);
        assert_eq!(run_finished(&rx), 1);
        assert_eq!(done.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn settles_after_warmup_worth_of_tutor_audio() {
        let (shared, _rx) = shared();
        let settling = Settling(shared.clone());
        let mut block = vec![0.0f32; 4_800]; // 100 ms
        for _ in 0..30 {
            shared.render(&mut block); // silence doesn't count
        }
        assert!(!settling.is_settled());
        let warmup = (RATE as u128 * WARMUP.as_millis() / 1000) as usize;
        VoiceOutput(shared.clone()).play(
            AudioClip {
                samples: vec![0.1; warmup],
                sample_rate: RATE,
            },
            Box::new(|| {}),
        );
        shared.render(&mut vec![0.0; warmup - 1]);
        assert!(!settling.is_settled());
        shared.render(&mut block);
        assert!(settling.is_settled());
    }

    #[test]
    fn clips_are_resampled_and_clear_goes_quiet() {
        let (shared, rx) = shared();
        let out = VoiceOutput(shared.clone());
        out.play(
            AudioClip {
                samples: vec![0.5; 24_000],
                sample_rate: 24_000,
            },
            Box::new(|| {}),
        );
        let queued = shared.out.lock().unwrap()[0].samples.len() as i64;
        assert!(
            (queued - RATE as i64).abs() < 100,
            "1 s at 48 kHz, got {queued}"
        );
        out.clear();
        let mut block = [9.0f32; 8];
        shared.render(&mut block);
        assert_eq!(block, [0.0; 8]);
        assert_eq!(run_finished(&rx), 0, "cleared clips never report done");
    }

    /// Plays a beep through the real unit while recording, then shuts it
    /// down: `cargo test live_voice_io -- --ignored --nocapture`
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn live_voice_io() {
        use crate::audio::playback::{Playback, PlaybackState};
        let states = Arc::new(Mutex::new(Vec::new()));
        let s2 = states.clone();
        let pb = Playback::new(Arc::new(move |s| s2.lock().unwrap().push(s)));
        let io = VoiceIo::start().unwrap();
        pb.set_output(Some(io.output()));
        let rec = capture::start_on(io.mic(), RATE, Box::new(|_| {}), None, None).unwrap();
        pb.enqueue(AudioClip {
            samples: (0..12_000)
                .map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / 24_000.0).sin() * 0.2)
                .collect(),
            sample_rate: 24_000,
        });
        std::thread::sleep(std::time::Duration::from_millis(1_200));
        assert!(!pb.is_playing(), "the clip finished");
        let mic = rec.stop().unwrap();
        println!(
            "{} ms of mic audio, rms {:.4}",
            mic.duration_ms(),
            capture::rms(&mic.samples)
        );
        assert!(mic.duration_ms() > 1_000);
        pb.set_output(None);
        drop(io);
        assert_eq!(
            *states.lock().unwrap(),
            [PlaybackState::Playing, PlaybackState::Idle]
        );
    }

    #[test]
    fn mic_audio_reaches_an_attached_recording() {
        let (shared, _rx) = shared();
        let rec = capture::start_on(&shared.mic, RATE, Box::new(|_| {}), None, None).unwrap();
        capture::feed(&shared.mic, &[0.1, 0.2]);
        assert_eq!(rec.stop().unwrap().samples, vec![0.1, 0.2]);
    }
}
