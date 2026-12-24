use std::f64::consts::TAU;
use std::sync::OnceLock;

use crate::envelope::{Param, ParamReader};
use crate::fir::{dot, kaiser, sinc};
use crate::{BLOCK_FRAMES, SAMPLE_RATE};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Sine,
    Triangle,
    Saw,
    Square,
}

const OVERSAMPLING: usize = 4;
/// Odd length, so the filter delay is a whole number of output frames.
const TAPS: usize = 241;
const HISTORY: usize = TAPS - 1;
const HALF: usize = HISTORY / 2;

/// Lowpass for decimation: flat to 20 kHz, about -80 dB from 24 kHz on.
fn decimation_taps() -> &'static [f32; TAPS] {
    static CELL: OnceLock<[f32; TAPS]> = OnceLock::new();
    CELL.get_or_init(|| {
        let rate = f64::from(SAMPLE_RATE) * OVERSAMPLING as f64;
        let cutoff = 2.0 * 22_000.0 / rate;
        let raw: [f64; TAPS] = std::array::from_fn(|i| {
            let x = i as f64 - HALF as f64;
            sinc(cutoff * x) * kaiser(x / HALF as f64, 7.857)
        });
        let sum: f64 = raw.iter().sum();
        raw.map(|v| (v / sum) as f32)
    })
}

/// Correction for a unit step at phase 0, spread over two samples.
fn poly_blep(phase: f64, step: f64) -> f64 {
    if phase < step {
        let x = phase / step;
        2.0 * x - x * x - 1.0
    } else if phase > 1.0 - step {
        let x = (phase - 1.0) / step;
        x * x + 2.0 * x + 1.0
    } else {
        0.0
    }
}

/// Oscillator with a 64 bit phase. Everything except sine runs at four times
/// the sample rate with PolyBLEP corrected edges and is then decimated.
#[derive(Debug)]
pub(crate) struct Oscillator {
    shape: Shape,
    freq: ParamReader,
    phase: f64,
    taps: &'static [f32; TAPS],
    /// `HISTORY` past samples followed by room for one oversampled block.
    history: Box<[f32]>,
}

impl Oscillator {
    pub const STATE_BYTES: usize = (HISTORY + BLOCK_FRAMES * OVERSAMPLING) * 4;

    pub fn new(shape: Shape, freq: Param, phase: f64) -> Self {
        let mut osc = Self {
            shape,
            freq: ParamReader::new(freq.clone()),
            phase: phase.rem_euclid(1.0),
            taps: decimation_taps(),
            history: Box::default(),
        };
        if shape != Shape::Sine {
            osc.history = vec![0.0; HISTORY + BLOCK_FRAMES * OVERSAMPLING].into();
            // Run ahead by half the filter so that the output has no delay.
            let first = ParamReader::new(freq).next_value();
            let step = Self::step(first, OVERSAMPLING);
            osc.phase = (osc.phase - HALF as f64 * step).rem_euclid(1.0);
            for i in 0..HALF {
                osc.history[i] = osc.next_shape_sample(step);
            }
            for frame in 0..HALF / OVERSAMPLING {
                let step = Self::step(osc.freq.next_value(), OVERSAMPLING);
                for sub in 0..OVERSAMPLING {
                    osc.history[HALF + frame * OVERSAMPLING + sub] = osc.next_shape_sample(step);
                }
            }
        }
        osc
    }

    fn step(freq: f32, oversampling: usize) -> f64 {
        f64::from(freq) / (f64::from(SAMPLE_RATE) * oversampling as f64)
    }

    fn advance(&mut self, step: f64) -> f64 {
        let phase = self.phase;
        self.phase += step;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        phase
    }

    fn next_shape_sample(&mut self, step: f64) -> f32 {
        let phase = self.advance(step);
        let wrap = |p: f64| if p >= 1.0 { p - 1.0 } else { p };
        let value = match self.shape {
            Shape::Sine => (phase * TAU).sin(),
            Shape::Triangle => 1.0 - 4.0 * (wrap(phase + 0.25) - 0.5).abs(),
            Shape::Saw => {
                let shifted = wrap(phase + 0.5);
                2.0 * shifted - 1.0 - poly_blep(shifted, step)
            }
            Shape::Square => {
                let naive = if phase < 0.5 { 1.0 } else { -1.0 };
                naive + poly_blep(phase, step) - poly_blep(wrap(phase + 0.5), step)
            }
        };
        value as f32
    }

    /// `out` holds at most `BLOCK_FRAMES` samples.
    pub fn process(&mut self, out: &mut [f32]) {
        if self.shape == Shape::Sine {
            for sample in out {
                let step = Self::step(self.freq.next_value(), 1);
                *sample = self.next_shape_sample(step);
            }
            return;
        }
        for frame in 0..out.len() {
            let step = Self::step(self.freq.next_value(), OVERSAMPLING);
            for sub in 0..OVERSAMPLING {
                self.history[HISTORY + frame * OVERSAMPLING + sub] = self.next_shape_sample(step);
            }
        }
        for (frame, sample) in out.iter_mut().enumerate() {
            let start = frame * OVERSAMPLING;
            *sample = dot(&self.history[start..start + TAPS], self.taps);
        }
        let used = out.len() * OVERSAMPLING;
        self.history.copy_within(used..used + HISTORY, 0);
    }
}
