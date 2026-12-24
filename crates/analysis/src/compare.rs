use clockworkdsp_engine::AudioBuffer;
use serde::Serialize;

use crate::spectrum::{FFT_SIZE, MelBank, PowerFft, frame_starts};
use crate::{Analysis, mono_48k, round, summary};

const BANDS: usize = 64;
const FLOOR_DB: f64 = -80.0;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MetricDifference {
    pub metric: &'static str,
    pub a: Option<f64>,
    pub b: Option<f64>,
    /// `b - a`, if both exist.
    pub delta: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Comparison {
    pub metrics: Vec<MetricDifference>,
    /// Mean absolute difference of the mel spectrograms in dB.
    pub spectral_distance_db: f64,
    pub summary: String,
}

/// Compares two sounds whose measurements are already known.
pub fn compare(a: (&AudioBuffer, &Analysis), b: (&AudioBuffer, &Analysis)) -> Comparison {
    let (x, y) = (a.1, b.1);
    let metrics = [
        ("duration_s", Some(x.duration_s), Some(y.duration_s)),
        ("peak_dbfs", x.peak_dbfs, y.peak_dbfs),
        ("integrated_lufs", x.integrated_lufs, y.integrated_lufs),
        (
            "momentary_max_lufs",
            x.momentary_max_lufs,
            y.momentary_max_lufs,
        ),
        ("attack_ms", x.attack_ms, y.attack_ms),
        ("decay_ms", x.decay_ms, y.decay_ms),
        ("f0_hz", x.f0_hz, y.f0_hz),
        (
            "spectral_centroid_hz",
            x.spectral_centroid_hz,
            y.spectral_centroid_hz,
        ),
        (
            "spectral_flatness",
            x.spectral_flatness,
            y.spectral_flatness,
        ),
        (
            "onset_count",
            Some(x.onsets_s.len() as f64),
            Some(y.onsets_s.len() as f64),
        ),
        (
            "silence_ratio",
            Some(x.silence_ratio),
            Some(y.silence_ratio),
        ),
        (
            "clipped_samples",
            Some(x.clipped_samples as f64),
            Some(y.clipped_samples as f64),
        ),
        ("dc_offset", Some(x.dc_offset), Some(y.dc_offset)),
    ]
    .map(|(metric, a, b)| MetricDifference {
        metric,
        a,
        b,
        delta: a.zip(b).map(|(a, b)| round(b - a, 5)),
    });
    let distance = round(spectral_distance(a.0, b.0), 2);
    Comparison {
        summary: summary::describe_difference(x, y, distance),
        metrics: metrics.into(),
        spectral_distance_db: distance,
    }
}

fn spectral_distance(a: &AudioBuffer, b: &AudioBuffer) -> f64 {
    let finite = |audio: &AudioBuffer| -> Vec<f32> {
        let mut mono = mono_48k(audio);
        mono.iter_mut()
            .filter(|v| !v.is_finite())
            .for_each(|v| *v = 0.0);
        mono
    };
    let (a, b) = (finite(a), finite(b));
    let bank = MelBank::new(FFT_SIZE, BANDS);
    let mut fft = PowerFft::new(FFT_SIZE);
    let mut power = vec![0.0; fft.bins()];
    let mut sum = 0.0;
    let mut frames = 0.0;
    for start in frame_starts(a.len().max(b.len())) {
        fft.power(&a, start as isize, &mut power);
        let levels: Vec<f64> = bank.levels(&power, FLOOR_DB).collect();
        fft.power(&b, start as isize, &mut power);
        sum += bank
            .levels(&power, FLOOR_DB)
            .zip(&levels)
            .map(|(x, y)| (x - y).abs())
            .sum::<f64>();
        frames += 1.0;
    }
    sum / (frames * BANDS as f64)
}
