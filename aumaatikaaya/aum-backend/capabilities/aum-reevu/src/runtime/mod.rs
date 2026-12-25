#![allow(missing_docs)]
pub(crate) mod agent;
pub mod codex;

pub use codex::CodexClient;
pub use codex::CodexClientConfig;
pub use codex::CodexError;
pub use codex::CodexEvent;

pub(crate) fn dynamic_specs(specs: &[crate::tools::ToolSpec]) -> serde_json::Value {
    let tools: Vec<serde_json::Value> = specs
        .iter()
        .map(|spec| {
            serde_json::json!({
                "type": "function",
                "name": format!("bijmantra_{}", spec.name),
                "description": spec.description,
                "inputSchema": spec.input_schema,
            })
        })
        .collect();
    serde_json::Value::Array(tools)
}
