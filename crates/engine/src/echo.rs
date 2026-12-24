use crate::renderer::TAIL_FADE_SECONDS;
use crate::seconds_to_frames;

/// Feedback delay: `out = in * (1 - mix) + delayed * mix`.
#[derive(Debug)]
pub(crate) struct Echo {
    line: Box<[f32]>,
    position: usize,
    feedback: f32,
    mix: f32,
}

impl Echo {
    pub fn line_frames(time: f64) -> usize {
        seconds_to_frames(time).max(1) as usize
    }

    pub fn new(time: f64, feedback: f32, mix: f32) -> Self {
        Self {
            line: vec![0.0; Self::line_frames(time)].into(),
            position: 0,
            feedback,
            mix,
        }
    }

    pub fn process(&mut self, input: &[f32], out: &mut [f32]) {
        for (x, y) in input.iter().zip(out) {
            let slot = &mut self.line[self.position];
            let delayed = *slot;
            let next = x + delayed * self.feedback;
            *slot = if next.abs() < 1e-20 { 0.0 } else { next };
            *y = x * (1.0 - self.mix) + delayed * self.mix;
            self.position += 1;
            if self.position == self.line.len() {
                self.position = 0;
            }
        }
    }

    /// Seconds until the repeats have dropped by 60 dB, plus room for the fade
    /// at the end, which must not touch the last repeat.
    pub fn tail_seconds(time: f64, feedback: f32, mix: f32) -> f64 {
        if mix <= 0.0 {
            return 0.0;
        }
        let repeats = if feedback > 0.0 {
            (0.001f64.ln() / f64::from(feedback).ln()).ceil()
        } else {
            0.0
        };
        time * (1.0 + repeats) + TAIL_FADE_SECONDS
    }
}
