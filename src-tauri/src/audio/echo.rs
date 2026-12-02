//! Echo measurement harness (M7.1): how much of the tutor's own voice does
//! the mic hear, and would the barge-in rule mistake it for the learner?
//!
//! A `Rig` is one audio path (today's raw cpal + rodio, or an
//! echo-cancelled one). The live test plays tutor replies through it while
//! recording the mic, runs Silero over the recording, and reports:
//! - the peak speech probability and the longest run at or above
//!   `bargeInThreshold` while the tutor talks (plus `ECHO_TAIL`),
//! - how many `SpeechStart` events the barge-in rule fires on its own voice
//!   (false barge-ins), and
//! - for replies where a second voice talks over the tutor (a stand-in for
//!   the learner, played as "other audio"), how long detection takes.
//!
//! ```sh
//! cargo test live_echo -- --ignored --nocapture
//! ```
//!
//! Pass bar for echo cancellation: no false starts over ~10 replies at
//! normal volume, and talk-over detected within ~600 ms.

use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use crate::audio::resample::{WHISPER_SAMPLE_RATE, resample_mono};
use crate::error::AppResult;
use crate::tts::AudioClip;
use crate::vad::{
    ECHO_TAIL, FRAME_MS, FRAME_SAMPLES, Listen, SpeechModel, VadEvent, VadMachine, VadSettings,
};

/// One recorded run: the mic audio plus where things happened in it.
#[derive(Debug, Default)]
pub struct Take {
    pub mic: Vec<f32>,
    pub rate: u32,
    /// Mic-timeline sample ranges during which a tutor reply played.
    pub replies: Vec<Range<usize>>,
    /// Mic-timeline sample at which the learner started talking.
    pub learner: Vec<usize>,
    /// Mic sample before which the app mutes the mic over the tutor while
    /// an echo canceller adapts (`voice_io::WARMUP`); 0 = never.
    pub settled_at: usize,
}

/// What the barge-in rule would have done.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Report {
    /// Replies with no one talking over them.
    pub quiet_replies: usize,
    /// Highest speech probability during quiet replies.
    pub peak: f32,
    /// Longest run of frames ≥ `barge_in_threshold` during quiet replies.
    pub longest_run_ms: u32,
    /// `SpeechStart`s the barge-in rule fired on the tutor's own voice.
    pub false_starts: usize,
    /// Where those were: (reply index, ms into the reply), once per start.
    pub false_start_replies: Vec<(usize, u32)>,
    /// Per talk-over reply: ms from the learner starting to `SpeechStart`
    /// (`None` = never detected).
    pub talk_over_ms: Vec<Option<u32>>,
    /// Per talk-over reply: the mic sample where `SpeechStart` fired.
    pub talk_over_at: Vec<Option<usize>>,
}

impl std::fmt::Display for Report {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let talk = self
            .talk_over_ms
            .iter()
            .map(|ms| ms.map_or("missed".into(), |ms| format!("{ms} ms")))
            .collect::<Vec<_>>()
            .join(", ");
        write!(
            f,
            "{} quiet replies: peak {:.2}, longest run ≥ threshold {} ms, false barge-ins {} {:?} | talk-over: {}",
            self.quiet_replies,
            self.peak,
            self.longest_run_ms,
            self.false_starts,
            self.false_start_replies,
            talk
        )
    }
}

/// Silero probability per 32 ms frame (16 kHz) over a whole recording.
pub fn probabilities(model: &mut dyn SpeechModel, mic: &[f32], rate: u32) -> AppResult<Vec<f32>> {
    let audio = resample_mono(mic, rate, WHISPER_SAMPLE_RATE)?;
    let (frames, _) = audio.as_chunks::<FRAME_SAMPLES>();
    frames
        .iter()
        .map(|frame| model.probability(frame))
        .collect()
}

/// Score a take from its per-frame probabilities (see `probabilities`).
pub fn report(probs: &[f32], take: &Take, cfg: &VadSettings) -> Report {
    let cfg = cfg.sanitized();
    let frame_of = |sample: usize| -> usize {
        (sample as u128 * WHISPER_SAMPLE_RATE as u128
            / take.rate.max(1) as u128
            / FRAME_SAMPLES as u128) as usize
    };
    let sample_of = |frame: usize| -> usize {
        (frame as u128 * FRAME_SAMPLES as u128 * take.rate as u128 / WHISPER_SAMPLE_RATE as u128)
            as usize
    };
    let tail_frames = (ECHO_TAIL.as_millis() as u32).div_ceil(FRAME_MS) as usize;
    let mut out = Report::default();

    for (index, reply) in take.replies.iter().enumerate() {
        let first = frame_of(reply.start).min(probs.len());
        let last = (frame_of(reply.end) + tail_frames).min(probs.len());
        let onset = take
            .learner
            .iter()
            .find(|&&s| reply.contains(&s))
            .map(|&s| frame_of(s));
        // A fresh machine per reply, in the mode the app uses over the tutor.
        let mut machine = VadMachine::new(&cfg);
        let mut detected = None;
        let mut detected_at = None;
        let mut run = 0u32;
        let settled = frame_of(take.settled_at);
        for (i, &p) in probs[first..last].iter().enumerate() {
            let frame = first + i;
            if frame < settled {
                // Muted while the canceller adapts: nothing to score.
                machine.update(p, Listen::Muted);
                continue;
            }
            let started = machine.update(p, Listen::OverTutor) == Some(VadEvent::SpeechStart);
            match onset {
                Some(onset) if frame >= onset => {
                    if started && detected.is_none() {
                        detected = Some((frame + 1 - onset) as u32 * FRAME_MS);
                        detected_at = Some(sample_of(frame + 1));
                    }
                }
                _ => {
                    // Only the tutor is talking here (a quiet reply, or
                    // before the learner cut in).
                    if started {
                        out.false_starts += 1;
                        out.false_start_replies
                            .push((index, (frame + 1 - first) as u32 * FRAME_MS));
                    }
                    if onset.is_none() {
                        out.peak = out.peak.max(p);
                        run = if p >= cfg.barge_in_threshold {
                            run + FRAME_MS
                        } else {
                            0
                        };
                        out.longest_run_ms = out.longest_run_ms.max(run);
                    }
                }
            }
        }
        match onset {
            Some(_) => {
                out.talk_over_ms.push(detected);
                out.talk_over_at.push(detected_at);
            }
            None => out.quiet_replies += 1,
        }
    }
    out
}

/// Barge-in thresholds and hold-offs tried by `sweep` (M7.5).
pub const SWEEP_THRESHOLDS: &[f32] = &[0.5, 0.6, 0.7, 0.85];
pub const SWEEP_HOLDS_MS: &[u32] = &[256, 320, 400, 512, 640];

/// Score the same take under every threshold × hold-off combination.
pub fn sweep(probs: &[f32], take: &Take, cfg: &VadSettings) -> Vec<(f32, u32, Report)> {
    let mut rows = Vec::new();
    for &threshold in SWEEP_THRESHOLDS {
        for &hold in SWEEP_HOLDS_MS {
            let cfg = VadSettings {
                barge_in_threshold: threshold,
                barge_in_ms: hold,
                ..cfg.clone()
            };
            rows.push((threshold, hold, report(probs, take, &cfg)));
        }
    }
    rows
}

/// An audio path under test.
pub trait Rig {
    /// The mic's sample rate.
    fn rate(&self) -> u32;
    /// Mic samples received so far (the take's timeline).
    fn mic_position(&self) -> usize;
    /// Queue a tutor clip.
    fn play_tutor(&self, clip: AudioClip);
    fn tutor_playing(&self) -> bool;
    /// Play the stand-in learner as other audio (not the tutor's output).
    fn play_learner(&self, clip: AudioClip);
    /// Stop and return the mic audio from the start.
    fn finish(self: Box<Self>) -> Vec<f32>;
    /// Tutor audio the path mutes the mic over while it adapts.
    fn warmup(&self) -> Duration {
        Duration::ZERO
    }
}

/// Plays `quiet` replies with nobody talking, then `talk_over` replies with
/// the learner cutting in 40% of the way through each: `learner` is played
/// as other audio, or with `None` a person is told to talk (the latency
/// then includes their reaction time). Returns the take.
pub fn record(
    rig: Box<dyn Rig>,
    quiet: &[AudioClip],
    talk_over: &[AudioClip],
    learner: Option<&AudioClip>,
) -> AppResult<Take> {
    let rate = rig.rate();
    let warmup = rate as usize * rig.warmup().as_millis() as usize / 1000;
    let mut replies = Vec::new();
    let mut learner_at = Vec::new();

    // Let the mic settle (and the first callbacks arrive).
    std::thread::sleep(Duration::from_millis(800));
    let clips = quiet
        .iter()
        .map(|c| (c, false))
        .chain(talk_over.iter().map(|c| (c, true)));
    for (clip, cut_in) in clips {
        let start = rig.mic_position();
        rig.play_tutor(clip.clone());
        if cut_in {
            std::thread::sleep(Duration::from_millis(clip.duration_ms() * 2 / 5));
            learner_at.push(rig.mic_position());
            match learner {
                Some(clip) => rig.play_learner(clip.clone()),
                None => println!(">>> TALK NOW: say \"{LEARNER_LINE}\" over the tutor"),
            }
        }
        while rig.tutor_playing() {
            std::thread::sleep(Duration::from_millis(10));
        }
        replies.push(start..rig.mic_position());
        // A gap like the learner thinking, long enough for any echo to die.
        std::thread::sleep(Duration::from_millis(if cut_in { 2_500 } else { 1_000 }));
    }
    // The first reply is longer than the warm-up, so it ends inside it.
    let settled_at = replies.first().map_or(0, |r| r.start + warmup);
    Ok(Take {
        settled_at,
        mic: rig.finish(),
        rate,
        replies,
        learner: learner_at,
    })
}

/// Counts mic samples as they arrive, for `Rig::mic_position`.
#[derive(Clone, Default)]
pub struct Counter(Arc<AtomicUsize>);

impl Counter {
    pub fn add(&self, n: usize) {
        self.0.fetch_add(n, Ordering::SeqCst);
    }

    pub fn get(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

use crate::audio::capture::{self, Recording};
use crate::audio::playback::Playback;

/// Collects a recording's tapped mic audio on a thread, counting samples
/// as they arrive. The thread ends when the recording stops.
fn collect(
    chunks: std::sync::mpsc::Receiver<Vec<f32>>,
) -> (Counter, std::thread::JoinHandle<Vec<f32>>) {
    let counter = Counter::default();
    let c2 = counter.clone();
    let collector = std::thread::spawn(move || {
        let mut mic = Vec::new();
        for chunk in chunks {
            c2.add(chunk.len());
            mic.extend(chunk);
        }
        mic
    });
    (counter, collector)
}

fn quiet_playback() -> Playback {
    Playback::new(Arc::new(|_| {}))
}

/// Today's path: rodio plays, cpal records, nothing cancels the echo.
pub struct RawRig {
    tutor: Playback,
    learner: Playback,
    recording: Recording,
    collector: std::thread::JoinHandle<Vec<f32>>,
    counter: Counter,
}

impl RawRig {
    pub fn start() -> AppResult<Self> {
        let (tap, chunks) = std::sync::mpsc::channel::<Vec<f32>>();
        let recording = capture::start(None, Box::new(|_| {}), Some(tap), None)?;
        let (counter, collector) = collect(chunks);
        Ok(Self {
            tutor: quiet_playback(),
            learner: quiet_playback(),
            recording,
            collector,
            counter,
        })
    }
}

impl Rig for RawRig {
    fn rate(&self) -> u32 {
        self.recording.sample_rate()
    }

    fn mic_position(&self) -> usize {
        self.counter.get()
    }

    fn play_tutor(&self, clip: AudioClip) {
        self.tutor.enqueue(clip);
    }

    fn tutor_playing(&self) -> bool {
        self.tutor.is_playing()
    }

    fn play_learner(&self, clip: AudioClip) {
        self.learner.enqueue(clip);
    }

    fn finish(self: Box<Self>) -> Vec<f32> {
        // Stopping drops the tap, which ends the collector.
        let _ = self.recording.stop();
        self.collector.join().unwrap_or_default()
    }
}

/// The echo-cancelled path the app uses (M7.3): the tutor's `Playback`
/// switched to the voice processing unit's output, and a recording
/// attached to its mic. The stand-in learner plays through rodio, as other
/// audio (which macOS cancels too; see `live_echo`).
pub struct VoiceIoRig {
    tutor: Playback,
    learner: Playback,
    recording: Recording,
    collector: std::thread::JoinHandle<Vec<f32>>,
    counter: Counter,
    /// Last, so it's dropped after the playback and recording using it.
    io: crate::audio::voice_io::VoiceIo,
}

impl VoiceIoRig {
    pub fn start() -> AppResult<Self> {
        use crate::audio::voice_io::{RATE, VoiceIo};
        let io = VoiceIo::start()?;
        let tutor = quiet_playback();
        tutor.set_output(Some(io.output()));
        let (tap, chunks) = std::sync::mpsc::channel::<Vec<f32>>();
        let recording = capture::start_on(io.mic(), RATE, Box::new(|_| {}), Some(tap), None)?;
        let (counter, collector) = collect(chunks);
        Ok(Self {
            tutor,
            learner: quiet_playback(),
            recording,
            collector,
            counter,
            io,
        })
    }
}

impl Rig for VoiceIoRig {
    fn rate(&self) -> u32 {
        self.recording.sample_rate()
    }

    fn mic_position(&self) -> usize {
        self.counter.get()
    }

    fn play_tutor(&self, clip: AudioClip) {
        self.tutor.enqueue(clip);
    }

    fn tutor_playing(&self) -> bool {
        self.tutor.is_playing()
    }

    fn play_learner(&self, clip: AudioClip) {
        self.learner.enqueue(clip);
    }

    fn warmup(&self) -> Duration {
        crate::audio::voice_io::WARMUP
    }

    fn finish(self: Box<Self>) -> Vec<f32> {
        let Self {
            recording,
            collector,
            io,
            ..
        } = *self;
        let _ = recording.stop();
        let mic = collector.join().unwrap_or_default();
        drop(io);
        mic
    }
}

/// Ten replies of the length the tutor gives (prompt v1: 1–3 sentences,
/// ending with a question), starting with the English voice sample.
pub const TUTOR_REPLIES: &[&str] = &[
    crate::tutor::language::ENGLISH.voice_sample,
    "That sounds like a lovely weekend. Did you go anywhere special with your family?",
    "Oh, I love cooking too! What's the dish you make most often at home?",
    "Learning to drive can be stressful at first. How long have you been practicing?",
    "A trip to Portugal sounds amazing. Which city are you most excited to visit?",
    "Good point, working from home has its pros and cons. What do you miss about the office?",
    "Wow, ten kilometers is a long run! How do you stay motivated when the weather is bad?",
    "I see, so your sister is moving to Canada next month. How do you feel about that?",
    "That's a great book choice. What did you think of the ending?",
    "Interesting! If you could change one thing about your job, what would it be?",
];

/// Replies the stand-in learner talks over.
pub const TALK_OVER_REPLIES: &[&str] = &[
    "Morning routines are really personal. Some people love to run before breakfast, others need two coffees first. What does your morning usually look like?",
    "Music can change a whole day. I find that slow songs help me focus when I'm reading or writing. What kind of music do you listen to when you work?",
    "Cities change so quickly these days. New buildings go up every year and old shops disappear. Has your neighborhood changed a lot since you moved there?",
];

/// What the stand-in learner says over the tutor.
pub const LEARNER_LINE: &str = "Wait, sorry, can I ask you something?";

#[cfg(test)]
mod tests {
    use super::*;

    /// A take at 16 kHz with replies as `(start, end)` sample pairs.
    fn take(replies: &[(usize, usize)], learner: Vec<usize>) -> Take {
        Take {
            rate: WHISPER_SAMPLE_RATE,
            replies: replies.iter().map(|&(start, end)| start..end).collect(),
            learner,
            ..Take::default()
        }
    }

    /// Sample index of frame `f` (16 kHz, 512-sample frames).
    fn at(f: usize) -> usize {
        f * FRAME_SAMPLES
    }

    #[test]
    fn echo_over_the_threshold_counts_as_false_barge_ins() {
        let cfg = VadSettings::default(); // 0.85 for 320 ms over the tutor
        let mut probs = vec![0.1; 200];
        // Reply 1 (frames 0..50): a 20-frame (640 ms) burst at 0.95.
        probs[10..30].fill(0.95);
        // Reply 2 (frames 100..150): echo that never reaches the threshold.
        probs[100..150].fill(0.8);
        let r = report(
            &probs,
            &take(&[(0, at(50)), (at(100), at(150))], vec![]),
            &cfg,
        );
        assert_eq!(r.quiet_replies, 2);
        assert_eq!(r.false_starts, 1);
        assert_eq!(r.longest_run_ms, 20 * FRAME_MS);
        assert!((r.peak - 0.95).abs() < 1e-6);
        assert!(r.talk_over_ms.is_empty());
    }

    #[test]
    fn the_echo_tail_after_a_reply_is_scored_too() {
        let mut probs = vec![0.1; 100];
        // The reply ends at frame 40; its echo lasts 14 frames past that.
        probs[40..54].fill(0.95);
        let r = report(
            &probs,
            &take(&[(0, at(40))], vec![]),
            &VadSettings::default(),
        );
        assert_eq!(r.false_starts, 1, "inside ECHO_TAIL");
    }

    #[test]
    fn talk_over_latency_runs_from_the_learner_onset() {
        let cfg = VadSettings::default();
        let mut probs = vec![0.1; 100];
        // The learner starts at frame 20; Silero is sure from frame 22.
        probs[22..60].fill(0.97);
        let r = report(&probs, &take(&[(0, at(80))], vec![at(20)]), &cfg);
        assert_eq!(r.quiet_replies, 0);
        assert_eq!(r.false_starts, 0);
        // 10 frames of 32 ms reach 320 ms; detected at the end of frame 31.
        assert_eq!(r.talk_over_ms, vec![Some((31 + 1 - 20) * FRAME_MS)]);
        assert_eq!(r.talk_over_at, vec![Some(at(32))]);

        let silent = vec![0.1; 100];
        let r = report(&silent, &take(&[(0, at(80))], vec![at(20)]), &cfg);
        assert_eq!(r.talk_over_ms, vec![None]);
    }

    #[test]
    fn the_warmup_is_not_scored() {
        let mut probs = vec![0.1; 100];
        probs[10..30].fill(0.95); // early burst while the canceller adapts
        let mut t = take(&[(0, at(80))], vec![]);
        assert_eq!(report(&probs, &t, &VadSettings::default()).false_starts, 1);
        t.settled_at = at(40);
        let r = report(&probs, &t, &VadSettings::default());
        assert_eq!(r.false_starts, 0);
        assert!(r.peak < 0.2);
    }

    #[test]
    fn sweep_scores_every_combination() {
        let mut probs = vec![0.1; 100];
        probs[10..22].fill(0.65); // 384 ms of residual echo at 0.65
        let rows = sweep(
            &probs,
            &take(&[(0, at(50))], vec![]),
            &VadSettings::default(),
        );
        assert_eq!(rows.len(), SWEEP_THRESHOLDS.len() * SWEEP_HOLDS_MS.len());
        let starts = |t: f32, ms: u32| {
            rows.iter()
                .find(|(rt, rm, _)| *rt == t && *rm == ms)
                .map(|(_, _, r)| r.false_starts)
                .unwrap()
        };
        assert_eq!(starts(0.6, 256), 1, "low and short: the echo fires");
        assert_eq!(starts(0.6, 400), 0, "a longer hold-off outlasts it");
        assert_eq!(starts(0.7, 256), 0, "a higher threshold ignores it");
    }

    #[test]
    fn a_short_take_does_not_panic() {
        let r = report(
            &[0.9; 3],
            &take(&[(0, at(50))], vec![]),
            &VadSettings::default(),
        );
        assert_eq!(r.quiet_replies, 1);
    }

    /// Default Silero path: the app's own download (override with SILERO_VAD).
    fn silero_path() -> std::path::PathBuf {
        std::env::var_os("SILERO_VAD")
            .map(Into::into)
            .unwrap_or_else(|| {
                let home = std::env::var_os("HOME").expect("HOME");
                std::path::Path::new(&home)
                    .join("Library/Application Support/dev.yappa.app/models/vad/silero_vad.onnx")
            })
    }

    #[cfg(target_os = "macos")]
    fn say(voice: &str, text: &str) -> AudioClip {
        crate::tts::system::synthesize_blocking(voice, 1.0, text).expect("say")
    }

    /// The tutor's replies (10 quiet, 3 talked over) and the learner's line.
    #[cfg(target_os = "macos")]
    fn clips() -> (Vec<AudioClip>, Vec<AudioClip>, AudioClip) {
        let tutor = std::env::var("YAPPA_ECHO_VOICE").unwrap_or_else(|_| "Samantha".into());
        let learner = std::env::var("YAPPA_ECHO_LEARNER").unwrap_or_else(|_| "Daniel".into());
        (
            TUTOR_REPLIES.iter().map(|t| say(&tutor, t)).collect(),
            TALK_OVER_REPLIES.iter().map(|t| say(&tutor, t)).collect(),
            say(&learner, LEARNER_LINE),
        )
    }

    /// Writes `samples` as a 16-bit WAV when YAPPA_ECHO_WAV_DIR is set.
    fn save_wav(name: &str, samples: &[f32], rate: u32) {
        let Some(dir) = std::env::var_os("YAPPA_ECHO_WAV_DIR") else {
            return;
        };
        let path = std::path::Path::new(&dir).join(name);
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(&path, spec).unwrap();
        for s in samples {
            w.write_sample((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)
                .unwrap();
        }
        w.finalize().unwrap();
        println!("wrote {}", path.display());
    }

    /// Plays 13 tutor replies (~90 s) on the default output while recording
    /// the default mic, then prints what the barge-in rule would do. Run it
    /// on the MacBook's speakers at normal volume, in a quiet room:
    /// `cargo test live_echo -- --ignored --nocapture`
    ///
    /// `YAPPA_ECHO_RIG=voice-io` measures the echo-cancelled path (Voice
    /// Processing I/O); the default `raw` rig is today's cpal + rodio.
    /// `YAPPA_ECHO_WAV_DIR=<dir>` saves the mic audio for listening.
    /// `YAPPA_ECHO_HUMAN=1` asks you to talk over the last 3 replies instead
    /// of playing a second voice.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn live_echo() {
        use crate::vad::silero::SileroVad;
        let cfg = VadSettings::default();
        let rig_name = std::env::var("YAPPA_ECHO_RIG").unwrap_or_else(|_| "raw".into());
        println!(
            "rig {rig_name}, output: built-in speakers = {}, barge-in rule {:.2} for {} ms",
            crate::audio::devices::output_is_built_in_speakers(),
            cfg.barge_in_threshold,
            cfg.barge_in_ms
        );
        let (quiet, talk_over, learner) = clips();
        // A real person talking over the tutor (the stand-in voice comes out
        // of the same speakers, and Voice Processing I/O cancels all of
        // the Mac's own output, so it can't stand in for rig A).
        let human = std::env::var_os("YAPPA_ECHO_HUMAN").is_some();
        if human {
            println!("Stay quiet for 10 replies, then talk over the next 3 when told.");
        }
        let rig: Box<dyn Rig> = match rig_name.as_str() {
            "raw" => Box::new(RawRig::start().expect("open the mic")),
            "voice-io" => Box::new(VoiceIoRig::start().expect("start voice processing")),
            other => panic!("unknown rig {other}"),
        };
        let take = record(rig, &quiet, &talk_over, (!human).then_some(&learner)).unwrap();
        let model = silero_path();
        let score = |label: &str, mic: &[f32]| {
            let mut vad = SileroVad::load(&model).expect("Silero model");
            let probs = probabilities(&mut vad, mic, take.rate).unwrap();
            println!("{label}: {}", report(&probs, &take, &cfg));
            save_wav(&format!("echo-{label}.wav"), mic, take.rate);
        };
        score(&rig_name, &take.mic);

        // M7.5: the same take under other barge-in rules.
        let mut vad = SileroVad::load(&model).expect("Silero model");
        let probs = probabilities(&mut vad, &take.mic, take.rate).unwrap();
        println!("sweep (threshold, hold-off):");
        for (threshold, hold, r) in sweep(&probs, &take, &cfg) {
            println!("  {threshold:.2} {hold:>3} ms: {r}");
        }
        transcribe_barge_ins(&take, &report(&probs, &take, &cfg));
    }

    /// What Whisper hears from each barge-in: the `PREROLL` kept before
    /// `SpeechStart` plus 2.5 s after (the tutor keeps talking here, unlike
    /// the app, where it stops). The tutor's words at the start would mean
    /// the pre-roll still holds its echo. Uses YAPPA_WHISPER_MODEL, or the
    /// app's base.en download.
    #[cfg(target_os = "macos")]
    fn transcribe_barge_ins(take: &Take, r: &Report) {
        use crate::stt::SttEngine;
        use crate::stt::whisper::WhisperStt;
        let path = std::env::var_os("YAPPA_WHISPER_MODEL")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                let home = std::env::var_os("HOME").expect("HOME");
                std::path::Path::new(&home)
                    .join("Library/Application Support/dev.yappa.app/models/stt/ggml-base.en.bin")
            });
        if !path.exists() {
            println!(
                "(no Whisper model at {}: skipping transcripts)",
                path.display()
            );
            return;
        }
        let stt = WhisperStt::from_path(path);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let rate = take.rate as usize;
        let preroll = rate * crate::audio::capture::PREROLL.as_millis() as usize / 1000;
        for at in r.talk_over_at.iter().flatten() {
            let window =
                &take.mic[at.saturating_sub(preroll)..(at + rate * 5 / 2).min(take.mic.len())];
            let pcm = resample_mono(window, take.rate, WHISPER_SAMPLE_RATE).unwrap();
            let text = rt
                .block_on(stt.transcribe(pcm, "en", "test"))
                .map(|t| t.text)
                .unwrap_or_else(|e| format!("(error: {e})"));
            println!(
                "barge-in at {:.1} s heard: {text:?}",
                *at as f64 / take.rate as f64
            );
        }
    }
}
