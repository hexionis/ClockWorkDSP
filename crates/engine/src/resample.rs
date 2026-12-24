use crate::fir::{kaiser, sinc};

/// Zero crossings of the interpolation kernel on each side.
const CROSSINGS: f64 = 32.0;
/// Table entries per zero crossing.
const RESOLUTION: usize = 512;

/// Offline sample rate conversion with a windowed sinc.
pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() {
        return input.to_vec();
    }
    let table: Vec<f64> = (0..=CROSSINGS as usize * RESOLUTION + 1)
        .map(|i| {
            let x = i as f64 / RESOLUTION as f64;
            sinc(x) * kaiser(x / CROSSINGS, 8.0)
        })
        .collect();
    let kernel = |x: f64| {
        let position = x.abs() * RESOLUTION as f64;
        let index = position as usize;
        match (table.get(index), table.get(index + 1)) {
            (Some(a), Some(b)) => a + (b - a) * (position - index as f64),
            _ => 0.0,
        }
    };
    let ratio = f64::from(from) / f64::from(to);
    // Cutoff relative to the input rate, slightly below Nyquist.
    let cutoff = 0.94 * (1.0 / ratio).min(1.0);
    let half_width = CROSSINGS / cutoff;
    let frames = (input.len() as f64 / ratio).round().max(1.0) as usize;
    (0..frames)
        .map(|n| {
            let center = n as f64 * ratio;
            let first = (center - half_width).ceil().max(0.0) as usize;
            let last = ((center + half_width).floor() as usize).min(input.len() - 1);
            let sum: f64 = (first..=last)
                .map(|i| f64::from(input[i]) * kernel((i as f64 - center) * cutoff))
                .sum();
            (sum * cutoff) as f32
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_sine_intact() {
        let tone = |rate: u32, n: usize| -> Vec<f32> {
            (0..n)
                .map(|i| (std::f64::consts::TAU * 1000.0 * i as f64 / f64::from(rate)).sin() as f32)
                .collect()
        };
        for from in [8_000, 44_100, 192_000] {
            let out = resample(&tone(from, from as usize), from, 48_000);
            let expected = tone(48_000, 48_000);
            assert_eq!(out.len(), 48_000);
            for i in 5_000..43_000 {
                assert!((out[i] - expected[i]).abs() < 2e-3, "{from} Hz, frame {i}");
            }
        }
    }
}
