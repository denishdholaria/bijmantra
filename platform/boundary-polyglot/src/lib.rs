//! L6 HTTP wall for the polyglot worker cell.
//!
//! ## Purpose
//! Translate REST/JSON into polyglot-cell job submissions and reads.
//! Identity is verified at this wall (OIDC token, or development headers
//! only under the enabled development profile). Shared wall utilities
//! (correlation/metrics middleware, denial envelope) come from `bij-gateway`.
//!
//! ## Non-responsibilities
//! Job data lives in the cell's store, never here. The worker runs inside
//! the cell's dispatch, never here. No cross-cell database access, no ref
//! resolution. Committed delegation completions are published by the local
//! outbox drainer (`drainer`); the cell owns the row and the event contract,
//! this boundary only carries acknowledged envelopes. Unverifiable identity
//! fails closed.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use bij_cell_polyglot::{
    CELL_TYPE_ID, JobCode, MemoryStore, POLYGLOT_CAPABILITY, POLYGLOT_READ_PERMISSION,
    POLYGLOT_WRITE_PERMISSION, PolyglotCell, PolyglotStore, PolyglotSubmit, PublicId,
    SubmitOutcome, WorkerBackend,
};
use bij_gateway::{
    AuthContext, Metrics, RateLimiter, RequestScope, WallState, charge_write_budget, denial_status,
    health_json, ready_json, request_from_headers, wall, with_wall,
};
use bij_kernel::{Activation, Denial, IdempotencyKey, InstanceId, RequestContext};
use serde::{Deserialize, Serialize};

pub mod drainer;

pub use drainer::{DrainReport, OutboxDrainer, OutboxDrainerConfig};

/// Frozen public route surface of this boundary (OpenAPI drift-tested).
pub const POLYGLOT_PUBLIC_ROUTES: &[(&str, &str)] = &[
    ("GET", "/health"),
    ("GET", "/ready"),
    ("GET", "/metrics"),
    ("POST", "/api/v2/polyglot/jobs"),
    ("GET", "/api/v2/polyglot/jobs"),
    ("GET", "/api/v2/polyglot/jobs/by-code/{code}"),
    ("GET", "/api/v2/polyglot/jobs/{publicId}"),
];

/// Documented request body limit at this boundary. Sized for the 366-day
/// maximum payload with headroom.
pub const POLYGLOT_MAX_BODY_BYTES: usize = 64 * 1024;

/// Documented default page size; the cell clamps larger requests.
pub const POLYGLOT_DEFAULT_PAGE_SIZE: u64 = 50;

pub struct AppState<S: PolyglotStore> {
    pub cell: tokio::sync::Mutex<PolyglotCell<S>>,
    pub auth: AuthContext,
    pub metrics: Arc<Metrics>,
    pub rate_limiter: Arc<RateLimiter>,
    /// Fail-closed backlog gate owned by the outbox drainer: when the
    /// undrained event backlog exceeds its bound, writes stop until it
    /// drains. Defaults to closed; the drainer owns the handle.
    pub backpressure: Arc<AtomicBool>,
}

/// The two admission scopes this boundary uses. The capability and the
/// permission strings are the cell's own; the request assembly, identity
/// resolution, and clock read are the shared shell's.
const READ_SCOPE: RequestScope =
    RequestScope::new(POLYGLOT_CAPABILITY, POLYGLOT_READ_PERMISSION, 1);
const WRITE_SCOPE: RequestScope =
    RequestScope::new(POLYGLOT_CAPABILITY, POLYGLOT_WRITE_PERMISSION, 1);

/// Short cell name, used to derive the development fixture instance id.
const POLYGLOT_CELL: &str = "polyglot";

/// The development fixture instance, from the shared identity module.
pub fn dev_instance_id() -> InstanceId {
    bij_gateway::dev::dev_instance_id(POLYGLOT_CELL)
}

/// Development activation from the shared module: the fixture placement
/// plus any tenants an operator declared in the environment.
pub fn dev_activation() -> Activation {
    bij_gateway::dev::configured_dev_activation(CELL_TYPE_ID, dev_instance_id(), POLYGLOT_CAPABILITY)
}

/// Lets the shared wall middleware reach this boundary's metrics registry.
impl<S: PolyglotStore + Send + Sync + 'static> WallState for AppState<S> {
    fn wall_metrics(&self) -> Arc<Metrics> {
        self.metrics.clone()
    }
}

impl<S: PolyglotStore> AppState<S> {
    pub fn new(auth: AuthContext, cell: PolyglotCell<S>) -> Arc<Self> {
        Arc::new(Self {
            cell: tokio::sync::Mutex::new(cell),
            auth,
            metrics: Arc::new(Metrics::default()),
            rate_limiter: Arc::new(RateLimiter::default()),
            backpressure: Arc::new(AtomicBool::new(false)),
        })
    }
}

impl AppState<MemoryStore> {
    /// Dev-only: memory store for tests. The worker backend is caller
    /// supplied so tests can point at the real pinned script.
    pub fn dev(worker: Arc<WorkerBackend>) -> Arc<Self> {
        Self::new(
            AuthContext::DevHeaders,
            PolyglotCell::new(dev_activation(), MemoryStore::default(), worker),
        )
    }
}

impl AppState<bij_cell_polyglot::PostgresPolyglotStore> {
    pub fn postgres(
        pool: sqlx::PgPool,
        auth: AuthContext,
        worker: Arc<WorkerBackend>,
        backpressure: Arc<AtomicBool>,
    ) -> Arc<Self> {
        Arc::new(Self {
            cell: tokio::sync::Mutex::new(PolyglotCell::new(
                dev_activation(),
                bij_cell_polyglot::PostgresPolyglotStore::new(pool),
                worker,
            )),
            auth,
            metrics: Arc::new(Metrics::default()),
            rate_limiter: Arc::new(RateLimiter::default()),
            backpressure,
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

impl StoreReady for bij_cell_polyglot::PostgresPolyglotStore {
    async fn store_ready(&self) -> bool {
        self.ping().await
    }
}

pub fn app<S: PolyglotStore + StoreReady + Send + Sync + 'static>(
    state: Arc<AppState<S>>,
) -> Router {
    let routes = Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/metrics", get(metrics))
        .route("/api/v2/polyglot/jobs", get(list_jobs).post(submit_job))
        .route("/api/v2/polyglot/jobs/by-code/{code}", get(get_job_by_code))
        .route("/api/v2/polyglot/jobs/{public_id}", get(get_job));
    with_wall(routes, state.clone(), POLYGLOT_MAX_BODY_BYTES).with_state(state)
}

async fn health() -> Json<serde_json::Value> {
    health_json(CELL_TYPE_ID, false)
}

async fn ready<S: PolyglotStore + StoreReady + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
) -> Result<Json<serde_json::Value>, GatewayError> {
    // Readiness: serving is safe when the store is reachable and the event
    // backlog gate is not tripped.
    let backlog_ok = !state.backpressure.load(Ordering::SeqCst);
    let store_ok = state.cell.lock().await.store().store_ready().await;
    if !backlog_ok || !store_ok {
        return Err(GatewayError::NotReady {
            backlog_ok,
            store_ok,
        });
    }
    Ok(ready_json(CELL_TYPE_ID))
}

async fn metrics<S: PolyglotStore + Send + Sync + 'static>(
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
    base_temp_milli: i64,
    upper_cap_milli: Option<i64>,
    daily: Vec<DailyBody>,
    source_refs: Option<Vec<String>>,
    assumptions: Option<String>,
    timeout_ms: Option<u64>,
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
    worker_contract: String,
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
    worker_digest: String,
    attempts: u32,
    duration_ms: u64,
    replayed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct JobListView {
    data: Vec<JobView>,
    pagination: bij_gateway::PaginationView,
}

async fn submit_job<S: PolyglotStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<SubmitBody>,
) -> Result<Json<JobView>, GatewayError> {
    // Backpressure first: when the undrained event backlog exceeds its
    // bound, writes fail closed until the drainer catches up.
    if state.backpressure.load(Ordering::SeqCst) {
        return Err(Denial::BacklogExceeded.into());
    }
    let request = request_from_headers(&headers, &state.auth, WRITE_SCOPE).await?;
    check_write_budget(&state, &request)?;
    let daily: Vec<(i64, i64)> = body
        .daily
        .into_iter()
        .map(|day| (day.tmax_milli, day.tmin_milli))
        .collect();
    let command = PolyglotSubmit::parse(
        parse_public_id(&body.public_id)?,
        body.code,
        body.method,
        body.base_temp_milli,
        body.upper_cap_milli,
        daily,
        body.source_refs.unwrap_or_default(),
        body.assumptions,
        body.timeout_ms,
        IdempotencyKey::parse(body.idempotency_key)?,
    )?;
    let mut cell = state.cell.lock().await;
    let outcome = cell
        .submit(&request, command, bij_gateway::real_now_secs)
        .await?;
    Ok(Json(match outcome {
        SubmitOutcome::Applied(entry) => job_view(entry, false),
        SubmitOutcome::Replayed(entry) => job_view(entry, true),
    }))
}

async fn list_jobs<S: PolyglotStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<JobListView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let filter = bij_cell_polyglot::JobFilter {
        search: query.search,
        method: query.method,
    };
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(POLYGLOT_DEFAULT_PAGE_SIZE);
    let cell = state.cell.lock().await;
    let result = cell
        .read_job_page(&request, &filter, page, page_size)
        .await?;
    Ok(Json(JobListView {
        data: result
            .entries
            .into_iter()
            .map(|entry| job_view(entry, false))
            .collect(),
        pagination: bij_gateway::PaginationView::new(page, page_size, result.total),
    }))
}

async fn get_job<S: PolyglotStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(public_id): Path<String>,
) -> Result<Json<JobView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let public_id = PublicId::parse(&public_id)?;
    let cell = state.cell.lock().await;
    match cell.read_job(&request, public_id).await? {
        Some(entry) => Ok(Json(job_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

async fn get_job_by_code<S: PolyglotStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Json<JobView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let code = JobCode::parse(code)?;
    let cell = state.cell.lock().await;
    match cell.read_job_by_code(&request, &code).await? {
        Some(entry) => Ok(Json(job_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

fn job_view(entry: bij_cell_polyglot::JobEntry, replayed: bool) -> JobView {
    JobView {
        public_id: entry.public_id.to_string(),
        code: entry.code.to_string(),
        method: entry.method,
        worker_contract: entry.worker_contract,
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
        worker_digest: entry.worker_digest,
        attempts: entry.attempts,
        duration_ms: entry.duration_ms,
        replayed,
    }
}

fn parse_public_id(body: &Option<String>) -> Result<PublicId, Denial> {
    match body {
        Some(value) => PublicId::parse(value),
        None => Ok(PublicId::new_uuid7()),
    }
}

fn check_write_budget<S: PolyglotStore>(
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
                "no polyglot job with that id exists for this tenant".to_owned(),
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
    use std::sync::Arc;

    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use super::*;
    use bij_cell_polyglot::{MemoryStore, WorkerArtifact, WorkerBackend};

    fn worker() -> Arc<WorkerBackend> {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../cells/polyglot/worker/gdd_worker.py");
        // A test fixture: the policy this host can enforce is declared
        // explicitly. Production builds the backend with WorkerBackend::new,
        // which never installs an override.
        Arc::new(WorkerBackend::test_with_env(
            WorkerArtifact::pin(manifest).expect("pin test worker"),
            Vec::new(),
        ))
    }

    fn app_with_worker() -> Router {
        app(AppState::new(
            AuthContext::DevHeaders,
            PolyglotCell::new(dev_activation(), MemoryStore::default(), worker()),
        ))
    }

    fn app_with_worker_and_state() -> (Router, Arc<AppState<MemoryStore>>) {
        let state = AppState::new(
            AuthContext::DevHeaders,
            PolyglotCell::new(dev_activation(), MemoryStore::default(), worker()),
        );
        let router = app(state.clone());
        (router, state)
    }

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
            r#"{{"code":"{code}","method":"gdd-delegated","baseTempMilli":10000,"daily":[{{"tmaxMilli":25000,"tminMilli":15000}},{{"tmaxMilli":8000,"tminMilli":2000}},{{"tmaxMilli":30000,"tminMilli":20000}}],"idempotencyKey":"{key}"}}"#
        )
    }

    async fn body_json(response: Response) -> serde_json::Value {
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    /// The gateway's production worker construction, exercised through the
    /// router. A fixture that installs a policy override would hide a refusal
    /// the deployed gateway would actually produce.
    #[tokio::test]
    async fn production_worker_construction_is_admitted() {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../cells/polyglot/worker/gdd_worker.py");
        let production_worker = Arc::new(WorkerBackend::new(
            WorkerArtifact::pin(manifest).expect("pin test worker"),
        ));
        let router = app(AppState::new(
            AuthContext::DevHeaders,
            PolyglotCell::new(dev_activation(), MemoryStore::default(), production_worker),
        ));
        let response = router
            .oneshot(post(
                "/api/v2/polyglot/jobs",
                &submit_body("production-key-01", "GDD-PROD-1"),
            ))
            .await
            .unwrap();
        let status = response.status();
        let body = body_json(response).await;
        if cfg!(target_os = "linux") {
            // The deployment target: the strict policy is enforceable, so the
            // worker runs confined and answers.
            assert_eq!(status, StatusCode::OK, "production worker failed: {body}");
            assert_eq!(body["totalGddMilli"], 25_000);
        } else {
            // A host without the kernel mechanisms must refuse rather than run
            // the worker with conventions around it. That refusal is the
            // property, not a failure of this test.
            assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
        }
    }

    #[tokio::test]
    async fn accepted_job_returns_recomputed_result() {
        let app = app_with_worker();
        let response = app
            .oneshot(post(
                "/api/v2/polyglot/jobs",
                &submit_body("accept-key-01", "GDD-WORKER-24"),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(body["code"], "GDD-WORKER-24");
        assert_eq!(body["method"], "gdd-delegated");
        assert_eq!(body["workerContract"], "python-worker-gdd-1");
        assert_eq!(body["totalGddMilli"], 25_000);
        assert_eq!(body["daysPositive"], 2);
        assert_eq!(body["attempts"], 1);
        assert_eq!(body["replayed"], false);
    }

    #[tokio::test]
    async fn identical_replay_returns_same_public_id() {
        let app = app_with_worker();
        let first = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/polyglot/jobs",
                    &submit_body("replay-key-01", "GDD-WORKER-24"),
                ))
                .await
                .unwrap(),
        )
        .await;
        let second = app
            .oneshot(post(
                "/api/v2/polyglot/jobs",
                &submit_body("replay-key-01", "GDD-WORKER-24"),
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
        let app = app_with_worker();
        app.clone()
            .oneshot(post(
                "/api/v2/polyglot/jobs",
                &submit_body("conflict-key-01", "GDD-WORKER-24"),
            ))
            .await
            .unwrap();
        let conflicting = r#"{"code":"GDD-WORKER-24","method":"gdd-delegated","baseTempMilli":12000,"daily":[{"tmaxMilli":25000,"tminMilli":15000}],"idempotencyKey":"conflict-key-01"}"#;
        let response = app
            .oneshot(post("/api/v2/polyglot/jobs", conflicting))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
        let body = body_json(response).await;
        assert_eq!(body["error"]["code"], "idempotency_conflict");
    }

    #[tokio::test]
    async fn duplicate_code_is_422_identity_collision() {
        let app = app_with_worker();
        app.clone()
            .oneshot(post(
                "/api/v2/polyglot/jobs",
                &submit_body("dup-key-0001", "GDD-WORKER-24"),
            ))
            .await
            .unwrap();
        let duplicate = r#"{"code":"GDD-WORKER-24","method":"gdd-delegated","baseTempMilli":10000,"daily":[{"tmaxMilli":25000,"tminMilli":15000}],"idempotencyKey":"dup-key-0002"}"#;
        let response = app
            .oneshot(post("/api/v2/polyglot/jobs", duplicate))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let body = body_json(response).await;
        assert_eq!(body["error"]["code"], "invalid_input");
    }

    #[tokio::test]
    async fn bad_job_fields_are_422() {
        let app = app_with_worker();
        for body in [
            // Unknown method.
            r#"{"code":"J-1","method":"linear-model","baseTempMilli":10000,"daily":[{"tmaxMilli":25000,"tminMilli":15000}],"idempotencyKey":"bad-key-0001"}"#,
            // Inverted day: physically impossible.
            r#"{"code":"J-1","method":"gdd-delegated","baseTempMilli":10000,"daily":[{"tmaxMilli":15000,"tminMilli":25000}],"idempotencyKey":"bad-key-0002"}"#,
            // Empty daily array.
            r#"{"code":"J-1","method":"gdd-delegated","baseTempMilli":10000,"daily":[],"idempotencyKey":"bad-key-0003"}"#,
            // Corn-specific with a caller cap: ambiguous semantics.
            r#"{"code":"J-1","method":"gdd-delegated-corn","baseTempMilli":10000,"upperCapMilli":28000,"daily":[{"tmaxMilli":25000,"tminMilli":15000}],"idempotencyKey":"bad-key-0004"}"#,
        ] {
            let response = app
                .clone()
                .oneshot(post("/api/v2/polyglot/jobs", body))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        }
    }

    #[tokio::test]
    async fn detail_and_by_code_reads() {
        let app = app_with_worker();
        let created = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/polyglot/jobs",
                    &submit_body("read-key-0001", "GDD-WORKER-24"),
                ))
                .await
                .unwrap(),
        )
        .await;
        let public_id = created["publicId"].as_str().unwrap();

        let detail = app
            .clone()
            .oneshot(get(&format!("/api/v2/polyglot/jobs/{public_id}")))
            .await
            .unwrap();
        assert_eq!(detail.status(), StatusCode::OK);
        let detail = body_json(detail).await;
        // The detail view carries the inputs for recomputation.
        assert_eq!(detail["daily"].as_array().unwrap().len(), 3);
        assert_eq!(detail["totalGddMilli"], 25_000);

        let by_code = app
            .clone()
            .oneshot(get("/api/v2/polyglot/jobs/by-code/GDD-WORKER-24"))
            .await
            .unwrap();
        assert_eq!(by_code.status(), StatusCode::OK);
        let by_code = body_json(by_code).await;
        assert_eq!(by_code["publicId"], public_id);

        let missing = app
            .clone()
            .oneshot(get(
                "/api/v2/polyglot/jobs/01999999-0000-7000-8000-000000000000",
            ))
            .await
            .unwrap();
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);

        let missing_code = app
            .oneshot(get("/api/v2/polyglot/jobs/by-code/NOPE"))
            .await
            .unwrap();
        assert_eq!(missing_code.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn list_is_paginated_ordered_and_method_filtered() {
        let app = app_with_worker();
        for (index, code) in ["ZZ-9", "AA-1", "MM-5"].iter().enumerate() {
            app.clone()
                .oneshot(post(
                    "/api/v2/polyglot/jobs",
                    &submit_body(&format!("list-key-0{index}"), code),
                ))
                .await
                .unwrap();
        }
        let listed = app
            .clone()
            .oneshot(get("/api/v2/polyglot/jobs?page=1&pageSize=2"))
            .await
            .unwrap();
        assert_eq!(listed.status(), StatusCode::OK);
        let body = body_json(listed).await;
        assert_eq!(body["data"].as_array().unwrap().len(), 2);
        assert_eq!(body["pagination"]["total"], 3);
        assert_eq!(body["data"][0]["code"], "AA-1");
        assert_eq!(body["data"][1]["code"], "MM-5");

        let filtered = app
            .oneshot(get("/api/v2/polyglot/jobs?method=gdd-delegated-corn"))
            .await
            .unwrap();
        assert_eq!(filtered.status(), StatusCode::OK);
        let body = body_json(filtered).await;
        assert_eq!(body["pagination"]["total"], 0);
    }

    #[tokio::test]
    async fn missing_identity_fails_closed() {
        let app = app_with_worker();
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/polyglot/jobs")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"code":"J-1","method":"gdd-delegated","baseTempMilli":10000,"daily":[{"tmaxMilli":25000,"tminMilli":15000}],"idempotencyKey":"noid-key-0001"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn oversized_body_is_rejected_at_the_boundary() {
        let app = app_with_worker();
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/polyglot/jobs")
                    .header("content-type", "application/json")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(Body::from(vec![b'x'; POLYGLOT_MAX_BODY_BYTES + 1]))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn write_rate_limit_returns_429_with_stable_code() {
        let app = app_with_worker();
        // Exhaust the default 120-per-window budget for tenant.00/actor.1:
        // submit until the first 429 rather than a fixed count, because each
        // submit runs the real worker subprocess and a fixed 130-iteration
        // loop can straddle a 60s window boundary under contention. The
        // fresh limiter opens its first window on the loop's first request,
        // so at least 120 writes succeed before the first 429 in every
        // schedule; the cap only bounds a pathological stall.
        let mut oks = 0u32;
        let mut denied = None;
        for index in 0..400 {
            let response = app
                .clone()
                .oneshot(post(
                    "/api/v2/polyglot/jobs",
                    &submit_body(&format!("rate-key-{index:03}"), &format!("RATE-{index:03}")),
                ))
                .await
                .unwrap();
            if response.status() == StatusCode::TOO_MANY_REQUESTS {
                denied = Some(response);
                break;
            }
            assert_eq!(response.status(), StatusCode::OK);
            oks += 1;
        }
        let denied = denied.expect("budget must exhaust within the cap");
        assert!(oks >= 120, "expected at least one full window, got {oks}");
        let body = body_json(denied).await;
        assert_eq!(body["error"]["code"], "rate_limited");
    }

    #[tokio::test]
    async fn backpressure_gate_fails_writes_closed_and_marks_not_ready() {
        let (router, state) = app_with_worker_and_state();
        state
            .backpressure
            .store(true, std::sync::atomic::Ordering::SeqCst);

        let denied = router
            .clone()
            .oneshot(post(
                "/api/v2/polyglot/jobs",
                &submit_body("bp-key-0001", "GDD-BP-1"),
            ))
            .await
            .unwrap();
        assert_eq!(denied.status(), StatusCode::SERVICE_UNAVAILABLE);
        let body = body_json(denied).await;
        assert_eq!(body["error"]["code"], "event_backlog_exceeded");

        let ready = router.oneshot(get("/ready")).await.unwrap();
        assert_eq!(ready.status(), StatusCode::SERVICE_UNAVAILABLE);
        let body = body_json(ready).await;
        assert_eq!(body["error"]["code"], "not_ready");
    }

    #[tokio::test]
    async fn health_ready_metrics_and_correlation() {
        let app = app_with_worker();
        let health = app.clone().oneshot(get("/health")).await.unwrap();
        assert_eq!(health.status(), StatusCode::OK);
        let body = body_json(health).await;
        assert_eq!(body["cellType"], "cell_type.polyglot_worker");

        let ready = app.clone().oneshot(get("/ready")).await.unwrap();
        assert_eq!(ready.status(), StatusCode::OK);

        let metrics = app.oneshot(get("/metrics")).await.unwrap();
        assert_eq!(metrics.status(), StatusCode::OK);
    }
}
