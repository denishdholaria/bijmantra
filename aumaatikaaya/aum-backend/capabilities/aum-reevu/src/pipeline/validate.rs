#![allow(missing_docs)]
use super::PipelineContext;
use crate::{ContractError, Result};

pub fn policy(ctx: &PipelineContext) -> Result<()> {
    if ctx.answer.is_empty() {
        return Err(ContractError::Invalid("empty answer".into()));
    }
    Ok(())
}
