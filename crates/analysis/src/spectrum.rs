use std::f64::consts::TAU;
use std::sync::Arc;

use clockworkdsp_engine::SAMPLE_RATE;
use realfft::{RealFftPlanner, RealToComplex, num_complex::Complex};

use crate::{Partial, round};

pub(crate) const FFT_SIZE: usize = 2048;
pub(crate) const HOP: usize = 512;
const MAX_PARTIALS: usize = 10;

/// Hann windowed FFT that returns power per bin. A full scale sine reaches 1.
pub(crate) struct PowerFft {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    scale: f64,
    input: Vec<f32>,
    output: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
}

impl PowerFft {
    pub fn new(size: usize) -> Self {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(size);
        let window: Vec<f32> = (0..size)
            .map(|i| (0.5 - 0.5 * (TAU * i as f64 / size as f64).cos()) as f32)
            .collect();
        let sum: f64 = window.iter().map(|v| f64::from(*v)).sum();
        Self {
            input: fft.make_input_vec(),
            output: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            fft,
            window,
            scale: 2.0 / sum,
        }
    }

    pub fn bins(&self) -> usize {
        self.output.len()
    }

    /// Transforms the window that starts at `start`. Samples outside of the
    /// signal count as silence.
    pub fn power(&mut self, signal: &[f32], start: isize, out: &mut [f64]) {
        for (i, x) in self.input.iter_mut().enumerate() {
            let sample = usize::try_from(start + i as isize)
                .ok()
                .and_then(|index| signal.get(index));
            *x = sample.unwrap_or(&0.0) * self.window[i];
        }
        // The buffers come from the plan itself, so their sizes always match.
        let _ = self
            .fft
            .process_with_scratch(&mut self.input, &mut self.output, &mut self.scratch);
        for (bin, power) in self.output.iter().zip(out) {
            *power = f64::from(bin.norm_sqr()) * self.scale * self.scale;
        }
    }
}

/// Start positions of analysis frames that together cover the signal.
pub(crate) fn frame_starts(len: usize) -> impl Iterator<Item = usize> {
    let count = 1 + len.saturating_sub(FFT_SIZE).div_ceil(HOP);
    (0..count).map(|i| i * HOP)
}

/// Start positions of frames whose centers run from the first sample to the
/// last. The window is zero at its edges, so frames that start with the signal
/// would hide its attack.
pub(crate) fn centered_starts(len: usize) -> impl Iterator<Item = isize> {
    (0..=len.div_ceil(HOP)).map(|i| (i * HOP) as isize - (FFT_SIZE / 2) as isize)
}

/// Triangular filters, evenly spaced on the mel scale.
pub(crate) struct MelBank {
    bands: Vec<Vec<(usize, f64)>>,
}

impl MelBank {
    pub fn new(fft_size: usize, bands: usize) -> Self {
        let to_mel = |hz: f64| 2595.0 * (1.0 + hz / 700.0).log10();
        let to_hz = |mel: f64| 700.0 * (10f64.powf(mel / 2595.0) - 1.0);
        let (low, high) = (to_mel(20.0), to_mel(20_000.0));
        let bin_hz = f64::from(SAMPLE_RATE) / fft_size as f64;
        let edge = |i: usize| to_hz(low + (high - low) * i as f64 / (bands + 1) as f64) / bin_hz;
        let bands = (0..bands)
            .map(|b| {
                let (left, center, right) = (edge(b), edge(b + 1), edge(b + 2));
                let mut weights: Vec<(usize, f64)> = (left.ceil() as usize..=right as usize)
                    .map(|bin| {
                        let x = bin as f64;
                        let rising = (x - left) / (center - left);
                        let falling = (right - x) / (right - center);
                        (bin, rising.min(falling))
                    })
                    .filter(|(_, w)| *w > 0.0)
                    .collect();
                let sum: f64 = weights.iter().map(|w| w.1).sum();
                if weights.is_empty() {
                    // Low bands can be narrower than one bin.
                    weights.push((center.round() as usize, 1.0));
                } else {
                    weights.iter_mut().for_each(|w| w.1 /= sum);
                }
                weights
            })
            .collect();
        Self { bands }
    }

    /// Band levels in dB, never below `floor_db`.
    pub fn levels<'a>(&'a self, power: &'a [f64], floor_db: f64) -> impl Iterator<Item = f64> + 'a {
        self.bands.iter().map(move |band| {
            let sum: f64 = band.iter().map(|(bin, w)| power[*bin] * w).sum();
            (10.0 * sum.max(1e-30).log10()).max(floor_db)
        })
    }
}

/// Power spectrum averaged over the whole sound.
pub(crate) struct MeanSpectrum {
    power: Vec<f64>,
}

impl MeanSpectrum {
    pub fn new(mono: &[f32]) -> Self {
        let mut fft = PowerFft::new(FFT_SIZE);
        let mut frame = vec![0.0; fft.bins()];
        let mut power = vec![0.0; fft.bins()];
        let mut count = 0.0;
        for start in centered_starts(mono.len()) {
            fft.power(mono, start, &mut frame);
            power.iter_mut().zip(&frame).for_each(|(sum, v)| *sum += v);
            count += 1.0;
        }
        power.iter_mut().for_each(|v| *v /= count);
        Self { power }
    }

    fn bin_hz() -> f64 {
        f64::from(SAMPLE_RATE) / FFT_SIZE as f64
    }

    fn audible(&self) -> Option<&[f64]> {
        let bins = &self.power[1..(20_000.0 / Self::bin_hz()) as usize + 1];
        (bins.iter().sum::<f64>() > 1e-15).then_some(bins)
    }

    pub fn centroid(&self) -> Option<f64> {
        let bins = self.audible()?;
        let weighted: f64 = bins
            .iter()
            .enumerate()
            .map(|(i, p)| (i + 1) as f64 * Self::bin_hz() * p)
            .sum();
        Some(weighted / bins.iter().sum::<f64>())
    }

    pub fn flatness(&self) -> Option<f64> {
        let bins = self.audible()?;
        let n = bins.len() as f64;
        let log_mean = bins.iter().map(|p| p.max(1e-30).ln()).sum::<f64>() / n;
        Some(log_mean.exp() / (bins.iter().sum::<f64>() / n))
    }

    pub fn partials(&self) -> Vec<Partial> {
        const REACH: usize = 3;
        if self.audible().is_none() {
            return Vec::new();
        }
        let db: Vec<f64> = self
            .power
            .iter()
            .map(|p| 10.0 * p.max(1e-30).log10())
            .collect();
        let mut peaks: Vec<(f64, f64)> = (1..db.len() - REACH)
            .filter(|&i| {
                let around = &db[i.saturating_sub(REACH)..=i + REACH];
                around.iter().all(|v| *v <= db[i]) && db[i] > db[i + 1]
            })
            .map(|i| {
                let (a, b, c) = (db[i - 1], db[i], db[i + 1]);
                let curvature = a - 2.0 * b + c;
                let offset = if curvature < 0.0 {
                    0.5 * (a - c) / curvature
                } else {
                    0.0
                };
                let level = b - 0.25 * (a - c) * offset;
                ((i as f64 + offset) * Self::bin_hz(), level)
            })
            .collect();
        peaks.sort_by(|a, b| b.1.total_cmp(&a.1));
        let top = peaks.first().map_or(0.0, |p| p.1);
        peaks
            .into_iter()
            .take(MAX_PARTIALS)
            .map(|(hz, level)| Partial {
                freq_hz: round(hz, 1),
                level_db: round(level - top, 1),
            })
            .filter(|p| p.level_db >= -60.0)
            .collect()
    }
}
