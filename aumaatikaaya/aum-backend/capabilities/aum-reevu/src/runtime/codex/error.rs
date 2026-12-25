#![allow(missing_docs)]
use std::fmt;

#[derive(Debug, Clone)]
pub enum CodexError {
    Io(String),
    Process(String),
    Protocol(String),
    Timeout,
    NotInitialized,
    RequestFailed(String),
    ToolFailed(axum::http::StatusCode, serde_json::Value),
}

impl fmt::Display for CodexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CodexError::Io(msg) => write!(f, "codex io error: {msg}"),
            CodexError::Process(msg) => write!(f, "codex process error: {msg}"),
            CodexError::Protocol(msg) => write!(f, "codex protocol error: {msg}"),
            CodexError::Timeout => write!(f, "codex request timed out"),
            CodexError::NotInitialized => write!(f, "codex runtime is not initialized"),
            CodexError::ToolFailed(status, _) => write!(f, "REEVU tool failed ({status})"),
            CodexError::RequestFailed(msg) => write!(f, "codex request failed: {msg}"),
        }
    }
}

impl std::error::Error for CodexError {}
impl From<std::io::Error> for CodexError {
    fn from(value: std::io::Error) -> Self {
        CodexError::Io(value.to_string())
    }
}
impl From<serde_json::Error> for CodexError {
    fn from(value: serde_json::Error) -> Self {
        CodexError::Protocol(value.to_string())
    }
}
impl From<tokio::time::error::Elapsed> for CodexError {
    fn from(_: tokio::time::error::Elapsed) -> Self {
        CodexError::Timeout
    }
}
