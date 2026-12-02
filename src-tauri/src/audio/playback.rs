//! Speaker output: a queue of clips that play back to back.
//!
//! `Playback` keeps the bookkeeping (is anything queued? which clips were
//! cleared by `stop()`?) and hands the audio to an `Output` backend:
//! - `RodioOutput`, the default: rodio on its own thread, full quality.
//! - `voice_io::VoiceIo`'s output (macOS, M7): the echo-cancelling unit
//!   that also owns the mic, used in hands-free mode on built-in speakers.
//!
//! Clips are queued so sentence N+1 starts right after sentence N, while
//! later sentences are still being synthesized.

use std::num::NonZero;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock, mpsc};

use rodio::buffer::SamplesBuffer;
use rodio::source::EmptyCallback;

use crate::tts::AudioClip;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    /// The first clip of a batch started.
    Playing,
    /// The queue drained, or playback was stopped.
    Idle,
}

pub type StateCallback = Arc<dyn Fn(PlaybackState) + Send + Sync>;

/// Called once a clip has finished playing (or couldn't be played).
pub type Done = Box<dyn FnOnce() + Send + 'static>;

/// Where clips actually play.
///
/// Rust note: `Send + Sync` because `Playback` is shared across threads
/// behind an `Arc<dyn Output>`, like an interface every backend implements.
pub trait Output: Send + Sync {
    /// Queue `clip` after whatever is playing; call `done` when it ends.
    fn play(&self, clip: AudioClip, done: Done);
    /// Go quiet now and drop everything queued. Their `done` callbacks may
    /// be dropped without being called.
    fn clear(&self);
}

/// Handle to the speaker. Cheap to share via `Arc`.
pub struct Playback {
    /// rodio: used whenever no other output is set.
    #[allow(dead_code)] // M7.4 wires the echo-cancelled path into hands-free
    default: Arc<dyn Output>,
    /// The output in use (`default` unless `set_output` chose another).
    output: RwLock<Arc<dyn Output>>,
    /// Clips queued or playing in the current generation.
    pending: Arc<AtomicUsize>,
    /// Bumped by `stop()`, so callbacks from cleared clips are ignored.
    generation: Arc<AtomicU64>,
    on_state: StateCallback,
    /// Held across `enqueue` and `stop`, so a clip can't be handed to the
    /// output after a `stop()` that already cleared its generation.
    order: Mutex<()>,
}

impl Playback {
    /// Play through rodio. The output device is opened lazily on the first
    /// clip, so creating this never fails.
    pub fn new(on_state: StateCallback) -> Self {
        Self::with_output(Arc::new(RodioOutput::new()), on_state)
    }

    /// Play through `default` (tests use a stub).
    pub fn with_output(default: Arc<dyn Output>, on_state: StateCallback) -> Self {
        Self {
            output: RwLock::new(default.clone()),
            default,
            pending: Arc::new(AtomicUsize::new(0)),
            generation: Arc::new(AtomicU64::new(0)),
            on_state,
            order: Mutex::new(()),
        }
    }

    /// Switch to `output` (`None` = back to the default). Whatever is
    /// playing stops first, so a clip never continues on the old output.
    #[allow(dead_code)] // M7.4 wires the echo-cancelled path into hands-free
    pub fn set_output(&self, output: Option<Arc<dyn Output>>) {
        self.stop();
        let next = output.unwrap_or_else(|| self.default.clone());
        *self.output.write().unwrap_or_else(|p| p.into_inner()) = next;
    }

    fn current(&self) -> Arc<dyn Output> {
        self.output
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    /// Queue a clip after whatever is already playing.
    pub fn enqueue(&self, clip: AudioClip) {
        if clip.samples.is_empty() || clip.sample_rate == 0 {
            return;
        }
        let _order = self.order.lock().unwrap_or_else(|p| p.into_inner());
        if self.pending.fetch_add(1, Ordering::SeqCst) == 0 {
            (self.on_state)(PlaybackState::Playing);
        }
        let generation = self.generation.load(Ordering::SeqCst);
        let st = self.thread_state();
        self.current()
            .play(clip, Box::new(move || st.clip_done(generation)));
    }

    /// Stop immediately and drop everything queued.
    pub fn stop(&self) {
        let _order = self.order.lock().unwrap_or_else(|p| p.into_inner());
        self.generation.fetch_add(1, Ordering::SeqCst);
        let was_playing = self.pending.swap(0, Ordering::SeqCst) > 0;
        self.current().clear();
        if was_playing {
            (self.on_state)(PlaybackState::Idle);
        }
    }

    pub fn is_playing(&self) -> bool {
        self.pending.load(Ordering::SeqCst) > 0
    }

    fn thread_state(&self) -> ThreadState {
        ThreadState {
            pending: self.pending.clone(),
            generation: self.generation.clone(),
            on_state: self.on_state.clone(),
        }
    }
}

#[derive(Clone)]
struct ThreadState {
    pending: Arc<AtomicUsize>,
    generation: Arc<AtomicU64>,
    on_state: StateCallback,
}

impl ThreadState {
    /// One clip of `generation` finished (or was dropped).
    fn clip_done(&self, generation: u64) {
        if generation != self.generation.load(Ordering::SeqCst) {
            return; // cleared by stop(); state already reported
        }
        // Decrement without going below zero (stop() may have reset it).
        let prev = self
            .pending
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1));
        if prev == Ok(1) {
            (self.on_state)(PlaybackState::Idle);
        }
    }
}

enum Cmd {
    Play { clip: AudioClip, done: Done },
    Stop,
}

/// rodio output. Like capture, the output device (`MixerDeviceSink`) lives
/// on its own thread; everything else sends it commands through a channel.
pub struct RodioOutput {
    tx: mpsc::Sender<Cmd>,
}

impl RodioOutput {
    fn new() -> Self {
        let (tx, rx) = mpsc::channel::<Cmd>();
        std::thread::Builder::new()
            .name("yappa-speaker".into())
            .spawn(move || rodio_thread(rx))
            .expect("spawn playback thread");
        Self { tx }
    }
}

impl Output for RodioOutput {
    fn play(&self, clip: AudioClip, done: Done) {
        let _ = self.tx.send(Cmd::Play { clip, done });
    }

    fn clear(&self) {
        let _ = self.tx.send(Cmd::Stop);
    }
}

/// Open the default output device.
///
/// rodio's `open_default_sink` forces a fixed ~50 ms buffer, which CoreAudio
/// rejects on some devices ("Error opening the stream with the OS"). So we
/// first ask for the device's own default buffer size, and only then fall back
/// to rodio's built-in strategy. (`Result` + `or_else` is like a promise
/// `.catch()` chain: the second attempt only runs if the first fails.)
fn open_sink() -> Result<rodio::MixerDeviceSink, rodio::DeviceSinkError> {
    rodio::DeviceSinkBuilder::from_default_device()
        .map(|b| b.with_buffer_size(rodio::cpal::BufferSize::Default))
        .and_then(|b| b.open_stream())
        .or_else(|first| {
            tracing::debug!(error = %first, "default-buffer open failed, trying fallbacks");
            rodio::DeviceSinkBuilder::open_default_sink()
        })
}

fn rodio_thread(rx: mpsc::Receiver<Cmd>) {
    // Opened on first use and kept for the app's lifetime.
    let mut sink: Option<rodio::MixerDeviceSink> = None;
    let mut player: Option<rodio::Player> = None;

    while let Ok(cmd) = rx.recv() {
        match cmd {
            Cmd::Play { clip, done } => {
                if sink.is_none() {
                    match open_sink() {
                        Ok(mut s) => {
                            s.log_on_drop(false);
                            sink = Some(s);
                        }
                        Err(e) => {
                            tracing::warn!(error = %e, "could not open the speakers");
                            done();
                            continue;
                        }
                    }
                }
                let mixer = sink.as_ref().expect("opened above").mixer();
                let p = player.get_or_insert_with(|| rodio::Player::connect_new(mixer));

                let (Some(channels), Some(rate)) =
                    (NonZero::new(1u16), NonZero::new(clip.sample_rate))
                else {
                    done();
                    continue;
                };
                p.append(SamplesBuffer::new(channels, rate, clip.samples));
                // rodio wants a `Fn` (callable many times); ours runs once.
                let done = Mutex::new(Some(done));
                p.append(EmptyCallback::new(Box::new(move || {
                    if let Some(done) = done.lock().unwrap_or_else(|p| p.into_inner()).take() {
                        done();
                    }
                })));
                p.play();
            }
            Cmd::Stop => {
                // Dropping a Player stops its sounds; a fresh one is created
                // for the next clip.
                player = None;
            }
        }
    }
}

/// An output that plays nothing: tests finish clips by hand.
#[cfg(test)]
#[derive(Default)]
pub struct StubOutput {
    /// Clips queued since the last `clear`, oldest first, with their `done`.
    pub queued: std::sync::Mutex<Vec<(AudioClip, Done)>>,
    pub clears: AtomicUsize,
}

#[cfg(test)]
impl StubOutput {
    /// Finish the oldest queued clip, as if it had played.
    pub fn finish_one(&self) -> bool {
        let mut q = self.queued.lock().unwrap();
        if q.is_empty() {
            return false;
        }
        let (_, done) = q.remove(0);
        drop(q);
        done();
        true
    }

    pub fn len(&self) -> usize {
        self.queued.lock().unwrap().len()
    }
}

#[cfg(test)]
impl Output for StubOutput {
    fn play(&self, clip: AudioClip, done: Done) {
        self.queued.lock().unwrap().push((clip, done));
    }

    fn clear(&self) {
        self.clears.fetch_add(1, Ordering::SeqCst);
        self.queued.lock().unwrap().clear();
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn recorder() -> (StateCallback, Arc<Mutex<Vec<PlaybackState>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let l2 = log.clone();
        (Arc::new(move |s| l2.lock().unwrap().push(s)), log)
    }

    fn clip() -> AudioClip {
        AudioClip {
            samples: vec![0.1; 240],
            sample_rate: 24_000,
        }
    }

    #[test]
    fn stale_callbacks_after_stop_are_ignored() {
        let (cb, log) = recorder();
        let st = ThreadState {
            pending: Arc::new(AtomicUsize::new(2)),
            generation: Arc::new(AtomicU64::new(1)),
            on_state: cb,
        };
        st.clip_done(0); // from before a stop
        assert_eq!(st.pending.load(Ordering::SeqCst), 2);
        st.clip_done(1);
        st.clip_done(1);
        st.clip_done(1); // extra: must not underflow
        assert_eq!(st.pending.load(Ordering::SeqCst), 0);
        assert_eq!(*log.lock().unwrap(), [PlaybackState::Idle]);
    }

    #[test]
    fn clips_play_through_the_output_and_report_idle() {
        let (cb, log) = recorder();
        let out = Arc::new(StubOutput::default());
        let pb = Playback::with_output(out.clone(), cb);
        pb.enqueue(clip());
        pb.enqueue(clip());
        assert!(pb.is_playing());
        assert_eq!(out.len(), 2);
        out.finish_one();
        assert!(pb.is_playing());
        out.finish_one();
        assert!(!pb.is_playing());
        assert_eq!(
            *log.lock().unwrap(),
            [PlaybackState::Playing, PlaybackState::Idle]
        );
    }

    #[test]
    fn switching_outputs_stops_the_old_one_and_routes_new_clips() {
        let (cb, log) = recorder();
        let rodio = Arc::new(StubOutput::default());
        let echo_cancelled = Arc::new(StubOutput::default());
        let pb = Playback::with_output(rodio.clone(), cb);

        pb.enqueue(clip());
        let stale = rodio.queued.lock().unwrap().remove(0).1;
        pb.set_output(Some(echo_cancelled.clone()));
        assert!(!pb.is_playing(), "switching stops playback");
        assert_eq!(rodio.clears.load(Ordering::SeqCst), 1);
        stale(); // the old output finishing late changes nothing
        assert!(!pb.is_playing());

        pb.enqueue(clip());
        assert_eq!(echo_cancelled.len(), 1);
        assert_eq!(rodio.len(), 0);
        pb.stop();
        assert_eq!(echo_cancelled.clears.load(Ordering::SeqCst), 1);

        pb.set_output(None); // back to the default
        pb.enqueue(clip());
        assert_eq!(rodio.len(), 1);
        assert_eq!(echo_cancelled.len(), 0);
        assert_eq!(
            *log.lock().unwrap(),
            [
                PlaybackState::Playing,
                PlaybackState::Idle,
                PlaybackState::Playing,
                PlaybackState::Idle,
                PlaybackState::Playing,
            ]
        );
    }

    /// Plays two short beeps on the real speakers:
    /// `cargo test live_playback -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_playback() {
        let (cb, log) = recorder();
        let pb = Playback::new(cb);
        let beep = |freq: f32| AudioClip {
            samples: (0..12_000)
                .map(|i| (i as f32 * freq * std::f32::consts::TAU / 24_000.0).sin() * 0.2)
                .collect(),
            sample_rate: 24_000,
        };
        pb.enqueue(beep(440.0));
        pb.enqueue(beep(660.0));
        assert!(pb.is_playing());
        std::thread::sleep(Duration::from_millis(1_500));
        assert!(!pb.is_playing());
        assert_eq!(
            *log.lock().unwrap(),
            [PlaybackState::Playing, PlaybackState::Idle]
        );

        // Stop cuts a long clip short.
        pb.enqueue(AudioClip {
            samples: vec![0.0; 24_000 * 5],
            sample_rate: 24_000,
        });
        std::thread::sleep(Duration::from_millis(200));
        pb.stop();
        assert!(!pb.is_playing());
    }
}
