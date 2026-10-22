//! L6 HTTP wall for the scientific-compute cell.
//!
//! ## Purpose
//! Translate REST/JSON into compute-cell job submissions and reads. Identity
//! is verified at this wall (OIDC token, or development headers only under
//! the enabled development profile). Shared wall utilities
//! (correlation/metrics middleware, denial envelope) come from `bij-gateway`.
//!
//! ## Non-responsibilities
//! Job data lives in the cell's store, never here. The kernel runs inside
//! the cell at registration; this wall never computes. No cross-cell
//! database access, no ref resolution, no event publication. Unverifiable
//! identity fails closed.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use bij_cell_compute::{
    CELL_TYPE_ID, COMPUTE_CAPABILITY, COMPUTE_READ_PERMISSION, COMPUTE_WRITE_PERMISSION,
    ComputeCell, ComputeStore, ComputeSubmit, JobCode, JobFilter, MemoryStore, PublicId,
    ScientificMethod, ScientificSubmit, SubmitOutcome,
};
use bij_gateway::{
    AuthContext, Metrics, RateLimiter, RequestScope, WallState, charge_write_budget, denial_status,
    health_json, ready_json, request_from_headers, wall, with_wall,
};
use bij_kernel::{Activation, Denial, IdempotencyKey, InstanceId, RequestContext};
use serde::{Deserialize, Serialize};

/// Frozen public route surface of this boundary (OpenAPI drift-tested).
pub const COMPUTE_PUBLIC_ROUTES: &[(&str, &str)] = &[
    ("GET", "/health"),
    ("GET", "/ready"),
    ("GET", "/metrics"),
    ("POST", "/api/v2/compute/jobs"),
    ("GET", "/api/v2/compute/jobs"),
    ("GET", "/api/v2/compute/jobs/by-code/{code}"),
    ("GET", "/api/v2/compute/jobs/{publicId}"),
];

/// Documented request body limit at this boundary. Sized for genotype
/// matrices (100K dosages ≈ 200KB JSON); per-method cell budgets remain the
/// real guardrails.
pub const COMPUTE_MAX_BODY_BYTES: usize = 512 * 1024;

/// Documented default page size; the cell clamps larger requests.
pub const COMPUTE_DEFAULT_PAGE_SIZE: u64 = 50;

pub struct AppState<S: ComputeStore> {
    pub cell: tokio::sync::Mutex<ComputeCell<S>>,
    pub auth: AuthContext,
    pub metrics: Arc<Metrics>,
    pub rate_limiter: Arc<RateLimiter>,
}

/// The two admission scopes this boundary uses. The capability and the
/// permission strings are the cell's own; the request assembly, identity
/// resolution, and clock read are the shared shell's.
const READ_SCOPE: RequestScope = RequestScope::new(COMPUTE_CAPABILITY, COMPUTE_READ_PERMISSION, 1);
const WRITE_SCOPE: RequestScope =
    RequestScope::new(COMPUTE_CAPABILITY, COMPUTE_WRITE_PERMISSION, 1);

/// Short cell name, used to derive the development fixture instance id.
const COMPUTE_CELL: &str = "compute";

/// The development fixture instance, from the shared identity module.
pub fn dev_instance_id() -> InstanceId {
    bij_gateway::dev::dev_instance_id(COMPUTE_CELL)
}

/// Development activation from the shared module: the fixture placement
/// plus any tenants an operator declared in the environment.
pub fn dev_activation() -> Activation {
    bij_gateway::dev::configured_dev_activation(CELL_TYPE_ID, dev_instance_id(), COMPUTE_CAPABILITY)
}

/// Lets the shared wall middleware reach this boundary's metrics registry.
impl<S: ComputeStore + Send + Sync + 'static> WallState for AppState<S> {
    fn wall_metrics(&self) -> Arc<Metrics> {
        self.metrics.clone()
    }
}

impl<S: ComputeStore> AppState<S> {
    pub fn new(auth: AuthContext, cell: ComputeCell<S>) -> Arc<Self> {
        Arc::new(Self {
            cell: tokio::sync::Mutex::new(cell),
            auth,
            metrics: Arc::new(Metrics::default()),
            rate_limiter: Arc::new(RateLimiter::default()),
        })
    }
}

impl AppState<MemoryStore> {
    /// Dev-only: memory store for tests.
    pub fn dev() -> Arc<Self> {
        Self::new(
            AuthContext::DevHeaders,
            ComputeCell::new(dev_activation(), MemoryStore::default()),
        )
    }
}

impl AppState<bij_cell_compute::PostgresComputeStore> {
    pub fn postgres(pool: sqlx::PgPool, auth: AuthContext) -> Arc<Self> {
        Arc::new(Self {
            cell: tokio::sync::Mutex::new(ComputeCell::new(
                dev_activation(),
                bij_cell_compute::PostgresComputeStore::new(pool),
            )),
            auth,
            metrics: Arc::new(Metrics::default()),
            rate_limiter: Arc::new(RateLimiter::default()),
        })
    }
}

/// Store reachability for the readiness probe. Defined locally (not reused
/// from another boundary) so this boundary never depends on another cell's
/// types: the orphan rule forbids implementing a foreign trait for a foreign
/// type, and the cell crate must not depend on any gateway.
pub trait StoreReady {
    fn store_ready(&self) -> impl std::future::Future<Output = bool> + Send;
}

impl StoreReady for MemoryStore {
    async fn store_ready(&self) -> bool {
        true
    }
}

impl StoreReady for bij_cell_compute::PostgresComputeStore {
    async fn store_ready(&self) -> bool {
        self.ping().await
    }
}

pub fn app<S: ComputeStore + StoreReady + Send + Sync + 'static>(
    state: Arc<AppState<S>>,
) -> Router {
    let routes = Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/metrics", get(metrics))
        .route("/api/v2/compute/jobs", get(list_jobs).post(submit_job))
        .route("/api/v2/compute/jobs/by-code/{code}", get(get_job_by_code))
        .route("/api/v2/compute/jobs/{public_id}", get(get_job));
    with_wall(routes, state.clone(), COMPUTE_MAX_BODY_BYTES).with_state(state)
}

async fn health() -> Json<serde_json::Value> {
    health_json(CELL_TYPE_ID, false)
}

async fn ready<S: ComputeStore + StoreReady + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
) -> Result<Json<serde_json::Value>, GatewayError> {
    let store_ok = state.cell.lock().await.store().store_ready().await;
    if !store_ok {
        return Err(GatewayError::NotReady {
            backlog_ok: true,
            store_ok,
        });
    }
    Ok(ready_json(CELL_TYPE_ID))
}

async fn metrics<S: ComputeStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
) -> String {
    state.metrics.render()
}

// ---------------------------------------------------------------------------
// Request/response bodies. Field names are the frozen contract: camelCase,
// cell-owned shapes.
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DailyBody {
    tmax_milli: i64,
    tmin_milli: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SubmitBody {
    code: String,
    method: String,
    // Thermal-time family (required when `method` is a GDD method).
    base_temp_milli: Option<i64>,
    upper_cap_milli: Option<i64>,
    daily: Option<Vec<DailyBody>>,
    // Scientific family (required when `method` is a scientific method):
    // validated method inputs as raw JSON; the cell parses and validates.
    inputs: Option<serde_json::Value>,
    source_refs: Option<Vec<String>>,
    assumptions: Option<String>,
    idempotency_key: String,
    public_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListQuery {
    search: Option<String>,
    method: Option<String>,
    page: Option<u64>,
    page_size: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DailyView {
    tmax_milli: i64,
    tmin_milli: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct JobView {
    public_id: String,
    code: String,
    method: String,
    kernel_version: String,
    base_temp_milli: i64,
    upper_cap_milli: Option<i64>,
    daily: Vec<DailyView>,
    source_refs: Vec<String>,
    assumptions: String,
    total_gdd_milli: i64,
    days_total: u64,
    days_positive: u64,
    uncertainty_milli: Option<i64>,
    inputs_digest: String,
    replayed: bool,
}

/// Scientific-family job view. GDD integer fields are absent by design;
/// `result` carries the kernel output and `tolerance` its verify band.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScientificJobView {
    public_id: String,
    code: String,
    method: String,
    kernel_version: String,
    inputs_digest: String,
    inputs: serde_json::Value,
    result: serde_json::Value,
    source_refs: Vec<String>,
    assumptions: String,
    tolerance: String,
    replayed: bool,
}

/// Either job family. Shapes are disjoint (GDD views carry
/// `totalGddMilli`; scientific views carry `result`), so untagged
/// serialization is unambiguous.
#[derive(Debug, Serialize)]
#[serde(untagged)]
enum AnyJobView {
    Gdd(JobView),
    Scientific(ScientificJobView),
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct JobListView {
    data: Vec<AnyJobView>,
    pagination: bij_gateway::PaginationView,
}

async fn submit_job<S: ComputeStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<SubmitBody>,
) -> Result<Json<AnyJobView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, WRITE_SCOPE).await?;
    check_write_budget(&state, &request)?;
    // Family dispatch is by method vocabulary only: GDD methods keep their
    // frozen contract; scientific methods take validated `inputs` JSON.
    if bij_cell_compute::GddMethod::parse(&body.method).is_some() {
        let daily: Vec<(i64, i64)> = body
            .daily
            .ok_or(Denial::InvalidInput)?
            .into_iter()
            .map(|day| (day.tmax_milli, day.tmin_milli))
            .collect();
        let command = ComputeSubmit::parse(
            parse_public_id(&body.public_id)?,
            body.code,
            body.method,
            body.base_temp_milli.ok_or(Denial::InvalidInput)?,
            body.upper_cap_milli,
            daily,
            body.source_refs.unwrap_or_default(),
            body.assumptions,
            IdempotencyKey::parse(body.idempotency_key)?,
        )?;
        let mut cell = state.cell.lock().await;
        let outcome = cell.submit(&request, command).await?;
        Ok(Json(AnyJobView::Gdd(match outcome {
            SubmitOutcome::Applied(entry) => job_view(entry, false),
            SubmitOutcome::Replayed(entry) => job_view(entry, true),
        })))
    } else if ScientificMethod::parse(&body.method).is_some() {
        let command = ScientificSubmit::parse(
            parse_public_id(&body.public_id)?,
            body.code,
            body.method,
            body.inputs.ok_or(Denial::InvalidInput)?,
            body.source_refs.unwrap_or_default(),
            body.assumptions,
            IdempotencyKey::parse(body.idempotency_key)?,
        )?;
        let mut cell = state.cell.lock().await;
        let outcome = cell.submit_scientific(&request, command).await?;
        Ok(Json(AnyJobView::Scientific(match outcome {
            SubmitOutcome::Applied(entry) => scientific_job_view(entry, false),
            SubmitOutcome::Replayed(entry) => scientific_job_view(entry, true),
        })))
    } else {
        Err(GatewayError::Denial(Denial::InvalidInput))
    }
}

async fn list_jobs<S: ComputeStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<JobListView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let filter = JobFilter {
        search: query.search,
        method: query.method,
    };
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(COMPUTE_DEFAULT_PAGE_SIZE);
    let cell = state.cell.lock().await;
    // Both families share the registry surface: fetch from the start through
    // the requested window from each, merge in code order, and cut the page.
    // Per-family fetches stay bounded (400 rows max) so the merge is bounded
    // at the query.
    let window = page.saturating_mul(page_size.clamp(1, 200));
    let result = cell.read_job_page(&request, &filter, 1, window).await?;
    let scientific = cell
        .read_scientific_job_page(&request, &filter, 1, window)
        .await?;
    let mut merged: Vec<AnyJobView> = result
        .entries
        .into_iter()
        .map(|entry| AnyJobView::Gdd(job_view(entry, false)))
        .chain(
            scientific
                .entries
                .into_iter()
                .map(|entry| AnyJobView::Scientific(scientific_job_view(entry, false))),
        )
        .collect();
    merged.sort_by(|a, b| any_job_code(a).cmp(any_job_code(b)));
    let total = result.total + scientific.total;
    let start = ((page - 1).saturating_mul(page_size.clamp(1, 200))) as usize;
    let data: Vec<AnyJobView> = merged
        .into_iter()
        .skip(start)
        .take(page_size.clamp(1, 200) as usize)
        .collect();
    Ok(Json(JobListView {
        data,
        pagination: bij_gateway::PaginationView::new(page, page_size, total),
    }))
}

async fn get_job<S: ComputeStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(public_id): Path<String>,
) -> Result<Json<AnyJobView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let public_id = PublicId::parse(&public_id)?;
    let cell = state.cell.lock().await;
    if let Some(entry) = cell.read_job(&request, public_id).await? {
        return Ok(Json(AnyJobView::Gdd(job_view(entry, false))));
    }
    match cell.read_scientific_job(&request, public_id).await? {
        Some(entry) => Ok(Json(AnyJobView::Scientific(scientific_job_view(
            entry, false,
        )))),
        None => Err(GatewayError::NotFound),
    }
}

async fn get_job_by_code<S: ComputeStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Json<AnyJobView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let code = JobCode::parse(code)?;
    let cell = state.cell.lock().await;
    if let Some(entry) = cell.read_job_by_code(&request, &code).await? {
        return Ok(Json(AnyJobView::Gdd(job_view(entry, false))));
    }
    match cell.read_scientific_job_by_code(&request, &code).await? {
        Some(entry) => Ok(Json(AnyJobView::Scientific(scientific_job_view(
            entry, false,
        )))),
        None => Err(GatewayError::NotFound),
    }
}

fn job_view(entry: bij_cell_compute::JobEntry, replayed: bool) -> JobView {
    JobView {
        public_id: entry.public_id.to_string(),
        code: entry.code.to_string(),
        method: entry.method,
        kernel_version: entry.kernel_version,
        base_temp_milli: entry.base_temp_milli,
        upper_cap_milli: entry.upper_cap_milli,
        daily: entry
            .daily
            .iter()
            .map(|day| DailyView {
                tmax_milli: day.tmax_milli,
                tmin_milli: day.tmin_milli,
            })
            .collect(),
        source_refs: entry.source_refs,
        assumptions: entry.assumptions,
        total_gdd_milli: entry.total_gdd_milli,
        days_total: entry.days_total,
        days_positive: entry.days_positive,
        uncertainty_milli: entry.uncertainty_milli,
        inputs_digest: entry.inputs_digest,
        replayed,
    }
}

fn parse_public_id(body: &Option<String>) -> Result<PublicId, Denial> {
    match body {
        Some(value) => PublicId::parse(value),
        None => Ok(PublicId::new_uuid7()),
    }
}

fn any_job_code(view: &AnyJobView) -> &str {
    match view {
        AnyJobView::Gdd(entry) => entry.code.as_str(),
        AnyJobView::Scientific(entry) => entry.code.as_str(),
    }
}

fn scientific_job_view(
    entry: bij_cell_compute::ScientificEntry,
    replayed: bool,
) -> ScientificJobView {
    ScientificJobView {
        public_id: entry.public_id.to_string(),
        code: entry.code.to_string(),
        method: entry.method,
        kernel_version: entry.kernel_version,
        inputs_digest: entry.inputs_digest,
        inputs: entry.inputs,
        result: entry.result,
        source_refs: entry.source_refs,
        assumptions: entry.assumptions,
        tolerance: entry.tolerance,
        replayed,
    }
}

fn check_write_budget<S: ComputeStore>(
    state: &Arc<AppState<S>>,
    request: &RequestContext,
) -> Result<(), GatewayError> {
    if !charge_write_budget(&state.rate_limiter, request, bij_gateway::real_now_secs()) {
        return Err(GatewayError::RateLimited);
    }
    Ok(())
}

enum GatewayError {
    Denial(Denial),
    NotFound,
    RateLimited,
    NotReady { backlog_ok: bool, store_ok: bool },
}

impl From<Denial> for GatewayError {
    fn from(value: Denial) -> Self {
        Self::Denial(value)
    }
}

impl IntoResponse for GatewayError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::Denial(denial) => (denial_status(&denial), denial.code(), denial.to_string()),
            Self::NotFound => (
                StatusCode::NOT_FOUND,
                "not_found",
                "no compute job with that id exists for this tenant".to_owned(),
            ),
            Self::RateLimited => (
                StatusCode::TOO_MANY_REQUESTS,
                "rate_limited",
                "submission rate budget exhausted; retry in the next window".to_owned(),
            ),
            Self::NotReady {
                backlog_ok,
                store_ok,
            } => (
                StatusCode::SERVICE_UNAVAILABLE,
                "not_ready",
                format!("not ready: backlog_ok={backlog_ok} store_ok={store_ok}"),
            ),
        };
        wall::denial_response(status, code, message)
    }
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use super::*;

    fn post(uri: &str, body: &str) -> Request<Body> {
        Request::builder()
            .method("POST")
            .uri(uri)
            .header("content-type", "application/json")
            .header("x-tenant-id", "tenant.00")
            .header("x-actor-id", "actor.1")
            .body(Body::from(body.to_owned()))
            .unwrap()
    }

    fn get(uri: &str) -> Request<Body> {
        Request::builder()
            .method("GET")
            .uri(uri)
            .header("x-tenant-id", "tenant.00")
            .header("x-actor-id", "actor.1")
            .body(Body::empty())
            .unwrap()
    }

    fn submit_body(key: &str, code: &str) -> String {
        format!(
            r#"{{"code":"{code}","method":"mcmaster-wilhelm","baseTempMilli":10000,"daily":[{{"tmaxMilli":25000,"tminMilli":15000}},{{"tmaxMilli":8000,"tminMilli":2000}},{{"tmaxMilli":30000,"tminMilli":20000}}],"idempotencyKey":"{key}"}}"#
        )
    }

    /// Small converging REML payload: 12 observations, 2 fixed-effect
    /// groups, 3 random-effect groups, identity relationship. Phenotypes
    /// are fixed literals with a strong group signal (see the cell's
    /// `reml_ai_converges_on_structured_data` test), not sampled data.
    fn reml_body(key: &str, code: &str) -> String {
        let phenotypes = "[13.2,10.9,9.3,10.8,9.1,6.7,13.1,11.2,8.9,10.9,8.8,7.2]";
        let x_rows: Vec<String> = (0..12)
            .map(|i| {
                if (i / 3) % 2 == 0 {
                    "1.0,0.0".to_owned()
                } else {
                    "0.0,1.0".to_owned()
                }
            })
            .collect();
        let z_rows: Vec<String> = (0..12)
            .map(|i| {
                let mut row = ["0.0", "0.0", "0.0"];
                row[i % 3] = "1.0";
                row.join(",")
            })
            .collect();
        format!(
            "{{\"code\":\"{code}\",\"method\":\"reml-ai\",\
             \"inputs\":{{\"kind\":\"reml-ai\",\"phenotypes\":{phenotypes},\
             \"fixedEffects\":{{\"rows\":12,\"cols\":2,\"valuesRowMajor\":[{}]}},\
             \"randomEffects\":{{\"rows\":12,\"cols\":3,\"valuesRowMajor\":[{}]}},\
             \"relationship\":{{\"rows\":3,\"cols\":3,\
             \"valuesRowMajor\":[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0]}},\
             \"initVarA\":1.0,\"initVarE\":1.0,\"tolerance\":0.00000001,\
             \"maxIterations\":100}},\
             \"assumptions\":\"boundary test: identity relationship\",\
             \"idempotencyKey\":\"{key}\"}}",
            x_rows.join(","),
            z_rows.join(","),
        )
    }

    async fn body_json(response: Response) -> serde_json::Value {
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[tokio::test]
    async fn accepted_job_returns_kernel_result() {
        let app = app(AppState::dev());
        let response = app
            .oneshot(post(
                "/api/v2/compute/jobs",
                &submit_body("accept-key-01", "GDD-KHARIF-24"),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(body["code"], "GDD-KHARIF-24");
        assert_eq!(body["method"], "mcmaster-wilhelm");
        assert_eq!(body["kernelVersion"], "thermal-time-gdd-1");
        assert_eq!(body["totalGddMilli"], 25_000);
        assert_eq!(body["daysTotal"], 3);
        assert_eq!(body["daysPositive"], 2);
        assert_eq!(body["uncertaintyMilli"], serde_json::Value::Null);
        assert!(!body["assumptions"].as_str().unwrap().is_empty());
        assert_eq!(body["inputsDigest"].as_str().unwrap().len(), 64);
        assert_eq!(body["replayed"], false);
    }

    #[tokio::test]
    async fn identical_replay_returns_same_public_id() {
        let app = app(AppState::dev());
        let first = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/compute/jobs",
                    &submit_body("replay-key-01", "GDD-KHARIF-24"),
                ))
                .await
                .unwrap(),
        )
        .await;
        let second = app
            .oneshot(post(
                "/api/v2/compute/jobs",
                &submit_body("replay-key-01", "GDD-KHARIF-24"),
            ))
            .await
            .unwrap();
        assert_eq!(second.status(), StatusCode::OK);
        let second = body_json(second).await;
        assert_eq!(second["publicId"], first["publicId"]);
        assert_eq!(second["totalGddMilli"], first["totalGddMilli"]);
        assert_eq!(second["replayed"], true);
    }

    #[tokio::test]
    async fn conflicting_payload_same_key_is_409() {
        let app = app(AppState::dev());
        app.clone()
            .oneshot(post(
                "/api/v2/compute/jobs",
                &submit_body("conflict-key-01", "GDD-KHARIF-24"),
            ))
            .await
            .unwrap();
        let conflicting = r#"{"code":"GDD-KHARIF-24","method":"mcmaster-wilhelm","baseTempMilli":12000,"daily":[{"tmaxMilli":25000,"tminMilli":15000}],"idempotencyKey":"conflict-key-01"}"#;
        let response = app
            .oneshot(post("/api/v2/compute/jobs", conflicting))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
        let body = body_json(response).await;
        assert_eq!(body["error"]["code"], "idempotency_conflict");
    }

    #[tokio::test]
    async fn duplicate_code_is_422_identity_collision() {
        let app = app(AppState::dev());
        app.clone()
            .oneshot(post(
                "/api/v2/compute/jobs",
                &submit_body("dup-key-0001", "GDD-KHARIF-24"),
            ))
            .await
            .unwrap();
        let duplicate = r#"{"code":"GDD-KHARIF-24","method":"mcmaster-wilhelm","baseTempMilli":10000,"daily":[{"tmaxMilli":25000,"tminMilli":15000}],"idempotencyKey":"dup-key-0002"}"#;
        let response = app
            .oneshot(post("/api/v2/compute/jobs", duplicate))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let body = body_json(response).await;
        assert_eq!(body["error"]["code"], "invalid_input");
    }

    #[tokio::test]
    async fn bad_job_fields_are_422() {
        let app = app(AppState::dev());
        for body in [
            // Unknown method.
            r#"{"code":"J-1","method":"degree-days","baseTempMilli":10000,"daily":[{"tmaxMilli":25000,"tminMilli":15000}],"idempotencyKey":"bad-key-0001"}"#,
            // Inverted day: physically impossible.
            r#"{"code":"J-1","method":"mcmaster-wilhelm","baseTempMilli":10000,"daily":[{"tmaxMilli":15000,"tminMilli":25000}],"idempotencyKey":"bad-key-0002"}"#,
            // Empty daily array.
            r#"{"code":"J-1","method":"mcmaster-wilhelm","baseTempMilli":10000,"daily":[],"idempotencyKey":"bad-key-0003"}"#,
            // Corn-specific with a caller cap: ambiguous semantics.
            r#"{"code":"J-1","method":"corn-specific","baseTempMilli":10000,"upperCapMilli":28000,"daily":[{"tmaxMilli":25000,"tminMilli":15000}],"idempotencyKey":"bad-key-0004"}"#,
            // Base temperature out of bounds.
            r#"{"code":"J-1","method":"mcmaster-wilhelm","baseTempMilli":60000,"daily":[{"tmaxMilli":25000,"tminMilli":15000}],"idempotencyKey":"bad-key-0005"}"#,
        ] {
            let response = app
                .clone()
                .oneshot(post("/api/v2/compute/jobs", body))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        }
    }

    #[tokio::test]
    async fn corn_specific_applies_fixed_caps() {
        let app = app(AppState::dev());
        let response = app
            .oneshot(post(
                "/api/v2/compute/jobs",
                r#"{"code":"CORN-1","method":"corn-specific","baseTempMilli":10000,"daily":[{"tmaxMilli":35000,"tminMilli":5000}],"idempotencyKey":"corn-key-0001"}"#,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(body["totalGddMilli"], 10_000);
        assert_eq!(body["daysPositive"], 1);
    }

    #[tokio::test]
    async fn reml_ai_submit_replays_and_rejects() {
        let app = app(AppState::dev());
        let first = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/compute/jobs",
                    &reml_body("reml-key-0001", "REML-BOUND-1"),
                ))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(first["method"], "reml-ai");
        assert_eq!(first["kernelVersion"], "reml-1");
        assert_eq!(first["result"]["converged"], true);
        assert_eq!(first["replayed"], false);
        assert_eq!(first["inputsDigest"].as_str().unwrap().len(), 64);

        // Identical resubmit replays the stored estimate.
        let second = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/compute/jobs",
                    &reml_body("reml-key-0001", "REML-BOUND-1"),
                ))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(second["publicId"], first["publicId"]);
        assert_eq!(second["replayed"], true);
        assert_eq!(
            second["result"]["heritability"],
            first["result"]["heritability"]
        );

        // Non-convergent REML (starved iteration budget) is 422: a failed
        // estimation never becomes a stored default.
        let starved = reml_body("reml-key-0002", "REML-BOUND-2")
            .replace(
                "\"tolerance\":0.00000001",
                "\"tolerance\":0.000000000000001",
            )
            .replace("\"maxIterations\":100", "\"maxIterations\":1")
            .replace("\"initVarA\":1.0", "\"initVarA\":100.0")
            .replace("\"initVarE\":1.0", "\"initVarE\":0.001");
        let denied = app
            .oneshot(post("/api/v2/compute/jobs", &starved))
            .await
            .unwrap();
        assert_eq!(denied.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    /// Zero between-genotype signal over the shared 12-observation design.
    fn reml_weak_body(key: &str, code: &str) -> String {
        reml_body(key, code)
            .replace(
                "[13.2,10.9,9.3,10.8,9.1,6.7,13.1,11.2,8.9,10.9,8.8,7.2]",
                "[12.0,10.2,8.0,8.0,9.8,12.0,12.0,10.2,8.0,8.0,9.8,12.0]",
            )
            .replace("\"initVarA\":1.0", "\"initVarA\":0.5")
            .replace("\"initVarE\":1.0", "\"initVarE\":0.5")
    }

    #[tokio::test]
    async fn reml_ai_boundary_submit_is_explicit() {
        let app = app(AppState::dev());
        let body = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/compute/jobs",
                    &reml_weak_body("reml-key-b1", "REML-BOUND-B1"),
                ))
                .await
                .unwrap(),
        )
        .await;
        // The constrained optimum is stored as a result, not a refusal —
        // with the boundary state explicit in the result fields.
        assert_eq!(body["method"], "reml-ai");
        assert_eq!(body["kernelVersion"], "reml-1");
        assert_eq!(body["result"]["varA"], 0.0);
        assert_eq!(body["result"]["heritability"], 0.0);
        assert_eq!(body["result"]["boundarySolution"], true);
        assert!(body["result"]["boundaryKktScore"].as_f64().unwrap() <= 0.0);
        assert_eq!(body["result"]["converged"], true);
        assert_eq!(body["replayed"], false);

        // The same boundary intent replays instead of recomputing.
        let second = body_json(
            app.oneshot(post(
                "/api/v2/compute/jobs",
                &reml_weak_body("reml-key-b1", "REML-BOUND-B1"),
            ))
            .await
            .unwrap(),
        )
        .await;
        assert_eq!(second["publicId"], body["publicId"]);
        assert_eq!(second["replayed"], true);
    }

    /// Hand-solved tiny MME (see the cell's `blup_mme_tiny_case_matches_
    /// hand_solve` test): beta=[2.0], u=[0.5,-0.5].
    fn blup_body(key: &str, code: &str, var_a: &str) -> String {
        format!(
            "{{\"code\":\"{code}\",\"method\":\"blup-mme\",\
             \"inputs\":{{\"kind\":\"blup-mme\",\"phenotypes\":[3.0,1.0],\
             \"fixedEffects\":{{\"rows\":2,\"cols\":1,\"valuesRowMajor\":[1.0,1.0]}},\
             \"randomEffects\":{{\"rows\":2,\"cols\":2,\
             \"valuesRowMajor\":[1.0,0.0,0.0,1.0]}},\
             \"relationshipInverse\":{{\"rows\":2,\"cols\":2,\
             \"valuesRowMajor\":[1.0,0.0,0.0,1.0]}},\
             \"aDiagonal\":[1.0,1.0],\
             \"varA\":{var_a},\"varE\":1.0}},\
             \"assumptions\":\"boundary test: tiny MME\",\
             \"idempotencyKey\":\"{key}\"}}",
        )
    }

    #[tokio::test]
    async fn blup_mme_submit_replays_and_marks_boundary() {
        let app = app(AppState::dev());
        let first = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/compute/jobs",
                    &blup_body("blup-key-0001", "BLUP-BOUND-1", "1.0"),
                ))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(first["method"], "blup-mme");
        assert_eq!(first["kernelVersion"], "blup-1");
        assert_eq!(first["result"]["boundarySolution"], false);
        assert!((first["result"]["breedingValues"][0].as_f64().unwrap() - 0.5).abs() < 1e-9);
        // Authoritative PEV/reliability ride the same result envelope.
        assert!(
            (first["result"]["predictionErrorVariance"][0]
                .as_f64()
                .unwrap()
                - 0.75)
                .abs()
                < 1e-9
        );
        assert!((first["result"]["reliability"][0].as_f64().unwrap() - 0.25).abs() < 1e-9);
        assert_eq!(first["result"]["reliabilityStatus"], "DEFINED");
        assert_eq!(first["replayed"], false);
        assert_eq!(first["inputsDigest"].as_str().unwrap().len(), 64);

        let second = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/compute/jobs",
                    &blup_body("blup-key-0001", "BLUP-BOUND-1", "1.0"),
                ))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(second["publicId"], first["publicId"]);
        assert_eq!(second["replayed"], true);

        // Boundary: exact-zero random effects with OLS fixed effect;
        // PEV is exactly zero while reliability is explicitly undefined.
        let boundary = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/compute/jobs",
                    &blup_body("blup-key-0002", "BLUP-BOUND-2", "0.0"),
                ))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(boundary["result"]["boundarySolution"], true);
        assert_eq!(boundary["result"]["breedingValues"][0], 0.0);
        assert_eq!(boundary["result"]["breedingValues"][1], 0.0);
        assert_eq!(boundary["result"]["predictionErrorVariance"][0], 0.0);
        assert_eq!(boundary["result"]["predictionErrorVariance"][1], 0.0);
        assert_eq!(
            boundary["result"]["reliability"],
            serde_json::json!([null, null])
        );
        assert_eq!(
            boundary["result"]["reliabilityStatus"],
            "UNDEFINED_ZERO_GENETIC_VARIANCE"
        );

        // Negative additive variance is unrepresentable, not clipped.
        let denied = app
            .oneshot(post(
                "/api/v2/compute/jobs",
                &blup_body("blup-key-0003", "BLUP-BOUND-3", "-0.5"),
            ))
            .await
            .unwrap();
        assert_eq!(denied.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    fn pedigree_body(key: &str, code: &str) -> String {
        format!(
            "{{\"code\":\"{code}\",\"method\":\"pedigree-relationship\",\
             \"inputs\":{{\"kind\":\"pedigree-relationship\",\
             \"individuals\":[\"P1\",\"P2\",\"C\"],\
             \"sires\":[null,null,\"P1\"],\"dams\":[null,null,\"P2\"]}},\
             \"assumptions\":\"boundary test: trio pedigree\",\
             \"idempotencyKey\":\"{key}\"}}",
        )
    }

    #[tokio::test]
    async fn pedigree_relationship_submit_replays_and_rejects() {
        let app = app(AppState::dev());
        let first = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/compute/jobs",
                    &pedigree_body("ped-key-0001", "PED-BOUND-1"),
                ))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(first["method"], "pedigree-relationship");
        assert_eq!(first["kernelVersion"], "pedigree-1");
        assert_eq!(first["result"]["relationshipInverse"]["rows"], 3);
        let values: Vec<f64> = first["result"]["relationshipInverse"]["valuesRowMajor"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        assert_eq!(
            values,
            vec![1.5, 0.5, -1.0, 0.5, 1.5, -1.0, -1.0, -1.0, 2.0]
        );
        assert_eq!(first["replayed"], false);

        let second = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/compute/jobs",
                    &pedigree_body("ped-key-0001", "PED-BOUND-1"),
                ))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(second["publicId"], first["publicId"]);
        assert_eq!(second["replayed"], true);

        // Cycle fails closed with the stable denial code.
        let cyclic = pedigree_body("ped-key-0002", "PED-BOUND-2")
            .replace("[\"P1\",\"P2\",\"C\"]", "[\"A\",\"B\"]")
            .replace("[null,null,\"P1\"]", "[\"B\",\"A\"]")
            .replace("[null,null,\"P2\"]", "[null,null]");
        let denied = app
            .oneshot(post("/api/v2/compute/jobs", &cyclic))
            .await
            .unwrap();
        assert_eq!(denied.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn detail_and_by_code_reads() {
        let app = app(AppState::dev());
        let created = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/compute/jobs",
                    &submit_body("read-key-0001", "GDD-KHARIF-24"),
                ))
                .await
                .unwrap(),
        )
        .await;
        let public_id = created["publicId"].as_str().unwrap();

        let detail = app
            .clone()
            .oneshot(get(&format!("/api/v2/compute/jobs/{public_id}")))
            .await
            .unwrap();
        assert_eq!(detail.status(), StatusCode::OK);
        let detail = body_json(detail).await;
        // The detail view carries the inputs for recomputation.
        assert_eq!(detail["daily"].as_array().unwrap().len(), 3);
        assert_eq!(detail["totalGddMilli"], 25_000);

        let by_code = app
            .clone()
            .oneshot(get("/api/v2/compute/jobs/by-code/GDD-KHARIF-24"))
            .await
            .unwrap();
        assert_eq!(by_code.status(), StatusCode::OK);
        let by_code = body_json(by_code).await;
        assert_eq!(by_code["publicId"], public_id);

        let missing = app
            .clone()
            .oneshot(get(
                "/api/v2/compute/jobs/01999999-0000-7000-8000-000000000000",
            ))
            .await
            .unwrap();
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);

        let missing_code = app
            .oneshot(get("/api/v2/compute/jobs/by-code/NOPE"))
            .await
            .unwrap();
        assert_eq!(missing_code.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn list_is_paginated_ordered_and_method_filtered() {
        let app = app(AppState::dev());
        for (index, code) in ["ZZ-9", "AA-1", "MM-5"].iter().enumerate() {
            app.clone()
                .oneshot(post(
                    "/api/v2/compute/jobs",
                    &submit_body(&format!("list-key-0{index}"), code),
                ))
                .await
                .unwrap();
        }
        let listed = app
            .clone()
            .oneshot(get("/api/v2/compute/jobs?page=1&pageSize=2"))
            .await
            .unwrap();
        assert_eq!(listed.status(), StatusCode::OK);
        let body = body_json(listed).await;
        assert_eq!(body["data"].as_array().unwrap().len(), 2);
        assert_eq!(body["pagination"]["total"], 3);
        assert_eq!(body["data"][0]["code"], "AA-1");
        assert_eq!(body["data"][1]["code"], "MM-5");

        let filtered = app
            .oneshot(get("/api/v2/compute/jobs?method=corn-specific"))
            .await
            .unwrap();
        assert_eq!(filtered.status(), StatusCode::OK);
        let body = body_json(filtered).await;
        assert_eq!(body["pagination"]["total"], 0);
    }

    #[tokio::test]
    async fn missing_identity_fails_closed() {
        let app = app(AppState::dev());
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/compute/jobs")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"code":"J-1","method":"mcmaster-wilhelm","baseTempMilli":10000,"daily":[{"tmaxMilli":25000,"tminMilli":15000}],"idempotencyKey":"noid-key-0001"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn oversized_body_is_rejected_at_the_boundary() {
        let app = app(AppState::dev());
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/compute/jobs")
                    .header("content-type", "application/json")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(Body::from(vec![b'x'; COMPUTE_MAX_BODY_BYTES + 1]))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn write_rate_limit_returns_429_with_stable_code() {
        let app = app(AppState::dev());
        let mut last = StatusCode::OK;
        for index in 0..130 {
            let response = app
                .clone()
                .oneshot(post(
                    "/api/v2/compute/jobs",
                    &submit_body(&format!("rate-key-{index:03}"), &format!("RATE-{index:03}")),
                ))
                .await
                .unwrap();
            last = response.status();
        }
        assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
    }

    #[tokio::test]
    async fn health_ready_metrics_and_correlation() {
        let app = app(AppState::dev());
        let health = app.clone().oneshot(get("/health")).await.unwrap();
        assert_eq!(health.status(), StatusCode::OK);
        let body = body_json(health).await;
        assert_eq!(body["cellType"], "cell_type.scientific_compute");

        let ready = app.clone().oneshot(get("/ready")).await.unwrap();
        assert_eq!(ready.status(), StatusCode::OK);

        let metrics = app.oneshot(get("/metrics")).await.unwrap();
        assert_eq!(metrics.status(), StatusCode::OK);
    }
}
