#![allow(missing_docs)]
mod filters;
mod reads;
mod research;

pub use filters::{AccessionGetTool, GermplasmSearchTool, TraitObservationSearchTool};
pub use reads::ReadStores;
pub use research::postgres_registry;

use async_trait::async_trait;
use aum_contracts::{ContractError, Result};
use serde::Serialize;
use serde_json::{Value, json};
use std::sync::Arc;

use std::time::Duration;

tokio::task_local! {
    pub static CURRENT_TENANT: Option<uuid::Uuid>;
}

pub fn current_tenant() -> Option<uuid::Uuid> {
    CURRENT_TENANT
        .try_get()
        .unwrap_or_default()
        .filter(|tenant| !tenant.is_nil())
}

pub async fn with_tenant<F, R>(tenant: Option<uuid::Uuid>, f: F) -> R
where
    F: std::future::Future<Output = R>,
{
    CURRENT_TENANT.scope(tenant, f).await
}

fn tenant() -> Result<uuid::Uuid> {
    current_tenant().ok_or_else(|| ContractError::Invalid("no authenticated tenant".into()))
}

fn count_tenant(input: &str) -> Result<uuid::Uuid> {
    let tenant = tenant()?;
    if !input.trim().is_empty() && serde_json::from_str::<Value>(input).ok() != Some(json!({})) {
        return Err(ContractError::Invalid(
            "count tools do not accept arguments".into(),
        ));
    }
    Ok(tenant)
}

/// Host-facing description of a tool, adapted from Codex's tool-spec pattern.
#[derive(Debug, Clone, Serialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    #[ts(type = "any")]
    pub input_schema: Value,
    #[ts(type = "any")]
    pub output_schema: Value,
}

/// Typed result envelope for tool execution. The underlying payload remains a
/// string today; richer typed payloads can replace it later without changing
/// the registry boundary.
#[derive(Debug, Clone, Serialize)]
pub struct ToolOutput {
    pub name: String,
    pub output: String,
}

#[async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &str;

    /// Human/model-facing description. Defaults to a stable generic description.
    fn description(&self) -> &str {
        "AuMaatiKaaya deterministic domain query tool"
    }

    /// JSON Schema for the tool input. Defaults to an empty object schema.
    fn input_schema(&self) -> Value {
        json!({ "type": "object", "properties": {}, "additionalProperties": false })
    }

    /// JSON Schema for the tool output. Defaults to a string schema.
    fn output_schema(&self) -> Value {
        json!({ "type": "string" })
    }

    async fn call(&self, input: &str) -> Result<String>;

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: self.name().to_string(),
            description: self.description().to_string(),
            input_schema: self.input_schema(),
            output_schema: self.output_schema(),
        }
    }
}

pub struct ToolRegistry {
    tools: Vec<Arc<dyn Tool>>,
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self { tools: Vec::new() }
    }

    pub fn register(&mut self, t: Arc<dyn Tool>) {
        self.tools.push(t);
    }

    pub async fn call(&self, name: &str, input: &str) -> Result<String> {
        // Require an object envelope here. Domain tools validate their own
        // argument schemas even when invoked directly outside this registry.
        if !input.trim().is_empty() {
            match serde_json::from_str::<Value>(input) {
                Ok(Value::Object(_)) => {}
                Ok(_) => {
                    return Err(ContractError::Invalid(
                        "tool input must be a JSON object".into(),
                    ));
                }
                Err(error) => {
                    return Err(ContractError::Invalid(format!(
                        "invalid tool input JSON: {error}"
                    )));
                }
            }
        }

        for t in &self.tools {
            if t.name() == name {
                return t.call(input).await;
            }
        }
        Err(ContractError::NotFound)
    }

    pub async fn call_typed(&self, name: &str, input: &str) -> Result<ToolOutput> {
        let output = self.call(name, input).await?;
        let resolved = self
            .tools
            .iter()
            .find(|t| t.name() == name)
            .map(|t| t.name().to_string())
            .unwrap_or_else(|| name.to_string());
        Ok(ToolOutput {
            name: resolved,
            output,
        })
    }

    pub fn names(&self) -> Vec<String> {
        self.tools.iter().map(|t| t.name().to_string()).collect()
    }

    pub fn specs(&self) -> Vec<ToolSpec> {
        self.tools.iter().map(|t| t.spec()).collect()
    }

    pub fn len(&self) -> usize {
        self.tools.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tools.is_empty()
    }
}

// --- ProgramQueryTool ---
pub struct ProgramQueryTool {
    pub store: Arc<dyn aum_core::ProgramStore>,
}
#[async_trait]
impl Tool for ProgramQueryTool {
    fn name(&self) -> &str {
        "program_query"
    }
    fn description(&self) -> &str {
        "Count persisted programs."
    }
    async fn call(&self, input: &str) -> Result<String> {
        let tenant_id = count_tenant(input)?;
        let count = self.store.count(tenant_id).await?;
        Ok(format!("{count} programs"))
    }
}

// --- AccessionQueryTool ---
pub struct AccessionQueryTool {
    pub store: Arc<dyn aum_germplasm::GermplasmStore>,
}
#[async_trait]
impl Tool for AccessionQueryTool {
    fn name(&self) -> &str {
        "accession_query"
    }
    fn description(&self) -> &str {
        "Count persisted accessions."
    }
    async fn call(&self, input: &str) -> Result<String> {
        let count = self.store.count(count_tenant(input)?).await?;
        Ok(format!("{count} accessions"))
    }
}

// --- TraitQueryTool ---
pub struct TraitQueryTool {
    pub store: Arc<dyn aum_phenotyping::TraitStore>,
}
#[async_trait]
impl Tool for TraitQueryTool {
    fn name(&self) -> &str {
        "trait_query"
    }
    fn description(&self) -> &str {
        "Count persisted traits."
    }
    async fn call(&self, _input: &str) -> Result<String> {
        scoped_count_unavailable("traits")
    }
}

fn scoped_count_unavailable(entity: &str) -> Result<String> {
    tenant()?;
    Err(ContractError::Invalid(format!(
        "{entity} query is unavailable until tenant-scoped counting is implemented"
    )))
}

// --- SampleQueryTool ---
pub struct SampleQueryTool {
    pub store: Arc<dyn aum_genotyping::SampleStore>,
}
#[async_trait]
impl Tool for SampleQueryTool {
    fn name(&self) -> &str {
        "sample_query"
    }
    fn description(&self) -> &str {
        "Count persisted samples."
    }
    async fn call(&self, input: &str) -> Result<String> {
        let tenant_id = count_tenant(input)?;
        let count = self.store.count(tenant_id).await?;
        Ok(format!("{} samples", count))
    }
}

// --- CrossQueryTool ---
pub struct CrossQueryTool {
    pub store: Arc<dyn aum_breeding::CrossStore>,
}
#[async_trait]
impl Tool for CrossQueryTool {
    fn name(&self) -> &str {
        "cross_query"
    }
    fn description(&self) -> &str {
        "Count persisted crosses."
    }
    async fn call(&self, _input: &str) -> Result<String> {
        scoped_count_unavailable("crosses")
    }
}

// --- VariantQueryTool ---
pub struct VariantQueryTool {
    pub store: Arc<dyn aum_genomics::VariantStore>,
}
#[async_trait]
impl Tool for VariantQueryTool {
    fn name(&self) -> &str {
        "variant_query"
    }
    fn description(&self) -> &str {
        "Count persisted variants."
    }
    async fn call(&self, _input: &str) -> Result<String> {
        scoped_count_unavailable("variants")
    }
}

pub struct ReferenceQueryTool {
    pub store: Arc<dyn aum_genotyping::ReferenceStore>,
}
#[async_trait]
impl Tool for ReferenceQueryTool {
    fn name(&self) -> &str {
        "reference_query"
    }
    fn description(&self) -> &str {
        "Count persisted references."
    }
    async fn call(&self, _input: &str) -> Result<String> {
        scoped_count_unavailable("Reference")
    }
}

pub struct PlateQueryTool {
    pub store: Arc<dyn aum_genotyping::PlateStore>,
}
#[async_trait]
impl Tool for PlateQueryTool {
    fn name(&self) -> &str {
        "plate_query"
    }
    fn description(&self) -> &str {
        "Count persisted plates."
    }
    async fn call(&self, _input: &str) -> Result<String> {
        scoped_count_unavailable("Plate")
    }
}

pub struct VariantSetQueryTool {
    pub store: Arc<dyn aum_genotyping::VariantSetStore>,
}
#[async_trait]
impl Tool for VariantSetQueryTool {
    fn name(&self) -> &str {
        "variant_set_query"
    }
    fn description(&self) -> &str {
        "Count persisted variant sets."
    }
    async fn call(&self, _input: &str) -> Result<String> {
        scoped_count_unavailable("VariantSet")
    }
}

pub struct CallSetQueryTool {
    pub store: Arc<dyn aum_genotyping::CallSetStore>,
}
#[async_trait]
impl Tool for CallSetQueryTool {
    fn name(&self) -> &str {
        "call_set_query"
    }
    fn description(&self) -> &str {
        "Count persisted call sets."
    }
    async fn call(&self, _input: &str) -> Result<String> {
        scoped_count_unavailable("CallSet")
    }
}

pub struct StudyQueryTool {
    pub store: Arc<dyn aum_core::StudyStore>,
}
#[async_trait]
impl Tool for StudyQueryTool {
    fn name(&self) -> &str {
        "study_query"
    }
    fn description(&self) -> &str {
        "Count persisted studies."
    }
    async fn call(&self, input: &str) -> Result<String> {
        let tenant_id = count_tenant(input)?;
        let count = self.store.count(tenant_id).await?;
        Ok(format!("{count} studies"))
    }
}

pub struct TrialQueryTool {
    pub store: Arc<dyn aum_core::TrialStore>,
}
#[async_trait]
impl Tool for TrialQueryTool {
    fn name(&self) -> &str {
        "trial_query"
    }
    fn description(&self) -> &str {
        "Count persisted trials."
    }
    async fn call(&self, input: &str) -> Result<String> {
        let tenant_id = count_tenant(input)?;
        let count = self.store.count(tenant_id).await?;
        Ok(format!("{count} trials"))
    }
}

pub struct LocationQueryTool {
    pub store: Arc<dyn aum_core::LocationStore>,
}
#[async_trait]
impl Tool for LocationQueryTool {
    fn name(&self) -> &str {
        "location_query"
    }
    fn description(&self) -> &str {
        "Count persisted locations."
    }
    async fn call(&self, _input: &str) -> Result<String> {
        scoped_count_unavailable("locations")
    }
}

pub struct PersonQueryTool {
    pub store: Arc<dyn aum_core::PersonStore>,
}
#[async_trait]
impl Tool for PersonQueryTool {
    fn name(&self) -> &str {
        "person_query"
    }
    fn description(&self) -> &str {
        "Count persisted people."
    }
    async fn call(&self, _input: &str) -> Result<String> {
        scoped_count_unavailable("people")
    }
}

pub struct MethodQueryTool {
    pub store: Arc<dyn aum_phenotyping::MethodStore>,
}
#[async_trait]
impl Tool for MethodQueryTool {
    fn name(&self) -> &str {
        "method_query"
    }
    fn description(&self) -> &str {
        "Count persisted methods."
    }
    async fn call(&self, _input: &str) -> Result<String> {
        scoped_count_unavailable("methods")
    }
}

pub struct VariableQueryTool {
    pub store: Arc<dyn aum_phenotyping::VariableStore>,
}
#[async_trait]
impl Tool for VariableQueryTool {
    fn name(&self) -> &str {
        "variable_query"
    }
    fn description(&self) -> &str {
        "Count persisted variables."
    }
    async fn call(&self, _input: &str) -> Result<String> {
        scoped_count_unavailable("variables")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn registry_exposes_specs() {
        let mut registry = ToolRegistry::new();
        registry.register(Arc::new(ProgramQueryTool {
            store: Arc::new(aum_core::InMemoryProgramStore::new()),
        }));
        let specs = registry.specs();
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].name, "program_query");
        assert!(specs[0].input_schema.is_object());
        assert!(specs[0].output_schema.is_object() || specs[0].output_schema.is_string());
    }
}

// --- Minimal MCP-compatible tool bridge ---
#[derive(Debug, Clone)]
pub struct McpToolDescriptor {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
    pub output_schema: Value,
}

#[async_trait]
pub trait McpClient: Send + Sync {
    async fn initialize(&self) -> Result<()> {
        Ok(())
    }

    async fn list_tools(&self) -> Result<Vec<McpToolDescriptor>>;

    async fn call_tool(&self, name: &str, input: &str) -> Result<String>;

    async fn shutdown(&self) -> Result<()> {
        Ok(())
    }
}

pub type McpHandler = Arc<dyn Fn(&str, &str) -> Result<String> + Send + Sync>;

pub struct InMemoryMcpClient {
    tools: Vec<McpToolDescriptor>,
    handler: McpHandler,
}

impl InMemoryMcpClient {
    pub fn new(tools: Vec<McpToolDescriptor>, handler: McpHandler) -> Self {
        Self { tools, handler }
    }
}

#[async_trait]
impl McpClient for InMemoryMcpClient {
    async fn list_tools(&self) -> Result<Vec<McpToolDescriptor>> {
        Ok(self.tools.clone())
    }

    async fn call_tool(&self, name: &str, input: &str) -> Result<String> {
        (self.handler)(name, input)
    }
}

struct McpTool<C>
where
    C: McpClient + Send + Sync + 'static,
{
    client: Arc<C>,
    descriptor: McpToolDescriptor,
}

#[async_trait]
impl<C> Tool for McpTool<C>
where
    C: McpClient + Send + Sync + 'static,
{
    fn name(&self) -> &str {
        &self.descriptor.name
    }

    fn description(&self) -> &str {
        &self.descriptor.description
    }

    fn input_schema(&self) -> Value {
        self.descriptor.input_schema.clone()
    }

    fn output_schema(&self) -> Value {
        self.descriptor.output_schema.clone()
    }

    async fn call(&self, input: &str) -> Result<String> {
        self.client
            .call_tool(self.descriptor.name.as_str(), input)
            .await
    }
}

/// Remove non-portable schema metadata before exposing tool specs to models.
pub fn sanitize_tool_schema(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut output = serde_json::Map::new();
            for (key, value) in map {
                if key == "title" || key.starts_with("x-") {
                    continue;
                }
                output.insert(key.clone(), sanitize_tool_schema(value));
            }
            Value::Object(output)
        }
        Value::Array(items) => Value::Array(items.iter().map(sanitize_tool_schema).collect()),
        other => other.clone(),
    }
}

pub async fn register_mcp_tools<C>(registry: &mut ToolRegistry, client: Arc<C>) -> Result<()>
where
    C: McpClient + Send + Sync + 'static,
{
    client.initialize().await?;
    for descriptor in client.list_tools().await? {
        registry.register(Arc::new(McpTool {
            client: client.clone(),
            descriptor,
        }));
    }
    Ok(())
}

// --- HTTP/JSON-RPC MCP transport ---
pub struct JsonRpcMcpClient {
    url: String,
    client: reqwest::Client,
}

impl JsonRpcMcpClient {
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            client: reqwest::Client::new(),
        }
    }

    async fn rpc(&self, method: &str, params: Value) -> Result<Value> {
        let request = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": method,
            "params": params,
        });
        let response: Value = self
            .client
            .post(&self.url)
            .json(&request)
            .send()
            .await
            .map_err(|error| ContractError::Internal(error.to_string()))?
            .json()
            .await
            .map_err(|error| ContractError::Internal(error.to_string()))?;

        if let Some(error) = response.get("error") {
            return Err(ContractError::Internal(error.to_string()));
        }
        response
            .get("result")
            .cloned()
            .ok_or_else(|| ContractError::Internal("missing JSON-RPC result".into()))
    }
}

#[async_trait]
impl McpClient for JsonRpcMcpClient {
    async fn list_tools(&self) -> Result<Vec<McpToolDescriptor>> {
        let result = self.rpc("tools/list", serde_json::json!({})).await?;
        let tools = result
            .get("tools")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut descriptors = Vec::new();
        for tool in tools {
            let name = tool
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| ContractError::Invalid("MCP tool missing name".into()))?;
            descriptors.push(McpToolDescriptor {
                name: name.to_string(),
                description: tool
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                input_schema: tool
                    .get("inputSchema")
                    .cloned()
                    .unwrap_or_else(|| json!({ "type": "object" })),
                output_schema: tool
                    .get("outputSchema")
                    .cloned()
                    .unwrap_or_else(|| json!({ "type": "string" })),
            });
        }
        Ok(descriptors)
    }

    async fn call_tool(&self, name: &str, input: &str) -> Result<String> {
        let arguments =
            serde_json::from_str::<Value>(input).unwrap_or(Value::String(input.to_string()));
        let result = self
            .rpc(
                "tools/call",
                serde_json::json!({ "name": name, "arguments": arguments }),
            )
            .await?;
        if let Some(text) = result
            .get("content")
            .and_then(Value::as_array)
            .and_then(|items| items.first())
            .and_then(|item| item.get("text"))
            .and_then(Value::as_str)
        {
            return Ok(text.to_string());
        }
        if let Some(output) = result.get("output").and_then(Value::as_str) {
            return Ok(output.to_string());
        }
        Ok(result.to_string())
    }
}

// --- Stdio MCP transport ---
pub struct StdioMcpClient {
    program: String,
    args: Vec<String>,
    timeout: Duration,
}

impl StdioMcpClient {
    pub fn new(program: impl Into<String>, args: Vec<String>) -> Self {
        Self {
            program: program.into(),
            args,
            timeout: Duration::from_secs(30),
        }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    async fn rpc(&self, method: &str, params: Value) -> Result<Value> {
        use tokio::io::AsyncWriteExt;
        use tokio::process::Command;

        let mut child = Command::new(&self.program)
            .args(&self.args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|error| ContractError::Internal(error.to_string()))?;

        let request = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": method,
            "params": params,
        });
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(request.to_string().as_bytes())
                .await
                .map_err(|error| ContractError::Internal(error.to_string()))?;
            stdin
                .write_all(b"\n")
                .await
                .map_err(|error| ContractError::Internal(error.to_string()))?;
            let _ = stdin.shutdown().await;
        }

        let output = tokio::time::timeout(self.timeout, child.wait_with_output())
            .await
            .map_err(|_| ContractError::Internal("stdio MCP timeout".into()))?
            .map_err(|error| ContractError::Internal(error.to_string()))?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let value: Value = stdout
            .lines()
            .find_map(|line| serde_json::from_str(line.trim()).ok())
            .ok_or_else(|| ContractError::Internal("invalid stdio MCP response".into()))?;

        if let Some(error) = value.get("error") {
            return Err(ContractError::Internal(error.to_string()));
        }
        value
            .get("result")
            .cloned()
            .ok_or_else(|| ContractError::Internal("missing stdio MCP result".into()))
    }
}

#[async_trait]
impl McpClient for StdioMcpClient {
    async fn list_tools(&self) -> Result<Vec<McpToolDescriptor>> {
        let result = self.rpc("tools/list", serde_json::json!({})).await?;
        let tools = result
            .get("tools")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut descriptors = Vec::new();
        for tool in tools {
            let name = tool
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| ContractError::Invalid("MCP tool missing name".into()))?;
            descriptors.push(McpToolDescriptor {
                name: name.to_string(),
                description: tool
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                input_schema: tool
                    .get("inputSchema")
                    .cloned()
                    .unwrap_or_else(|| json!({ "type": "object" })),
                output_schema: tool
                    .get("outputSchema")
                    .cloned()
                    .unwrap_or_else(|| json!({ "type": "string" })),
            });
        }
        Ok(descriptors)
    }

    async fn call_tool(&self, name: &str, input: &str) -> Result<String> {
        let arguments =
            serde_json::from_str::<Value>(input).unwrap_or(Value::String(input.to_string()));
        let result = self
            .rpc(
                "tools/call",
                serde_json::json!({ "name": name, "arguments": arguments }),
            )
            .await?;
        if let Some(text) = result
            .get("content")
            .and_then(Value::as_array)
            .and_then(|items| items.first())
            .and_then(|item| item.get("text"))
            .and_then(Value::as_str)
        {
            return Ok(text.to_string());
        }
        if let Some(output) = result.get("output").and_then(Value::as_str) {
            return Ok(output.to_string());
        }
        Ok(result.to_string())
    }
}

#[cfg(test)]
mod mcp_stdio_tests {
    use super::*;
    use std::fs;

    #[tokio::test]
    async fn stdio_mcp_client_lists_and_calls_tools() {
        let path = std::env::temp_dir().join("mcp_mock.py");
        fs::write(
            &path,
            r#"
import sys, json
line = sys.stdin.readline()
request = json.loads(line)
if request["method"] == "tools/list":
    response = {"jsonrpc":"2.0","id":request["id"],"result":{"tools":[{"name":"stdio_tool","description":"stdio","inputSchema":{"type":"object"},"outputSchema":{"type":"string"}}]}}
else:
    response = {"jsonrpc":"2.0","id":request["id"],"result":{"content":[{"type":"text","text":"stdio result"}]}}
print(json.dumps(response), flush=True)
"#,
        )
        .unwrap();

        let client = StdioMcpClient::new("python3", vec![path.to_string_lossy().to_string()]);
        let mut registry = ToolRegistry::new();
        register_mcp_tools(&mut registry, Arc::new(client))
            .await
            .unwrap();

        assert_eq!(registry.names(), vec!["stdio_tool".to_string()]);
        assert_eq!(
            registry.call("stdio_tool", "{}").await.unwrap(),
            "stdio result"
        );

        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
mod mcp_http_tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn mock_mcp_server(listener: TcpListener) {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buffer = vec![0_u8; 8192];
                let _ = socket.read(&mut buffer).await;
                let request = String::from_utf8_lossy(&buffer);
                let body = if request.contains("tools/list") {
                    r#"{"jsonrpc":"2.0","id":1,"result":{"tools":[{"name":"remote_tool","description":"remote","inputSchema":{"type":"object"},"outputSchema":{"type":"string"}}]}}"#
                } else {
                    r#"{"jsonrpc":"2.0","id":1,"result":{"content":[{"type":"text","text":"remote result"}]}}"#
                };
                let response = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = socket.write_all(response.as_bytes()).await;
            });
        }
    }

    #[tokio::test]
    async fn json_rpc_mcp_client_lists_and_calls_tools() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(mock_mcp_server(listener));

        let client = JsonRpcMcpClient::new(format!("http://{address}"));
        let mut registry = ToolRegistry::new();
        register_mcp_tools(&mut registry, Arc::new(client))
            .await
            .unwrap();

        assert_eq!(registry.names(), vec!["remote_tool".to_string()]);
        assert_eq!(
            registry.call("remote_tool", "{}").await.unwrap(),
            "remote result"
        );
    }
}

#[cfg(test)]
mod mcp_tests {
    use super::*;

    #[tokio::test]
    async fn registers_and_calls_mcp_tools() {
        let client = Arc::new(InMemoryMcpClient::new(
            vec![McpToolDescriptor {
                name: "external_count".into(),
                description: "Count via MCP".into(),
                input_schema: json!({ "type": "object" }),
                output_schema: json!({ "type": "string" }),
            }],
            Arc::new(|name, _input| {
                if name == "external_count" {
                    Ok("42 external".into())
                } else {
                    Err(ContractError::NotFound)
                }
            }),
        ));

        let mut registry = ToolRegistry::new();
        register_mcp_tools(&mut registry, client).await.unwrap();
        assert_eq!(registry.names(), vec!["external_count".to_string()]);
        assert_eq!(
            registry.call("external_count", "{}").await.unwrap(),
            "42 external"
        );
    }

    #[test]
    fn sanitizes_schema_metadata() {
        let schema = json!({
            "title": "ignored",
            "x-custom": true,
            "type": "object",
            "properties": { "name": { "title": "ignored", "type": "string" } }
        });
        let sanitized = sanitize_tool_schema(&schema);
        assert!(sanitized.get("title").is_none());
        assert!(sanitized.get("x-custom").is_none());
        assert_eq!(sanitized["properties"]["name"]["type"], "string");
    }
}
