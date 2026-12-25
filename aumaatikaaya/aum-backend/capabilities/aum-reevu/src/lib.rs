//! Reevu capability: AI chat pipeline, conversations, case files, run journal, tools.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
//!
//! Concurrency note: in-memory stores in this crate use `Arc<Mutex<...>>` (shared store handles).
//! This is a deliberate, documented exception to BRE-001 §6.1 for in-memory development stores;
//! production uses `Pg*Store` adapters with single ownership. See the engineering standard §6.1
//! and §23 for the exception record.
mod agent_files;
/// Agent runtime support.
pub mod agent_runtime;
mod execution;
/// Feedback handling.
pub mod feedback;
/// Guidance support.
pub mod guidance;
/// Model routing.
pub mod model_routing;
/// Chat pipeline.
pub mod pipeline;
mod private;
/// Runtime support.
pub mod runtime;
/// Todo management.
pub mod todos;
/// Tool definitions.
pub mod tools;
pub use pipeline::PipelineProvider;
/// Re-exports of reevu domain contracts.
pub mod interface;
/// PostgreSQL-backed store implementations.
pub mod pg;
/// REST API route handlers.
pub mod routes;
pub use pg::PgCaseFileStore;
pub use pg::PgConversationStore;
pub use pg::PgFeedbackStore;
pub use pg::PgMessageStore;
pub use pg::PgRunEventStore;
pub use pg::PgTodoStore;
pub use routes::*;
/// Chat API handlers.
pub mod chat_api;
/// Provider implementations.
pub mod providers;

use async_trait::async_trait;
use aum_contracts::{
    CaseFile, CaseFileStore, ChatResponse, ContractError, Conversation, ConversationStore, Message,
    MessageReadState, MessageStore, RegisterCaseFile, RegisterConversation, RegisterMessage,
    RegisterRunEvent, Result, RunEvent, RunEventStore,
};
use std::sync::Arc;

use std::time::Duration;

/// Item.
#[async_trait]
pub trait ChatProvider: Send + Sync {
    /// Method.
    fn name(&self) -> &'static str;
    /// Method.
    async fn complete(&self, message: &str, images: &[String]) -> Result<ChatResponse>;

    /// Lightweight readiness check. Defaults to success for providers that do
    /// not need external configuration.
    async fn health_check(&self) -> Result<()> {
        Ok(())
    }
}

/// Item.
pub struct TemplateProvider;
#[async_trait]
impl ChatProvider for TemplateProvider {
    /// Method.
    fn name(&self) -> &'static str {
        "template"
    }
    /// Method.
    async fn complete(&self, message: &str, _images: &[String]) -> Result<ChatResponse> {
        Ok(ChatResponse {
            answer: format!("template reply: {message}"),
            provider: "template".into(),
        })
    }
}

/// Shared, configured HTTP client for model providers. This avoids constructing
/// an unconfigured client in every request and gives one place for timeout and
/// transport policy.
#[derive(Clone)]
pub struct ProviderHttpClient {
    client: reqwest::Client,
    timeout: Duration,
}

impl Default for ProviderHttpClient {
    /// Method.
    fn default() -> Self {
        Self::new()
    }
}

impl ProviderHttpClient {
    /// Method.
    pub fn new() -> Self {
        let timeout = std::env::var("REEVU_PROVIDER_TIMEOUT_SECS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .map(Duration::from_secs)
            .unwrap_or_else(|| Duration::from_secs(30));
        Self::from_timeout(timeout)
    }

    /// Method.
    pub fn from_timeout(timeout: Duration) -> Self {
        let client = reqwest::Client::builder()
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { client, timeout }
    }

    /// Method.
    pub fn from_env() -> Self {
        Self::new()
    }

    /// Method.
    pub fn client(&self) -> &reqwest::Client {
        &self.client
    }

    /// Method.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Method.
    pub async fn send_with_retry<F>(&self, build: F) -> Result<reqwest::Response>
    where
        F: Fn(&reqwest::Client) -> reqwest::RequestBuilder,
    {
        let mut last_error = None;
        for attempt in 0..3usize {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_millis(50 * attempt as u64)).await;
            }
            let request = build(&self.client);
            match request.send().await {
                Ok(response) => {
                    let status = response.status();
                    if status.is_server_error() || status.as_u16() == 429 {
                        last_error = Some(format!("http status {status}"));
                        continue;
                    }
                    return Ok(response);
                }
                Err(error) => {
                    last_error = Some(error.to_string());
                    continue;
                }
            }
        }
        Err(ContractError::Internal(
            last_error.unwrap_or_else(|| "provider request failed".into()),
        ))
    }
}

/// Provider runtime settings that can be sourced from layered configuration.
#[derive(Clone, Debug)]
pub struct ProviderConfig {
    /// Field.
    pub timeout: Duration,
}

impl Default for ProviderConfig {
    /// Method.
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(30),
        }
    }
}

impl ProviderConfig {
    /// Method.
    pub fn from_timeout_secs(timeout_secs: u64) -> Self {
        Self {
            timeout: Duration::from_secs(timeout_secs),
        }
    }

    /// Method.
    pub fn from_env() -> Self {
        Self::from_timeout_secs(
            std::env::var("REEVU_PROVIDER_TIMEOUT_SECS")
                .ok()
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(30),
        )
    }
}

/// Item.
pub struct ProviderRegistry {
    providers: Vec<Arc<dyn ChatProvider>>,
}

impl Default for ProviderRegistry {
    /// Method.
    fn default() -> Self {
        Self::new()
    }
}

impl ProviderRegistry {
    /// Method.
    pub fn new() -> Self {
        Self::from_config(&ProviderConfig::from_env())
    }

    /// Method.
    pub fn from_config(config: &ProviderConfig) -> Self {
        let http = ProviderHttpClient::from_timeout(config.timeout);
        let mut providers: Vec<Arc<dyn ChatProvider>> = Vec::new();
        if let Some(provider) =
            providers::openai_compatible::CompatibleProvider::nvidia_from_env(http.clone())
        {
            providers.push(Arc::new(provider));
        }
        let configured = |name| std::env::var(name).is_ok_and(|value| !value.trim().is_empty());
        if configured("GROQ_API_KEY") {
            providers.push(Arc::new(GroqProvider { http: http.clone() }));
        }
        if configured("GEMINI_API_KEY") {
            providers.push(Arc::new(GeminiProvider { http: http.clone() }));
        }
        if configured("OPENAI_API_KEY") {
            providers.push(Arc::new(OpenAiProvider { http: http.clone() }));
        }
        if configured("ANTHROPIC_API_KEY") {
            providers.push(Arc::new(AnthropicProvider { http: http.clone() }));
        }
        if configured("OLLAMA_URL") {
            providers.push(Arc::new(OllamaProvider { http: http.clone() }));
        }
        if providers.is_empty() {
            providers.push(Arc::new(TemplateProvider));
        }
        Self { providers }
    }

    /// Method.
    pub async fn complete(&self, message: &str, images: &[String]) -> Result<ChatResponse> {
        for p in &self.providers {
            match p.complete(message, images).await {
                Ok(r) => return Ok(r),
                Err(_) => continue,
            }
        }
        Err(ContractError::Internal("no provider available".into()))
    }

    /// Method.
    pub async fn health_check(&self) -> Result<()> {
        if self.providers.is_empty() {
            return Err(ContractError::Invalid("no AI provider configured".into()));
        }
        for p in &self.providers {
            p.health_check().await?;
        }
        Ok(())
    }
}

#[async_trait]
impl ChatProvider for ProviderRegistry {
    /// Method.
    fn name(&self) -> &'static str {
        "registry"
    }
    /// Method.
    async fn complete(&self, message: &str, images: &[String]) -> Result<ChatResponse> {
        self.complete(message, images).await
    }
    /// Method.
    async fn health_check(&self) -> Result<()> {
        self.health_check().await
    }
}

// Providers use the shared client. They remain env-gated by ProviderRegistry.
/// Item.
pub struct GroqProvider {
    http: ProviderHttpClient,
}
/// Item.
pub struct GeminiProvider {
    http: ProviderHttpClient,
}
/// Item.
pub struct OpenAiProvider {
    http: ProviderHttpClient,
}
/// Item.
pub struct AnthropicProvider {
    http: ProviderHttpClient,
}
/// Item.
pub struct OllamaProvider {
    http: ProviderHttpClient,
}

// Groq (OpenAI-compatible)
#[async_trait]
impl ChatProvider for GroqProvider {
    /// Method.
    fn name(&self) -> &'static str {
        "groq"
    }
    /// Method.
    async fn complete(&self, message: &str, _images: &[String]) -> Result<ChatResponse> {
        let key = std::env::var("GROQ_API_KEY")
            .map_err(|_| ContractError::Invalid("GROQ_API_KEY missing".into()))?;
        let model =
            std::env::var("GROQ_MODEL").unwrap_or_else(|_| "llama-3.3-70b-versatile".into());
        let body =
            serde_json::json!({"model": model, "messages": [{"role":"user","content": message}]});
        let timeout = self.http.timeout();
        let resp = self
            .http
            .send_with_retry(move |client| {
                client
                    .post("https://api.groq.com/openai/v1/chat/completions")
                    .timeout(timeout)
                    .bearer_auth(key.clone())
                    .json(&body)
            })
            .await?;
        if !resp.status().is_success() {
            return Err(ContractError::Internal(format!(
                "groq status {}",
                resp.status()
            )));
        }
        let v: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let answer = v["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or("")
            .to_string();
        Ok(ChatResponse {
            answer,
            provider: "groq".into(),
        })
    }
    /// Method.
    async fn health_check(&self) -> Result<()> {
        if std::env::var("GROQ_API_KEY").is_err() {
            return Err(ContractError::Invalid("GROQ_API_KEY missing".into()));
        }
        Ok(())
    }
}

// Gemini
#[async_trait]
impl ChatProvider for GeminiProvider {
    /// Method.
    fn name(&self) -> &'static str {
        "gemini"
    }
    /// Method.
    async fn complete(&self, message: &str, _images: &[String]) -> Result<ChatResponse> {
        let key = std::env::var("GEMINI_API_KEY")
            .map_err(|_| ContractError::Invalid("GEMINI_API_KEY missing".into()))?;
        let model = std::env::var("GEMINI_MODEL").unwrap_or_else(|_| "gemini-1.5-flash".into());
        let body = serde_json::json!({"contents":[{"parts":[{"text": message}]}]});
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",
            model, key
        );
        let timeout = self.http.timeout();
        let url_for_retry = url.clone();
        let body_for_retry = body.clone();
        let resp = self
            .http
            .send_with_retry(move |client| {
                client
                    .post(&url_for_retry)
                    .timeout(timeout)
                    .json(&body_for_retry)
            })
            .await?;
        if !resp.status().is_success() {
            return Err(ContractError::Internal(format!(
                "gemini status {}",
                resp.status()
            )));
        }
        let v: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let answer = v["candidates"][0]["content"]["parts"][0]["text"]
            .as_str()
            .unwrap_or("")
            .to_string();
        Ok(ChatResponse {
            answer,
            provider: "gemini".into(),
        })
    }
    /// Method.
    async fn health_check(&self) -> Result<()> {
        if std::env::var("GEMINI_API_KEY").is_err() {
            return Err(ContractError::Invalid("GEMINI_API_KEY missing".into()));
        }
        Ok(())
    }
}

// Anthropic
#[async_trait]
impl ChatProvider for AnthropicProvider {
    /// Method.
    fn name(&self) -> &'static str {
        "anthropic"
    }
    /// Method.
    async fn complete(&self, message: &str, _images: &[String]) -> Result<ChatResponse> {
        let key = std::env::var("ANTHROPIC_API_KEY")
            .map_err(|_| ContractError::Invalid("ANTHROPIC_API_KEY missing".into()))?;
        let model =
            std::env::var("ANTHROPIC_MODEL").unwrap_or_else(|_| "claude-3-5-sonnet-latest".into());
        let body = serde_json::json!({"model": model, "max_tokens": 1024, "messages": [{"role":"user","content": message}]});
        let timeout = self.http.timeout();
        let key = key.clone();
        let body = body.clone();
        let resp = self
            .http
            .send_with_retry(move |client| {
                client
                    .post("https://api.anthropic.com/v1/messages")
                    .timeout(timeout)
                    .header("x-api-key", key.clone())
                    .header("anthropic-version", "2023-06-01")
                    .json(&body)
            })
            .await?;
        if !resp.status().is_success() {
            return Err(ContractError::Internal(format!(
                "anthropic status {}",
                resp.status()
            )));
        }
        let v: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let answer = v["content"][0]["text"].as_str().unwrap_or("").to_string();
        Ok(ChatResponse {
            answer,
            provider: "anthropic".into(),
        })
    }
    /// Method.
    async fn health_check(&self) -> Result<()> {
        if std::env::var("ANTHROPIC_API_KEY").is_err() {
            return Err(ContractError::Invalid("ANTHROPIC_API_KEY missing".into()));
        }
        Ok(())
    }
}

// OpenAI real implementation
#[async_trait]
impl ChatProvider for OpenAiProvider {
    /// Method.
    fn name(&self) -> &'static str {
        "openai"
    }
    /// Method.
    async fn complete(&self, message: &str, _images: &[String]) -> Result<ChatResponse> {
        let key = std::env::var("OPENAI_API_KEY")
            .map_err(|_| ContractError::Invalid("OPENAI_API_KEY missing".into()))?;
        let model = std::env::var("OPENAI_MODEL").unwrap_or_else(|_| "gpt-4o-mini".into());
        let body = serde_json::json!({
            "model": model,
            "messages": [{"role":"user","content": message}]
        });
        let timeout = self.http.timeout();
        let key = key.clone();
        let body = body.clone();
        let resp = self
            .http
            .send_with_retry(move |client| {
                client
                    .post("https://api.openai.com/v1/chat/completions")
                    .timeout(timeout)
                    .bearer_auth(key.clone())
                    .json(&body)
            })
            .await?;
        if !resp.status().is_success() {
            return Err(ContractError::Internal(format!(
                "openai status {}",
                resp.status()
            )));
        }
        let v: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let answer = v["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or("")
            .to_string();
        Ok(ChatResponse {
            answer,
            provider: "openai".into(),
        })
    }
    /// Method.
    async fn health_check(&self) -> Result<()> {
        if std::env::var("OPENAI_API_KEY").is_err() {
            return Err(ContractError::Invalid("OPENAI_API_KEY missing".into()));
        }
        Ok(())
    }
}

// Ollama real implementation
#[async_trait]
impl ChatProvider for OllamaProvider {
    /// Method.
    fn name(&self) -> &'static str {
        "ollama"
    }
    /// Method.
    async fn complete(&self, message: &str, _images: &[String]) -> Result<ChatResponse> {
        let base = std::env::var("OLLAMA_URL")
            .map_err(|_| ContractError::Invalid("OLLAMA_URL missing".into()))?;
        let model = std::env::var("OLLAMA_MODEL").unwrap_or_else(|_| "llama3.2".into());
        let threads = std::env::var("REEVU_OLLAMA_NUM_THREADS")
            .ok()
            .and_then(|value| value.parse::<u32>().ok())
            .filter(|value| (1..=32).contains(value))
            .unwrap_or(4);
        let output_tokens = std::env::var("REEVU_OLLAMA_MAX_OUTPUT_TOKENS")
            .ok()
            .and_then(|value| value.parse::<u32>().ok())
            .filter(|value| (16..=1024).contains(value))
            .unwrap_or(256);
        let body = serde_json::json!({
            "model": model,
            "messages": [{"role":"user","content": message}],
            "stream": false,
            "think": false,
            "keep_alive": "30m",
            "options": {"num_ctx": 4096, "num_predict": output_tokens, "num_thread": threads, "num_batch": 64}
        });
        let url = format!("{}/api/chat", base.trim_end_matches('/'));
        let timeout = self.http.timeout();
        // Do not repeat long-running inference automatically on timeout.
        let resp = self
            .http
            .client()
            .post(&url)
            .timeout(timeout)
            .json(&body)
            .send()
            .await
            .map_err(|_| ContractError::Internal("Ollama request failed or timed out".into()))?;
        if !resp.status().is_success() {
            return Err(ContractError::Internal(format!(
                "ollama status {}",
                resp.status()
            )));
        }
        let v: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let mut answer = v["message"]["content"].as_str().unwrap_or("").to_string();
        if answer.trim().is_empty() {
            return Err(ContractError::Internal(
                "Ollama returned an empty answer".into(),
            ));
        }
        if v["done_reason"] == "length" {
            answer.push_str("\n\n[Local output limit reached; ask REEVU to continue.]");
        }
        Ok(ChatResponse {
            answer,
            provider: "ollama".into(),
        })
    }
    /// Method.
    async fn health_check(&self) -> Result<()> {
        let base = std::env::var("OLLAMA_URL")
            .map_err(|_| ContractError::Invalid("OLLAMA_URL missing".into()))?;
        let response = self
            .http
            .client()
            .get(format!("{}/api/tags", base.trim_end_matches('/')))
            .timeout(Duration::from_secs(3))
            .send()
            .await
            .map_err(|_| ContractError::Internal("Ollama is unreachable".into()))?;
        if !response.status().is_success() {
            return Err(ContractError::Internal("Ollama model lookup failed".into()));
        }
        let payload: serde_json::Value = response
            .json()
            .await
            .map_err(|_| ContractError::Internal("Invalid Ollama model response".into()))?;
        let model = std::env::var("OLLAMA_MODEL").unwrap_or_else(|_| "llama3.2".into());
        let installed = payload["models"].as_array().is_some_and(|models| {
            models.iter().any(|entry| {
                entry["name"]
                    .as_str()
                    .is_some_and(|name| name == model || name == format!("{model}:latest"))
            })
        });
        if installed {
            Ok(())
        } else {
            Err(ContractError::Invalid(
                "Configured Ollama model is not installed".into(),
            ))
        }
    }
}

// --- Conversation store ---
/// Item.
#[derive(Clone)]
pub struct InMemoryConversationStore {
    inner: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<uuid::Uuid, Conversation>>>,
}
impl Default for InMemoryConversationStore {
    /// Method.
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryConversationStore {
    /// Method.
    pub fn new() -> Self {
        Self {
            inner: std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
        }
    }
}
#[async_trait]
impl ConversationStore for InMemoryConversationStore {
    /// Method.
    async fn create(&self, input: RegisterConversation) -> Result<Conversation> {
        let c = Conversation {
            id: uuid::Uuid::now_v7(),
            title: input.title,
        };
        self.inner.lock().unwrap().insert(c.id, c.clone());
        Ok(c)
    }
    /// Method.
    async fn get(&self, id: uuid::Uuid) -> Result<Conversation> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    /// Method.
    async fn list(&self) -> Result<Vec<Conversation>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    /// Method.
    async fn update(&self, id: uuid::Uuid, input: RegisterConversation) -> Result<Conversation> {
        let mut g = self.inner.lock().unwrap();
        if !g.contains_key(&id) {
            return Err(ContractError::NotFound);
        }
        let c = Conversation {
            id,
            title: input.title,
        };
        g.insert(id, c.clone());
        Ok(c)
    }
}

// --- Message store ---
/// Item.
#[derive(Clone)]
pub struct InMemoryMessageStore {
    inner: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<uuid::Uuid, Vec<Message>>>>,
    read_state:
        std::sync::Arc<std::sync::Mutex<std::collections::HashMap<uuid::Uuid, Option<uuid::Uuid>>>>,
}
impl Default for InMemoryMessageStore {
    /// Method.
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryMessageStore {
    /// Method.
    pub fn new() -> Self {
        Self {
            inner: std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            read_state: std::sync::Arc::new(
                std::sync::Mutex::new(std::collections::HashMap::new()),
            ),
        }
    }
}
#[async_trait]
impl MessageStore for InMemoryMessageStore {
    /// Method.
    async fn append(&self, input: RegisterMessage) -> Result<Message> {
        let m = Message {
            id: uuid::Uuid::now_v7(),
            conversation_id: input.conversation_id,
            role: input.role,
            content: input.content,
        };
        self.inner
            .lock()
            .unwrap()
            .entry(input.conversation_id)
            .or_default()
            .push(m.clone());
        Ok(m)
    }
    /// Method.
    async fn list(&self, conversation_id: uuid::Uuid) -> Result<Vec<Message>> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .get(&conversation_id)
            .cloned()
            .unwrap_or_default())
    }

    /// Method.
    async fn read_state(&self, conversation_id: uuid::Uuid) -> Result<MessageReadState> {
        let messages = self.list(conversation_id).await?;
        let mut sorted = messages.clone();
        sorted.sort_by_key(|m| m.id);
        let last_read = *self
            .read_state
            .lock()
            .unwrap()
            .get(&conversation_id)
            .unwrap_or(&None);
        let first_unread = sorted.iter().find(|m| Some(m.id) > last_read).map(|m| m.id);
        let unread_count = sorted.iter().filter(|m| Some(m.id) > last_read).count();
        Ok(MessageReadState {
            conversation_id,
            last_read_message_id: last_read,
            first_unread_message_id: first_unread,
            unread_count,
        })
    }

    /// Method.
    async fn mark_read(&self, conversation_id: uuid::Uuid) -> Result<MessageReadState> {
        let messages = self.list(conversation_id).await?;
        let last = messages.iter().map(|m| m.id).max();
        self.read_state
            .lock()
            .unwrap()
            .insert(conversation_id, last);
        self.read_state(conversation_id).await
    }

    /// Method.
    async fn mark_unread(&self, conversation_id: uuid::Uuid) -> Result<MessageReadState> {
        self.read_state
            .lock()
            .unwrap()
            .insert(conversation_id, None);
        self.read_state(conversation_id).await
    }
}

// --- CaseFile store ---
/// Item.
#[derive(Clone)]
pub struct InMemoryCaseFileStore {
    inner: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<uuid::Uuid, CaseFile>>>,
}
impl Default for InMemoryCaseFileStore {
    /// Method.
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryCaseFileStore {
    /// Method.
    pub fn new() -> Self {
        Self {
            inner: std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
        }
    }
}
#[async_trait]
impl CaseFileStore for InMemoryCaseFileStore {
    /// Method.
    async fn create(&self, input: RegisterCaseFile) -> Result<CaseFile> {
        if input.title.trim().is_empty() {
            return Err(ContractError::Invalid("title required".into()));
        }
        let c = CaseFile {
            id: uuid::Uuid::now_v7(),
            title: input.title,
            conversation_id: input.conversation_id,
        };
        self.inner.lock().unwrap().insert(c.id, c.clone());
        Ok(c)
    }
    /// Method.
    async fn get(&self, id: uuid::Uuid) -> Result<CaseFile> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    /// Method.
    async fn list(&self) -> Result<Vec<CaseFile>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
}

// --- RunEvent store ---
/// Item.
#[derive(Clone)]
pub struct InMemoryRunEventStore {
    inner: std::sync::Arc<std::sync::Mutex<Vec<RunEvent>>>,
}
impl Default for InMemoryRunEventStore {
    /// Method.
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryRunEventStore {
    /// Method.
    pub fn new() -> Self {
        Self {
            inner: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
        }
    }
}
#[async_trait]
impl RunEventStore for InMemoryRunEventStore {
    /// Method.
    async fn append(&self, input: RegisterRunEvent) -> Result<RunEvent> {
        if input.event_type.trim().is_empty() {
            return Err(ContractError::Invalid("event_type required".into()));
        }
        let e = RunEvent {
            id: uuid::Uuid::now_v7(),
            case_id: input.case_id,
            event_type: input.event_type,
            payload: input.payload,
        };
        self.inner.lock().unwrap().push(e.clone());
        Ok(e)
    }
    /// Method.
    async fn list(&self, case_id: Option<uuid::Uuid>) -> Result<Vec<RunEvent>> {
        let all = self.inner.lock().unwrap().clone();
        Ok(match case_id {
            Some(id) => all.into_iter().filter(|e| e.case_id == Some(id)).collect(),
            None => all,
        })
    }
}
/// Application-owned handles. Per-caller state is resolved only after authentication.
#[derive(Clone)]
pub struct AppState {
    tools: Arc<tools::ToolRegistry>,
    pool: Option<sqlx::PgPool>,
}

impl AppState {
    /// Pass the application pool for durable deployments, or None for in-memory tests.
    pub fn new(tools: Arc<tools::ToolRegistry>, pool: Option<sqlx::PgPool>) -> Self {
        Self { tools, pool }
    }
}
