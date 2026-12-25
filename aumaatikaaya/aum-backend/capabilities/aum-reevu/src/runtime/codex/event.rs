#![allow(missing_docs)]
use serde_json::Value;

#[derive(Debug, Clone)]
pub enum CodexEvent {
    Notification {
        method: String,
        params: Value,
    },
    ServerRequest {
        id: serde_json::Value,
        method: String,
        params: Value,
    },
    ToolResult {
        turn_id: Option<String>,
        tool: String,
        output: String,
        success: bool,
    },
    ProcessExited {
        code: Option<i32>,
    },
}
