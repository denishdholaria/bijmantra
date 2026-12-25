#![allow(missing_docs)]
use super::PipelineContext;

pub fn generate(ctx: &mut PipelineContext) {
    ctx.plan = match ctx.intent.as_str() {
        "query" => vec!["fetch data".into(), "summarize".into()],
        _ => vec!["respond".into()],
    };
    ctx.todos = ctx.plan.iter().map(|s| format!("[ ] {s}")).collect();
}
