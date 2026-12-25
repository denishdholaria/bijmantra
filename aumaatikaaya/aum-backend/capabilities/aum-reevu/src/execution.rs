//! One allow-list and dispatcher for the authenticated HTTP and Codex entry points.
//! A turn owns its files, tool results and identity. Nothing persists in a model thread.
use crate::{
    agent_files::{self, ToolResult},
    chat_api::{ApiError, error},
    private::Owner,
    tools::{self, ToolRegistry, ToolSpec},
};
use aum_gateway::{AuthenticatedUser, MembershipRecheck};
use axum::http::StatusCode;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use uuid::Uuid;

pub(crate) const MAX_STEPS: usize = 6;
const MAX_OUTPUT: usize = 512 * 1024;
const MAX_ARTIFACT_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Call {
    pub name: String,
    pub arguments: Value,
}

fn accession_access(user: &AuthenticatedUser) -> bool {
    user.permissions
        .iter()
        .any(|p| p == "germplasm:accession:read")
}

fn allowed(user: &AuthenticatedUser, name: &str) -> bool {
    match name {
        "search_germplasm"
        | "get_accession"
        | "accession_query"
        | "search_trait_observations"
        | "get_trial_observations" => accession_access(user),
        "sample_query" => user.permissions.iter().any(|p| p == "genotyping.read"),
        "program_query"
        | "trial_query"
        | "study_query"
        | "list_trials"
        | "search_traits"
        | "search_ontology"
        | "search_scientific_library"
        | "search_records"
        | "get_record" => true,
        _ => false,
    }
}

pub(crate) fn specs(tools: &ToolRegistry, user: &AuthenticatedUser) -> Vec<ToolSpec> {
    if Owner::from_user(user).is_none() {
        return vec![];
    }
    let mut list = vec![ToolSpec {
        name: "list_available_tools".into(),
        description: "List the tools authorized for this request.".into(),
        input_schema: json!({"type":"object","properties":{},"additionalProperties":false}),
        output_schema: json!({"type":"array","items":{"type":"string"}}),
    }];
    list.extend(agent_files::specs());
    for mut spec in tools.specs().into_iter().filter(|s| allowed(user, &s.name)) {
        if !accession_access(user)
            && matches!(spec.name.as_str(), "get_record" | "search_records")
            && let Some(kinds) = spec.input_schema["properties"]["kind"]["enum"].as_array_mut()
        {
            kinds.retain(|kind| kind != "accession");
        }
        list.push(spec);
    }
    list
}

pub(crate) struct Turn<'a> {
    pub id: Uuid,
    pub results: Vec<Value>,
    pub catalog: Vec<ToolSpec>,
    pub database_used: bool,
    user: &'a AuthenticatedUser,
    recheck: Option<&'a MembershipRecheck>,
    owner: Owner,
    pool: Option<&'a PgPool>,
    registry: &'a ToolRegistry,
    files: Arc<Value>,
    steps: i32,
    artifact_bytes: usize,
}

pub(crate) fn invalid() -> ApiError {
    error(
        StatusCode::BAD_REQUEST,
        "invalid_tool_input",
        "Check the requested tool, its arguments and the supplied data.",
    )
}

fn digest(value: &Value) -> String {
    Sha256::digest(value.to_string().as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn storage_error<E>(_: E) -> ApiError {
    error(
        StatusCode::SERVICE_UNAVAILABLE,
        "receipt_failed",
        "Tool results withheld because the execution receipt could not be saved.",
    )
}

impl<'a> Turn<'a> {
    pub fn new(
        user: &'a AuthenticatedUser,
        recheck: Option<&'a MembershipRecheck>,
        registry: &'a ToolRegistry,
        pool: Option<&'a PgPool>,
        files: Value,
    ) -> Result<Self, ApiError> {
        let owner = Owner::from_user(user).ok_or_else(|| {
            error(
                StatusCode::FORBIDDEN,
                "tenant_required",
                "Active membership required.",
            )
        })?;
        Ok(Self {
            id: Uuid::now_v7(),
            results: vec![],
            catalog: specs(registry, user),
            database_used: false,
            user,
            recheck,
            owner,
            pool,
            registry,
            files: Arc::new(files),
            steps: 0,
            artifact_bytes: 0,
        })
    }

    // A provider can take seconds to reply. Check that the account, membership
    // and grants are still current before releasing protected application data.
    pub async fn authorize_output(&self) -> Result<(), ApiError> {
        if self.database_used && self.pool.is_some() {
            let denied = || {
                error(
                    StatusCode::FORBIDDEN,
                    "membership_changed",
                    "Active membership and current permissions required.",
                )
            };
            self.recheck
                .ok_or_else(denied)?
                .require_current(self.user)
                .await
                .map_err(|_| denied())?;
        }
        Ok(())
    }

    async fn dispatch(&mut self, call: &Call) -> Result<ToolResult, ApiError> {
        let name = call.name.as_str();
        let args = &call.arguments;
        if !self.catalog.iter().any(|s| s.name == name)
            || (matches!(name, "search_records" | "get_record")
                && args["kind"] == "accession"
                && !accession_access(self.user))
        {
            return Err(error(
                StatusCode::FORBIDDEN,
                "tool_not_allowed",
                "This tool or record type is unavailable for this caller.",
            ));
        }
        if !args.is_object() || args.to_string().len() > 1024 * 1024 {
            return Err(invalid());
        }
        if name == "list_available_tools" {
            if args != &json!({}) {
                return Err(invalid());
            }
            return Ok(ToolResult {
                output: json!(self.catalog.iter().map(|s| &s.name).collect::<Vec<_>>()),
                artifact: None,
            });
        }
        if agent_files::specs().iter().any(|s| s.name == name) {
            let previous = self.results.last().map(|r| r["output"].clone());
            let files = self.files.clone();
            let args = args.clone();
            let name = name.to_owned();
            return tokio::task::spawn_blocking(move || {
                agent_files::execute(&name, &args, &files, previous.as_ref())
            })
            .await
            .map_err(|_| invalid())?
            .map_err(|_| invalid());
        }
        self.database_used |= name != "search_scientific_library";
        self.authorize_output().await?;
        let response = tools::with_tenant(
            Some(self.owner.tenant),
            self.registry.call(name, &args.to_string()),
        )
        .await;
        let output = match response {
            Ok(data) => serde_json::from_str(&data).unwrap_or(Value::String(data)),
            Err(crate::ContractError::NotFound) => Value::Null,
            Err(crate::ContractError::Invalid(_)) => return Err(invalid()),
            Err(_) => {
                return Err(error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "read_failed",
                    "The authorized read could not be completed.",
                ));
            }
        };
        Ok(ToolResult {
            output,
            artifact: None,
        })
    }

    pub async fn execute(&mut self, call: Call) -> Result<(), ApiError> {
        if self.steps >= MAX_STEPS as i32 {
            return Err(error(
                StatusCode::BAD_REQUEST,
                "step_limit",
                "At most six tools per request.",
            ));
        }
        self.steps += 1;
        let started = Instant::now();
        let result = tokio::time::timeout(Duration::from_secs(15), async {
            let data = self.dispatch(&call).await?;
            self.authorize_output().await?;
            Ok(data)
        })
        .await
        .unwrap_or_else(|_| {
            Err(error(
                StatusCode::GATEWAY_TIMEOUT,
                "tool_timeout",
                "Tool timed out.",
            ))
        })
        .and_then(|result| {
            self.artifact_bytes += result.artifact.as_ref().map_or(0, |a| a.data_base64.len());
            if result.output.to_string().len() > MAX_OUTPUT
                || self.artifact_bytes > MAX_ARTIFACT_BYTES
            {
                return Err(error(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "result_too_large",
                    "Narrow the selection or reduce the number of rows.",
                ));
            }
            Ok(result)
        });
        let duration = started.elapsed().as_millis() as i64;
        let outcome = match &result {
            Ok(_) => "ok",
            Err((StatusCode::FORBIDDEN, _)) => "denied",
            Err(_) => "failed",
        };
        let tool = if self.catalog.iter().any(|s| s.name == call.name) {
            call.name.as_str()
        } else {
            "unavailable"
        };
        let hash = result.as_ref().ok().map(|r| digest(&json!(r)));
        // Never interpret an uploaded table's "id" column as a database source.
        let mut ids = Vec::new();
        if self.registry.names().iter().any(|n| n == tool)
            && let Ok(data) = &result
        {
            let rows = data
                .output
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or(std::slice::from_ref(&data.output));
            for row in rows
                .iter()
                .chain(
                    data.output["trait_observations"]
                        .as_array()
                        .into_iter()
                        .flatten(),
                )
                .take(101)
            {
                if let Some(id) = row["id"].as_str()
                    && (tool == "search_scientific_library" || Uuid::parse_str(id).is_ok())
                {
                    ids.push(json!({"id":id,"revision":row["revision"],"source":row["source"]}));
                }
            }
        }
        if let Some(pool) = self.pool {
            let mut tx = self
                .owner
                .transaction(pool, "reevu_tool_receipts")
                .await
                .map_err(storage_error)?;
            sqlx::query("INSERT INTO reevu_tool_receipts(request_id,step,tool,outcome,arguments_sha256,result_sha256,source_ids,duration_ms) VALUES($1,$2,$3,$4,$5,$6,$7,$8)")
                .bind(self.id).bind(self.steps).bind(tool).bind(outcome).bind(digest(&call.arguments)).bind(&hash)
                .bind(json!(ids)).bind(duration).execute(&mut *tx).await.map_err(storage_error)?;
            tx.commit().await.map_err(storage_error)?;
        }
        tracing::info!(request_id=%self.id,step=self.steps,tenant=%self.owner.tenant,tool,outcome,duration_ms=duration,"REEVU tool execution");
        let result = result?;
        self.results.push(json!({"type":"tool_result","name":call.name,"request_id":self.id,"step":self.steps,
            "result_sha256":hash,"output":result.output,"artifact":result.artifact,"duration_ms":duration}));
        Ok(())
    }
}
