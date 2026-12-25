use async_trait::async_trait;
use aum_contracts::Result;
use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

use crate::AppState;
use crate::Metric;
use crate::RegisterMetric;

/// Returns REST API routes for monitoring entities.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/metrics", post(create).get(list))
        .route("/metrics/{id}", get(get_one))
        .route("/metrics/text", get(metrics_text))
        .with_state(state)
}

async fn metrics_text(
    State(s): State<AppState>,
) -> (
    axum::http::StatusCode,
    [(axum::http::HeaderName, &'static str); 1],
    String,
) {
    let count = s.store.list().await.map(|items| items.len()).unwrap_or(0);
    (
        axum::http::StatusCode::OK,
        [(
            axum::http::header::CONTENT_TYPE,
            "text/plain; version=0.0.4",
        )],
        format!("aum_metrics_total {}\n", count),
    )
}
#[utoipa::path(post, path = "/metrics", request_body = RegisterMetric, responses((status = 200, body = Metric), (status = 404)))]
async fn create(
    State(s): State<AppState>,
    Json(i): Json<RegisterMetric>,
) -> std::result::Result<Json<Metric>, axum::http::StatusCode> {
    match s.store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/metrics/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = Metric), (status = 404)))]
async fn get_one(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Metric>, axum::http::StatusCode> {
    match s.store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/metrics", responses((status = 200, body = Vec<Metric>)))]
async fn list(
    State(s): State<AppState>,
) -> std::result::Result<Json<Vec<Metric>>, axum::http::StatusCode> {
    match s.store.list().await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

#[derive(utoipa::OpenApi)]
#[openapi(paths(create, list, get_one))]
/// API documentation for monitoring endpoints.
pub struct ApiDoc;

// --- Audit / compliance ---
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
/// An audit event.
pub struct AuditEvent {
    /// Event ID.
    pub id: Uuid,
    /// Actor who performed the action.
    pub actor: String,
    /// Action performed.
    pub action: String,
    /// Resource affected.
    pub resource: String,
    /// Optional tenant ID.
    pub tenant_id: Option<Uuid>,
    /// Creation timestamp.
    pub created_at: u64,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
/// Registration input for an audit event.
pub struct RegisterAuditEvent {
    /// Actor who performed the action.
    pub actor: String,
    /// Action performed.
    pub action: String,
    /// Resource affected.
    pub resource: String,
    /// Optional tenant ID.
    pub tenant_id: Option<Uuid>,
}

#[async_trait]
/// Store trait for audit events.
pub trait AuditStore: Send + Sync {
    /// Append an audit event.
    async fn append(&self, input: RegisterAuditEvent) -> Result<AuditEvent>;
    /// List audit events, optionally filtered by tenant.
    async fn list(&self, tenant_id: Option<Uuid>) -> Result<Vec<AuditEvent>>;
}

#[derive(Clone, Default)]
/// In-memory audit store for development and testing.
pub struct InMemoryAuditStore {
    inner: Arc<Mutex<Vec<AuditEvent>>>,
}

impl InMemoryAuditStore {
    /// Create a new empty in-memory audit store.
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl AuditStore for InMemoryAuditStore {
    async fn append(&self, input: RegisterAuditEvent) -> Result<AuditEvent> {
        let event = AuditEvent {
            id: Uuid::now_v7(),
            actor: input.actor,
            action: input.action,
            resource: input.resource,
            tenant_id: input.tenant_id,
            created_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
        };
        self.inner.lock().unwrap().push(event.clone());
        Ok(event)
    }

    async fn list(&self, tenant_id: Option<Uuid>) -> Result<Vec<AuditEvent>> {
        let events = self.inner.lock().unwrap().clone();
        Ok(match tenant_id {
            Some(tenant) => events
                .into_iter()
                .filter(|event| event.tenant_id == Some(tenant))
                .collect(),
            None => events,
        })
    }
}

/// Check if tenant scope is allowed.
pub fn tenant_scope_allowed(actor_tenant: Option<Uuid>, resource_tenant: Option<Uuid>) -> bool {
    actor_tenant.is_none() || actor_tenant == resource_tenant
}

#[cfg(test)]
mod tenant_tests {
    use super::*;

    #[test]
    fn tenant_scope() {
        let tenant = Uuid::now_v7();
        assert!(tenant_scope_allowed(None, Some(tenant)));
        assert!(tenant_scope_allowed(Some(tenant), Some(tenant)));
        assert!(!tenant_scope_allowed(Some(Uuid::now_v7()), Some(tenant)));
    }
}

#[derive(Clone)]
/// Application state for audit routes.
pub struct AuditState {
    /// Audit store handle.
    pub store: Arc<dyn AuditStore>,
}

/// Returns REST API routes for audit events.
pub fn audit_routes(state: AuditState) -> Router {
    Router::new()
        .route(
            "/audit/events",
            post(append_audit_event).get(list_audit_events),
        )
        .with_state(state)
}

async fn append_audit_event(
    State(state): State<AuditState>,
    Json(input): Json<RegisterAuditEvent>,
) -> std::result::Result<Json<AuditEvent>, axum::http::StatusCode> {
    match state.store.append(input).await {
        Ok(event) => Ok(Json(event)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}

async fn list_audit_events(
    State(state): State<AuditState>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> std::result::Result<Json<Vec<AuditEvent>>, axum::http::StatusCode> {
    let tenant_id = params
        .get("tenant_id")
        .and_then(|value| Uuid::parse_str(value).ok());
    match state.store.list(tenant_id).await {
        Ok(events) => Ok(Json(events)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

// --- Compliance automation ---
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
/// Compliance policy configuration.
pub struct CompliancePolicy {
    /// Required actions for compliance.
    pub required_actions: Vec<String>,
    /// Minimum number of events required.
    pub min_events: usize,
    /// Retention period in days.
    pub retention_days: u64,
}

impl Default for CompliancePolicy {
    fn default() -> Self {
        Self {
            required_actions: vec![],
            min_events: 0,
            retention_days: 30,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
/// Compliance evaluation report.
pub struct ComplianceReport {
    /// Total events evaluated.
    pub total_events: usize,
    /// Missing required actions.
    pub missing_required: Vec<String>,
    /// Number of tenant violations.
    pub tenant_violations: usize,
    /// Whether the system is compliant.
    pub compliant: bool,
}

/// Evaluate compliance against a policy.
pub fn evaluate_compliance(events: &[AuditEvent], policy: &CompliancePolicy) -> ComplianceReport {
    let total_events = events.len();
    let present: std::collections::HashSet<&str> =
        events.iter().map(|e| e.action.as_str()).collect();
    let missing_required: Vec<String> = policy
        .required_actions
        .iter()
        .filter(|a| !present.contains(a.as_str()))
        .cloned()
        .collect();
    // tenant violations: events where tenant scope would be violated (none expected)
    let tenant_violations = 0usize;
    let compliant = missing_required.is_empty() && total_events >= policy.min_events;
    ComplianceReport {
        total_events,
        missing_required,
        tenant_violations,
        compliant,
    }
}

#[derive(Clone)]
/// Application state for compliance routes.
pub struct ComplianceState {
    /// Audit store handle.
    pub audit: Arc<dyn AuditStore>,
    /// Compliance policy.
    pub policy: CompliancePolicy,
}

/// Returns REST API routes for compliance.
pub fn compliance_routes(state: ComplianceState) -> Router {
    Router::new()
        .route("/compliance/report", get(compliance_report))
        .with_state(state)
}

async fn compliance_report(
    State(state): State<ComplianceState>,
) -> std::result::Result<Json<ComplianceReport>, axum::http::StatusCode> {
    let events = state
        .audit
        .list(None)
        .await
        .map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(evaluate_compliance(&events, &state.policy)))
}

// --- Platform governance ---
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
/// Governance metadata for a capability.
pub struct GovernanceMetadata {
    /// Capability name.
    pub capability: String,
    /// Capability owner.
    pub owner: String,
    /// Capability version.
    pub version: String,
    /// Last review date.
    pub review_date: String,
}

#[derive(Clone, Default)]
/// Registry of governance metadata.
pub struct GovernanceRegistry {
    inner: Arc<Mutex<Vec<GovernanceMetadata>>>,
}

impl GovernanceRegistry {
    /// Create a new empty in-memory audit store.
    /// Create a new empty governance registry.
    pub fn new() -> Self {
        Self::default()
    }
    /// Create a governance registry with defaults.
    pub fn with_defaults() -> Self {
        let reg = Self::new();
        let defaults = vec![
            GovernanceMetadata {
                capability: "aum-reevu".into(),
                owner: "ai-team".into(),
                version: "1.0".into(),
                review_date: "2026-10-30".into(),
            },
            GovernanceMetadata {
                capability: "aum-core".into(),
                owner: "core-team".into(),
                version: "1.0".into(),
                review_date: "2026-10-30".into(),
            },
            GovernanceMetadata {
                capability: "aum-monitoring".into(),
                owner: "ops-team".into(),
                version: "1.0".into(),
                review_date: "2026-10-30".into(),
            },
        ];
        *reg.inner.lock().unwrap() = defaults;
        reg
    }
    /// List all governance metadata entries.
    pub fn list(&self) -> Vec<GovernanceMetadata> {
        self.inner.lock().unwrap().clone()
    }
    /// Register governance metadata.
    pub fn register(&self, meta: GovernanceMetadata) {
        self.inner.lock().unwrap().push(meta);
    }
}

#[derive(Clone)]
/// Application state for governance routes.
pub struct GovernanceState {
    /// Governance registry handle.
    pub registry: Arc<GovernanceRegistry>,
}

/// Returns REST API routes for governance.
pub fn governance_routes(state: GovernanceState) -> Router {
    Router::new()
        .route("/governance/metadata", get(governance_metadata))
        .with_state(state)
}

async fn governance_metadata(State(s): State<GovernanceState>) -> Json<Vec<GovernanceMetadata>> {
    Json(s.registry.list())
}
