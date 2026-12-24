use std::sync::Arc;

use crate::SAMPLE_RATE;

/// Zero is replaced by this value (-80 dB) in exponential envelopes.
pub const EXP_FLOOR: f32 = 1e-4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Curve {
    Linear,
    Exp,
}

/// Breakpoint curve. Times are in seconds, relative to the owning signal.
#[derive(Debug, Clone, PartialEq)]
pub struct Envelope {
    points: Vec<(f64, f32)>,
    curve: Curve,
}

impl Envelope {
    /// Returns `None` unless there is at least one point, times never go
    /// backwards, every number is finite and exponential values are not
    /// negative.
    pub fn new(mut points: Vec<(f64, f32)>, curve: Curve) -> Option<Self> {
        let valid = !points.is_empty()
            && points
                .iter()
                .all(|(t, v)| t.is_finite() && *t >= 0.0 && v.is_finite())
            && points.windows(2).all(|w| w[0].0 <= w[1].0);
        if !valid {
            return None;
        }
        if curve == Curve::Exp {
            for (_, value) in &mut points {
                if *value < 0.0 {
                    return None;
                }
                *value = value.max(EXP_FLOOR);
            }
        }
        Some(Self { points, curve })
    }

    pub fn min_value(&self) -> f32 {
        self.points.iter().map(|p| p.1).fold(f32::MAX, f32::min)
    }

    pub fn max_value(&self) -> f32 {
        self.points.iter().map(|p| p.1).fold(f32::MIN, f32::max)
    }
}

/// A block parameter: a fixed number or an envelope.
#[derive(Debug, Clone, PartialEq)]
pub enum Param {
    Const(f32),
    Env(Arc<Envelope>),
}

impl Param {
    pub fn min_value(&self) -> f32 {
        match self {
            Self::Const(v) => *v,
            Self::Env(e) => e.min_value(),
        }
    }
}

/// Reads a parameter one frame at a time, always forward.
#[derive(Debug)]
pub(crate) struct ParamReader {
    param: Param,
    frame: u64,
    /// Index of the next breakpoint that has not been reached yet.
    next: usize,
    value: f64,
    /// Added (linear) or multiplied (exp) after every frame.
    step: f64,
}

impl ParamReader {
    pub fn new(param: Param) -> Self {
        let value = match &param {
            Param::Const(v) => f64::from(*v),
            Param::Env(e) => f64::from(e.points[0].1),
        };
        Self {
            param,
            frame: 0,
            next: 0,
            value,
            step: 0.0,
        }
    }

    pub fn is_const(&self) -> bool {
        matches!(self.param, Param::Const(_))
    }

    pub fn next_value(&mut self) -> f32 {
        let Param::Env(env) = &self.param else {
            return self.value as f32;
        };
        let rate = f64::from(SAMPLE_RATE);
        let time = self.frame as f64 / rate;
        let mut entered = false;
        while env.points.get(self.next).is_some_and(|p| p.0 <= time) {
            self.next += 1;
            entered = true;
        }
        if entered {
            let (t0, v0) = env.points[self.next - 1];
            let v0 = f64::from(v0);
            match (env.points.get(self.next), env.curve) {
                (None, _) => {
                    self.value = v0;
                    self.step = if env.curve == Curve::Exp { 1.0 } else { 0.0 };
                }
                (Some(&(t1, v1)), Curve::Linear) => {
                    let slope = (f64::from(v1) - v0) / (t1 - t0);
                    self.value = v0 + slope * (time - t0);
                    self.step = slope / rate;
                }
                (Some(&(t1, v1)), Curve::Exp) => {
                    let log_slope = (f64::from(v1) / v0).ln() / (t1 - t0);
                    self.value = v0 * (log_slope * (time - t0)).exp();
                    self.step = (log_slope / rate).exp();
                }
            }
        }
        let current = self.value;
        self.frame += 1;
        if self.next > 0 {
            match env.curve {
                Curve::Linear => self.value += self.step,
                Curve::Exp => self.value *= self.step,
            }
        }
        current as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(points: Vec<(f64, f32)>, curve: Curve, frames: usize) -> Vec<f32> {
        let env = Envelope::new(points, curve).unwrap();
        let mut reader = ParamReader::new(Param::Env(Arc::new(env)));
        (0..frames).map(|_| reader.next_value()).collect()
    }

    #[test]
    fn holds_first_and_last_value() {
        let v = read(vec![(0.001, 2.0), (0.002, 4.0)], Curve::Linear, 200);
        assert_eq!(v[0], 2.0);
        assert!((v[72] - 3.0).abs() < 1e-3);
        assert_eq!(v[199], 4.0);
    }

    #[test]
    fn exponential_curve_passes_the_geometric_mean() {
        let v = read(vec![(0.0, 2400.0), (0.1, 150.0)], Curve::Exp, 4801);
        assert!((v[2400] - 600.0).abs() < 0.1, "{}", v[2400]);
        assert!((v[4800] - 150.0).abs() < 1e-3);
    }

    #[test]
    fn equal_times_jump() {
        let v = read(
            vec![(0.0, 1.0), (0.001, 1.0), (0.001, 0.0)],
            Curve::Linear,
            60,
        );
        assert_eq!((v[47], v[48]), (1.0, 0.0));
    }

    #[test]
    fn rejects_invalid_points() {
        assert!(Envelope::new(vec![], Curve::Linear).is_none());
        assert!(Envelope::new(vec![(1.0, 0.0), (0.5, 0.0)], Curve::Linear).is_none());
        assert!(Envelope::new(vec![(0.0, -1.0)], Curve::Exp).is_none());
        assert!(Envelope::new(vec![(0.0, f32::NAN)], Curve::Linear).is_none());
    }
}
