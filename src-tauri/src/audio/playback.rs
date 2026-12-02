//! Speaker output with `rodio`: a queue of clips that play back to back.
//!
//! Like capture, the output device (`MixerDeviceSink`) lives on its own
//! thread; the rest of the app sends it commands through a channel. Clips are
//! queued so sentence N+1 starts right after sentence N, while later
//! sentences are still being synthesized.

use std::num::NonZero;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc;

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

enum Cmd {
    Play { clip: AudioClip, generation: u64 },
    Stop,
}

/// Handle to the playback thread. Cheap to share via `Arc`.
pub struct Playback {
    tx: mpsc::Sender<Cmd>,
    /// Clips queued or playing in the current generation.
    pending: Arc<AtomicUsize>,
    /// Bumped by `stop()`, so callbacks from cleared clips are ignored.
    generation: Arc<AtomicU64>,
    on_state: StateCallback,
}

impl Playback {
    /// Spawn the playback thread. The output device is opened lazily on the
    /// first clip, so creating this never fails.
    pub fn new(on_state: StateCallback) -> Self {
        let (tx, rx) = mpsc::channel::<Cmd>();
        let pending = Arc::new(AtomicUsize::new(0));
        let generation = Arc::new(AtomicU64::new(0));
        let thread_state = ThreadState {
            pending: pending.clone(),
            generation: generation.clone(),
            on_state: on_state.clone(),
        };
        std::thread::Builder::new()
            .name("yappa-speaker".into())
            .spawn(move || playback_thread(rx, thread_state))
            .expect("spawn playback thread");
        Self {
            tx,
            pending,
            generation,
            on_state,
        }
    }

    /// Queue a clip after whatever is already playing.
    pub fn enqueue(&self, clip: AudioClip) {
        if clip.samples.is_empty() || clip.sample_rate == 0 {
            return;
        }
        if self.pending.fetch_add(1, Ordering::SeqCst) == 0 {
            (self.on_state)(PlaybackState::Playing);
        }
        let generation = self.generation.load(Ordering::SeqCst);
        let _ = self.tx.send(Cmd::Play { clip, generation });
    }

    /// Stop immediately and drop everything queued.
    pub fn stop(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        let was_playing = self.pending.swap(0, Ordering::SeqCst) > 0;
        let _ = self.tx.send(Cmd::Stop);
        if was_playing {
            (self.on_state)(PlaybackState::Idle);
        }
    }

    pub fn is_playing(&self) -> bool {
        self.pending.load(Ordering::SeqCst) > 0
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

fn playback_thread(rx: mpsc::Receiver<Cmd>, st: ThreadState) {
    // Opened on first use and kept for the app's lifetime.
    let mut sink: Option<rodio::MixerDeviceSink> = None;
    let mut player: Option<rodio::Player> = None;

    while let Ok(cmd) = rx.recv() {
        match cmd {
            Cmd::Play { clip, generation } => {
                if generation != st.generation.load(Ordering::SeqCst) {
                    continue; // stopped before it reached us
                }
                if sink.is_none() {
                    match open_sink() {
                        Ok(mut s) => {
                            s.log_on_drop(false);
                            sink = Some(s);
                        }
                        Err(e) => {
                            tracing::warn!(error = %e, "could not open the speakers");
                            st.clip_done(generation);
                            continue;
                        }
                    }
                }
                let mixer = sink.as_ref().expect("opened above").mixer();
                let p = player.get_or_insert_with(|| rodio::Player::connect_new(mixer));

                let (Some(channels), Some(rate)) =
                    (NonZero::new(1u16), NonZero::new(clip.sample_rate))
                else {
                    st.clip_done(generation);
                    continue;
                };
                p.append(SamplesBuffer::new(channels, rate, clip.samples));
                let done = st.clone();
                p.append(EmptyCallback::new(Box::new(move || {
                    done.clip_done(generation)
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

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use super::*;

    fn recorder() -> (StateCallback, Arc<Mutex<Vec<PlaybackState>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let l2 = log.clone();
        (Arc::new(move |s| l2.lock().unwrap().push(s)), log)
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
