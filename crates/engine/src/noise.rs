use std::f64::consts::TAU;
use std::sync::OnceLock;

use crate::SAMPLE_RATE;
use crate::rng::Xoshiro256pp;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoiseColor {
    White,
    Pink,
    Brown,
}

/// Long-term RMS of every color, about -12 dBFS.
const TARGET_RMS: f64 = 0.25;
const WARM_UP_FRAMES: usize = 4_800;

/// Turns white noise into the requested color. Linear, so its gain can be
/// computed exactly from its impulse response.
#[derive(Debug, Clone)]
struct Shaper {
    color: NoiseColor,
    pink: [f64; 7],
    low: f64,
    high_in: f64,
    high_out: f64,
}

impl Shaper {
    fn new(color: NoiseColor) -> Self {
        Self {
            color,
            pink: [0.0; 7],
            low: 0.0,
            high_in: 0.0,
            high_out: 0.0,
        }
    }

    fn process(&mut self, white: f64) -> f64 {
        match self.color {
            NoiseColor::White => white,
            NoiseColor::Pink => {
                // Paul Kellet's -3 dB/octave filter.
                let b = &mut self.pink;
                b[0] = 0.99886 * b[0] + white * 0.055_517_9;
                b[1] = 0.99332 * b[1] + white * 0.075_075_9;
                b[2] = 0.96900 * b[2] + white * 0.153_852;
                b[3] = 0.86650 * b[3] + white * 0.310_485_6;
                b[4] = 0.55000 * b[4] + white * 0.532_952_2;
                b[5] = -0.7616 * b[5] - white * 0.016_898;
                let sum = b.iter().sum::<f64>() + white * 0.5362;
                b[6] = white * 0.115_926;
                sum
            }
            NoiseColor::Brown => {
                // Integrator plus a 20 Hz highpass, so no DC builds up.
                let pole = 1.0 - TAU * 20.0 / f64::from(SAMPLE_RATE);
                self.low = pole * self.low + white;
                self.high_out = pole * (self.high_out + self.low - self.high_in);
                self.high_in = self.low;
                self.high_out
            }
        }
    }
}

/// Factor that brings uniform white noise in [-1, 1) to `TARGET_RMS`.
fn scale(color: NoiseColor) -> f64 {
    static CELL: OnceLock<[f64; 3]> = OnceLock::new();
    let scales = CELL.get_or_init(|| {
        [NoiseColor::White, NoiseColor::Pink, NoiseColor::Brown].map(|color| {
            let mut shaper = Shaper::new(color);
            let energy: f64 = (0..SAMPLE_RATE)
                .map(|i| shaper.process(if i == 0 { 1.0 } else { 0.0 }).powi(2))
                .sum();
            // Uniform noise in [-1, 1) has a variance of 1/3.
            TARGET_RMS / (energy / 3.0).sqrt()
        })
    });
    match color {
        NoiseColor::White => scales[0],
        NoiseColor::Pink => scales[1],
        NoiseColor::Brown => scales[2],
    }
}

#[derive(Debug)]
pub(crate) struct Noise {
    rng: Xoshiro256pp,
    shaper: Shaper,
    scale: f64,
}

impl Noise {
    pub fn new(color: NoiseColor, seed: u64) -> Self {
        let mut noise = Self {
            rng: Xoshiro256pp::new(seed),
            shaper: Shaper::new(color),
            scale: scale(color),
        };
        if color != NoiseColor::White {
            for _ in 0..WARM_UP_FRAMES {
                noise.next_sample();
            }
        }
        noise
    }

    fn next_sample(&mut self) -> f32 {
        let white = self.rng.next_bipolar();
        (self.shaper.process(white) * self.scale) as f32
    }

    pub fn process(&mut self, out: &mut [f32]) {
        for sample in out {
            *sample = self.next_sample();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_color_has_the_same_level_and_no_dc() {
        for color in [NoiseColor::White, NoiseColor::Pink, NoiseColor::Brown] {
            let mut out = vec![0.0; 48_000 * 20];
            Noise::new(color, 7).process(&mut out);
            let n = out.len() as f64;
            let rms = (out.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / n).sqrt();
            let mean = out.iter().map(|v| f64::from(*v)).sum::<f64>() / n;
            assert!((rms - TARGET_RMS).abs() < 0.02, "{color:?} rms {rms}");
            assert!(mean.abs() < 0.005, "{color:?} mean {mean}");
        }
    }
}
