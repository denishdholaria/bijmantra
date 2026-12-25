#![allow(missing_docs)]
use super::PipelineContext;

pub fn scope(ctx: &mut PipelineContext) {
    let m = ctx.message.to_lowercase();
    ctx.intent = if m.contains("list") || m.contains("show") {
        "query".into()
    } else {
        "chat".into()
    };
}
