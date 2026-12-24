//! Measurements, plain language summaries and spectrograms.
//!
//! This crate only receives audio data. It does not know how it was made.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

mod compare;
mod levels;
mod onsets;
mod pitch;
mod spectrogram;
mod spectrum;
mod summary;

use clockworkdsp_engine::{AudioBuffer, SAMPLE_RATE, amplitude_to_db, resample};
use serde::Serialize;

pub use compare::{Comparison, MetricDifference, compare};
pub use spectrogram::{SPECTROGRAM_HEIGHT, SPECTROGRAM_WIDTH, spectrogram_png};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Partial {
    pub freq_hz: f64,
    /// Relative to the strongest partial.
    pub level_db: f64,
}

/// Every value that cannot be measured is `None`, never a made-up number.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Analysis {
    pub schema_version: u32,
    pub sample_rate_hz: u32,
    pub channels: usize,
    pub duration_s: f64,
    pub peak_dbfs: Option<f64>,
    pub integrated_lufs: Option<f64>,
    pub momentary_max_lufs: Option<f64>,
    pub attack_ms: Option<f64>,
    pub decay_ms: Option<f64>,
    pub f0_hz: Option<f64>,
    pub f0_track: Vec<[f64; 2]>,
    pub partials: Vec<Partial>,
    pub spectral_centroid_hz: Option<f64>,
    pub spectral_flatness: Option<f64>,
    pub onsets_s: Vec<f64>,
    pub silence_ratio: f64,
    pub clipped_samples: u64,
    pub non_finite_samples: u64,
    pub dc_offset: f64,
    pub summary: String,
}

pub(crate) fn round(value: f64, decimals: i32) -> f64 {
    let factor = 10f64.powi(decimals);
    // Adding zero turns -0.0 into 0.0.
    (value * factor).round() / factor + 0.0
}

/// Average of all channels at the internal sample rate.
pub(crate) fn mono_48k(audio: &AudioBuffer) -> Vec<f32> {
    let scale = 1.0 / audio.channels.len().max(1) as f32;
    let mono: Vec<f32> = (0..audio.frames())
        .map(|i| audio.channels.iter().map(|c| c[i]).sum::<f32>() * scale)
        .collect();
    resample(&mono, audio.sample_rate, SAMPLE_RATE)
}

/// Replaces NaN and infinity with silence and counts them.
fn sanitize(audio: &AudioBuffer) -> (AudioBuffer, u64) {
    let mut clean = audio.clone();
    let mut count = 0;
    for sample in clean.channels.iter_mut().flatten() {
        if !sample.is_finite() {
            *sample = 0.0;
            count += 1;
        }
    }
    (clean, count)
}

pub fn analyze(audio: &AudioBuffer) -> Analysis {
    let (audio, non_finite_samples) = sanitize(audio);
    let mono = mono_48k(&audio);
    let peak = levels::peak(&audio);
    let loudness = levels::loudness(&audio);
    let shape = levels::attack_and_decay(&mono);
    let pitch = pitch::track(&mono);
    let spectrum = spectrum::MeanSpectrum::new(&mono);
    let mut analysis = Analysis {
        schema_version: 1,
        sample_rate_hz: audio.sample_rate,
        channels: audio.channels.len(),
        duration_s: round(audio.duration_seconds(), 4),
        peak_dbfs: (peak > 0.0).then(|| round(f64::from(amplitude_to_db(peak)), 2)),
        integrated_lufs: loudness.integrated.map(|v| round(v, 1)),
        momentary_max_lufs: loudness.momentary_max.map(|v| round(v, 1)),
        attack_ms: shape.map(|s| round(s.attack_seconds * 1000.0, 1)),
        decay_ms: shape.map(|s| round(s.decay_seconds * 1000.0, 1)),
        f0_hz: pitch.median_hz.map(|v| round(v, 1)),
        f0_track: pitch
            .track
            .iter()
            .map(|(t, hz)| [round(*t, 3), round(*hz, 1)])
            .collect(),
        partials: spectrum.partials(),
        spectral_centroid_hz: spectrum.centroid().map(|v| round(v, 1)),
        spectral_flatness: spectrum.flatness().map(|v| round(v, 4)),
        onsets_s: onsets::detect(&mono)
            .into_iter()
            .map(|t| round(t, 3))
            .collect(),
        silence_ratio: round(levels::silence_ratio(&mono), 3),
        clipped_samples: levels::clipped_samples(&audio),
        non_finite_samples,
        dc_offset: round(levels::dc_offset(&audio), 5),
        summary: String::new(),
    };
    analysis.summary = summary::describe(&analysis);
    analysis
}
