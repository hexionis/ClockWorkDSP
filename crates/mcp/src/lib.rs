//! MCP server and the protocol independent render pipeline.
//!
//! In stdio mode stdout belongs to the protocol. Nothing in this crate may
//! print to it.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

mod error;
mod files;
mod limits;
mod pipeline;
mod server;
mod store;
pub mod wav;
mod worker;

pub use clockworkdsp_analysis::{analyze, spectrogram_png};
pub use error::ToolError;
pub use files::Folders;
pub use limits::Limits;
pub use pipeline::{Pipeline, RenderReport, RenderResult, Rendered};
pub use server::serve_stdio;
pub use worker::{WorkerCommand, run_worker};

pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");
