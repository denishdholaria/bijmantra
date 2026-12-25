use async_trait::async_trait;
use aum_contracts::{ChatResponse, ContractError, Result};
use aum_reevu::tools::{Tool, ToolRegistry};
use aum_reevu::{ChatProvider, TemplateProvider};
use std::sync::Arc;

#[tokio::test]
async fn template_provider_echoes() {
    let p = TemplateProvider;
    let r = p.complete("hi", &[]).await.unwrap();
    assert!(r.answer.contains("hi"));
    assert_eq!(r.provider, "template");
}

use aum_reevu::PipelineProvider;

struct LargeEvidenceTool;

#[async_trait]
impl Tool for LargeEvidenceTool {
    fn name(&self) -> &'static str {
        "program_query"
    }
    async fn call(&self, _input: &str) -> Result<String> {
        Ok("x".repeat(20_000))
    }
}

#[tokio::test]
async fn pipeline_runs() {
    // Explicit fixture only: production registries must never synthesize a template fallback.
    let p = PipelineProvider {
        inner: TemplateProvider,
        tools: None,
        hooks: None,
    };
    let r = p.complete("hello", &[]).await.unwrap();
    assert!(r.answer.contains("evidence"));
}

struct FailingProgramTool;

#[async_trait]
impl Tool for FailingProgramTool {
    fn name(&self) -> &'static str {
        "program_query"
    }

    async fn call(&self, _input: &str) -> Result<String> {
        Err(ContractError::Internal("store unavailable".into()))
    }
}

struct CountingProvider(std::sync::atomic::AtomicUsize);

#[async_trait]
impl ChatProvider for CountingProvider {
    fn name(&self) -> &'static str {
        "counting"
    }

    async fn complete(&self, _message: &str, _images: &[String]) -> Result<ChatResponse> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(ChatResponse {
            answer: "should not be generated".into(),
            provider: self.name().into(),
        })
    }
}

#[tokio::test]
async fn pipeline_surfaces_tool_failures_without_synthesizing_an_answer() {
    let mut registry = ToolRegistry::new();
    registry.register(Arc::new(FailingProgramTool));
    let provider = CountingProvider(std::sync::atomic::AtomicUsize::new(0));
    let result = aum_reevu::pipeline::run(
        &provider,
        "show programs",
        &[],
        Some(Arc::new(registry)),
        None,
    )
    .await;

    let error = result.expect_err("a failed evidence tool must stop synthesis");
    assert!(
        error
            .to_string()
            .contains("program_query failed: internal: store unavailable")
    );
    assert_eq!(
        provider.0.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "the model must not run after evidence collection fails"
    );
}

#[tokio::test]
async fn pipeline_handles_large_evidence() {
    let mut registry = ToolRegistry::new();
    registry.register(Arc::new(LargeEvidenceTool));
    let provider = CountingProvider(std::sync::atomic::AtomicUsize::new(0));
    let result = aum_reevu::pipeline::run(
        &provider,
        "show programs",
        &[],
        Some(Arc::new(registry)),
        None,
    )
    .await;
    assert!(result.is_ok());
}
