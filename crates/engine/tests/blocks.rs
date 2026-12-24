use std::sync::Arc;

use clockworkdsp_engine::*;
use realfft::RealFftPlanner;

fn osc(shape: Shape, freq: f32, seconds: f64) -> Graph {
    let mut graph = Graph::new();
    let source = Source::Osc {
        shape,
        freq: freq.into(),
        phase: 0.0,
    };
    graph.add_source(source, 0, seconds);
    graph
}

fn samples(graph: &Graph) -> Vec<f32> {
    let out = render(graph, &RenderOptions::default()).unwrap();
    out.audio.channels[0].clone()
}

/// Magnitude spectrum in dB relative to the strongest bin.
fn spectrum(samples: &[f32]) -> Vec<f64> {
    let n = samples.len();
    let mut input: Vec<f64> = samples
        .iter()
        .enumerate()
        .map(|(i, v)| {
            // Blackman-Harris: side lobes below -92 dB.
            let x = std::f64::consts::TAU * i as f64 / n as f64;
            let w =
                0.35875 - 0.48829 * x.cos() + 0.14128 * (2.0 * x).cos() - 0.01168 * (3.0 * x).cos();
            f64::from(*v) * w
        })
        .collect();
    let fft = RealFftPlanner::<f64>::new().plan_fft_forward(n);
    let mut bins = fft.make_output_vec();
    fft.process(&mut input, &mut bins).unwrap();
    let peak = bins.iter().map(|b| b.norm()).fold(0.0, f64::max);
    bins.iter()
        .map(|b| 20.0 * (b.norm() / peak).log10())
        .collect()
}

#[test]
fn oscillators_have_low_aliasing() {
    const N: usize = 65_536;
    let bin = 48_000.0 / N as f64;
    for shape in [Shape::Saw, Shape::Square, Shape::Triangle] {
        for freq in [440.0, 2093.0, 7001.0] {
            let all = samples(&osc(shape, freq, 2.0));
            let db = spectrum(&all[1000..1000 + N]);
            let worst = db
                .iter()
                .enumerate()
                .skip(8)
                .filter(|(i, _)| {
                    let hz = *i as f64 * bin;
                    let harmonic = (hz / f64::from(freq)).round().max(1.0) * f64::from(freq);
                    (hz - harmonic).abs() > 6.0 * bin
                })
                .map(|(i, v)| (*v, i as f64 * bin))
                .fold((f64::MIN, 0.0), |a, b| if b.0 > a.0 { b } else { a });
            assert!(worst.0 < -50.0, "{shape:?} {freq} Hz: {worst:?}");
        }
    }
}

#[test]
fn saw_harmonics_follow_one_over_k() {
    const N: usize = 48_000;
    let all = samples(&osc(Shape::Saw, 1000.0, 1.5));
    let db = spectrum(&all[1000..1000 + N]);
    for k in 1..=20 {
        let expected = -20.0 * f64::from(k).log10();
        let actual = db[1000 * k as usize];
        assert!(
            (actual - expected).abs() < 0.6,
            "harmonic {k}: {actual} vs {expected}"
        );
    }
}

#[test]
fn oscillator_starts_without_delay() {
    for shape in [Shape::Sine, Shape::Triangle, Shape::Saw] {
        let s = samples(&osc(shape, 100.0, 0.1));
        assert!(s[0].abs() < 0.02, "{shape:?} starts at {}", s[0]);
        // Band limited edges overshoot, so the ceiling lowers the saw a little.
        assert!(s[60] > 0.15, "{shape:?} rises, got {}", s[60]);
    }
}

fn gain_at(kind: FilterType, cutoff: f32, tone: f32) -> f32 {
    let mut graph = osc(Shape::Sine, tone, 1.0);
    graph.add_processor(
        Processor::Filter {
            kind,
            freq: cutoff.into(),
            q: 0.707,
        },
        0,
    );
    let peak = samples(&graph)[24_000..40_000]
        .iter()
        .fold(0.0f32, |a, b| a.max(b.abs()));
    amplitude_to_db(peak)
}

#[test]
fn filters_attenuate_the_right_side() {
    // The ceiling lowers full scale tones by 1 dB.
    assert!((gain_at(FilterType::Lowpass, 1000.0, 100.0) + 1.0).abs() < 0.1);
    assert!((gain_at(FilterType::Lowpass, 1000.0, 1000.0) + 3.0).abs() < 0.1);
    assert!((gain_at(FilterType::Lowpass, 1000.0, 4000.0) + 24.5).abs() < 1.0);
    assert!((gain_at(FilterType::Highpass, 1000.0, 250.0) + 24.0).abs() < 1.0);
    assert!((gain_at(FilterType::Bandpass, 1000.0, 1000.0) + 1.0).abs() < 0.1);
    assert!(gain_at(FilterType::Notch, 1000.0, 1000.0) < -50.0);
}

#[test]
fn echo_repeats_at_the_right_time_and_level() {
    let mut graph = osc(Shape::Square, 1000.0, 0.01);
    graph.add_processor(
        Processor::Echo {
            time: 0.1,
            feedback: 0.5,
            mix: 0.5,
        },
        0,
    );
    let s = samples(&graph);
    let peak = |from: f64| {
        let start = seconds_to_frames(from) as usize;
        s[start..start + 400]
            .iter()
            .fold(0.0f32, |a, b| a.max(b.abs()))
    };
    assert!((peak(0.1) / peak(0.0) - 1.0).abs() < 0.01);
    assert!((peak(0.2) / peak(0.1) - 0.5).abs() < 0.01);
    assert_eq!(peak(0.05), 0.0);
    // 0.5^10 is the first repeat below -60 dB.
    // The final 50 ms are only a fade.
    assert_eq!(s.len() as u64, seconds_to_frames(0.01 + 0.1 * 11.0 + 0.05));
}

#[test]
fn a_single_echo_keeps_its_level() {
    let mut graph = osc(Shape::Square, 1000.0, 0.01);
    graph.add_processor(
        Processor::Echo {
            time: 0.2,
            feedback: 0.0,
            mix: 0.5,
        },
        0,
    );
    let s = samples(&graph);
    let (dry, wet) = (&s[..480], &s[9600..10_080]);
    for (a, b) in dry.iter().zip(wet) {
        assert!((a - b).abs() < 1e-4, "{a} {b}");
    }
}

#[test]
fn sounds_end_without_a_click() {
    let mut graph = osc(Shape::Saw, 220.0, 0.2);
    let dry = samples(&graph);
    assert!(dry[dry.len() - 1].abs() < 1e-3);
    graph.add_processor(
        Processor::Filter {
            kind: FilterType::Bandpass,
            freq: 20.0.into(),
            q: 20.0,
        },
        0,
    );
    let wet = samples(&graph);
    assert!(
        wet.len() > dry.len() + 48_000,
        "ringing is part of the sound"
    );
    assert!(wet[wet.len() - 1].abs() < 1e-4);
}

#[test]
fn mixing_respects_offsets_that_are_not_block_aligned() {
    let mut graph = Graph::new();
    let noise = |seed| Source::Noise {
        color: NoiseColor::White,
        seed,
    };
    let a = graph.add_source(noise(1), 0, 0.01);
    let b = graph.add_source(noise(1), 1001, 0.01);
    graph.add_mix(vec![a, b], 0);
    let s = samples(&graph);
    assert_eq!(s.len(), 1001 + 480);
    assert_eq!(s[..480], s[1001..]);
    assert!(s[480..1001].iter().all(|v| *v == 0.0));
}

#[test]
fn same_seed_is_bit_identical_and_other_seeds_differ() {
    let make = |seed| {
        let mut graph = Graph::new();
        graph.add_source(
            Source::Noise {
                color: NoiseColor::Pink,
                seed,
            },
            0,
            0.5,
        );
        samples(&graph)
    };
    assert_eq!(make(1), make(1));
    assert_ne!(make(1), make(2));
}

#[test]
fn limits_are_enforced() {
    let options = RenderOptions {
        max_render_time: std::time::Duration::ZERO,
        ..Default::default()
    };
    let graph = osc(Shape::Saw, 100.0, 1.0);
    assert_eq!(render(&graph, &options), Err(RenderError::Timeout));

    assert_eq!(
        render(&osc(Shape::Sine, 1.0, 121.0), &RenderOptions::default()),
        Err(RenderError::TooLong)
    );

    let mut graph = osc(Shape::Sine, 100.0, 0.1);
    for i in 0..9_999 {
        graph.add_processor(
            Processor::Echo {
                time: 2.0,
                feedback: 0.0,
                mix: 0.1,
            },
            i,
        );
    }
    assert!(matches!(
        render(&graph, &RenderOptions::default()),
        Err(RenderError::Memory { .. })
    ));
}

#[test]
fn deep_chains_render() {
    let mut graph = osc(Shape::Sine, 100.0, 0.05);
    for i in 0..9_999 {
        graph.add_processor(Processor::Gain { amount: 1.0.into() }, i);
    }
    assert_eq!(samples(&graph).len(), 2400);
}

#[test]
fn extreme_parameters_stay_finite() {
    let sweep = Envelope::new(
        vec![(0.0, 20.0), (0.05, 20_000.0), (0.05, 20.0)],
        Curve::Exp,
    )
    .unwrap();
    for kind in [
        FilterType::Lowpass,
        FilterType::Highpass,
        FilterType::Bandpass,
        FilterType::Notch,
    ] {
        for q in [0.1, 20.0] {
            let mut graph = osc(Shape::Square, 20_000.0, 0.1);
            let freq = Param::Env(Arc::new(sweep.clone()));
            graph.add_processor(Processor::Filter { kind, freq, q }, 0);
            let out = render(&graph, &RenderOptions::default()).unwrap();
            assert_eq!(out.non_finite_samples, 0);
            assert!(
                out.pre_limit_peak < 100.0,
                "{kind:?} {q}: {}",
                out.pre_limit_peak
            );
        }
    }
}
