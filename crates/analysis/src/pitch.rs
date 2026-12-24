use clockworkdsp_engine::SAMPLE_RATE;
use realfft::RealFftPlanner;

use crate::levels::rms;
use crate::spectrum::{FFT_SIZE, frame_starts};

const THRESHOLD: f64 = 0.15;
const MIN_HZ: f64 = 50.0;
const MAX_HZ: f64 = 5_000.0;
const MAX_TRACK_POINTS: usize = 64;

/// Integration window and largest lag, in samples. The long window is needed
/// for low notes, the short one follows fast sweeps.
const LONG: (usize, usize) = (1024, 962);
const SHORT: (usize, usize) = (256, 240);

pub(crate) struct Pitch {
    pub median_hz: Option<f64>,
    pub track: Vec<(f64, f64)>,
}

/// First dip of the cumulative mean normalized difference (YIN).
fn first_dip(difference: &[f64]) -> Option<f64> {
    let mut sum = 0.0;
    let normalized: Vec<f64> = difference
        .iter()
        .enumerate()
        .map(|(lag, d)| {
            sum += d;
            if lag == 0 || sum <= 0.0 {
                1.0
            } else {
                d * lag as f64 / sum
            }
        })
        .collect();
    let mut lag = (2..normalized.len() - 1).find(|&i| normalized[i] < THRESHOLD)?;
    while lag + 2 < normalized.len() && normalized[lag + 1] < normalized[lag] {
        lag += 1;
    }
    let (a, b, c) = (difference[lag - 1], difference[lag], difference[lag + 1]);
    let curvature = a - 2.0 * b + c;
    let offset = if curvature > 0.0 {
        (0.5 * (a - c) / curvature).clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let hz = f64::from(SAMPLE_RATE) / (lag as f64 + offset);
    (MIN_HZ..=MAX_HZ).contains(&hz).then_some(hz)
}

/// Squared difference for every lag, from energies and cross-correlation.
fn difference(
    frame: &[f32],
    window: usize,
    correlation: impl Fn(usize) -> f64,
    lags: usize,
) -> Vec<f64> {
    let energy = |from: usize| -> f64 {
        frame[from..from + window]
            .iter()
            .map(|v| f64::from(*v).powi(2))
            .sum()
    };
    let first = energy(0);
    let mut moving = first;
    (0..=lags)
        .map(|lag| {
            if lag > 0 {
                moving +=
                    f64::from(frame[lag + window - 1]).powi(2) - f64::from(frame[lag - 1]).powi(2);
            }
            (first + moving - 2.0 * correlation(lag)).max(0.0)
        })
        .collect()
}

pub(crate) fn track(mono: &[f32]) -> Pitch {
    const SIZE: usize = FFT_SIZE * 2;
    let mut planner = RealFftPlanner::<f64>::new();
    let forward = planner.plan_fft_forward(SIZE);
    let inverse = planner.plan_fft_inverse(SIZE);
    let mut head = forward.make_input_vec();
    let mut whole = forward.make_input_vec();
    let mut head_bins = forward.make_output_vec();
    let mut whole_bins = forward.make_output_vec();
    let mut correlation = inverse.make_output_vec();

    let mut frame = vec![0.0f32; FFT_SIZE];
    let mut sounding = 0;
    let mut voiced = Vec::new();
    for start in frame_starts(mono.len()) {
        for (i, x) in frame.iter_mut().enumerate() {
            *x = mono.get(start + i).copied().unwrap_or(0.0);
        }
        if rms(&frame) < 1e-3 {
            continue;
        }
        sounding += 1;

        head.fill(0.0);
        whole.fill(0.0);
        for (i, v) in frame.iter().enumerate() {
            whole[i] = f64::from(*v);
            if i < LONG.0 {
                head[i] = f64::from(*v);
            }
        }
        // Buffer sizes come from the plans, so these calls cannot fail.
        let _ = forward.process(&mut head, &mut head_bins);
        let _ = forward.process(&mut whole, &mut whole_bins);
        for (a, b) in head_bins.iter().zip(whole_bins.iter_mut()) {
            *b *= a.conj();
        }
        let _ = inverse.process(&mut whole_bins, &mut correlation);
        let long = difference(&frame, LONG.0, |lag| correlation[lag] / SIZE as f64, LONG.1);

        let hz = first_dip(&long).or_else(|| {
            let offset = (FFT_SIZE - SHORT.0 - SHORT.1) / 2;
            let middle = &frame[offset..offset + SHORT.0 + SHORT.1];
            let direct = |lag: usize| -> f64 {
                (0..SHORT.0)
                    .map(|i| f64::from(middle[i]) * f64::from(middle[i + lag]))
                    .sum()
            };
            first_dip(&difference(middle, SHORT.0, direct, SHORT.1))
        });
        if let Some(hz) = hz {
            let center = (start + FFT_SIZE / 2) as f64 / f64::from(SAMPLE_RATE);
            voiced.push((center, hz));
        }
    }
    if voiced.is_empty() || voiced.len() * 2 < sounding {
        return Pitch {
            median_hz: None,
            track: Vec::new(),
        };
    }
    let mut sorted: Vec<f64> = voiced.iter().map(|v| v.1).collect();
    sorted.sort_by(f64::total_cmp);
    let points = voiced.len().min(MAX_TRACK_POINTS);
    let last = voiced.len() - 1;
    let track = (0..points)
        .map(|i| {
            voiced[if points > 1 {
                i * last / (points - 1)
            } else {
                0
            }]
        })
        .collect();
    Pitch {
        median_hz: Some(sorted[sorted.len() / 2]),
        track,
    }
}
