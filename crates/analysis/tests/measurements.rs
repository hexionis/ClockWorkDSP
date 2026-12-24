use std::f64::consts::TAU;
use std::sync::Arc;

use clockworkdsp_analysis::{Analysis, analyze, compare, spectrogram_png};
use clockworkdsp_engine::*;

fn tone(hz: f64, amplitude: f64, seconds: f64) -> Vec<f32> {
    (0..(seconds * 48_000.0) as usize)
        .map(|i| (amplitude * (TAU * hz * i as f64 / 48_000.0).sin()) as f32)
        .collect()
}

fn mono(samples: Vec<f32>) -> AudioBuffer {
    AudioBuffer::mono(48_000, samples)
}

fn measure(samples: Vec<f32>) -> Analysis {
    analyze(&mono(samples))
}

fn noise(seconds: f64) -> Vec<f32> {
    let mut graph = Graph::new();
    graph.add_source(
        Source::Noise {
            color: NoiseColor::White,
            seed: 3,
        },
        0,
        seconds,
    );
    render(&graph, &RenderOptions::default())
        .unwrap()
        .audio
        .channels[0]
        .clone()
}

#[test]
fn sine_pitch_and_level_are_accurate() {
    for hz in [55.0, 110.0, 440.0, 1000.0, 3520.0] {
        let a = measure(tone(hz, 0.5, 1.0));
        let f0 = a.f0_hz.unwrap();
        assert!((f0 - hz).abs() < 1.0f64.max(hz * 0.003), "{hz}: {f0}");
        assert!((a.peak_dbfs.unwrap() + 6.02).abs() < 0.1);
        assert!((a.partials[0].freq_hz - hz).abs() < 2.0, "{:?}", a.partials);
        assert!(a.spectral_flatness.unwrap() < 0.05);
        assert_eq!(a.clipped_samples, 0);
        assert!(
            (a.decay_ms.unwrap() - 1000.0).abs() < 25.0,
            "{:?}",
            a.decay_ms
        );
    }
    assert!((measure(tone(440.0, 0.5, 1.0)).f0_hz.unwrap() - 440.0).abs() < 0.2);
}

#[test]
fn loudness_matches_the_reference_tone() {
    // BS.1770: a 997 Hz full scale sine in one channel reads -3.01 LUFS.
    let a = measure(tone(997.0, 0.1, 2.0));
    assert!(
        (a.integrated_lufs.unwrap() + 23.0).abs() < 0.2,
        "{:?}",
        a.integrated_lufs
    );
    let short = measure(tone(997.0, 0.1, 0.2));
    assert_eq!(short.integrated_lufs, None);
    assert!((short.momentary_max_lufs.unwrap() + 26.0).abs() < 0.3);
}

#[test]
fn noise_has_no_pitch_and_is_flat() {
    let a = measure(noise(1.0));
    assert_eq!(a.f0_hz, None);
    assert!(
        a.spectral_flatness.unwrap() > 0.9,
        "{:?}",
        a.spectral_flatness
    );
    assert!(a.onsets_s.len() <= 1, "{:?}", a.onsets_s);
}

#[test]
fn follows_an_exponential_sweep() {
    let env = Envelope::new(vec![(0.0, 2400.0), (0.35, 180.0)], Curve::Exp).unwrap();
    let mut graph = Graph::new();
    let freq = Param::Env(Arc::new(env));
    graph.add_source(
        Source::Osc {
            shape: Shape::Saw,
            freq,
            phase: 0.0,
        },
        0,
        0.35,
    );
    let out = render(&graph, &RenderOptions::default()).unwrap();
    let a = analyze(&out.audio);
    assert!(a.f0_track.len() > 15, "{:?}", a.f0_track);
    for [time, hz] in &a.f0_track {
        let expected = 2400.0 * (180.0f64 / 2400.0).powf(time / 0.35);
        assert!(
            (hz / expected - 1.0).abs() < 0.1,
            "{time} s: {hz} vs {expected}"
        );
    }
    assert!(a.summary.contains("iniyor"), "{}", a.summary);
}

#[test]
fn attack_time_of_a_linear_ramp() {
    let mut samples = tone(1000.0, 0.8, 0.5);
    for (i, v) in samples.iter_mut().enumerate().take(240) {
        *v *= i as f32 / 240.0;
    }
    let attack = measure(samples).attack_ms.unwrap();
    assert!((3.0..=5.0).contains(&attack), "{attack}");
}

#[test]
fn decay_time_of_an_exponential() {
    // exp(-t * 20) is 40 dB down after 0.2303 seconds.
    let mut samples = tone(1000.0, 0.8, 1.0);
    for (i, v) in samples.iter_mut().enumerate() {
        *v *= (-20.0 * i as f32 / 48_000.0).exp();
    }
    let decay = measure(samples).decay_ms.unwrap();
    assert!((decay - 230.0).abs() < 8.0, "{decay}");
}

#[test]
fn finds_every_hit() {
    let mut samples = vec![0.0; 48_000];
    let hits = [0.0, 0.25, 0.4, 0.73];
    for hit in hits {
        let start = (hit * 48_000.0) as usize;
        for (i, v) in tone(800.0, 0.7, 0.1).into_iter().enumerate() {
            samples[start + i] += v * (-60.0 * i as f32 / 48_000.0).exp();
        }
    }
    let onsets = measure(samples).onsets_s;
    assert_eq!(onsets.len(), hits.len(), "{onsets:?}");
    for (found, expected) in onsets.iter().zip(hits) {
        assert!((found - expected).abs() < 0.005, "{onsets:?}");
    }
}

#[test]
fn reports_defects() {
    let mut samples = vec![0.1; 4800];
    samples[10..15].fill(1.0);
    samples[100] = 1.0;
    samples[200] = f32::NAN;
    let a = measure(samples);
    assert_eq!((a.clipped_samples, a.non_finite_samples), (5, 1));
    assert!((a.dc_offset - 0.1).abs() < 0.01);
    assert!(a.summary.contains("UYARI"));
}

#[test]
fn silence_and_tiny_sounds_do_not_fail() {
    let a = measure(vec![0.0; 9600]);
    assert_eq!(
        (a.peak_dbfs, a.f0_hz, a.attack_ms, a.spectral_centroid_hz),
        (None, None, None, None)
    );
    assert_eq!(a.silence_ratio, 1.0);
    assert!(a.onsets_s.is_empty());
    for frames in [0, 1, 2, 48] {
        let audio = mono(vec![0.5; frames]);
        let a = analyze(&audio);
        assert!(serde_json::to_string(&a).is_ok());
        assert!(spectrogram_png(&audio).unwrap().starts_with(b"\x89PNG"));
    }
}

#[test]
fn other_sample_rates_give_the_same_picture() {
    let at = |rate: u32| {
        let samples = (0..rate)
            .map(|i| (0.5 * (TAU * 600.0 * f64::from(i) / f64::from(rate)).sin()) as f32)
            .collect();
        AudioBuffer::mono(rate, samples)
    };
    let (a, b) = (at(44_100), at(48_000));
    let (x, y) = (analyze(&a), analyze(&b));
    assert!((x.f0_hz.unwrap() - 600.0).abs() < 0.5);
    let result = compare((&a, &x), (&b, &y));
    assert!(
        result.spectral_distance_db < 0.5,
        "{}",
        result.spectral_distance_db
    );
}

#[test]
fn comparison_names_the_change() {
    let (a, b) = (mono(tone(440.0, 0.5, 1.0)), mono(tone(880.0, 0.5, 1.0)));
    let (x, y) = (analyze(&a), analyze(&b));
    let same = compare((&a, &x), (&a, &x));
    assert_eq!(same.spectral_distance_db, 0.0);
    let result = compare((&a, &x), (&b, &y));
    let f0 = result.metrics.iter().find(|m| m.metric == "f0_hz").unwrap();
    assert!((f0.delta.unwrap() - 440.0).abs() < 1.5);
    assert!(
        result.summary.contains("Perde 440,0 Hz"),
        "{}",
        result.summary
    );
    assert!(result.spectral_distance_db > 1.0);
}

#[test]
fn the_end_of_a_tone_is_not_a_hit() {
    for hz in [100.0, 440.0, 1000.0, 5000.0] {
        assert_eq!(measure(tone(hz, 0.5, 1.0)).onsets_s, [0.0], "{hz}");
        let mut samples = tone(hz, 0.5, 0.3);
        samples.resize(24_000, 0.0);
        samples.extend(tone(hz, 0.5, 0.3));
        let onsets = measure(samples).onsets_s;
        assert_eq!(onsets.len(), 2, "{hz}: {onsets:?}");
        assert!((onsets[1] - 0.5).abs() < 0.005, "{hz}: {onsets:?}");
    }
}

#[test]
fn a_change_of_pitch_is_a_hit() {
    let mut samples = tone(440.0, 0.5, 0.5);
    samples.extend(tone(880.0, 0.5, 0.5));
    let onsets = measure(samples).onsets_s;
    assert_eq!(onsets.len(), 2, "{onsets:?}");
    assert!((onsets[1] - 0.5).abs() < 0.02, "{onsets:?}");
}

#[test]
fn comparison_sees_the_first_milliseconds() {
    let distance = |a: Vec<f32>, b: Vec<f32>| {
        let (a, b) = (mono(a), mono(b));
        compare((&a, &analyze(&a)), (&b, &analyze(&b))).spectral_distance_db
    };
    let short = distance(tone(1000.0, 0.5, 0.001), tone(8000.0, 0.5, 0.001));
    assert!(short > 3.0, "{short}");
    let plain = tone(440.0, 0.1, 0.1);
    let mut click = plain.clone();
    for (x, y) in click.iter_mut().zip(tone(6000.0, 0.9, 0.004)) {
        *x += y;
    }
    let attack = distance(plain, click);
    assert!(attack > 1.0, "{attack}");
}

#[test]
fn stereo_defects_are_counted_per_channel() {
    let left = tone(440.0, 0.5, 0.5);
    let mut right = tone(440.0, 0.25, 0.5);
    right[100..105].fill(1.0);
    let a = analyze(&AudioBuffer {
        sample_rate: 48_000,
        channels: vec![left, right],
    });
    assert_eq!(a.channels, 2);
    // Averaging the channels first would hide the clipping.
    assert_eq!((a.clipped_samples, a.peak_dbfs), (5, Some(0.0)));
    assert!((a.f0_hz.unwrap() - 440.0).abs() < 1.0);
}
