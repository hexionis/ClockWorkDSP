//! Runs untrusted JavaScript that describes a sound and turns the
//! description into an engine graph. Never touches files, the network or
//! other processes.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

mod args;
mod builder;
mod error;
mod runtime;
mod spec;

pub use error::{ErrorCode, ScriptError};
pub use runtime::{ScriptLimits, run};
pub use spec::{BLOCKS, BlockSpec, Default as DefaultValue, Kind, ParamSpec};
