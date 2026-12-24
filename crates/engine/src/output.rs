use crate::{AudioBuffer, SAMPLE_RATE};

/// Highest sample peak that ever leaves the engine.
pub const CEILING_DBFS: f32 = -1.0;

pub fn amplitude_to_db(amplitude: f32) -> f32 {
    20.0 * amplitude.log10()
}

/// Finished sound plus what the output stage had to do to it.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderOutput {
    pub audio: AudioBuffer,
    /// Peak before the ceiling was applied, as linear amplitude.
    pub pre_limit_peak: f32,
    /// Gain applied to keep the peak below the ceiling. Never above 0.
    pub output_gain_db: f32,
    pub non_finite_samples: u64,
    /// The tail was cut at the maximum duration.
    pub tail_truncated: bool,
}

/// Removes NaN and infinity, then lowers the whole sound if it is too loud.
pub(crate) fn finish(mut samples: Vec<f32>, tail_truncated: bool) -> RenderOutput {
    let mut non_finite_samples = 0;
    let mut peak = 0.0f32;
    for sample in &mut samples {
        if !sample.is_finite() {
            *sample = 0.0;
            non_finite_samples += 1;
        }
        peak = peak.max(sample.abs());
    }
    let ceiling = 10f32.powf(CEILING_DBFS / 20.0);
    let mut output_gain_db = 0.0;
    if peak > ceiling {
        let gain = ceiling / peak;
        output_gain_db = amplitude_to_db(gain);
        for sample in &mut samples {
            *sample *= gain;
        }
    }
    RenderOutput {
        audio: AudioBuffer::mono(SAMPLE_RATE, samples),
        pre_limit_peak: peak,
        output_gain_db,
        non_finite_samples,
        tail_truncated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_non_finite_samples_and_limits_the_peak() {
        let out = finish(vec![0.5, f32::NAN, -4.0, f32::INFINITY], false);
        assert_eq!(out.non_finite_samples, 2);
        assert_eq!(out.pre_limit_peak, 4.0);
        let samples = &out.audio.channels[0];
        assert_eq!((samples[1], samples[3]), (0.0, 0.0));
        assert!((amplitude_to_db(samples[2].abs()) - CEILING_DBFS).abs() < 1e-3);
        assert!(out.output_gain_db < -12.0);
    }

    #[test]
    fn never_raises_quiet_sounds() {
        let out = finish(vec![0.01, -0.01], false);
        assert_eq!(out.output_gain_db, 0.0);
        assert_eq!(out.audio.channels[0], vec![0.01, -0.01]);
    }
}
