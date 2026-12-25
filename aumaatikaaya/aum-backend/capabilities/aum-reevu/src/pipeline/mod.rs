#![allow(missing_docs)]
pub mod compute;
pub mod evidence;
pub mod execute;
pub mod intent;
pub mod plan;
pub mod synthesize;
pub mod validate;

use crate::{ChatProvider, ChatResponse, Result};
use async_trait::async_trait;

use std::sync::Arc;

#[derive(Clone, Default)]
pub struct PipelineContext {
    pub tools: Option<Arc<crate::tools::ToolRegistry>>,
    pub hooks: Option<Arc<dyn crate::pipeline::PipelineHooks>>,
    pub guardian: Option<Arc<dyn Guardian>>,
    pub guidance: String,
    pub todos: Vec<String>,
    pub message: String,
    pub images: Vec<String>,
    pub intent: String,
    pub plan: Vec<String>,
    pub data: Vec<String>,
    pub evidence: Vec<String>,
    pub answer: String,
}

#[async_trait::async_trait]
pub trait Guardian: Send + Sync {
    async fn review(&self, ctx: &PipelineContext) -> crate::Result<()>;
}

#[derive(Clone, Default)]
pub struct BasicGuardian;

#[async_trait::async_trait]
impl Guardian for BasicGuardian {
    async fn review(&self, ctx: &PipelineContext) -> crate::Result<()> {
        if ctx.intent == "query" && ctx.evidence.is_empty() {
            return Err(crate::ContractError::Invalid(
                "guardian: no evidence collected for query".into(),
            ));
        }
        if ctx.answer.trim().is_empty() {
            return Err(crate::ContractError::Invalid(
                "guardian: empty answer".into(),
            ));
        }
        Ok(())
    }
}

#[async_trait::async_trait]
pub trait PipelineHooks: Send + Sync {
    async fn session_start(&self, _ctx: &PipelineContext) {}
    async fn pre_tool(&self, _name: &str, _input: &str) {}
    async fn post_tool(&self, _name: &str, _result: &str) {}
    async fn notification(&self, _message: &str) {}
    async fn on_stop(&self, _ctx: &PipelineContext) {}
}

pub struct NoopHooks;
#[async_trait::async_trait]
impl PipelineHooks for NoopHooks {}

pub async fn run<P: ChatProvider>(
    provider: &P,
    message: &str,
    images: &[String],
    tools: Option<std::sync::Arc<crate::tools::ToolRegistry>>,
    hooks: Option<std::sync::Arc<dyn PipelineHooks>>,
) -> Result<ChatResponse> {
    let span = tracing::info_span!("reevu.pipeline.run", message_len = message.len());
    let _enter = span.enter();
    tracing::info!("starting REEVU pipeline");

    let guidance_root = std::env::var("REEVU_GUIDANCE_ROOT").unwrap_or_else(|_| ".".into());
    let guidance =
        crate::guidance::GuidanceLayers::from_root(std::path::Path::new(&guidance_root)).render();
    let mut ctx = PipelineContext {
        tools,
        hooks: hooks.clone(),
        guidance,
        message: message.to_string(),
        images: images.to_vec(),
        ..Default::default()
    };
    if let Some(h) = &hooks {
        h.session_start(&ctx).await;
    }
    intent::scope(&mut ctx);
    plan::generate(&mut ctx);
    execute::data(&mut ctx).await?;
    if let Some(h) = &ctx.hooks {
        h.notification(&format!("gathered {} evidence items", ctx.data.len()))
            .await;
    }
    compute::run(&mut ctx);
    evidence::assemble(&mut ctx);
    synthesize::answer(&mut ctx, provider).await?;
    if let Some(h) = &ctx.hooks {
        h.on_stop(&ctx).await;
    }
    let guardian = ctx
        .guardian
        .clone()
        .unwrap_or_else(|| Arc::new(BasicGuardian));
    guardian.review(&ctx).await?;
    validate::policy(&ctx)?;
    tracing::info!("REEVU pipeline complete");
    Ok(ChatResponse {
        answer: ctx.answer.clone(),
        provider: provider.name().to_string(),
    })
}

pub struct PipelineProvider<P> {
    pub inner: P,
    pub tools: Option<std::sync::Arc<crate::tools::ToolRegistry>>,
    pub hooks: Option<std::sync::Arc<dyn PipelineHooks>>,
}

#[async_trait]
impl<P: ChatProvider + Send + Sync> ChatProvider for PipelineProvider<P> {
    fn name(&self) -> &'static str {
        self.inner.name()
    }
    async fn complete(&self, message: &str, images: &[String]) -> Result<ChatResponse> {
        run(
            &self.inner,
            message,
            images,
            self.tools.clone(),
            self.hooks.clone(),
        )
        .await
    }
    async fn health_check(&self) -> Result<()> {
        self.inner.health_check().await
    }
}
