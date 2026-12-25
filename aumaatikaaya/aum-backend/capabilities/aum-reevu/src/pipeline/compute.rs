#![allow(missing_docs)]
use super::PipelineContext;

pub fn run(ctx: &mut PipelineContext) {
    if ctx.data.is_empty() {
        return;
    }
    ctx.data.push("computed: ok".into());
}
