//! Typed errors for the qonfig core.
//!
//! Every expected failure carries a stable `QFG-*` code so the
//! CLI, MCP, and A2A faces report one taxonomy. Internal
//! invariants are enforced with `assert!`, never with these.

use std::fmt;

/// Stable error codes, one per failure class.
pub mod code {
    pub const PARSE: &str = "QFG-PARSE";
    pub const IO: &str = "QFG-IO";
    pub const VALIDATE: &str = "QFG-VALIDATE";
    pub const APPLY: &str = "QFG-APPLY";
    pub const REFUSED: &str = "QFG-REFUSED";
    pub const ARG: &str = "QFG-ARG";
    pub const TOO_LARGE: &str = "QFG-TOO-LARGE";
    pub const PROTOCOL: &str = "QFG-PROTOCOL";
}

/// One typed failure: stable code + bounded human context.
#[derive(Debug)]
pub struct QfgError {
    pub code: &'static str,
    pub message: String,
}

impl QfgError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        QfgError {
            code,
            message: message.into(),
        }
    }

    pub fn parse(message: impl Into<String>) -> Self {
        Self::new(code::PARSE, message)
    }

    pub fn io(message: impl Into<String>) -> Self {
        Self::new(code::IO, message)
    }

    pub fn validate(message: impl Into<String>) -> Self {
        Self::new(code::VALIDATE, message)
    }

    pub fn arg(message: impl Into<String>) -> Self {
        Self::new(code::ARG, message)
    }
}

impl fmt::Display for QfgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for QfgError {}

impl From<std::io::Error> for QfgError {
    fn from(e: std::io::Error) -> Self {
        Self::new(code::IO, e.to_string())
    }
}

pub type QfgResult<T> = Result<T, QfgError>;
