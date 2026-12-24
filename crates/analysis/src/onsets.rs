use clockworkdsp_engine::SAMPLE_RATE;

use crate::levels::envelope;
use crate::spectrum::{MelBank, PowerFft};

const SIZE: usize = 1024;
const HOP: usize = 240;
const BANDS: usize = 24;
const FLOOR_DB: f64 = -80.0;
/// Average rise over all bands, above the local median, that counts as a hit.
const THRESHOLD_DB: f64 = 3.0;
/// Frames on each side: 50 ms.
const REACH: usize = 10;

/// Onset times in seconds, from peaks of the logarithmic spectral flux.
pub(crate) fn detect(mono: &[f32]) -> Vec<f64> {
    let mut fft = PowerFft::new(SIZE);
    let bank = MelBank::new(SIZE, BANDS);
    let mut power = vec![0.0; fft.bins()];
    let mut previous = [FLOOR_DB; BANDS];
    let frames = (mono.len() + SIZE).div_ceil(HOP);
    // Frame 0 ends where the sound starts, so an immediate attack is a rise.
    let position = |frame: usize| (frame * HOP) as isize - SIZE as isize;
    let flux: Vec<f64> = (0..frames)
        .map(|frame| {
            fft.power(mono, position(frame), &mut power);
            let mut rise = 0.0;
            for (old, new) in previous.iter_mut().zip(bank.levels(&power, FLOOR_DB)) {
                rise += (new - *old).max(0.0);
                *old = new;
            }
            rise / BANDS as f64
        })
        .collect();

    let env = envelope(mono);
    let mut onsets: Vec<usize> = Vec::new();
    for (i, value) in flux.iter().enumerate() {
        let around = &flux[i.saturating_sub(REACH)..(i + REACH + 1).min(flux.len())];
        let mut sorted = around.to_vec();
        sorted.sort_by(f64::total_cmp);
        let median = sorted[sorted.len() / 2];
        let is_peak = around.iter().all(|v| v <= value);
        if !is_peak || *value < median + THRESHOLD_DB {
            continue;
        }
        if is_ending(&env, position(i)) {
            continue;
        }
        let sample = refine(&env, position(i));
        let far = onsets
            .last()
            .is_none_or(|last| sample >= last + REACH * HOP);
        if far {
            onsets.push(sample);
        }
    }
    onsets
        .into_iter()
        .map(|s| s as f64 / f64::from(SAMPLE_RATE))
        .collect()
}

/// Cutting a sound off also spreads its spectrum and looks like a rise. Then
/// the newest part of the frame is much quieter than the oldest.
fn is_ending(env: &[f64], start: isize) -> bool {
    let level = |from: usize, len: usize| {
        let sum: f64 = (from..from + len)
            .filter_map(|i| usize::try_from(start + i as isize).ok())
            .filter_map(|i| env.get(i))
            .map(|v| v * v)
            .sum();
        (sum / len as f64).sqrt()
    };
    level(SIZE - HOP, HOP) < 0.5 * level(0, SIZE / 2)
}

/// Moves an onset from its analysis frame to the steepest rise inside it.
fn refine(env: &[f64], start: isize) -> usize {
    let step = SAMPLE_RATE as usize / 1000;
    let from = start.max(0) as usize;
    let to = ((start + (SIZE + HOP) as isize).max(0) as usize).min(env.len());
    if start <= 0 && env.iter().take(step).any(|v| *v > 1e-3) {
        return 0;
    }
    (from..to)
        .map(|i| {
            let next = env[(i + step).min(env.len() - 1)];
            (i, next - env[i])
        })
        .fold((from, f64::MIN), |a, b| if b.1 > a.1 { b } else { a })
        .0
}
