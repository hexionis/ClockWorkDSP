//! `Renderer::process` must never touch the allocator.
#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Arc;

use clockworkdsp_engine::*;

thread_local! {
    static COUNT: Cell<u64> = const { Cell::new(0) };
}

struct Counting;

// SAFETY: forwards every call to the system allocator unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        COUNT.with(|c| c.set(c.get() + 1));
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        COUNT.with(|c| c.set(c.get() + 1));
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[test]
fn process_does_not_allocate() {
    let env = Envelope::new(vec![(0.0, 200.0), (0.1, 4000.0)], Curve::Exp).unwrap();
    let sweep = Param::Env(Arc::new(env));
    let mut graph = Graph::new();
    let mut parts = Vec::new();
    for shape in [Shape::Sine, Shape::Triangle, Shape::Saw, Shape::Square] {
        let freq = sweep.clone();
        parts.push(graph.add_source(
            Source::Osc {
                shape,
                freq,
                phase: 0.0,
            },
            100,
            0.1,
        ));
    }
    for color in [NoiseColor::White, NoiseColor::Pink, NoiseColor::Brown] {
        parts.push(graph.add_source(Source::Noise { color, seed: 1 }, 0, 0.1));
    }
    let mix = graph.add_mix(parts, 0);
    let filter = Processor::Filter {
        kind: FilterType::Lowpass,
        freq: sweep,
        q: 2.0,
    };
    let node = graph.add_processor(filter, mix);
    let node = graph.add_processor(Processor::Gain { amount: 0.5.into() }, node);
    graph.add_processor(
        Processor::Echo {
            time: 0.01,
            feedback: 0.5,
            mix: 0.5,
        },
        node,
    );

    let mut renderer = Renderer::new(&graph);
    let mut block = [0.0; BLOCK_FRAMES];
    let mut energy = 0.0;
    let before = COUNT.with(Cell::get);
    for _ in 0..100 {
        renderer.process(&mut block);
        energy += block.iter().map(|v| v * v).sum::<f32>();
    }
    assert_eq!(COUNT.with(Cell::get), before);
    assert!(energy > 1.0);
}
