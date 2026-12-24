//! Collects the signals created by a script and expands them into a graph.

use std::sync::Arc;

use clockworkdsp_engine::{
    Curve, Envelope, FilterType, Graph, Length, NodeId, NoiseColor, Param, Processor, Shape,
    Source, Xoshiro256pp, derive_seed, seconds_to_frames,
};

use crate::args::{Args, check_count};
use crate::error::{ErrorCode, ScriptError};
use crate::spec;

/// Streams 0 and 1 are reserved, noise blocks follow.
const RANDOM_STREAM: u32 = 0;
const EXPLICIT_SEED_STREAM: u32 = 1;
const FIRST_NOISE_STREAM: u32 = 2;
/// Items in all layers and scenes together, per allowed node.
const LINKS_PER_NODE: usize = 10;

#[derive(Debug)]
enum Definition {
    Source(Source, f64),
    Processor(Processor, u32),
    /// Signal ids with their offset in frames.
    Mix(Vec<(u32, u64)>),
}

#[derive(Debug)]
struct Signal {
    definition: Definition,
    length: Length,
    /// Nodes after shared signals have been duplicated, envelopes included.
    cost: u64,
}

#[derive(Debug)]
pub(crate) struct Builder {
    signals: Vec<Signal>,
    envelopes: Vec<Arc<Envelope>>,
    links: usize,
    noise_count: u32,
    seed: u32,
    random: Xoshiro256pp,
    max_nodes: usize,
    max_seconds: f64,
}

fn envelope_cost(param: &Param) -> u64 {
    match param {
        Param::Const(_) => 0,
        Param::Env(_) => 1,
    }
}

impl Builder {
    pub fn new(seed: u32, max_nodes: usize, max_seconds: f64) -> Self {
        Self {
            signals: Vec::new(),
            envelopes: Vec::new(),
            links: 0,
            noise_count: 0,
            seed,
            random: Xoshiro256pp::new(derive_seed(seed, RANDOM_STREAM)),
            max_nodes,
            max_seconds,
        }
    }

    pub fn random(&mut self) -> f64 {
        self.random.next_unit()
    }

    pub fn envelope(&self, id: u32) -> Option<Arc<Envelope>> {
        self.envelopes.get(id as usize).cloned()
    }

    fn node_limit(&self) -> ScriptError {
        ScriptError::new(
            ErrorCode::NodeLimit,
            format!("Ses en fazla {} düğüm içerebilir", self.max_nodes),
        )
        .hint("Aynı sinyali çok kez katmanlamak veya döngüde blok üretmek düğüm sayısını hızla artırır.")
    }

    fn check_created(&self) -> Result<(), ScriptError> {
        let full = self.signals.len() + self.envelopes.len() >= self.max_nodes
            || self.links > self.max_nodes.saturating_mul(LINKS_PER_NODE);
        if full { Err(self.node_limit()) } else { Ok(()) }
    }

    fn push(
        &mut self,
        definition: Definition,
        length: Length,
        cost: u64,
    ) -> Result<u32, ScriptError> {
        self.check_created()?;
        if cost > self.max_nodes as u64 {
            return Err(self.node_limit());
        }
        self.signals.push(Signal {
            definition,
            length,
            cost,
        });
        Ok((self.signals.len() - 1) as u32)
    }

    fn get(&self, id: u32) -> Result<&Signal, ScriptError> {
        self.signals
            .get(id as usize)
            .ok_or_else(|| ScriptError::new(ErrorCode::InvalidParameter, "Geçersiz sinyal"))
    }

    pub fn osc(&mut self, args: &Args) -> Result<u32, ScriptError> {
        let shapes = [Shape::Sine, Shape::Triangle, Shape::Saw, Shape::Square];
        let shape = shapes[args.choice("shape")?];
        let freq = args.param("freq")?;
        let seconds = args.number("duration")?;
        let phase = args.number("phase")?;
        let cost = 1 + envelope_cost(&freq);
        let source = Source::Osc { shape, freq, phase };
        self.push(
            Definition::Source(source, seconds),
            Length::source(seconds),
            cost,
        )
    }

    pub fn noise(&mut self, args: &Args) -> Result<u32, ScriptError> {
        let colors = [NoiseColor::White, NoiseColor::Pink, NoiseColor::Brown];
        let color = colors[args.choice("color")?];
        let seconds = args.number("duration")?;
        let seed = match args.integer("seed")? {
            Some(seed) => derive_seed(seed, EXPLICIT_SEED_STREAM),
            None => derive_seed(self.seed, FIRST_NOISE_STREAM + self.noise_count),
        };
        let source = Source::Noise { color, seed };
        let id = self.push(
            Definition::Source(source, seconds),
            Length::source(seconds),
            1,
        )?;
        self.noise_count += 1;
        Ok(id)
    }

    pub fn env(&mut self, points: Vec<(f64, f32)>, args: &Args) -> Result<u32, ScriptError> {
        let curve = [Curve::Linear, Curve::Exp][args.choice("curve")?];
        let invalid = |message: &str| ScriptError::new(ErrorCode::InvalidParameter, message);
        if points.windows(2).any(|w| w[0].0 > w[1].0) {
            return Err(invalid("env.points zamanları azalamaz"));
        }
        if curve == Curve::Exp && points.iter().any(|p| p.1 < 0.0) {
            return Err(invalid("env.points değerleri exp eğrisinde negatif olamaz"));
        }
        let env = Envelope::new(points, curve).ok_or_else(|| {
            invalid("env.points sonlu sayılardan oluşmalı ve zamanlar negatif olmamalı")
        })?;
        self.check_created()?;
        self.envelopes.push(Arc::new(env));
        Ok((self.envelopes.len() - 1) as u32)
    }

    fn processor(
        &mut self,
        processor: Processor,
        cost: u64,
        input: u32,
    ) -> Result<u32, ScriptError> {
        let from = self.get(input)?;
        let length = from.length.after(&processor);
        let cost = from.cost.saturating_add(cost);
        self.push(Definition::Processor(processor, input), length, cost)
    }

    pub fn filter(&mut self, input: u32, args: &Args) -> Result<u32, ScriptError> {
        let kinds = [
            FilterType::Lowpass,
            FilterType::Highpass,
            FilterType::Bandpass,
            FilterType::Notch,
        ];
        let kind = kinds[args.choice("type")?];
        let freq = args.param("freq")?;
        let q = args.number("q")? as f32;
        let cost = 1 + envelope_cost(&freq);
        self.processor(Processor::Filter { kind, freq, q }, cost, input)
    }

    pub fn gain(&mut self, input: u32, args: &Args) -> Result<u32, ScriptError> {
        let amount = args.param("amount")?;
        let cost = 1 + envelope_cost(&amount);
        self.processor(Processor::Gain { amount }, cost, input)
    }

    pub fn echo(&mut self, input: u32, args: &Args) -> Result<u32, ScriptError> {
        let time = args.number("time")?;
        let feedback = args.number("feedback")? as f32;
        let mix = args.number("mix")? as f32;
        let echo = Processor::Echo {
            time,
            feedback,
            mix,
        };
        self.processor(echo, 1, input)
    }

    fn mix(&mut self, parts: Vec<(u32, u64)>) -> Result<u32, ScriptError> {
        let mut cost = 1u64;
        let mut lengths = Vec::with_capacity(parts.len());
        for (id, offset) in &parts {
            let signal = self.get(*id)?;
            cost = cost.saturating_add(signal.cost);
            lengths.push((*offset, signal.length));
        }
        self.links += parts.len();
        self.push(Definition::Mix(parts), Length::mix(lengths), cost)
    }

    pub fn layer(&mut self, ids: Vec<u32>) -> Result<u32, ScriptError> {
        check_count(&spec::LAYER, "signals", ids.len())?;
        self.mix(ids.into_iter().map(|id| (id, 0)).collect())
    }

    /// `items` are pairs of start time in seconds and signal id.
    pub fn scene(&mut self, items: Vec<(f64, u32)>) -> Result<u32, ScriptError> {
        check_count(&spec::SCENE, "items", items.len())?;
        let parts = items
            .into_iter()
            .map(|(time, id)| (id, seconds_to_frames(time)))
            .collect();
        let id = self.mix(parts)?;
        let main = self.get(id)?.length.main;
        if main > seconds_to_frames(self.max_seconds) {
            let seconds = main as f64 / f64::from(clockworkdsp_engine::SAMPLE_RATE);
            return Err(ScriptError::new(
                ErrorCode::DurationLimit,
                format!(
                    "Ses en fazla {} saniye olabilir, sahne {seconds:.1} saniye sürüyor",
                    self.max_seconds
                ),
            ));
        }
        Ok(id)
    }

    /// Duplicates shared signals and returns the graph that ends in `root`.
    /// The cost check in `push` already bounds the size of the result.
    pub fn graph(&self, root: u32) -> Result<Graph, ScriptError> {
        struct Visit {
            id: u32,
            start: u64,
            children: Vec<NodeId>,
        }
        let visit = |id, start| Visit {
            id,
            start,
            children: Vec::new(),
        };
        let mut graph = Graph::new();
        let mut stack = vec![visit(root, 0)];
        while let Some(top) = stack.last_mut() {
            let done = match &self.get(top.id)?.definition {
                Definition::Source(source, seconds) => {
                    Ok(graph.add_source(source.clone(), top.start, *seconds))
                }
                Definition::Processor(processor, input) => match top.children.first() {
                    Some(child) => Ok(graph.add_processor(processor.clone(), *child)),
                    None => Err((*input, top.start)),
                },
                Definition::Mix(parts) => match parts.get(top.children.len()) {
                    Some((id, offset)) => Err((*id, top.start + offset)),
                    None => Ok(graph.add_mix(std::mem::take(&mut top.children), top.start)),
                },
            };
            match done {
                Ok(node) => {
                    stack.pop();
                    if let Some(parent) = stack.last_mut() {
                        parent.children.push(node);
                    }
                }
                Err((id, start)) => stack.push(visit(id, start)),
            }
        }
        Ok(graph)
    }
}
