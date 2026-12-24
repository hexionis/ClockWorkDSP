use std::io;

use clockworkdsp_engine::{AudioBuffer, SAMPLE_RATE};

use crate::mono_48k;
use crate::spectrum::{FFT_SIZE, PowerFft};

pub const SPECTROGRAM_WIDTH: usize = 1024;
pub const SPECTROGRAM_HEIGHT: usize = 512;

const LEFT: usize = 52;
const RIGHT: usize = 72;
const TOP: usize = 12;
const BOTTOM: usize = 28;
const PLOT_WIDTH: usize = SPECTROGRAM_WIDTH - LEFT - RIGHT;
const PLOT_HEIGHT: usize = SPECTROGRAM_HEIGHT - TOP - BOTTOM;
const MIN_HZ: f64 = 20.0;
const MAX_HZ: f64 = 20_000.0;
const RANGE_DB: f64 = 90.0;

type Rgb = [u8; 3];
const BACKGROUND: Rgb = [18, 18, 24];
const TEXT: Rgb = [225, 225, 232];

/// Dark to bright, evenly spaced.
const COLORS: [Rgb; 6] = [
    [0, 0, 4],
    [59, 15, 112],
    [140, 41, 129],
    [222, 73, 104],
    [254, 159, 109],
    [252, 253, 191],
];

fn color(db: f64) -> Rgb {
    let x = ((db + RANGE_DB) / RANGE_DB).clamp(0.0, 1.0) * (COLORS.len() - 1) as f64;
    let i = (x as usize).min(COLORS.len() - 2);
    let f = x - i as f64;
    std::array::from_fn(|c| {
        let (a, b) = (f64::from(COLORS[i][c]), f64::from(COLORS[i + 1][c]));
        (a + (b - a) * f).round() as u8
    })
}

/// 5x7 glyphs, one byte per row, most significant of 5 bits on the left.
fn glyph(c: char) -> [u8; 7] {
    match c {
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [31, 2, 4, 2, 1, 17, 14],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 30, 1, 1, 17, 14],
        '6' => [6, 8, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 2, 12],
        '.' => [0, 0, 0, 0, 0, 12, 12],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'd' => [1, 1, 13, 19, 17, 17, 15],
        'k' => [16, 16, 18, 20, 24, 20, 18],
        's' => [0, 0, 14, 16, 14, 1, 30],
        'z' => [0, 0, 31, 2, 4, 8, 31],
        _ => [0; 7],
    }
}

struct Canvas {
    pixels: Vec<u8>,
}

impl Canvas {
    fn set(&mut self, x: usize, y: usize, rgb: Rgb) {
        if x < SPECTROGRAM_WIDTH && y < SPECTROGRAM_HEIGHT {
            let i = (y * SPECTROGRAM_WIDTH + x) * 3;
            self.pixels[i..i + 3].copy_from_slice(&rgb);
        }
    }

    fn text(&mut self, x: usize, y: usize, text: &str) {
        for (n, c) in text.chars().enumerate() {
            for (row, bits) in glyph(c).into_iter().enumerate() {
                for column in 0..5 {
                    if bits >> (4 - column) & 1 == 1 {
                        self.set(x + n * 6 + column, y + row, TEXT);
                    }
                }
            }
        }
    }
}

/// Row of a frequency inside the plot.
fn row(hz: f64) -> usize {
    let x = (hz / MIN_HZ).ln() / (MAX_HZ / MIN_HZ).ln();
    TOP + ((1.0 - x) * (PLOT_HEIGHT - 1) as f64).round() as usize
}

/// Largest "round" step that gives at least four labels.
fn time_step(seconds: f64) -> f64 {
    let magnitude = 10f64.powf((seconds / 4.0).log10().floor());
    [5.0, 2.0, 1.0]
        .into_iter()
        .map(|m| m * magnitude)
        .find(|step| *step <= seconds / 4.0)
        .unwrap_or(magnitude)
}

/// PNG with a logarithmic 20 Hz to 20 kHz axis and a 0 to -90 dB color scale.
pub fn spectrogram_png(audio: &AudioBuffer) -> io::Result<Vec<u8>> {
    let mono = mono_48k(audio);
    let mut canvas = Canvas {
        pixels: BACKGROUND.repeat(SPECTROGRAM_WIDTH * SPECTROGRAM_HEIGHT),
    };
    let mut fft = PowerFft::new(FFT_SIZE);
    let mut frame = vec![0.0; fft.bins()];
    let mut column = vec![0.0f64; fft.bins()];
    let per_column = mono.len() as f64 / PLOT_WIDTH as f64;
    // Long sounds use several frames per column so that no hit is skipped.
    let frames = (per_column / (FFT_SIZE / 2) as f64).ceil().max(1.0) as usize;
    let bin_hz = f64::from(SAMPLE_RATE) / FFT_SIZE as f64;
    let row_bin =
        |y: f64| MIN_HZ * (MAX_HZ / MIN_HZ).powf(1.0 - y / (PLOT_HEIGHT - 1) as f64) / bin_hz;
    for x in 0..PLOT_WIDTH {
        column.fill(0.0);
        for f in 0..frames {
            let center = (x as f64 + (f as f64 + 0.5) / frames as f64) * per_column;
            fft.power(&mono, center as isize - (FFT_SIZE / 2) as isize, &mut frame);
            for (max, v) in column.iter_mut().zip(&frame) {
                *max = max.max(if v.is_finite() { *v } else { 0.0 });
            }
        }
        for y in 0..PLOT_HEIGHT {
            let (low, high) = (row_bin(y as f64 + 0.5), row_bin(y as f64 - 0.5));
            let power = if high - low < 1.0 {
                let bin = row_bin(y as f64);
                let i = (bin as usize).min(column.len() - 2);
                column[i] + (column[i + 1] - column[i]) * (bin - i as f64)
            } else {
                let last = (high as usize).min(column.len() - 1);
                column[(low.ceil() as usize).min(last)..=last]
                    .iter()
                    .copied()
                    .fold(0.0, f64::max)
            };
            canvas.set(LEFT + x, TOP + y, color(10.0 * power.max(1e-30).log10()));
        }
    }

    for (hz, label) in [
        (20.0, "20"),
        (50.0, "50"),
        (100.0, "100"),
        (200.0, "200"),
        (500.0, "500"),
        (1_000.0, "1k"),
        (2_000.0, "2k"),
        (5_000.0, "5k"),
        (10_000.0, "10k"),
        (20_000.0, "20k"),
    ] {
        let y = row(hz);
        (LEFT - 5..LEFT).for_each(|x| canvas.set(x, y, TEXT));
        canvas.text(LEFT - 8 - label.len() * 6, y.saturating_sub(3), label);
    }
    canvas.text(4, SPECTROGRAM_HEIGHT - 12, "Hz");

    let seconds = mono.len() as f64 / f64::from(SAMPLE_RATE);
    if seconds > 0.0 {
        let step = time_step(seconds);
        let decimals = (-step.log10().floor()).max(0.0) as usize;
        for i in 0.. {
            let time = f64::from(i) * step;
            if time > seconds * 1.0001 {
                break;
            }
            let x = LEFT + ((time / seconds) * (PLOT_WIDTH - 1) as f64) as usize;
            (0..5).for_each(|y| canvas.set(x, TOP + PLOT_HEIGHT + y, TEXT));
            let label = format!("{time:.decimals$}");
            let label_x = x - label.len() * 3;
            canvas.text(label_x, TOP + PLOT_HEIGHT + 9, &label);
        }
    }
    canvas.text(SPECTROGRAM_WIDTH - RIGHT + 30, SPECTROGRAM_HEIGHT - 12, "s");

    let bar = SPECTROGRAM_WIDTH - RIGHT + 14;
    for y in 0..PLOT_HEIGHT {
        let rgb = color(-RANGE_DB * y as f64 / (PLOT_HEIGHT - 1) as f64);
        (bar..bar + 12).for_each(|x| canvas.set(x, TOP + y, rgb));
    }
    for db in [0, 30, 60, 90] {
        let y = TOP + (PLOT_HEIGHT - 1) * db / RANGE_DB as usize;
        let label = if db == 0 {
            "0dB".to_owned()
        } else {
            format!("-{db}")
        };
        canvas.text(bar + 17, y.saturating_sub(3), &label);
    }

    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(
        &mut out,
        SPECTROGRAM_WIDTH as u32,
        SPECTROGRAM_HEIGHT as u32,
    );
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(io::Error::other)?;
    writer
        .write_image_data(&canvas.pixels)
        .map_err(io::Error::other)?;
    writer.finish().map_err(io::Error::other)?;
    Ok(out)
}
