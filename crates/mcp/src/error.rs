use std::fmt;

use clockworkdsp_script::ScriptError;
use serde::{Deserialize, Serialize};

/// Error returned to the client. `code` is stable and English, `message` is
/// Turkish and written so that a model can correct itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolError {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

impl ToolError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_owned(),
            message: message.into(),
            line: None,
            hint: None,
        }
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Logs the details to stderr and returns a general message.
    pub fn internal(details: impl fmt::Display) -> Self {
        eprintln!("clockworkdsp: internal error: {details}");
        Self::new(
            "internal_error",
            "Motor beklenmedik bir hatayla karşılaştı; ayrıntı stderr'de",
        )
    }
}

impl From<ScriptError> for ToolError {
    fn from(error: ScriptError) -> Self {
        Self {
            code: error.code.as_str().to_owned(),
            message: error.to_string(),
            line: error.line,
            hint: error.hint,
        }
    }
}

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for ToolError {}
