use std::fmt;
use std::time::{Duration, Instant};

use crate::echo::Echo;
use crate::envelope::{Param, ParamReader};
use crate::filter::Filter;
use crate::graph::{Graph, NodeKind, Processor, Source};
use crate::noise::Noise;
use crate::osc::Oscillator;
use crate::output::{self, RenderOutput};
use crate::seconds_to_frames;

/// Frames processed at a time.
pub const BLOCK_FRAMES: usize = 128;

const SOURCE_FADE_SECONDS: f64 = 0.002;
pub(crate) const TAIL_FADE_SECONDS: f64 = 0.05;
static ZEROS: [f32; BLOCK_FRAMES] = [0.0; BLOCK_FRAMES];

#[derive(Debug, Clone)]
pub struct RenderOptions {
    pub max_seconds: f64,
    pub max_render_time: Duration,
    pub max_memory_bytes: u64,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            max_seconds: 120.0,
            max_render_time: Duration::from_secs(60),
            max_memory_bytes: 512 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderError {
    Empty,
    TooLong,
    Timeout,
    Memory { required: u64, limit: u64 },
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "the graph is empty"),
            Self::TooLong => write!(f, "the sound is longer than allowed"),
            Self::Timeout => write!(f, "rendering took too long"),
            Self::Memory { required, limit } => {
                write!(f, "rendering needs {required} bytes, the limit is {limit}")
            }
        }
    }
}

impl std::error::Error for RenderError {}

#[derive(Debug)]
enum Dsp {
    Osc(Oscillator),
    Noise(Noise),
    Filter(Filter),
    Gain(ParamReader),
    Echo(Echo),
    Mix,
}

#[derive(Debug)]
struct Unit {
    dsp: Dsp,
    inputs: Box<[u32]>,
    start: u64,
    total: u64,
    fade: u64,
}

/// Runs a graph block by block. All memory is allocated in `new`.
#[derive(Debug)]
pub struct Renderer {
    units: Vec<Unit>,
    /// One block of output per unit.
    buffers: Vec<f32>,
    /// Whether the unit produced sound in the current block.
    active: Vec<bool>,
    position: u64,
}

impl Renderer {
    /// Memory needed by `new`, computed without allocating it.
    pub fn required_bytes(graph: &Graph) -> u64 {
        graph
            .nodes
            .iter()
            .map(|node| {
                let state = match &node.kind {
                    NodeKind::Source(Source::Osc { .. }) => Oscillator::STATE_BYTES,
                    NodeKind::Processor(Processor::Echo { time, .. }) => {
                        Echo::line_frames(*time) * 4
                    }
                    _ => 0,
                };
                (state + size_of::<Unit>() + BLOCK_FRAMES * 4 + node.inputs.len() * 4) as u64
            })
            .sum()
    }

    pub fn new(graph: &Graph) -> Self {
        let units: Vec<Unit> = graph
            .nodes
            .iter()
            .map(|node| {
                let tail = node.length.total - node.length.main;
                let (dsp, fade) = match &node.kind {
                    NodeKind::Source(source) => {
                        let fade = seconds_to_frames(SOURCE_FADE_SECONDS).min(node.length.main / 2);
                        let dsp = match source.clone() {
                            Source::Osc { shape, freq, phase } => {
                                Dsp::Osc(Oscillator::new(shape, freq, phase))
                            }
                            Source::Noise { color, seed } => Dsp::Noise(Noise::new(color, seed)),
                        };
                        (dsp, fade)
                    }
                    NodeKind::Processor(processor) => {
                        let fade = seconds_to_frames(TAIL_FADE_SECONDS).min(tail);
                        match processor.clone() {
                            Processor::Filter { kind, freq, q } => {
                                (Dsp::Filter(Filter::new(kind, freq, q)), fade)
                            }
                            Processor::Gain { amount } => (Dsp::Gain(ParamReader::new(amount)), 0),
                            Processor::Echo {
                                time,
                                feedback,
                                mix,
                            } => (Dsp::Echo(Echo::new(time, feedback, mix)), fade),
                        }
                    }
                    NodeKind::Mix => (Dsp::Mix, 0),
                };
                Unit {
                    dsp,
                    inputs: node.inputs.clone().into(),
                    start: node.start,
                    total: node.length.total,
                    fade,
                }
            })
            .collect();
        Self {
            buffers: vec![0.0; units.len() * BLOCK_FRAMES],
            active: vec![false; units.len()],
            units,
            position: 0,
        }
    }

    /// Renders the next block. Does not allocate, lock, log or do I/O.
    pub fn process(&mut self, out: &mut [f32; BLOCK_FRAMES]) {
        let block_start = self.position;
        let block_end = block_start + BLOCK_FRAMES as u64;
        for (index, unit) in self.units.iter_mut().enumerate() {
            let end = unit.start + unit.total;
            self.active[index] = block_start < end && block_end > unit.start;
            if !self.active[index] {
                continue;
            }
            let from = unit.start.saturating_sub(block_start) as usize;
            let to = (end.min(block_end) - block_start) as usize;
            let (before, rest) = self.buffers.split_at_mut(index * BLOCK_FRAMES);
            let buffer = &mut rest[..BLOCK_FRAMES];
            buffer[..from].fill(0.0);
            buffer[to..].fill(0.0);
            let target = &mut buffer[from..to];
            let input_block = |id: u32| {
                let id = id as usize;
                if self.active[id] {
                    &before[id * BLOCK_FRAMES..][..BLOCK_FRAMES]
                } else {
                    &ZEROS[..]
                }
            };
            let input = unit
                .inputs
                .first()
                .map_or(&ZEROS[from..to], |id| &input_block(*id)[from..to]);
            match &mut unit.dsp {
                Dsp::Osc(osc) => osc.process(target),
                Dsp::Noise(noise) => noise.process(target),
                Dsp::Filter(filter) => filter.process(input, target),
                Dsp::Gain(amount) => {
                    for (x, y) in input.iter().zip(target.iter_mut()) {
                        *y = x * amount.next_value();
                    }
                }
                Dsp::Echo(echo) => echo.process(input, target),
                Dsp::Mix => {
                    target.fill(0.0);
                    for id in unit.inputs.iter().filter(|id| self.active[**id as usize]) {
                        for (x, y) in input_block(*id)[from..to].iter().zip(target.iter_mut()) {
                            *y += x;
                        }
                    }
                }
            }
            fade_out(target, block_start + from as u64, end, unit.fade);
        }
        match self.active.last() {
            Some(true) => {
                out.copy_from_slice(&self.buffers[self.buffers.len() - BLOCK_FRAMES..]);
            }
            _ => out.fill(0.0),
        }
        self.position = block_end;
    }
}

/// Raised cosine fade over the last `fade` frames before `end`.
fn fade_out(samples: &mut [f32], first_frame: u64, end: u64, fade: u64) {
    if fade == 0 || first_frame + samples.len() as u64 <= end.saturating_sub(fade) {
        return;
    }
    for (i, sample) in samples.iter_mut().enumerate() {
        let remaining = end.saturating_sub(first_frame + i as u64 + 1);
        if remaining < fade {
            let x = remaining as f64 / fade as f64;
            *sample *= (0.5 - 0.5 * (std::f64::consts::PI * x).cos()) as f32;
        }
    }
}

/// Renders a whole graph to memory and applies the output stage.
pub fn render(graph: &Graph, options: &RenderOptions) -> Result<RenderOutput, RenderError> {
    let started = Instant::now();
    if graph.is_empty() {
        return Err(RenderError::Empty);
    }
    let length = graph.length();
    let max_frames = seconds_to_frames(options.max_seconds);
    if length.main > max_frames {
        return Err(RenderError::TooLong);
    }
    let frames = length.total.min(max_frames);
    let required = Renderer::required_bytes(graph) + frames * 4;
    if required > options.max_memory_bytes {
        return Err(RenderError::Memory {
            required,
            limit: options.max_memory_bytes,
        });
    }
    let mut renderer = Renderer::new(graph);
    let mut samples = Vec::with_capacity(frames as usize + BLOCK_FRAMES);
    let mut block = [0.0; BLOCK_FRAMES];
    while (samples.len() as u64) < frames {
        if started.elapsed() > options.max_render_time {
            return Err(RenderError::Timeout);
        }
        renderer.process(&mut block);
        samples.extend_from_slice(&block);
    }
    samples.truncate(frames as usize);
    let truncated = length.total > frames;
    if truncated {
        let fade = seconds_to_frames(TAIL_FADE_SECONDS).min(frames);
        fade_out(&mut samples, 0, frames, fade);
    }
    Ok(output::finish(samples, truncated))
}

impl From<f32> for Param {
    fn from(value: f32) -> Self {
        Self::Const(value)
    }
}
