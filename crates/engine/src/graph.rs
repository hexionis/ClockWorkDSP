use crate::echo::Echo;
use crate::envelope::Param;
use crate::filter::{Filter, FilterType};
use crate::noise::NoiseColor;
use crate::osc::Shape;
use crate::{MAX_TAIL_SECONDS, seconds_to_frames};

pub type NodeId = u32;

/// A block that creates sound.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    Osc {
        shape: Shape,
        freq: Param,
        phase: f64,
    },
    Noise {
        color: NoiseColor,
        seed: u64,
    },
}

/// A block that changes one signal.
#[derive(Debug, Clone, PartialEq)]
pub enum Processor {
    Filter {
        kind: FilterType,
        freq: Param,
        q: f32,
    },
    Gain {
        amount: Param,
    },
    Echo {
        time: f64,
        feedback: f32,
        mix: f32,
    },
}

/// Length of a signal in frames. The part after `main` is the tail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Length {
    pub main: u64,
    pub total: u64,
}

impl Length {
    pub fn source(seconds: f64) -> Self {
        let main = seconds_to_frames(seconds).max(1);
        Self { main, total: main }
    }

    /// Length after passing through a processor.
    pub fn after(self, processor: &Processor) -> Self {
        let added = match processor {
            Processor::Filter { freq, q, .. } => Filter::tail_seconds(freq, *q),
            Processor::Gain { .. } => 0.0,
            Processor::Echo {
                time,
                feedback,
                mix,
            } => Echo::tail_seconds(*time, *feedback, *mix),
        };
        let limit = seconds_to_frames(MAX_TAIL_SECONDS);
        let tail = (self.total - self.main) + seconds_to_frames(added.min(MAX_TAIL_SECONDS));
        Self {
            main: self.main,
            total: self.main + tail.min(limit),
        }
    }

    /// Length of a sum of signals, each starting at its own offset.
    pub fn mix(parts: impl IntoIterator<Item = (u64, Self)>) -> Self {
        parts
            .into_iter()
            .fold(Self::default(), |acc, (offset, part)| Self {
                main: acc.main.max(offset.saturating_add(part.main)),
                total: acc.total.max(offset.saturating_add(part.total)),
            })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum NodeKind {
    Source(Source),
    Processor(Processor),
    Mix,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub(crate) kind: NodeKind,
    pub(crate) inputs: Vec<NodeId>,
    /// First frame in scene time.
    pub(crate) start: u64,
    pub(crate) length: Length,
}

/// Flat list of nodes. Inputs always come before the nodes that use them, so
/// building, rendering and dropping never recurse.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Graph {
    pub(crate) nodes: Vec<Node>,
}

impl Graph {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Length of the last node, which is the output of the graph.
    pub fn length(&self) -> Length {
        self.nodes.last().map_or(Length::default(), |node| Length {
            main: node.start + node.length.main,
            total: node.start + node.length.total,
        })
    }

    pub fn add_source(&mut self, source: Source, start: u64, seconds: f64) -> NodeId {
        self.push(
            NodeKind::Source(source),
            Vec::new(),
            start,
            Length::source(seconds),
        )
    }

    /// `input` must be an id returned by this graph.
    pub fn add_processor(&mut self, processor: Processor, input: NodeId) -> NodeId {
        let from = &self.nodes[input as usize];
        let (start, length) = (from.start, from.length.after(&processor));
        self.push(NodeKind::Processor(processor), vec![input], start, length)
    }

    /// Every id in `inputs` must have been returned by this graph.
    pub fn add_mix(&mut self, inputs: Vec<NodeId>, start: u64) -> NodeId {
        let length = Length::mix(inputs.iter().map(|id| {
            let node = &self.nodes[*id as usize];
            (node.start.saturating_sub(start), node.length)
        }));
        self.push(NodeKind::Mix, inputs, start, length)
    }

    fn push(&mut self, kind: NodeKind, inputs: Vec<NodeId>, start: u64, length: Length) -> NodeId {
        self.nodes.push(Node {
            kind,
            inputs,
            start,
            length,
        });
        (self.nodes.len() - 1) as NodeId
    }
}
