#![allow(missing_docs)]
use super::PipelineContext;

pub fn assemble(ctx: &mut PipelineContext) {
    ctx.evidence = ctx.data.clone();
}
