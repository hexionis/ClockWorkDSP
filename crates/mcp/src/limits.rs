use std::time::Duration;

use clockworkdsp_engine::RenderOptions;
use clockworkdsp_script::ScriptLimits;
use serde::{Deserialize, Serialize};

/// Limits for untrusted scripts. Only whoever starts the program can change
/// them; scripts and tool calls cannot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Limits {
    pub script_seconds: f64,
    pub script_memory_mb: u32,
    pub stack_kb: u32,
    pub code_kb: u32,
    pub nodes: u32,
    pub audio_seconds: f64,
    pub render_seconds: f64,
    pub render_memory_mb: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            script_seconds: 2.0,
            script_memory_mb: 64,
            stack_kb: 256,
            code_kb: 256,
            nodes: 10_000,
            audio_seconds: 120.0,
            render_seconds: 60.0,
            render_memory_mb: 512,
        }
    }
}

fn duration(seconds: f64) -> Duration {
    Duration::try_from_secs_f64(seconds).unwrap_or(Duration::ZERO)
}

impl Limits {
    pub fn script_time(&self) -> Duration {
        duration(self.script_seconds)
    }

    pub fn render_time(&self) -> Duration {
        duration(self.render_seconds)
    }

    pub(crate) fn script(&self) -> ScriptLimits {
        ScriptLimits {
            max_time: self.script_time(),
            max_memory_bytes: self.script_memory_mb as usize * 1024 * 1024,
            max_stack_bytes: self.stack_kb as usize * 1024,
            max_code_bytes: self.code_kb as usize * 1024,
            max_nodes: self.nodes as usize,
            max_seconds: self.audio_seconds,
        }
    }

    pub(crate) fn render(&self) -> RenderOptions {
        RenderOptions {
            max_seconds: self.audio_seconds,
            max_render_time: self.render_time(),
            max_memory_bytes: u64::from(self.render_memory_mb) * 1024 * 1024,
        }
    }
}
