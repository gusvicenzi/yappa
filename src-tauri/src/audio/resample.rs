//! Resample captured audio to the 16 kHz mono that Whisper expects.
//!
//! Uses rubato's synchronous FFT resampler: the ratio is fixed (e.g. 48 kHz
//! to 16 kHz) and we have the whole clip at once, which is its best case.

use audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler};

use crate::error::{AppError, AppResult};

pub const WHISPER_SAMPLE_RATE: u32 = 16_000;

/// Resample mono `samples` from `from_hz` to `to_hz`.
pub fn resample_mono(samples: &[f32], from_hz: u32, to_hz: u32) -> AppResult<Vec<f32>> {
    if from_hz == to_hz || samples.is_empty() {
        return Ok(samples.to_vec());
    }
    let err = |e: &dyn std::fmt::Display| AppError::Engine {
        engine: "resampler".into(),
        message: e.to_string(),
    };

    let mut resampler = Fft::<f32>::new(from_hz as usize, to_hz as usize, 1024, 1, FixedSync::Both)
        .map_err(|e| err(&e))?;

    let input = InterleavedSlice::new(samples, 1, samples.len()).map_err(|e| err(&e))?;
    let out_len = resampler.process_all_needed_output_len(samples.len());
    let mut out = vec![0.0f32; out_len];
    let mut output = InterleavedSlice::new_mut(&mut out, 1, out_len).map_err(|e| err(&e))?;

    let (_consumed, produced) = resampler
        .process_all_into_buffer(&input, &mut output, samples.len(), None)
        .map_err(|e| err(&e))?;
    out.truncate(produced);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::*;

    fn sine(freq: f32, rate: u32, secs: f32) -> Vec<f32> {
        let n = (rate as f32 * secs) as usize;
        (0..n)
            .map(|i| (TAU * freq * i as f32 / rate as f32).sin() * 0.5)
            .collect()
    }

    /// Count upward zero crossings to estimate the frequency.
    fn freq_of(samples: &[f32], rate: u32) -> f32 {
        let crossings = samples
            .windows(2)
            .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
            .count();
        crossings as f32 / (samples.len() as f32 / rate as f32)
    }

    #[test]
    fn downsamples_48k_to_16k_keeping_pitch_and_length() {
        let input = sine(440.0, 48_000, 1.0);
        let out = resample_mono(&input, 48_000, WHISPER_SAMPLE_RATE).unwrap();
        let expected = 16_000;
        assert!(
            (out.len() as i64 - expected).abs() < 160,
            "len {} vs {expected}",
            out.len()
        );
        let f = freq_of(&out, WHISPER_SAMPLE_RATE);
        assert!((f - 440.0).abs() < 5.0, "frequency {f}");
        let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((peak - 0.5).abs() < 0.05, "amplitude {peak}");
    }

    #[test]
    fn handles_44_1k_and_short_clips() {
        let out = resample_mono(&sine(300.0, 44_100, 0.05), 44_100, 16_000).unwrap();
        assert!((out.len() as i64 - 800).abs() < 40, "len {}", out.len());
    }

    #[test]
    fn same_rate_and_empty_are_passthrough() {
        assert_eq!(
            resample_mono(&[0.1, 0.2], 16_000, 16_000).unwrap(),
            [0.1, 0.2]
        );
        assert!(resample_mono(&[], 48_000, 16_000).unwrap().is_empty());
    }
}
