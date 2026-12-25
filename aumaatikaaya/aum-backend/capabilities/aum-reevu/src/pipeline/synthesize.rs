#![allow(missing_docs)]
use super::PipelineContext;
use crate::{ChatProvider, Result};

pub async fn answer(ctx: &mut PipelineContext, provider: &dyn ChatProvider) -> Result<()> {
    const MAX_EVIDENCE_TOKENS: usize = 2048;
    const CHARS_PER_TOKEN: usize = 4;

    // Rank evidence by simple keyword overlap with the user request, then retain
    // complete items until the token budget is exhausted. This keeps the most
    // relevant facts while preserving deterministic ordering for equal scores.
    let message_terms: std::collections::HashSet<String> = ctx
        .message
        .to_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let mut ranked: Vec<(usize, usize, &String)> = ctx
        .evidence
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let score = item
                .to_lowercase()
                .split_whitespace()
                .filter(|term| message_terms.contains(*term))
                .count();
            (score, index, item)
        })
        .collect();
    ranked.sort_by(|left, right| right.0.cmp(&left.0).then(left.1.cmp(&right.1)));

    let mut selected = Vec::new();
    let mut dropped = Vec::new();
    let mut used_tokens = 0usize;
    for (_score, _index, item) in ranked {
        let item_tokens = item.len().div_ceil(CHARS_PER_TOKEN);
        if used_tokens + item_tokens <= MAX_EVIDENCE_TOKENS {
            selected.push(item.clone());
            used_tokens += item_tokens;
        } else {
            let remaining_tokens = MAX_EVIDENCE_TOKENS.saturating_sub(used_tokens);
            let remaining_chars = remaining_tokens * CHARS_PER_TOKEN;
            if remaining_chars > 64 && !item.is_empty() {
                let mut truncated = item.clone();
                truncated.truncate(remaining_chars);
                truncated.push_str("...[truncated]");
                selected.push(truncated);
            }
            dropped.push(item.clone());
            break;
        }
    }

    // Preserve a compact trace of dropped evidence instead of silently losing it.
    if !dropped.is_empty() {
        let summary: Vec<String> = dropped
            .iter()
            .map(|item| {
                let preview: String = item.chars().take(80).collect();
                format!("{preview}...[summarized]")
            })
            .collect();
        selected.push(format!("compaction_summary: {}", summary.join(" | ")));
    }

    let evidence = if selected.is_empty() {
        ctx.evidence.join("; ")
    } else {
        selected.join("; ")
    };
    let mut prompt = format!("{} (evidence: {})", ctx.message, evidence);
    if !ctx.guidance.is_empty() {
        prompt = format!("{}\n\n{}", ctx.guidance, prompt);
    }
    let resp = provider.complete(&prompt, &ctx.images).await?;
    ctx.answer = resp.answer;
    Ok(())
}
