use clockworkdsp_engine::{AudioBuffer, SAMPLE_RATE};
use ebur128::{EbuR128, Mode};

const SILENCE_AMPLITUDE: f64 = 1e-3;
const CLIP_LEVEL: f32 = 0.999;
const CLIP_RUN: u64 = 3;

pub(crate) fn peak(audio: &AudioBuffer) -> f32 {
    audio
        .channels
        .iter()
        .flatten()
        .fold(0.0, |a, b| a.max(b.abs()))
}

/// Mean of the channel with the largest offset.
pub(crate) fn dc_offset(audio: &AudioBuffer) -> f64 {
    audio
        .channels
        .iter()
        .map(|c| c.iter().map(|v| f64::from(*v)).sum::<f64>() / c.len().max(1) as f64)
        .fold(0.0, |a, b| if b.abs() > a.abs() { b } else { a })
}

pub(crate) fn clipped_samples(audio: &AudioBuffer) -> u64 {
    let mut total = 0;
    for channel in &audio.channels {
        let mut run = 0;
        for sample in channel.iter().chain([&0.0]) {
            if sample.abs() >= CLIP_LEVEL {
                run += 1;
            } else {
                if run >= CLIP_RUN {
                    total += run;
                }
                run = 0;
            }
        }
    }
    total
}

/// Share of 10 ms frames whose RMS is below -60 dBFS.
pub(crate) fn silence_ratio(mono: &[f32]) -> f64 {
    let frames = mono.chunks(SAMPLE_RATE as usize / 100);
    let count = frames.len().max(1) as f64;
    frames.filter(|f| rms(f) < SILENCE_AMPLITUDE).count() as f64 / count
}

pub(crate) fn rms(samples: &[f32]) -> f64 {
    let energy: f64 = samples.iter().map(|v| f64::from(*v).powi(2)).sum();
    (energy / samples.len().max(1) as f64).sqrt()
}

pub(crate) struct Loudness {
    pub integrated: Option<f64>,
    pub momentary_max: Option<f64>,
}

/// ITU-R BS.1770 loudness.
pub(crate) fn loudness(audio: &AudioBuffer) -> Loudness {
    let none = Loudness {
        integrated: None,
        momentary_max: None,
    };
    let rate = audio.sample_rate as usize;
    let channels = audio.channels.len();
    let Ok(mut meter) = EbuR128::new(channels as u32, audio.sample_rate, Mode::I | Mode::M) else {
        return none;
    };
    // Short sounds are padded so that one 400 ms window fits.
    let window = rate * 2 / 5;
    let frames = audio.frames().max(window);
    let mut interleaved = Vec::with_capacity(rate / 100 * channels);
    let mut momentary = f64::NEG_INFINITY;
    let step = rate / 100;
    for start in (0..frames).step_by(step) {
        interleaved.clear();
        for i in start..(start + step).min(frames) {
            interleaved.extend(audio.channels.iter().map(|c| c.get(i).unwrap_or(&0.0)));
        }
        if meter.add_frames_f32(&interleaved).is_err() {
            return none;
        }
        if start + step >= window {
            momentary = momentary.max(meter.loudness_momentary().unwrap_or(f64::NEG_INFINITY));
        }
    }
    let integrated = (audio.frames() >= window)
        .then(|| meter.loudness_global().ok())
        .flatten();
    Loudness {
        integrated: integrated.filter(|v| v.is_finite()),
        momentary_max: Some(momentary).filter(|v| v.is_finite()),
    }
}

/// Amplitude envelope: RMS over a centered 1 ms window.
pub(crate) fn envelope(mono: &[f32]) -> Vec<f64> {
    let half = SAMPLE_RATE as usize / 2000;
    let mut sums = Vec::with_capacity(mono.len() + 1);
    let mut sum = 0.0;
    sums.push(sum);
    for v in mono {
        sum += f64::from(*v).powi(2);
        sums.push(sum);
    }
    (0..mono.len())
        .map(|i| {
            let from = i.saturating_sub(half);
            let to = (i + half).min(mono.len());
            ((sums[to] - sums[from]).max(0.0) / (to - from).max(1) as f64).sqrt()
        })
        .collect()
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct AttackDecay {
    pub attack_seconds: f64,
    pub decay_seconds: f64,
}

pub(crate) fn attack_and_decay(mono: &[f32]) -> Option<AttackDecay> {
    let env = envelope(mono);
    let max = env.iter().copied().fold(0.0, f64::max);
    if max < 1e-6 {
        return None;
    }
    let first_above = |level: f64| env.iter().position(|v| *v >= max * level);
    let last_above = env.iter().rposition(|v| *v > max * 0.01)?;
    let rate = f64::from(SAMPLE_RATE);
    // A steady tone reaches its maximum again and again; the first time counts.
    let top = first_above(0.98)?;
    Some(AttackDecay {
        attack_seconds: (first_above(0.9)? - first_above(0.1)?) as f64 / rate,
        decay_seconds: (last_above + 1).saturating_sub(top) as f64 / rate,
    })
}
