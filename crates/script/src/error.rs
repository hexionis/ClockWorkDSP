use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    ScriptError,
    ScriptTimeout,
    ScriptMemory,
    ScriptStack,
    CodeTooLarge,
    InvalidExport,
    InvalidParameter,
    DurationLimit,
    NodeLimit,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ScriptError => "script_error",
            Self::ScriptTimeout => "script_timeout",
            Self::ScriptMemory => "script_memory",
            Self::ScriptStack => "script_stack",
            Self::CodeTooLarge => "code_too_large",
            Self::InvalidExport => "invalid_export",
            Self::InvalidParameter => "invalid_parameter",
            Self::DurationLimit => "duration_limit",
            Self::NodeLimit => "node_limit",
        }
    }
}

/// An error written for a model that will fix its own code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptError {
    pub code: ErrorCode,
    /// Turkish, without the line number.
    pub message: String,
    pub line: Option<u32>,
    pub hint: Option<String>,
}

impl ScriptError {
    pub(crate) fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            line: None,
            hint: None,
        }
    }

    pub(crate) fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)?;
        if let Some(line) = self.line {
            write!(f, " (satır {line})")?;
        }
        Ok(())
    }
}

impl std::error::Error for ScriptError {}
