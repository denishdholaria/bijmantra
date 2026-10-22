//! L6 HTTP wall for the phenotype observation cell.
//!
//! ## Purpose
//! Translate REST/JSON into phenotype-cell registrations and reads. Identity
//! is verified at this wall (OIDC token, or development headers only under
//! the enabled development profile). Shared wall utilities
//! (correlation/metrics middleware, denial envelope) come from `bij-gateway`.
//!
//! ## Non-responsibilities
//! Observation data lives in the cell's store, never here. No cross-cell
//! database access, no ref resolution, no value interpretation, no event
//! publication. Unverifiable identity fails closed.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use bij_cell_phenotype::{
    CELL_TYPE_ID, MemoryStore, ObservationRegister, PHENOTYPE_CAPABILITY,
    PHENOTYPE_READ_PERMISSION, PHENOTYPE_WRITE_PERMISSION, PhenotypeCell, PhenotypeStore, PublicId,
    RecordCode, RegisterOutcome, UnitRegister,
};
use bij_gateway::{
    AuthContext, Metrics, RateLimiter, RequestScope, WallState, charge_write_budget, denial_status,
    health_json, ready_json, request_from_headers, wall, with_wall,
};
use bij_kernel::{Activation, Denial, IdempotencyKey, InstanceId, RequestContext};
use serde::{Deserialize, Serialize};

/// Frozen public route surface of this boundary (OpenAPI drift-tested).
pub const PHENOTYPE_PUBLIC_ROUTES: &[(&str, &str)] = &[
    ("GET", "/health"),
    ("GET", "/ready"),
    ("GET", "/metrics"),
    ("POST", "/api/v2/phenotype/units"),
    ("GET", "/api/v2/phenotype/units"),
    ("GET", "/api/v2/phenotype/units/by-code/{code}"),
    ("GET", "/api/v2/phenotype/units/{publicId}"),
    ("POST", "/api/v2/phenotype/observations"),
    ("GET", "/api/v2/phenotype/observations"),
    ("GET", "/api/v2/phenotype/observations/by-code/{code}"),
    ("GET", "/api/v2/phenotype/observations/{publicId}"),
];

/// Documented request body limit at this boundary.
pub const PHENOTYPE_MAX_BODY_BYTES: usize = 16 * 1024;

/// Documented default page size; the cell clamps larger requests.
pub const PHENOTYPE_DEFAULT_PAGE_SIZE: u64 = 50;

pub struct AppState<S: PhenotypeStore> {
    pub cell: tokio::sync::Mutex<PhenotypeCell<S>>,
    pub auth: AuthContext,
    pub metrics: Arc<Metrics>,
    pub rate_limiter: Arc<RateLimiter>,
}

/// The two admission scopes this boundary uses. The capability and the
/// permission strings are the cell's own; the request assembly, identity
/// resolution, and clock read are the shared shell's.
const READ_SCOPE: RequestScope =
    RequestScope::new(PHENOTYPE_CAPABILITY, PHENOTYPE_READ_PERMISSION, 1);
const WRITE_SCOPE: RequestScope =
    RequestScope::new(PHENOTYPE_CAPABILITY, PHENOTYPE_WRITE_PERMISSION, 1);

/// Short cell name, used to derive the development fixture instance id.
const PHENOTYPE_CELL: &str = "phenotype";

/// The development fixture instance, from the shared identity module.
pub fn dev_instance_id() -> InstanceId {
    bij_gateway::dev::dev_instance_id(PHENOTYPE_CELL)
}

/// Development activation from the shared module: the fixture placement
/// plus any tenants an operator declared in the environment.
pub fn dev_activation() -> Activation {
    bij_gateway::dev::configured_dev_activation(CELL_TYPE_ID, dev_instance_id(), PHENOTYPE_CAPABILITY)
}

/// Lets the shared wall middleware reach this boundary's metrics registry.
impl<S: PhenotypeStore + Send + Sync + 'static> WallState for AppState<S> {
    fn wall_metrics(&self) -> Arc<Metrics> {
        self.metrics.clone()
    }
}

impl<S: PhenotypeStore> AppState<S> {
    pub fn new(auth: AuthContext, cell: PhenotypeCell<S>) -> Arc<Self> {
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
            PhenotypeCell::new(dev_activation(), MemoryStore::default()),
        )
    }
}

impl AppState<bij_cell_phenotype::PostgresPhenotypeStore> {
    pub fn postgres(pool: sqlx::PgPool, auth: AuthContext) -> Arc<Self> {
        Arc::new(Self {
            cell: tokio::sync::Mutex::new(PhenotypeCell::new(
                dev_activation(),
                bij_cell_phenotype::PostgresPhenotypeStore::new(pool),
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

impl StoreReady for bij_cell_phenotype::PostgresPhenotypeStore {
    async fn store_ready(&self) -> bool {
        self.ping().await
    }
}

pub fn app<S: PhenotypeStore + StoreReady + Send + Sync + 'static>(
    state: Arc<AppState<S>>,
) -> Router {
    let routes = Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/metrics", get(metrics))
        .route("/api/v2/phenotype/units", get(list_units).post(create_unit))
        .route(
            "/api/v2/phenotype/units/by-code/{code}",
            get(get_unit_by_code),
        )
        .route("/api/v2/phenotype/units/{public_id}", get(get_unit))
        .route(
            "/api/v2/phenotype/observations",
            get(list_observations).post(create_observation),
        )
        .route(
            "/api/v2/phenotype/observations/by-code/{code}",
            get(get_observation_by_code),
        )
        .route(
            "/api/v2/phenotype/observations/{public_id}",
            get(get_observation),
        );
    with_wall(routes, state.clone(), PHENOTYPE_MAX_BODY_BYTES).with_state(state)
}

async fn health() -> Json<serde_json::Value> {
    health_json(CELL_TYPE_ID, false)
}

async fn ready<S: PhenotypeStore + StoreReady + Send + Sync + 'static>(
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

async fn metrics<S: PhenotypeStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
) -> String {
    state.metrics.render()
}

// ---------------------------------------------------------------------------
// Request/response bodies. Field names are the frozen contract: camelCase,
// cell-owned shapes, never BrAPI-shaped.
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateUnitBody {
    code: String,
    name: String,
    level: Option<String>,
    germplasm_ref: Option<String>,
    study_ref: Option<String>,
    idempotency_key: String,
    public_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateObservationBody {
    code: String,
    variable_ref: String,
    unit_ref: String,
    value: String,
    observed_at: Option<String>,
    idempotency_key: String,
    public_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListQuery {
    search: Option<String>,
    unit_code: Option<String>,
    variable_ref: Option<String>,
    study_ref: Option<String>,
    page: Option<u64>,
    page_size: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct UnitView {
    public_id: String,
    code: String,
    name: String,
    level: Option<String>,
    germplasm_ref: Option<String>,
    study_ref: Option<String>,
    replayed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ObservationView {
    public_id: String,
    code: String,
    variable_ref: String,
    unit_ref: String,
    value: String,
    observed_at: Option<String>,
    replayed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RecordListView<T: Serialize> {
    data: Vec<T>,
    pagination: bij_gateway::PaginationView,
}

// ---------------------------------------------------------------------------
// Handlers.
// ---------------------------------------------------------------------------

fn parse_public_id(body: &Option<String>) -> Result<PublicId, Denial> {
    match body {
        Some(value) => PublicId::parse(value),
        None => Ok(PublicId::new_uuid7()),
    }
}

fn check_write_budget<S: PhenotypeStore>(
    state: &Arc<AppState<S>>,
    request: &RequestContext,
) -> Result<(), GatewayError> {
    if !charge_write_budget(&state.rate_limiter, request, bij_gateway::real_now_secs()) {
        return Err(GatewayError::RateLimited);
    }
    Ok(())
}

async fn create_unit<S: PhenotypeStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<CreateUnitBody>,
) -> Result<Json<UnitView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, WRITE_SCOPE).await?;
    check_write_budget(&state, &request)?;
    let command = UnitRegister::parse(
        parse_public_id(&body.public_id)?,
        body.code,
        body.name,
        body.level,
        body.germplasm_ref,
        body.study_ref,
        IdempotencyKey::parse(body.idempotency_key)?,
    )?;
    let mut cell = state.cell.lock().await;
    let outcome = cell.register_unit(&request, command).await?;
    Ok(Json(match outcome {
        RegisterOutcome::Applied(entry) => unit_view(entry, false),
        RegisterOutcome::Replayed(entry) => unit_view(entry, true),
    }))
}

async fn list_units<S: PhenotypeStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<RecordListView<UnitView>>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    // `studyRef` passes through verbatim like the sibling opaque `variableRef`
    // filter: exact match on the stored ref, never resolved, never validated.
    let filter = bij_cell_phenotype::RecordFilter {
        search: query.search,
        study_ref: query.study_ref,
    };
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(PHENOTYPE_DEFAULT_PAGE_SIZE);
    let cell = state.cell.lock().await;
    let result = cell
        .read_unit_page(&request, &filter, page, page_size)
        .await?;
    Ok(Json(RecordListView {
        data: result
            .entries
            .into_iter()
            .map(|entry| unit_view(entry, false))
            .collect(),
        pagination: bij_gateway::PaginationView::new(page, page_size, result.total),
    }))
}

async fn get_unit<S: PhenotypeStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(public_id): Path<String>,
) -> Result<Json<UnitView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let public_id = PublicId::parse(&public_id)?;
    let cell = state.cell.lock().await;
    match cell.read_unit(&request, public_id).await? {
        Some(entry) => Ok(Json(unit_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

async fn get_unit_by_code<S: PhenotypeStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Json<UnitView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let code = RecordCode::parse(code)?;
    let cell = state.cell.lock().await;
    match cell.read_unit_by_code(&request, &code).await? {
        Some(entry) => Ok(Json(unit_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

fn unit_view(entry: bij_cell_phenotype::UnitEntry, replayed: bool) -> UnitView {
    UnitView {
        public_id: entry.public_id.to_string(),
        code: entry.code.to_string(),
        name: entry.name,
        level: entry.level,
        germplasm_ref: entry.germplasm_ref.map(|id| id.to_string()),
        study_ref: entry.study_ref.map(|id| id.to_string()),
        replayed,
    }
}

async fn create_observation<S: PhenotypeStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<CreateObservationBody>,
) -> Result<Json<ObservationView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, WRITE_SCOPE).await?;
    check_write_budget(&state, &request)?;
    let command = ObservationRegister::parse(
        parse_public_id(&body.public_id)?,
        body.code,
        body.variable_ref,
        body.unit_ref,
        body.value,
        body.observed_at,
        IdempotencyKey::parse(body.idempotency_key)?,
    )?;
    let mut cell = state.cell.lock().await;
    let outcome = cell.register_observation(&request, command).await?;
    Ok(Json(match outcome {
        RegisterOutcome::Applied(entry) => observation_view(entry, false),
        RegisterOutcome::Replayed(entry) => observation_view(entry, true),
    }))
}

async fn list_observations<S: PhenotypeStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<RecordListView<ObservationView>>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let filter = bij_cell_phenotype::ObservationFilter {
        search: query.search,
        unit_code: query.unit_code,
        variable_ref: query.variable_ref,
    };
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(PHENOTYPE_DEFAULT_PAGE_SIZE);
    let cell = state.cell.lock().await;
    let result = cell
        .read_observation_page(&request, &filter, page, page_size)
        .await?;
    Ok(Json(RecordListView {
        data: result
            .entries
            .into_iter()
            .map(|entry| observation_view(entry, false))
            .collect(),
        pagination: bij_gateway::PaginationView::new(page, page_size, result.total),
    }))
}

async fn get_observation<S: PhenotypeStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(public_id): Path<String>,
) -> Result<Json<ObservationView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let public_id = PublicId::parse(&public_id)?;
    let cell = state.cell.lock().await;
    match cell.read_observation(&request, public_id).await? {
        Some(entry) => Ok(Json(observation_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

async fn get_observation_by_code<S: PhenotypeStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Json<ObservationView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let code = RecordCode::parse(code)?;
    let cell = state.cell.lock().await;
    match cell.read_observation_by_code(&request, &code).await? {
        Some(entry) => Ok(Json(observation_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

fn observation_view(
    entry: bij_cell_phenotype::ObservationEntry,
    replayed: bool,
) -> ObservationView {
    ObservationView {
        public_id: entry.public_id.to_string(),
        code: entry.code.to_string(),
        variable_ref: entry.variable_ref.to_string(),
        unit_ref: entry.unit_ref.to_string(),
        value: entry.value,
        observed_at: entry.observed_at,
        replayed,
    }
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
                "no phenotype record with that id exists for this tenant".to_owned(),
            ),
            Self::RateLimited => (
                StatusCode::TOO_MANY_REQUESTS,
                "rate_limited",
                "registration rate budget exhausted; retry in the next window".to_owned(),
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

    fn unit_body(key: &str, code: &str) -> String {
        format!(
            r#"{{"code":"{code}","name":"Northwest plot 12","level":"plot","idempotencyKey":"{key}"}}"#
        )
    }

    async fn body_json(response: Response) -> serde_json::Value {
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn register_unit(app: &Router, tag: &str) -> String {
        body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/phenotype/units",
                    &unit_body(&format!("{tag}-u-01"), "PLOT-12"),
                ))
                .await
                .unwrap(),
        )
        .await["publicId"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    fn observation_body(key: &str, code: &str, variable_ref: &str, unit_ref: &str) -> String {
        format!(
            r#"{{"code":"{code}","variableRef":"{variable_ref}","unitRef":"{unit_ref}","value":"12.5","observedAt":"2024-06-15T08:30:00Z","idempotencyKey":"{key}"}}"#
        )
    }

    #[tokio::test]
    async fn accepted_unit_registration_returns_view() {
        let app = app(AppState::dev());
        let response = app
            .oneshot(post(
                "/api/v2/phenotype/units",
                &unit_body("accept-key-01", "PLOT-12"),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(body["code"], "PLOT-12");
        assert_eq!(body["level"], "plot");
        assert_eq!(body["replayed"], false);
    }

    #[tokio::test]
    async fn accepted_chain_returns_views_with_byte_identical_value() {
        let app = app(AppState::dev());
        let unit_id = register_unit(&app, "chain").await;
        let variable_ref = "01999999-0000-7000-8000-000000000001";
        let response = app
            .clone()
            .oneshot(post(
                "/api/v2/phenotype/observations",
                &observation_body("obs-000001", "OBS-1", variable_ref, &unit_id),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(body["code"], "OBS-1");
        assert_eq!(body["value"], "12.5");
        assert_eq!(body["observedAt"], "2024-06-15T08:30:00Z");
        assert_eq!(body["replayed"], false);
    }

    #[tokio::test]
    async fn identical_replay_returns_same_public_id() {
        let app = app(AppState::dev());
        let first = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/phenotype/units",
                    &unit_body("replay-key-01", "PLOT-12"),
                ))
                .await
                .unwrap(),
        )
        .await;
        let second = app
            .oneshot(post(
                "/api/v2/phenotype/units",
                &unit_body("replay-key-01", "PLOT-12"),
            ))
            .await
            .unwrap();
        assert_eq!(second.status(), StatusCode::OK);
        let second = body_json(second).await;
        assert_eq!(second["publicId"], first["publicId"]);
        assert_eq!(second["replayed"], true);
    }

    #[tokio::test]
    async fn conflicting_payload_same_key_is_409() {
        let app = app(AppState::dev());
        app.clone()
            .oneshot(post(
                "/api/v2/phenotype/units",
                &unit_body("conflict-key-01", "PLOT-12"),
            ))
            .await
            .unwrap();
        let conflicting =
            r#"{"code":"PLOT-12","name":"Southeast plot 3","idempotencyKey":"conflict-key-01"}"#;
        let response = app
            .oneshot(post("/api/v2/phenotype/units", conflicting))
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
                "/api/v2/phenotype/units",
                &unit_body("dup-key-0001", "PLOT-12"),
            ))
            .await
            .unwrap();
        let duplicate =
            r#"{"code":"PLOT-12","name":"Northwest plot 12","idempotencyKey":"dup-key-0002"}"#;
        let response = app
            .oneshot(post("/api/v2/phenotype/units", duplicate))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let body = body_json(response).await;
        assert_eq!(body["error"]["code"], "invalid_input");
    }

    #[tokio::test]
    async fn bad_record_fields_are_422() {
        let app = app(AppState::dev());
        for (uri, body) in [
            (
                "/api/v2/phenotype/units",
                r#"{"code":"","name":"Plot","idempotencyKey":"bad-key-0001"}"#,
            ),
            (
                "/api/v2/phenotype/observations",
                r#"{"code":"OBS-1","variableRef":"not-a-uuid","unitRef":"01999999-0000-7000-8000-000000000001","value":"1","idempotencyKey":"bad-key-0002"}"#,
            ),
            (
                "/api/v2/phenotype/observations",
                r#"{"code":"OBS-1","variableRef":"01999999-0000-7000-8000-000000000001","unitRef":"01999999-0000-7000-8000-000000000001","value":"","idempotencyKey":"bad-key-0003"}"#,
            ),
            (
                "/api/v2/phenotype/observations",
                r#"{"code":"OBS-1","variableRef":"01999999-0000-7000-8000-000000000001","unitRef":"01999999-0000-7000-8000-000000000001","value":"1","observedAt":"tomorrow","idempotencyKey":"bad-key-0004"}"#,
            ),
        ] {
            let response = app.clone().oneshot(post(uri, body)).await.unwrap();
            assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        }
    }

    #[tokio::test]
    async fn observation_with_missing_unit_is_denied() {
        let app = app(AppState::dev());
        let missing = "01999999-0000-7000-8000-000000000000";
        let variable = "01999999-0000-7000-8000-000000000001";
        let body = format!(
            r#"{{"code":"OBS-X","variableRef":"{variable}","unitRef":"{missing}","value":"1","idempotencyKey":"miss-key-0001"}}"#
        );
        let response = app
            .oneshot(post("/api/v2/phenotype/observations", &body))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn detail_and_by_code_reads() {
        let app = app(AppState::dev());
        let created = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/phenotype/units",
                    &unit_body("read-key-0001", "PLOT-12"),
                ))
                .await
                .unwrap(),
        )
        .await;
        let public_id = created["publicId"].as_str().unwrap();

        let detail = app
            .clone()
            .oneshot(get(&format!("/api/v2/phenotype/units/{public_id}")))
            .await
            .unwrap();
        assert_eq!(detail.status(), StatusCode::OK);

        let by_code = app
            .clone()
            .oneshot(get("/api/v2/phenotype/units/by-code/PLOT-12"))
            .await
            .unwrap();
        assert_eq!(by_code.status(), StatusCode::OK);
        let by_code = body_json(by_code).await;
        assert_eq!(by_code["publicId"], public_id);

        let missing = app
            .clone()
            .oneshot(get(
                "/api/v2/phenotype/units/01999999-0000-7000-8000-000000000000",
            ))
            .await
            .unwrap();
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);

        let missing_code = app
            .oneshot(get("/api/v2/phenotype/units/by-code/NOPE"))
            .await
            .unwrap();
        assert_eq!(missing_code.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn unit_list_filters_by_study_ref_exact() {
        let app = app(AppState::dev());
        // One unit carrying a study ref, one without.
        let study = "01999999-0000-7000-8000-0000000000a1";
        let with_study = format!(
            r#"{{"code":"PLOT-S1","name":"Study plot","idempotencyKey":"studyf-key-0001","studyRef":"{study}"}}"#
        );
        let created = body_json(
            app.clone()
                .oneshot(post("/api/v2/phenotype/units", &with_study))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(created["code"], "PLOT-S1");
        app.clone()
            .oneshot(post(
                "/api/v2/phenotype/units",
                &unit_body("studyf-key-0002", "PLOT-S2"),
            ))
            .await
            .unwrap();

        // Exact match returns only the scoped unit.
        let filtered = app
            .clone()
            .oneshot(get(&format!("/api/v2/phenotype/units?studyRef={study}")))
            .await
            .unwrap();
        assert_eq!(filtered.status(), StatusCode::OK);
        let body = body_json(filtered).await;
        assert_eq!(body["pagination"]["total"], 1);
        assert_eq!(body["data"][0]["code"], "PLOT-S1");

        // Unknown or malformed refs match nothing with 200, never 422: the
        // filter is raw passthrough over the stored opaque ref.
        for query in [
            "/api/v2/phenotype/units?studyRef=01999999-0000-7000-8000-000000000099".to_owned(),
            "/api/v2/phenotype/units?studyRef=not-a-uuid".to_owned(),
        ] {
            let response = app.clone().oneshot(get(&query)).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let body = body_json(response).await;
            assert_eq!(body["pagination"]["total"], 0);
        }

        // Combined with the literal search.
        let combined = app
            .oneshot(get(&format!(
                "/api/v2/phenotype/units?search=PLOT-&studyRef={study}"
            )))
            .await
            .unwrap();
        assert_eq!(combined.status(), StatusCode::OK);
        let body = body_json(combined).await;
        assert_eq!(body["pagination"]["total"], 1);
    }

    #[tokio::test]
    async fn observation_list_filters_by_unit_and_variable() {
        let app = app(AppState::dev());
        let unit_a = register_unit(&app, "unitfa").await;
        let unit_b = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/phenotype/units",
                    &unit_body("unit-fb-0001", "PLOT-13"),
                ))
                .await
                .unwrap(),
        )
        .await["publicId"]
            .as_str()
            .unwrap()
            .to_owned();
        let variable_a = "01999999-0000-7000-8000-0000000000a1";
        let variable_b = "01999999-0000-7000-8000-0000000000b2";
        app.clone()
            .oneshot(post(
                "/api/v2/phenotype/observations",
                &observation_body("obs-fa-0001", "OBS-A", variable_a, &unit_a),
            ))
            .await
            .unwrap();
        app.clone()
            .oneshot(post(
                "/api/v2/phenotype/observations",
                &observation_body("obs-fb-0001", "OBS-B", variable_b, &unit_b),
            ))
            .await
            .unwrap();

        let by_unit = app
            .clone()
            .oneshot(get("/api/v2/phenotype/observations?unitCode=PLOT-13"))
            .await
            .unwrap();
        assert_eq!(by_unit.status(), StatusCode::OK);
        let body = body_json(by_unit).await;
        assert_eq!(body["pagination"]["total"], 1);
        assert_eq!(body["data"][0]["code"], "OBS-B");

        let by_variable = app
            .oneshot(get(&format!(
                "/api/v2/phenotype/observations?variableRef={variable_a}"
            )))
            .await
            .unwrap();
        assert_eq!(by_variable.status(), StatusCode::OK);
        let body = body_json(by_variable).await;
        assert_eq!(body["pagination"]["total"], 1);
        assert_eq!(body["data"][0]["code"], "OBS-A");
    }

    #[tokio::test]
    async fn missing_identity_fails_closed() {
        let app = app(AppState::dev());
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/phenotype/units")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"code":"PLOT-12","name":"Plot","idempotencyKey":"noid-key-0001"}"#,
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
                    .uri("/api/v2/phenotype/units")
                    .header("content-type", "application/json")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(Body::from(vec![b'x'; PHENOTYPE_MAX_BODY_BYTES + 1]))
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
                    "/api/v2/phenotype/units",
                    &unit_body(&format!("rate-key-{index:03}"), &format!("RATE-{index:03}")),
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
        assert_eq!(body["cellType"], "cell_type.phenotype_observation");

        let ready = app.clone().oneshot(get("/ready")).await.unwrap();
        assert_eq!(ready.status(), StatusCode::OK);

        let metrics = app.oneshot(get("/metrics")).await.unwrap();
        assert_eq!(metrics.status(), StatusCode::OK);
    }
}
