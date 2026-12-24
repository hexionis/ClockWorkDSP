use std::f64::consts::PI;

use crate::SAMPLE_RATE;
use crate::envelope::{Param, ParamReader};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterType {
    Lowpass,
    Highpass,
    Bandpass,
    Notch,
}

/// Values below this are flushed to zero so that no denormals circulate.
const SILENCE: f64 = 1e-15;

/// Second order state variable filter (trapezoidal integration), stable under
/// fast modulation.
#[derive(Debug)]
pub(crate) struct Filter {
    kind: FilterType,
    freq: ParamReader,
    damping: f64,
    gain: f64,
    state: [f64; 2],
}

impl Filter {
    pub fn new(kind: FilterType, freq: Param, q: f32) -> Self {
        let mut freq = ParamReader::new(freq);
        let gain = if freq.is_const() {
            Self::warp(freq.next_value())
        } else {
            0.0
        };
        Self {
            kind,
            freq,
            damping: 1.0 / f64::from(q),
            gain,
            state: [0.0; 2],
        }
    }

    fn warp(freq: f32) -> f64 {
        (PI * f64::from(freq) / f64::from(SAMPLE_RATE)).tan()
    }

    pub fn process(&mut self, input: &[f32], out: &mut [f32]) {
        let k = self.damping;
        let modulated = !self.freq.is_const();
        for (x, y) in input.iter().zip(out) {
            if modulated {
                self.gain = Self::warp(self.freq.next_value());
            }
            let g = self.gain;
            let x = f64::from(*x);
            let a1 = 1.0 / (1.0 + g * (g + k));
            let v3 = x - self.state[1];
            let band = a1 * (self.state[0] + g * v3);
            let low = self.state[1] + g * band;
            self.state = [2.0 * band - self.state[0], 2.0 * low - self.state[1]];
            let result = match self.kind {
                FilterType::Lowpass => low,
                FilterType::Highpass => x - k * band - low,
                FilterType::Bandpass => k * band,
                FilterType::Notch => x - k * band,
            };
            *y = result as f32;
        }
        for s in &mut self.state {
            if s.abs() < SILENCE {
                *s = 0.0;
            }
        }
    }

    /// Seconds until the ringing has dropped by 60 dB.
    pub fn tail_seconds(freq: &Param, q: f32) -> f64 {
        let omega = 2.0 * PI * f64::from(freq.min_value().max(1.0));
        let half_damping = 0.5 / f64::from(q);
        // Slowest pole of s^2 + 2*d*s + 1.
        let decay = if half_damping > 1.0 {
            half_damping - (half_damping * half_damping - 1.0).sqrt()
        } else {
            half_damping
        };
        1000f64.ln() / (omega * decay)
    }
}
