//! Pitch-preserving time-stretch (WSOLA), for slow replays of tutor speech.
//!
//! Engines such as Phonon have no speed control, so "slow" is made after
//! synthesis, independent of the engine. WSOLA (Waveform Similarity
//! Overlap-Add) cuts the input into short overlapping windows and lays them
//! out further apart (slower) or closer together (faster). Each window is
//! picked from a small search range around its nominal position: the one
//! that lines up best with how the previous window would naturally continue.
//! That keeps the waveform phase-aligned, so the voice keeps its pitch and
//! doesn't warble. Hand-written to avoid GPL time-stretch libraries
//! (rubberband, soundtouch).

use crate::tts::AudioClip;

/// Window length: ~30 ms, a few pitch periods of speech.
const WINDOW_SECS: f32 = 0.030;
/// How far a window may move to find the best match: ±5 ms, at least half a
/// pitch period of a low (100 Hz) voice.
const TOLERANCE_SECS: f32 = 0.005;

/// Play `clip` at `speed` (0.75 = 25% slower) without changing its pitch.
/// The result is about `len / speed` samples long. `speed` is clamped to
/// 0.25..=4.0; 1.0 (or an empty clip) returns the clip unchanged.
pub fn time_stretch(clip: &AudioClip, speed: f32) -> AudioClip {
    let speed = if speed.is_finite() {
        speed.clamp(0.25, 4.0)
    } else {
        1.0
    };
    if (speed - 1.0).abs() < 1e-3 || clip.samples.is_empty() || clip.sample_rate == 0 {
        return clip.clone();
    }
    let rate = clip.sample_rate as f32;
    let win = ((rate * WINDOW_SECS) as usize).max(16) & !1; // even, so hop = win / 2
    let hop_out = win / 2;
    let hop_in = hop_out as f64 * speed as f64;
    let tol = ((rate * TOLERANCE_SECS) as usize).max(1);

    // Pad the end with silence so every window has a full input frame.
    let n = clip.samples.len();
    let mut input = Vec::with_capacity(n + win + tol);
    input.extend_from_slice(&clip.samples);
    input.resize(n + win + tol, 0.0);
    let last_start = input.len() - win;

    let out_len = (n as f64 / speed as f64).round() as usize;
    let mut out = vec![0.0f32; out_len + win];
    let mut weight = vec![0.0f32; out_len + win];
    // Periodic Hann: at 50% overlap the windows add up to 1.
    let window: Vec<f32> = (0..win)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / win as f32).cos())
        .collect();

    let mut prev: Option<usize> = None;
    let mut k = 0usize;
    loop {
        let out_pos = k * hop_out;
        if out_pos >= out_len {
            break;
        }
        let nominal = ((k as f64 * hop_in).round() as usize).min(last_start);
        let start = match prev {
            None => nominal,
            Some(p) => best_match(&input, (p + hop_out).min(last_start), nominal, tol, hop_out),
        };
        let frame = &input[start..start + win];
        for (i, (&x, &w)) in frame.iter().zip(&window).enumerate() {
            out[out_pos + i] += x * w;
            weight[out_pos + i] += w;
        }
        prev = Some(start);
        k += 1;
    }

    // Divide by the summed window so the edges (where only one window
    // contributes) keep their level instead of fading.
    out.truncate(out_len);
    for (s, &w) in out.iter_mut().zip(&weight) {
        *s = if w > 1e-4 { *s / w } else { 0.0 };
    }
    AudioClip {
        samples: out,
        sample_rate: clip.sample_rate,
    }
}

/// The start in `nominal ± tol` whose first `len` samples correlate best
/// with the natural continuation at `target`.
fn best_match(input: &[f32], target: usize, nominal: usize, tol: usize, len: usize) -> usize {
    let last_start = input.len() - 2 * len;
    let template = &input[target..target + len];
    let lo = nominal.saturating_sub(tol);
    let hi = (nominal + tol).min(last_start);
    let mut best = nominal.min(last_start);
    let mut best_score = f32::NEG_INFINITY;
    for pos in lo..=hi {
        let score: f32 = template
            .iter()
            .zip(&input[pos..pos + len])
            .map(|(a, b)| a * b)
            .sum();
        if score > best_score {
            best_score = score;
            best = pos;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 24_000;

    fn sine(freq: f32, secs: f32) -> AudioClip {
        let n = (RATE as f32 * secs) as usize;
        AudioClip {
            samples: (0..n)
                .map(|i| (i as f32 * freq * std::f32::consts::TAU / RATE as f32).sin() * 0.5)
                .collect(),
            sample_rate: RATE,
        }
    }

    /// Rising zero crossings per second, a rough pitch estimate.
    fn pitch(clip: &AudioClip) -> f32 {
        let crossings = clip
            .samples
            .windows(2)
            .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
            .count();
        crossings as f32 * clip.sample_rate as f32 / clip.samples.len() as f32
    }

    #[test]
    fn slow_output_is_longer_by_the_factor() {
        let input = sine(220.0, 2.0);
        let out = time_stretch(&input, 0.75);
        let expected = input.samples.len() as f32 / 0.75;
        assert!((out.samples.len() as f32 - expected).abs() <= 1.0);
        assert_eq!(out.sample_rate, RATE);
    }

    #[test]
    fn fast_output_is_shorter_by_the_factor() {
        let input = sine(220.0, 2.0);
        let out = time_stretch(&input, 1.5);
        let expected = input.samples.len() as f32 / 1.5;
        assert!((out.samples.len() as f32 - expected).abs() <= 1.0);
    }

    #[test]
    fn keeps_pitch_and_level_without_nans() {
        let input = sine(220.0, 2.0);
        let out = time_stretch(&input, 0.75);
        assert!(out.samples.iter().all(|s| s.is_finite()));
        let peak = out.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.4 && peak < 0.6, "level kept, got peak {peak}");
        let (p_in, p_out) = (pitch(&input), pitch(&out));
        assert!(
            (p_out - p_in).abs() / p_in < 0.03,
            "pitch {p_in} Hz became {p_out} Hz"
        );
    }

    #[test]
    fn handles_edge_cases() {
        let empty = AudioClip {
            samples: vec![],
            sample_rate: RATE,
        };
        assert!(time_stretch(&empty, 0.75).samples.is_empty());

        let tiny = AudioClip {
            samples: vec![0.1; 10],
            sample_rate: RATE,
        };
        let out = time_stretch(&tiny, 0.75);
        assert_eq!(out.samples.len(), 13);
        assert!(out.samples.iter().all(|s| s.is_finite()));

        let input = sine(220.0, 0.5);
        assert_eq!(time_stretch(&input, 1.0).samples, input.samples);
        assert_eq!(time_stretch(&input, f32::NAN).samples, input.samples);
    }

    #[tokio::test]
    async fn stretches_stub_engine_output() {
        use crate::tts::{TtsEngine, TtsOptions, stub::StubTts};
        let clip = StubTts
            .synthesize("How was your weekend?", &TtsOptions::default())
            .await
            .unwrap();
        let out = time_stretch(&clip, 0.75);
        let ratio = out.samples.len() as f32 / clip.samples.len() as f32;
        assert!((ratio - 1.0 / 0.75).abs() < 0.01);
        assert!(out.samples.iter().all(|s| s.is_finite()));
    }
}
