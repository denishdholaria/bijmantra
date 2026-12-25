#![allow(missing_docs)]
use super::error::CodexError;
use super::event::CodexEvent;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{Mutex, broadcast, oneshot};
use tokio::time::{Duration, timeout};

#[derive(Clone)]
pub struct CodexClientConfig {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<std::path::PathBuf>,
    pub request_timeout: Duration,
    pub model: Option<String>,
    pub model_provider: Option<String>,
    pub reasoning_effort: Option<String>,
}

impl Default for CodexClientConfig {
    fn default() -> Self {
        Self {
            program: "codex".into(),
            args: vec!["app-server".into(), "--listen".into(), "stdio://".into()],
            cwd: None,
            request_timeout: Duration::from_secs(30),
            model: None,
            model_provider: None,
            reasoning_effort: None,
        }
    }
}

struct Inner {
    config: CodexClientConfig,
    stdin: Mutex<Option<tokio::process::ChildStdin>>,
    pending: Mutex<HashMap<u64, oneshot::Sender<Result<Value, CodexError>>>>,
    next_id: AtomicU64,
    events: broadcast::Sender<CodexEvent>,
    alive: AtomicBool,
    initialized: AtomicBool,
    reader: Mutex<Option<tokio::task::JoinHandle<()>>>,
    child: Mutex<Option<Child>>,
}

#[derive(Clone)]
pub struct CodexClient {
    inner: Arc<Inner>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.child.try_lock()
            && let Some(child) = guard.as_mut()
        {
            let _ = child.start_kill();
        }
        if let Ok(mut guard) = self.reader.try_lock()
            && let Some(handle) = guard.take()
        {
            handle.abort();
        }
    }
}

impl CodexClient {
    pub async fn connect(config: CodexClientConfig) -> Result<Self, CodexError> {
        let (events_tx, _) = broadcast::channel(256);
        let inner = Arc::new(Inner {
            config: config.clone(),
            stdin: Mutex::new(None),
            pending: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
            events: events_tx,
            alive: AtomicBool::new(false),
            initialized: AtomicBool::new(false),
            reader: Mutex::new(None),
            child: Mutex::new(None),
        });
        let client = CodexClient {
            inner: inner.clone(),
        };

        client.spawn().await?;

        Ok(client)
    }

    async fn spawn(&self) -> Result<(), CodexError> {
        let config = self.inner.config.clone();
        let inner = self.inner.clone();

        let mut cmd = Command::new(&config.program);
        // Never inherit DB URLs, JWT signing keys or unrelated model credentials.
        cmd.env_clear().kill_on_drop(true);
        if let Some(path) = std::env::var_os("PATH") {
            cmd.env("PATH", path);
        }
        // The agent always supplies an empty private directory. Never load a
        // desktop or shared service profile (hooks, MCP servers, history).
        if let Some(cwd) = &config.cwd {
            cmd.env("CODEX_HOME", cwd);
        }
        if let Some(key) = std::env::var_os("REEVU_CODEX_API_KEY") {
            cmd.env("REEVU_CODEX_API_KEY", key);
        }
        cmd.args(&config.args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null());
        if let Some(cwd) = &config.cwd {
            cmd.current_dir(cwd).env("HOME", cwd);
        }
        let mut child = cmd.spawn().map_err(CodexError::from)?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| CodexError::Process("missing stdin".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| CodexError::Process("missing stdout".into()))?;
        *inner.stdin.lock().await = Some(stdin);
        *inner.child.lock().await = Some(child);
        inner.alive.store(true, Ordering::SeqCst);

        let weak = Arc::downgrade(&inner);
        let reader_handle = tokio::spawn(async move {
            let mut reader = BufReader::new(stdout);
            loop {
                use tokio::io::AsyncReadExt;
                let mut line = Vec::new();
                // A child that never terminates a frame cannot grow RAM without bound.
                let length = (&mut reader)
                    .take(4 * 1024 * 1024)
                    .read_until(b'\n', &mut line)
                    .await;
                if !matches!(length, Ok(1..)) || !line.ends_with(b"\n") {
                    break;
                }
                let Some(inner_reader) = weak.upgrade() else {
                    return;
                };
                let Ok(value) = serde_json::from_slice::<Value>(&line) else {
                    continue;
                };
                if let (Some(id), Some(method)) = (value.get("id"), value["method"].as_str()) {
                    if method == "item/tool/call" {
                        // Only the request-local consumer may dispatch, after it has
                        // matched both thread and turn. No ambient tenant fallback.
                        let _ = inner_reader.events.send(CodexEvent::ServerRequest {
                            id: id.clone(),
                            method: method.to_string(),
                            params: value["params"].clone(),
                        });
                    } else {
                        let client = CodexClient {
                            inner: inner_reader,
                        };
                        let _ = client
                            .write_json(json!({"jsonrpc":"2.0","id":id,
                            "error":{"code":-32601,"message":"unsupported server request"}}))
                            .await;
                    }
                    continue;
                }
                if let Some(id) = value.get("id").and_then(|v| v.as_u64()) {
                    let mut pending = inner_reader.pending.lock().await;
                    if let Some(tx) = pending.remove(&id) {
                        if let Some(err) = value.get("error") {
                            let _ = tx.send(Err(CodexError::RequestFailed(err.to_string())));
                        } else {
                            let result = value.get("result").cloned().unwrap_or(Value::Null);
                            let _ = tx.send(Ok(result));
                        }
                    }
                    continue;
                }

                if let Some(method) = value.get("method").and_then(|v| v.as_str()) {
                    let params = value.get("params").cloned().unwrap_or(Value::Null);
                    let _ = inner_reader.events.send(CodexEvent::Notification {
                        method: method.to_string(),
                        params,
                    });
                }
            }
            let Some(inner_reader) = weak.upgrade() else {
                return;
            };
            inner_reader.alive.store(false, Ordering::SeqCst);
            let mut pending = inner_reader.pending.lock().await;
            for (_, tx) in pending.drain() {
                let _ = tx.send(Err(CodexError::Process("codex process exited".into())));
            }
            let _ = inner_reader
                .events
                .send(CodexEvent::ProcessExited { code: None });
        });
        *inner.reader.lock().await = Some(reader_handle);

        // initialize handshake
        let init_result = self
            .request(
                "initialize",
                json!({
                    "clientInfo": { "name": "aum-reevu", "version": env!("CARGO_PKG_VERSION") },
                    "capabilities": { "experimentalApi": true }
                }),
            )
            .await?;
        let _ = init_result;
        self.notify("initialized", json!({})).await.ok();
        inner.initialized.store(true, Ordering::SeqCst);

        Ok(())
    }

    pub async fn request(&self, method: &str, params: Value) -> Result<Value, CodexError> {
        let id = self.inner.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.inner.pending.lock().await.insert(id, tx);

        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        if let Err(err) = self.write_json(req).await {
            self.inner.pending.lock().await.remove(&id);
            return Err(err);
        }

        match timeout(self.inner.config.request_timeout, rx).await {
            Ok(Ok(Ok(value))) => Ok(value),
            Ok(Ok(Err(err))) => Err(err),
            Ok(Err(_)) => {
                self.inner.pending.lock().await.remove(&id);
                Err(CodexError::Process("response channel closed".into()))
            }
            Err(_) => {
                self.inner.pending.lock().await.remove(&id);
                Err(CodexError::Timeout)
            }
        }
    }

    pub async fn notify(&self, method: &str, params: Value) -> Result<(), CodexError> {
        let req = json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params,
        });
        self.write_json(req).await
    }

    async fn write_json(&self, value: Value) -> Result<(), CodexError> {
        let mut guard = self.inner.stdin.lock().await;
        let stdin = guard
            .as_mut()
            .ok_or(CodexError::Process("stdin closed".into()))?;
        stdin
            .write_all(value.to_string().as_bytes())
            .await
            .map_err(CodexError::from)?;
        stdin.write_all(b"\n").await.map_err(CodexError::from)?;
        stdin.flush().await.map_err(CodexError::from)?;
        Ok(())
    }

    pub fn health_check(&self) -> Result<(), CodexError> {
        if !self.inner.alive.load(Ordering::SeqCst) {
            return Err(CodexError::Process("codex process is not alive".into()));
        }
        if !self.inner.initialized.load(Ordering::SeqCst) {
            return Err(CodexError::NotInitialized);
        }
        Ok(())
    }

    pub async fn shutdown(&self) -> Result<(), CodexError> {
        let mut child_guard = self.inner.child.lock().await;
        if let Some(child) = child_guard.as_mut() {
            let _ = child.kill().await;
        }
        *child_guard = None;
        self.inner.alive.store(false, Ordering::SeqCst);
        if let Some(handle) = self.inner.reader.lock().await.take() {
            handle.abort();
        }

        Ok(())
    }

    pub async fn restart(&self) -> Result<(), CodexError> {
        let _ = self.shutdown().await;
        self.inner.pending.lock().await.clear();
        self.spawn().await
    }

    pub fn subscribe(&self) -> broadcast::Receiver<CodexEvent> {
        self.inner.events.subscribe()
    }

    pub fn config(&self) -> CodexClientConfig {
        self.inner.config.clone()
    }

    pub async fn start_thread(
        &self,
        cwd: Option<&str>,
        developer_instructions: Option<&str>,
        dynamic_tools: Option<serde_json::Value>,
    ) -> Result<String, CodexError> {
        let mut params = serde_json::json!({
            "approvalPolicy": "never",
            "sandbox": "read-only",
            "ephemeral":true,
            "environments":[],
            "model":self.inner.config.model,
            "modelProvider":self.inner.config.model_provider,
            "config":{
                "web_search":"disabled",
                "features.shell_tool":false,
                "features.multi_agent":false,
                "features.apps":false,
                "features.js_repl":false,
                "features.code_mode":false,
                "features.memories":false,
                "features.view_image":false,
                "features.goals":false,
                "features.hooks":false,
                "features.image_generation":false,
                "features.default_mode_request_user_input":false,
                "features.send_message_to_user_async":false,
                "tools.experimental_request_user_input.enabled":false,
                "tools.update_plan.enabled":false,
                "analytics.enabled":false,
                "feedback.enabled":false
            },
        });
        if let Some(effort) = self.inner.config.reasoning_effort.as_ref() {
            params["config"]["model_reasoning_effort"] = json!(effort);
        }
        if let Some(cwd) = cwd {
            params["cwd"] = serde_json::Value::String(cwd.to_string());
        }
        if let Some(instructions) = developer_instructions {
            params["baseInstructions"] = serde_json::Value::String(instructions.to_string());
        }
        if let Some(tools) = dynamic_tools {
            params["dynamicTools"] = tools;
        }
        let result = self.request("thread/start", params).await?;
        result
            .get("thread")
            .and_then(|t| t.get("id"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .ok_or_else(|| CodexError::Protocol("thread/start response missing thread.id".into()))
    }

    pub async fn start_turn(&self, thread_id: &str, message: &str) -> Result<String, CodexError> {
        self.begin_turn(thread_id, message, &[]).await
    }

    async fn begin_turn(
        &self,
        thread_id: &str,
        message: &str,
        images: &[String],
    ) -> Result<String, CodexError> {
        let mut input = vec![json!({"type":"text","text":message})];
        input.extend(images.iter().map(|url| json!({"type":"image","url":url})));
        let result = self
            .request(
                "turn/start",
                json!({"threadId":thread_id,"input":input,"environments":[]}),
            )
            .await?;
        result["turn"]["id"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| CodexError::Protocol("missing turn id".into()))
    }

    pub async fn interrupt_turn(&self, thread_id: &str, turn_id: &str) -> Result<(), CodexError> {
        self.request(
            "turn/interrupt",
            serde_json::json!({
                "threadId": thread_id,
                "turnId": turn_id,
            }),
        )
        .await?;
        Ok(())
    }

    pub async fn run_turn(&self, thread_id: &str, message: &str) -> Result<String, CodexError> {
        self.drive(thread_id, message, &[], None).await
    }

    pub(crate) async fn drive(
        &self,
        thread_id: &str,
        message: &str,
        images: &[String],
        mut turn: Option<&mut crate::execution::Turn<'_>>,
    ) -> Result<String, CodexError> {
        let mut rx = self.subscribe();
        let turn_id = self.begin_turn(thread_id, message, images).await?;
        let mut answer = String::new();
        let mut completed_message = None;
        loop {
            let event = timeout(self.inner.config.request_timeout, rx.recv())
                .await?
                .map_err(|_| CodexError::Process("event channel closed".into()))?;
            match event {
                CodexEvent::ServerRequest { id, method, params } if method == "item/tool/call" => {
                    if params["threadId"] != thread_id
                        || params["turnId"] != turn_id
                        || !params["namespace"].is_null()
                    {
                        return Err(CodexError::Protocol("foreign tool request".into()));
                    }
                    let current = turn.as_deref_mut().ok_or_else(|| {
                        CodexError::Protocol("tool call without an authenticated turn".into())
                    })?;
                    let name = params["tool"]
                        .as_str()
                        .and_then(|s| s.strip_prefix("bijmantra_"))
                        .ok_or_else(|| CodexError::Protocol("unregistered tool".into()))?;
                    let args = params["arguments"].clone();
                    current
                        .execute(crate::execution::Call {
                            name: name.to_string(),
                            arguments: args,
                        })
                        .await
                        .map_err(|(status, body)| CodexError::ToolFailed(status, body.0))?;
                    let entry = current
                        .results
                        .last()
                        .ok_or_else(|| CodexError::Protocol("missing tool output".into()))?;
                    let mut text = entry["output"].to_string();
                    if text.chars().count() > 8000 {
                        text = text.chars().take(8000).collect();
                        text.push_str("… [partial result]");
                    }
                    self.write_json(json!({"jsonrpc":"2.0","id":id,
                        "result":{"contentItems":[{"type":"inputText","text":text}],"success":true}})).await?;
                }
                CodexEvent::Notification { method, params } => {
                    if params["threadId"] != thread_id {
                        continue;
                    }
                    match method.as_str() {
                        "item/agentMessage/delta" if params["turnId"] == turn_id => {
                            answer.push_str(params["delta"].as_str().unwrap_or_default());
                            if answer.len() > 256 * 1024 {
                                return Err(CodexError::Protocol("answer too large".into()));
                            }
                        }
                        // Some Responses providers emit only completed items.
                        // Prefer the final assistant text to accumulated commentary.
                        "item/completed"
                            if params["turnId"] == turn_id
                                && params["item"]["type"] == "agentMessage"
                                && params["item"]["phase"] != "commentary" =>
                        {
                            completed_message = params["item"]["text"].as_str().map(String::from);
                        }
                        "turn/completed" if params["turn"]["id"] == turn_id => {
                            let answer = completed_message.unwrap_or(answer);
                            if answer.len() > 256 * 1024
                                || params["turn"]["status"] != "completed"
                                || answer.trim().is_empty()
                            {
                                return Err(CodexError::RequestFailed("turn incomplete".into()));
                            }
                            return Ok(answer);
                        }
                        "error" if params["willRetry"] != true => {
                            return Err(CodexError::RequestFailed("turn failed".into()));
                        }
                        _ => {}
                    }
                }
                CodexEvent::ProcessExited { .. } => {
                    return Err(CodexError::Process("app server exited".into()));
                }
                _ => {}
            }
        }
    }
}
