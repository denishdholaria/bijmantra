#![allow(missing_docs)]
use super::PipelineContext;
use crate::{ContractError, Result};
use tokio::task::JoinSet;

pub async fn data(ctx: &mut PipelineContext) -> Result<()> {
    ctx.data.push(format!("input: {}", ctx.message));

    let tools = match &ctx.tools {
        Some(t) => t.clone(),
        None => return Ok(()),
    };

    let lower = ctx.message.to_lowercase();
    let mut wanted: Vec<&'static str> = Vec::new();
    if lower.contains("program") {
        wanted.push("program_query");
    }
    if lower.contains("accession") {
        wanted.push("accession_query");
    }
    if lower.contains("trait") {
        wanted.push("trait_query");
    }
    if lower.contains("sample") {
        wanted.push("sample_query");
    }
    if lower.contains("cross") {
        wanted.push("cross_query");
    }
    if lower.contains("variant") {
        wanted.push("variant_query");
    }
    if lower.contains("study") {
        wanted.push("study_query");
    }
    if lower.contains("trial") {
        wanted.push("trial_query");
    }
    if lower.contains("location") {
        wanted.push("location_query");
    }
    if lower.contains("person") || lower.contains("people") {
        wanted.push("person_query");
    }

    if wanted.is_empty() {
        return Ok(());
    }

    // Pre-tool hooks (best-effort, sequential).
    if let Some(h) = &ctx.hooks {
        for name in &wanted {
            h.pre_tool(name, "").await;
        }
    }

    const MAX_CONCURRENCY: usize = 8;
    let mut join_set: JoinSet<(String, Result<String>)> = JoinSet::new();
    let mut in_flight = 0usize;
    let mut idx = 0usize;

    while idx < wanted.len() || !join_set.is_empty() {
        while in_flight < MAX_CONCURRENCY && idx < wanted.len() {
            let name = wanted[idx];
            idx += 1;
            in_flight += 1;
            let tools = tools.clone();
            join_set.spawn(async move {
                tracing::debug!(tool = name, "calling REEVU tool");
                let res = tools.call(name, "").await;
                (name.to_string(), res)
            });
        }

        if let Some(res) = join_set.join_next().await {
            in_flight = in_flight.saturating_sub(1);
            match res {
                Ok((name, Ok(r))) => {
                    if let Some(h) = &ctx.hooks {
                        h.post_tool(&name, &r).await;
                    }
                    ctx.data.push(format!("tool({name}): {r}"));
                }
                Ok((name, Err(error))) => {
                    let message = format!("tool {name} failed: {error}");
                    if let Some(h) = &ctx.hooks {
                        h.post_tool(&name, &message).await;
                    }
                    return Err(ContractError::Internal(message));
                }
                Err(error) => {
                    return Err(ContractError::Internal(format!(
                        "tool task failed: {error}"
                    )));
                }
            }
        }
    }

    Ok(())
}
