//! Microphone capture with `cpal`.
//!
//! Rust note: a cpal `Stream` is not `Send` on every platform (it can't move
//! between threads), so each recording gets its own OS thread that creates,
//! owns and drops the stream. The rest of the app talks to that thread
//! through a channel and gets the samples back when it ends, a bit like
//! spawning a worker and awaiting its result.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Sample, SampleFormat, SizedSample};

use crate::error::{AppError, AppResult};

/// Hard cap on one push-to-talk recording. Longer audio is dropped (and
/// Whisper works best on short utterances anyway).
pub const MAX_RECORDING: Duration = Duration::from_secs(60);

/// Hands-free: audio kept from before voice detection fired, so the start
/// of the first word isn't cut off.
pub const PREROLL: Duration = Duration::from_millis(1000);

/// How often the input level is reported while recording.
const LEVEL_INTERVAL: Duration = Duration::from_millis(50);

/// Raw mono capture at the device's native sample rate.
#[derive(Debug, Clone)]
pub struct Captured {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
}

impl Captured {
    pub fn duration_ms(&self) -> u64 {
        self.samples.len() as u64 * 1000 / self.sample_rate.max(1) as u64
    }
}

/// A recording in progress. Call `stop()` to end it and get the audio.
pub struct Recording {
    stop_tx: mpsc::Sender<()>,
    thread: JoinHandle<AppResult<Captured>>,
    sample_rate: u32,
}

/// Callback for the input level (RMS, 0.0..=1.0), called ~20x per second
/// from the audio thread.
pub type LevelCallback = Box<dyn Fn(f32) + Send + 'static>;

/// Live copy of the mono audio (device rate), e.g. for voice detection.
/// Closes when the recording stops.
pub type Tap = mpsc::Sender<Vec<f32>>;

/// Hands-free: while this is `false`, only the last `PREROLL` of audio is
/// kept (the learner hasn't started talking yet). Voice detection sets it.
pub type Gate = Arc<AtomicBool>;

/// Start recording from the default input device. Returns once the stream
/// is running, or with an error (no mic, permission denied, ...).
pub fn start(
    on_level: LevelCallback,
    tap: Option<Tap>,
    gate: Option<Gate>,
) -> AppResult<Recording> {
    let (stop_tx, stop_rx) = mpsc::channel::<()>();
    let (ready_tx, ready_rx) = mpsc::channel::<AppResult<u32>>();

    let thread = std::thread::Builder::new()
        .name("yappa-mic".into())
        .spawn(move || record_thread(stop_rx, ready_tx, on_level, tap, gate))?;

    match ready_rx.recv() {
        Ok(Ok(sample_rate)) => Ok(Recording {
            stop_tx,
            thread,
            sample_rate,
        }),
        Ok(Err(e)) => {
            let _ = thread.join();
            Err(e)
        }
        Err(_) => Err(audio_err("the recording thread stopped unexpectedly")),
    }
}

impl Recording {
    /// The device's native sample rate (what the tap delivers).
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Stop and return everything captured so far.
    pub fn stop(self) -> AppResult<Captured> {
        let _ = self.stop_tx.send(());
        self.thread
            .join()
            .map_err(|_| audio_err("the recording thread panicked"))?
    }
}

/// A running input stream and the buffer its callback fills.
struct OpenStream {
    stream: cpal::Stream,
    sample_rate: u32,
    buffer: Arc<Mutex<Vec<f32>>>,
}

fn open_default_input(
    on_level: LevelCallback,
    tap: Option<Tap>,
    gate: Option<Gate>,
) -> AppResult<OpenStream> {
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| audio_err("no microphone found"))?;
    let config = device
        .default_input_config()
        .map_err(|e| audio_err(format!("could not read the microphone config: {e}")))?;
    let sample_rate = config.sample_rate();
    let channels = config.channels() as usize;
    tracing::debug!(
        device = ?device.id().ok(),
        sample_rate,
        channels,
        format = ?config.sample_format(),
        "opening microphone"
    );

    let buffer = Arc::new(Mutex::new(Vec::<f32>::with_capacity(
        sample_rate as usize * 10,
    )));
    let sink = Sink {
        buffer: buffer.clone(),
        channels,
        max_samples: sample_rate as usize * MAX_RECORDING.as_secs() as usize,
        on_level,
        last_level: Instant::now(),
        tap,
        gate,
        preroll_samples: (sample_rate as u128 * PREROLL.as_millis() / 1000) as usize,
    };

    let stream = match config.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, config.into(), sink),
        SampleFormat::I16 => build::<i16>(&device, config.into(), sink),
        SampleFormat::I32 => build::<i32>(&device, config.into(), sink),
        SampleFormat::U16 => build::<u16>(&device, config.into(), sink),
        other => Err(audio_err(format!("unsupported sample format {other}"))),
    }?;
    stream
        .play()
        .map_err(|e| audio_err(format!("could not start the microphone: {e}")))?;
    Ok(OpenStream {
        stream,
        sample_rate,
        buffer,
    })
}

fn record_thread(
    stop_rx: mpsc::Receiver<()>,
    ready_tx: mpsc::Sender<AppResult<u32>>,
    on_level: LevelCallback,
    tap: Option<Tap>,
    gate: Option<Gate>,
) -> AppResult<Captured> {
    let open = match open_default_input(on_level, tap, gate) {
        Ok(open) => {
            let _ = ready_tx.send(Ok(open.sample_rate));
            open
        }
        Err(e) => {
            let _ = ready_tx.send(Err(audio_err(e.to_string())));
            return Err(e);
        }
    };

    // Block until `stop()` (or the Recording is dropped, which closes the
    // channel). The stream keeps calling our callback in the meantime.
    let _ = stop_rx.recv();
    drop(open.stream);

    let samples = std::mem::take(&mut *open.buffer.lock().unwrap_or_else(|p| p.into_inner()));
    Ok(Captured {
        samples,
        sample_rate: open.sample_rate,
    })
}

/// State moved into the audio callback.
struct Sink {
    buffer: Arc<Mutex<Vec<f32>>>,
    channels: usize,
    max_samples: usize,
    on_level: LevelCallback,
    last_level: Instant,
    tap: Option<Tap>,
    gate: Option<Gate>,
    preroll_samples: usize,
}

impl Sink {
    fn push<T: Sample>(&mut self, data: &[T])
    where
        f32: cpal::FromSample<T>,
    {
        let mono = downmix(data, self.channels);
        if self.last_level.elapsed() >= LEVEL_INTERVAL {
            self.last_level = Instant::now();
            (self.on_level)(rms(&mono));
        }
        if let Some(tap) = &self.tap
            && tap.send(mono.clone()).is_err()
        {
            self.tap = None; // the listener went away
        }
        if let Ok(mut buf) = self.buffer.lock() {
            let room = self.max_samples.saturating_sub(buf.len());
            buf.extend(mono.into_iter().take(room));
            let waiting = self
                .gate
                .as_ref()
                .is_some_and(|g| !g.load(Ordering::Relaxed));
            // Trim in batches (every ~100 ms of extra audio), not per callback.
            if waiting && buf.len() > self.preroll_samples + self.preroll_samples / 10 {
                let cut = buf.len() - self.preroll_samples;
                buf.drain(..cut);
            }
        }
    }
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut sink: Sink,
) -> AppResult<cpal::Stream>
where
    T: SizedSample,
    f32: cpal::FromSample<T>,
{
    device
        .build_input_stream::<T, _, _>(
            config,
            move |data, _| sink.push(data),
            |e| tracing::warn!(error = %e, "microphone stream error"),
            None,
        )
        .map_err(|e| audio_err(format!("could not open the microphone: {e}")))
}

/// Average interleaved channels into mono f32.
fn downmix<T: Sample>(data: &[T], channels: usize) -> Vec<f32>
where
    f32: cpal::FromSample<T>,
{
    let channels = channels.max(1);
    data.chunks(channels)
        .map(|frame| frame.iter().map(|s| s.to_sample::<f32>()).sum::<f32>() / frame.len() as f32)
        .collect()
}

/// Root-mean-square level, 0.0..=1.0.
pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let mean_sq = samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32;
    mean_sq.sqrt().min(1.0)
}

fn audio_err(message: impl Into<String>) -> AppError {
    AppError::Engine {
        engine: "microphone".into(),
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downmixes_stereo_and_converts_ints() {
        let stereo = [0.5f32, -0.5, 1.0, 0.0];
        assert_eq!(downmix(&stereo, 2), vec![0.0, 0.5]);

        let ints = [i16::MAX, 0, i16::MIN];
        let mono = downmix(&ints, 1);
        assert!((mono[0] - 1.0).abs() < 1e-3);
        assert_eq!(mono[1], 0.0);
        assert_eq!(mono[2], -1.0);
    }

    #[test]
    fn rms_of_silence_and_full_scale() {
        assert_eq!(rms(&[]), 0.0);
        assert_eq!(rms(&[0.0; 10]), 0.0);
        assert!((rms(&[1.0, -1.0]) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn sink_caps_length_and_reports_levels() {
        let levels = Arc::new(Mutex::new(Vec::new()));
        let l2 = levels.clone();
        let buffer = Arc::new(Mutex::new(Vec::new()));
        let mut sink = Sink {
            buffer: buffer.clone(),
            channels: 1,
            max_samples: 5,
            on_level: Box::new(move |v| l2.lock().unwrap().push(v)),
            last_level: Instant::now() - LEVEL_INTERVAL,
            tap: None,
            gate: None,
            preroll_samples: 0,
        };
        sink.push(&[0.1f32, 0.2, 0.3]);
        sink.push(&[0.4f32, 0.5, 0.6]);
        assert_eq!(*buffer.lock().unwrap(), vec![0.1, 0.2, 0.3, 0.4, 0.5]);
        assert_eq!(levels.lock().unwrap().len(), 1, "throttled to one report");
    }

    #[test]
    fn gated_sink_keeps_only_the_preroll_until_armed() {
        let buffer = Arc::new(Mutex::new(Vec::new()));
        let gate: Gate = Arc::new(AtomicBool::new(false));
        let mut sink = Sink {
            buffer: buffer.clone(),
            channels: 1,
            max_samples: 1_000,
            on_level: Box::new(|_| {}),
            last_level: Instant::now(),
            tap: None,
            gate: Some(gate.clone()),
            preroll_samples: 10,
        };
        for i in 0..50 {
            sink.push(&[i as f32]);
        }
        let kept = buffer.lock().unwrap().clone();
        assert!(kept.len() <= 11, "{}", kept.len());
        assert_eq!(kept.last(), Some(&49.0), "the newest audio is kept");

        gate.store(true, Ordering::Relaxed);
        sink.push(&[0.5; 100]);
        assert!(
            buffer.lock().unwrap().len() >= 100,
            "armed: everything is kept"
        );
    }

    /// Records 2 s from the real default mic: `cargo test live_record -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_record() {
        let rec = start(Box::new(|_| {}), None, None).unwrap();
        std::thread::sleep(Duration::from_secs(2));
        let c = rec.stop().unwrap();
        println!(
            "{} samples @ {} Hz, rms {}",
            c.samples.len(),
            c.sample_rate,
            rms(&c.samples)
        );
        assert!(c.duration_ms() > 1500);
    }
}
