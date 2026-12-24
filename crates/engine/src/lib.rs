//! Sound graph, DSP blocks and offline rendering.
//!
//! This crate knows nothing about files, networking, JavaScript or models.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

mod buffer;
mod echo;
mod envelope;
mod filter;
mod fir;
mod graph;
mod noise;
mod osc;
mod output;
mod renderer;
mod resample;
mod rng;

pub use buffer::AudioBuffer;
pub use envelope::{Curve, EXP_FLOOR, Envelope, Param};
pub use filter::FilterType;
pub use graph::{Graph, Length, Node, NodeId, Processor, Source};
pub use noise::NoiseColor;
pub use osc::Shape;
pub use output::{CEILING_DBFS, RenderOutput, amplitude_to_db};
pub use renderer::{BLOCK_FRAMES, RenderError, RenderOptions, Renderer, render};
pub use resample::resample;
pub use rng::{Xoshiro256pp, derive_seed};

/// Internal sample rate in Hz.
pub const SAMPLE_RATE: u32 = 48_000;

/// Longest tail a signal may have, in seconds.
pub const MAX_TAIL_SECONDS: f64 = 10.0;

/// Converts seconds to frames at the internal sample rate.
pub fn seconds_to_frames(seconds: f64) -> u64 {
    (seconds * f64::from(SAMPLE_RATE)).round() as u64
}
