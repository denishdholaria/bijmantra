//! L6 HTTP wall for the ontology vocabulary cell.
//!
//! ## Purpose
//! Translate REST/JSON into ontology-cell registrations and reads. Identity
//! is verified at this wall (OIDC token, or development headers only under
//! the enabled development profile). Shared wall utilities
//! (correlation/metrics middleware, denial envelope) come from `bij-gateway`.
//!
//! ## Non-responsibilities
//! Vocabulary data lives in the cell's store, never here. No cross-cell
//! database access, no ontology resolution, no observation values, no event
//! publication. Unverifiable identity fails closed.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use bij_cell_ontology::{
    CELL_TYPE_ID, MemoryStore, MethodRegister, ONTOLOGY_CAPABILITY, ONTOLOGY_READ_PERMISSION,
    ONTOLOGY_WRITE_PERMISSION, OntologyCell, OntologyStore, PublicId, RegisterOutcome,
    ScaleRegister, TermCode, TraitRegister, VariableRegister,
};
use bij_gateway::{
    AuthContext, Metrics, RateLimiter, RequestScope, WallState, charge_write_budget, denial_status,
    health_json, ready_json, request_from_headers, wall, with_wall,
};
use bij_kernel::{Activation, Denial, IdempotencyKey, InstanceId, RequestContext};
use serde::{Deserialize, Serialize};

/// Frozen public route surface of this boundary (OpenAPI drift-tested).
pub const ONTOLOGY_PUBLIC_ROUTES: &[(&str, &str)] = &[
    ("GET", "/health"),
    ("GET", "/ready"),
    ("GET", "/metrics"),
    ("POST", "/api/v2/ontology/traits"),
    ("GET", "/api/v2/ontology/traits"),
    ("GET", "/api/v2/ontology/traits/by-code/{code}"),
    ("GET", "/api/v2/ontology/traits/{publicId}"),
    ("POST", "/api/v2/ontology/scales"),
    ("GET", "/api/v2/ontology/scales"),
    ("GET", "/api/v2/ontology/scales/by-code/{code}"),
    ("GET", "/api/v2/ontology/scales/{publicId}"),
    ("POST", "/api/v2/ontology/methods"),
    ("GET", "/api/v2/ontology/methods"),
    ("GET", "/api/v2/ontology/methods/by-code/{code}"),
    ("GET", "/api/v2/ontology/methods/{publicId}"),
    ("POST", "/api/v2/ontology/variables"),
    ("GET", "/api/v2/ontology/variables"),
    ("GET", "/api/v2/ontology/variables/by-code/{code}"),
    ("GET", "/api/v2/ontology/variables/{publicId}"),
];

/// Documented request body limit at this boundary.
pub const ONTOLOGY_MAX_BODY_BYTES: usize = 16 * 1024;

/// Documented default page size; the cell clamps larger requests.
pub const ONTOLOGY_DEFAULT_PAGE_SIZE: u64 = 50;

pub struct AppState<S: OntologyStore> {
    pub cell: tokio::sync::Mutex<OntologyCell<S>>,
    pub auth: AuthContext,
    pub metrics: Arc<Metrics>,
    pub rate_limiter: Arc<RateLimiter>,
}

/// The two admission scopes this boundary uses. The capability and the
/// permission strings are the cell's own; the request assembly, identity
/// resolution, and clock read are the shared shell's.
const READ_SCOPE: RequestScope =
    RequestScope::new(ONTOLOGY_CAPABILITY, ONTOLOGY_READ_PERMISSION, 1);
const WRITE_SCOPE: RequestScope =
    RequestScope::new(ONTOLOGY_CAPABILITY, ONTOLOGY_WRITE_PERMISSION, 1);

/// Short cell name, used to derive the development fixture instance id.
const ONTOLOGY_CELL: &str = "ontology";

/// The development fixture instance, from the shared identity module.
pub fn dev_instance_id() -> InstanceId {
    bij_gateway::dev::dev_instance_id(ONTOLOGY_CELL)
}

/// Development activation from the shared module: the fixture placement
/// plus any tenants an operator declared in the environment.
pub fn dev_activation() -> Activation {
    bij_gateway::dev::configured_dev_activation(CELL_TYPE_ID, dev_instance_id(), ONTOLOGY_CAPABILITY)
}

/// Lets the shared wall middleware reach this boundary's metrics registry.
impl<S: OntologyStore + Send + Sync + 'static> WallState for AppState<S> {
    fn wall_metrics(&self) -> Arc<Metrics> {
        self.metrics.clone()
    }
}

impl<S: OntologyStore> AppState<S> {
    pub fn new(auth: AuthContext, cell: OntologyCell<S>) -> Arc<Self> {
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
            OntologyCell::new(dev_activation(), MemoryStore::default()),
        )
    }
}

impl AppState<bij_cell_ontology::PostgresOntologyStore> {
    pub fn postgres(pool: sqlx::PgPool, auth: AuthContext) -> Arc<Self> {
        Arc::new(Self {
            cell: tokio::sync::Mutex::new(OntologyCell::new(
                dev_activation(),
                bij_cell_ontology::PostgresOntologyStore::new(pool),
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

impl StoreReady for bij_cell_ontology::PostgresOntologyStore {
    async fn store_ready(&self) -> bool {
        self.ping().await
    }
}

pub fn app<S: OntologyStore + StoreReady + Send + Sync + 'static>(
    state: Arc<AppState<S>>,
) -> Router {
    let routes = Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/metrics", get(metrics))
        .route(
            "/api/v2/ontology/traits",
            get(list_traits).post(create_trait),
        )
        .route(
            "/api/v2/ontology/traits/by-code/{code}",
            get(get_trait_by_code),
        )
        .route("/api/v2/ontology/traits/{public_id}", get(get_trait))
        .route(
            "/api/v2/ontology/scales",
            get(list_scales).post(create_scale),
        )
        .route(
            "/api/v2/ontology/scales/by-code/{code}",
            get(get_scale_by_code),
        )
        .route("/api/v2/ontology/scales/{public_id}", get(get_scale))
        .route(
            "/api/v2/ontology/methods",
            get(list_methods).post(create_method),
        )
        .route(
            "/api/v2/ontology/methods/by-code/{code}",
            get(get_method_by_code),
        )
        .route("/api/v2/ontology/methods/{public_id}", get(get_method))
        .route(
            "/api/v2/ontology/variables",
            get(list_variables).post(create_variable),
        )
        .route(
            "/api/v2/ontology/variables/by-code/{code}",
            get(get_variable_by_code),
        )
        .route("/api/v2/ontology/variables/{public_id}", get(get_variable));
    with_wall(routes, state.clone(), ONTOLOGY_MAX_BODY_BYTES).with_state(state)
}

async fn health() -> Json<serde_json::Value> {
    health_json(CELL_TYPE_ID, false)
}

async fn ready<S: OntologyStore + StoreReady + Send + Sync + 'static>(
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

async fn metrics<S: OntologyStore + Send + Sync + 'static>(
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
struct CreateTraitBody {
    code: String,
    name: String,
    trait_class: String,
    description: Option<String>,
    ontology_refs: Option<Vec<String>>,
    idempotency_key: String,
    public_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateScaleBody {
    code: String,
    name: String,
    datatype: String,
    decimal_places: Option<i64>,
    valid_values: Option<Vec<String>>,
    unit: Option<String>,
    idempotency_key: String,
    public_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateMethodBody {
    code: String,
    name: String,
    method_class: String,
    description: Option<String>,
    formula: Option<String>,
    idempotency_key: String,
    public_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateVariableBody {
    code: String,
    name: String,
    trait_id: String,
    method_id: String,
    scale_id: String,
    growth_stage: Option<String>,
    status: Option<String>,
    idempotency_key: String,
    public_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListQuery {
    search: Option<String>,
    trait_code: Option<String>,
    page: Option<u64>,
    page_size: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct TraitView {
    public_id: String,
    code: String,
    name: String,
    trait_class: String,
    description: Option<String>,
    ontology_refs: Vec<String>,
    replayed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScaleView {
    public_id: String,
    code: String,
    name: String,
    datatype: String,
    decimal_places: Option<i64>,
    valid_values: Vec<String>,
    unit: Option<String>,
    replayed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MethodView {
    public_id: String,
    code: String,
    name: String,
    method_class: String,
    description: Option<String>,
    formula: Option<String>,
    replayed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct VariableView {
    public_id: String,
    code: String,
    name: String,
    trait_id: String,
    method_id: String,
    scale_id: String,
    growth_stage: Option<String>,
    status: String,
    replayed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct TermListView<T: Serialize> {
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

fn check_write_budget<S: OntologyStore>(
    state: &Arc<AppState<S>>,
    request: &RequestContext,
) -> Result<(), GatewayError> {
    if !charge_write_budget(&state.rate_limiter, request, bij_gateway::real_now_secs()) {
        return Err(GatewayError::RateLimited);
    }
    Ok(())
}

async fn create_trait<S: OntologyStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<CreateTraitBody>,
) -> Result<Json<TraitView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, WRITE_SCOPE).await?;
    check_write_budget(&state, &request)?;
    let command = TraitRegister::parse(
        parse_public_id(&body.public_id)?,
        body.code,
        body.name,
        body.trait_class,
        body.description,
        body.ontology_refs.unwrap_or_default(),
        IdempotencyKey::parse(body.idempotency_key)?,
    )?;
    let mut cell = state.cell.lock().await;
    let outcome = cell.register_trait(&request, command).await?;
    Ok(Json(match outcome {
        RegisterOutcome::Applied(entry) => trait_view(entry, false),
        RegisterOutcome::Replayed(entry) => trait_view(entry, true),
    }))
}

async fn list_traits<S: OntologyStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<TermListView<TraitView>>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let filter = bij_cell_ontology::TermFilter {
        search: query.search,
    };
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(ONTOLOGY_DEFAULT_PAGE_SIZE);
    let cell = state.cell.lock().await;
    let result = cell
        .read_trait_page(&request, &filter, page, page_size)
        .await?;
    Ok(Json(TermListView {
        data: result
            .entries
            .into_iter()
            .map(|entry| trait_view(entry, false))
            .collect(),
        pagination: bij_gateway::PaginationView::new(page, page_size, result.total),
    }))
}

async fn get_trait<S: OntologyStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(public_id): Path<String>,
) -> Result<Json<TraitView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let public_id = PublicId::parse(&public_id)?;
    let cell = state.cell.lock().await;
    match cell.read_trait(&request, public_id).await? {
        Some(entry) => Ok(Json(trait_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

async fn get_trait_by_code<S: OntologyStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Json<TraitView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let code = TermCode::parse(code)?;
    let cell = state.cell.lock().await;
    match cell.read_trait_by_code(&request, &code).await? {
        Some(entry) => Ok(Json(trait_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

fn trait_view(entry: bij_cell_ontology::TraitEntry, replayed: bool) -> TraitView {
    TraitView {
        public_id: entry.public_id.to_string(),
        code: entry.code.to_string(),
        name: entry.name,
        trait_class: entry.trait_class,
        description: entry.description,
        ontology_refs: entry.ontology_refs,
        replayed,
    }
}

async fn create_scale<S: OntologyStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<CreateScaleBody>,
) -> Result<Json<ScaleView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, WRITE_SCOPE).await?;
    check_write_budget(&state, &request)?;
    let command = ScaleRegister::parse(
        parse_public_id(&body.public_id)?,
        body.code,
        body.name,
        body.datatype,
        body.decimal_places,
        body.valid_values,
        body.unit,
        IdempotencyKey::parse(body.idempotency_key)?,
    )?;
    let mut cell = state.cell.lock().await;
    let outcome = cell.register_scale(&request, command).await?;
    Ok(Json(match outcome {
        RegisterOutcome::Applied(entry) => scale_view(entry, false),
        RegisterOutcome::Replayed(entry) => scale_view(entry, true),
    }))
}

async fn list_scales<S: OntologyStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<TermListView<ScaleView>>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let filter = bij_cell_ontology::TermFilter {
        search: query.search,
    };
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(ONTOLOGY_DEFAULT_PAGE_SIZE);
    let cell = state.cell.lock().await;
    let result = cell
        .read_scale_page(&request, &filter, page, page_size)
        .await?;
    Ok(Json(TermListView {
        data: result
            .entries
            .into_iter()
            .map(|entry| scale_view(entry, false))
            .collect(),
        pagination: bij_gateway::PaginationView::new(page, page_size, result.total),
    }))
}

async fn get_scale<S: OntologyStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(public_id): Path<String>,
) -> Result<Json<ScaleView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let public_id = PublicId::parse(&public_id)?;
    let cell = state.cell.lock().await;
    match cell.read_scale(&request, public_id).await? {
        Some(entry) => Ok(Json(scale_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

async fn get_scale_by_code<S: OntologyStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Json<ScaleView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let code = TermCode::parse(code)?;
    let cell = state.cell.lock().await;
    match cell.read_scale_by_code(&request, &code).await? {
        Some(entry) => Ok(Json(scale_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

fn scale_view(entry: bij_cell_ontology::ScaleEntry, replayed: bool) -> ScaleView {
    ScaleView {
        public_id: entry.public_id.to_string(),
        code: entry.code.to_string(),
        name: entry.name,
        datatype: entry.datatype,
        decimal_places: entry.decimal_places,
        valid_values: entry.valid_values,
        unit: entry.unit,
        replayed,
    }
}

async fn create_method<S: OntologyStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<CreateMethodBody>,
) -> Result<Json<MethodView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, WRITE_SCOPE).await?;
    check_write_budget(&state, &request)?;
    let command = MethodRegister::parse(
        parse_public_id(&body.public_id)?,
        body.code,
        body.name,
        body.method_class,
        body.description,
        body.formula,
        IdempotencyKey::parse(body.idempotency_key)?,
    )?;
    let mut cell = state.cell.lock().await;
    let outcome = cell.register_method(&request, command).await?;
    Ok(Json(match outcome {
        RegisterOutcome::Applied(entry) => method_view(entry, false),
        RegisterOutcome::Replayed(entry) => method_view(entry, true),
    }))
}

async fn list_methods<S: OntologyStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<TermListView<MethodView>>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let filter = bij_cell_ontology::TermFilter {
        search: query.search,
    };
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(ONTOLOGY_DEFAULT_PAGE_SIZE);
    let cell = state.cell.lock().await;
    let result = cell
        .read_method_page(&request, &filter, page, page_size)
        .await?;
    Ok(Json(TermListView {
        data: result
            .entries
            .into_iter()
            .map(|entry| method_view(entry, false))
            .collect(),
        pagination: bij_gateway::PaginationView::new(page, page_size, result.total),
    }))
}

async fn get_method<S: OntologyStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(public_id): Path<String>,
) -> Result<Json<MethodView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let public_id = PublicId::parse(&public_id)?;
    let cell = state.cell.lock().await;
    match cell.read_method(&request, public_id).await? {
        Some(entry) => Ok(Json(method_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

async fn get_method_by_code<S: OntologyStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Json<MethodView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let code = TermCode::parse(code)?;
    let cell = state.cell.lock().await;
    match cell.read_method_by_code(&request, &code).await? {
        Some(entry) => Ok(Json(method_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

fn method_view(entry: bij_cell_ontology::MethodEntry, replayed: bool) -> MethodView {
    MethodView {
        public_id: entry.public_id.to_string(),
        code: entry.code.to_string(),
        name: entry.name,
        method_class: entry.method_class,
        description: entry.description,
        formula: entry.formula,
        replayed,
    }
}

async fn create_variable<S: OntologyStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<CreateVariableBody>,
) -> Result<Json<VariableView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, WRITE_SCOPE).await?;
    check_write_budget(&state, &request)?;
    let command = VariableRegister::parse(
        parse_public_id(&body.public_id)?,
        body.code,
        body.name,
        PublicId::parse(&body.trait_id)?,
        PublicId::parse(&body.method_id)?,
        PublicId::parse(&body.scale_id)?,
        body.growth_stage,
        body.status,
        IdempotencyKey::parse(body.idempotency_key)?,
    )?;
    let mut cell = state.cell.lock().await;
    let outcome = cell.register_variable(&request, command).await?;
    Ok(Json(match outcome {
        RegisterOutcome::Applied(entry) => variable_view(entry, false),
        RegisterOutcome::Replayed(entry) => variable_view(entry, true),
    }))
}

async fn list_variables<S: OntologyStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<TermListView<VariableView>>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let filter = bij_cell_ontology::VariableFilter {
        search: query.search,
        trait_code: query.trait_code,
    };
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(ONTOLOGY_DEFAULT_PAGE_SIZE);
    let cell = state.cell.lock().await;
    let result = cell
        .read_variable_page(&request, &filter, page, page_size)
        .await?;
    Ok(Json(TermListView {
        data: result
            .entries
            .into_iter()
            .map(|entry| variable_view(entry, false))
            .collect(),
        pagination: bij_gateway::PaginationView::new(page, page_size, result.total),
    }))
}

async fn get_variable<S: OntologyStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(public_id): Path<String>,
) -> Result<Json<VariableView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let public_id = PublicId::parse(&public_id)?;
    let cell = state.cell.lock().await;
    match cell.read_variable(&request, public_id).await? {
        Some(entry) => Ok(Json(variable_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

async fn get_variable_by_code<S: OntologyStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Json<VariableView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let code = TermCode::parse(code)?;
    let cell = state.cell.lock().await;
    match cell.read_variable_by_code(&request, &code).await? {
        Some(entry) => Ok(Json(variable_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

fn variable_view(entry: bij_cell_ontology::VariableEntry, replayed: bool) -> VariableView {
    VariableView {
        public_id: entry.public_id.to_string(),
        code: entry.code.to_string(),
        name: entry.name,
        trait_id: entry.trait_id.to_string(),
        method_id: entry.method_id.to_string(),
        scale_id: entry.scale_id.to_string(),
        growth_stage: entry.growth_stage,
        status: entry.status,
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
                "no vocabulary term with that id exists for this tenant".to_owned(),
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

    fn trait_body(key: &str, code: &str) -> String {
        format!(
            r#"{{"code":"{code}","name":"Plant height","traitClass":"Morphological","ontologyRefs":["CO_334:000001"],"idempotencyKey":"{key}"}}"#
        )
    }

    async fn body_json(response: Response) -> serde_json::Value {
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn register_components(app: &Router, tag: &str) -> (String, String, String) {
        let trait_created = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/ontology/traits",
                    &trait_body(&format!("{tag}-t-01"), "PH"),
                ))
                .await
                .unwrap(),
        )
        .await;
        let method_created = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/ontology/methods",
                    &format!(
                        r#"{{"code":"TAPE","name":"Measuring tape","methodClass":"Measurement","idempotencyKey":"{tag}-m-01"}}"#
                    ),
                ))
                .await
                .unwrap(),
        )
        .await;
        let scale_created = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/ontology/scales",
                    &format!(
                        r#"{{"code":"CM","name":"Centimetres","datatype":"numeric","decimalPlaces":2,"unit":"cm","idempotencyKey":"{tag}-s-01"}}"#
                    ),
                ))
                .await
                .unwrap(),
        )
        .await;
        (
            trait_created["publicId"].as_str().unwrap().to_owned(),
            method_created["publicId"].as_str().unwrap().to_owned(),
            scale_created["publicId"].as_str().unwrap().to_owned(),
        )
    }

    fn variable_body(
        key: &str,
        code: &str,
        trait_id: &str,
        method_id: &str,
        scale_id: &str,
    ) -> String {
        format!(
            r#"{{"code":"{code}","name":"Plant height in cm by tape","traitId":"{trait_id}","methodId":"{method_id}","scaleId":"{scale_id}","idempotencyKey":"{key}"}}"#
        )
    }

    #[tokio::test]
    async fn accepted_trait_registration_returns_view() {
        let app = app(AppState::dev());
        let response = app
            .oneshot(post(
                "/api/v2/ontology/traits",
                &trait_body("accept-key-01", "PH"),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(body["code"], "PH");
        assert_eq!(body["traitClass"], "Morphological");
        assert_eq!(body["replayed"], false);
    }

    #[tokio::test]
    async fn identical_replay_returns_same_public_id() {
        let app = app(AppState::dev());
        let first = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/ontology/traits",
                    &trait_body("replay-key-01", "PH"),
                ))
                .await
                .unwrap(),
        )
        .await;
        let second = app
            .oneshot(post(
                "/api/v2/ontology/traits",
                &trait_body("replay-key-01", "PH"),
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
                "/api/v2/ontology/traits",
                &trait_body("conflict-key-01", "PH"),
            ))
            .await
            .unwrap();
        let conflicting = r#"{"code":"PH","name":"Grain yield","traitClass":"Morphological","idempotencyKey":"conflict-key-01"}"#;
        let response = app
            .oneshot(post("/api/v2/ontology/traits", conflicting))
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
                "/api/v2/ontology/traits",
                &trait_body("dup-key-01", "PH"),
            ))
            .await
            .unwrap();
        let duplicate = r#"{"code":"PH","name":"Plant height","traitClass":"Morphological","idempotencyKey":"dup-key-02"}"#;
        let response = app
            .oneshot(post("/api/v2/ontology/traits", duplicate))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let body = body_json(response).await;
        assert_eq!(body["error"]["code"], "invalid_input");
    }

    #[tokio::test]
    async fn bad_term_fields_are_422() {
        let app = app(AppState::dev());
        for (uri, body) in [
            (
                "/api/v2/ontology/traits",
                r#"{"code":"","name":"Plant height","traitClass":"Morphological","idempotencyKey":"bad-key-01"}"#,
            ),
            (
                "/api/v2/ontology/scales",
                r#"{"code":"CM","name":"Centimetres","datatype":"float","idempotencyKey":"bad-key-02"}"#,
            ),
            (
                "/api/v2/ontology/scales",
                r#"{"code":"CM","name":"Centimetres","datatype":"numeric","decimalPlaces":9,"idempotencyKey":"bad-key-03"}"#,
            ),
            (
                "/api/v2/ontology/methods",
                r#"{"code":"TAPE","name":"","methodClass":"Measurement","idempotencyKey":"bad-key-04"}"#,
            ),
        ] {
            let response = app.clone().oneshot(post(uri, body)).await.unwrap();
            assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        }
    }

    #[tokio::test]
    async fn variable_requires_existing_components() {
        let app = app(AppState::dev());
        let (trait_id, method_id, scale_id) = register_components(&app, "varref").await;

        let missing_ref = format!(
            r#"{{"code":"V-MISS","name":"Missing","traitId":"01999999-0000-7000-8000-000000000000","methodId":"{method_id}","scaleId":"{scale_id}","idempotencyKey":"varref-miss-01"}}"#
        );
        let response = app
            .clone()
            .oneshot(post("/api/v2/ontology/variables", &missing_ref))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);

        let ok = variable_body("varref-ok-0001", "V-PH", &trait_id, &method_id, &scale_id);
        let response = app
            .clone()
            .oneshot(post("/api/v2/ontology/variables", &ok))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(body["status"], "active");
        assert_eq!(body["traitId"], trait_id);
    }

    #[tokio::test]
    async fn detail_and_by_code_reads() {
        let app = app(AppState::dev());
        let created = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/ontology/traits",
                    &trait_body("read-key-01", "PH"),
                ))
                .await
                .unwrap(),
        )
        .await;
        let public_id = created["publicId"].as_str().unwrap();

        let detail = app
            .clone()
            .oneshot(get(&format!("/api/v2/ontology/traits/{public_id}")))
            .await
            .unwrap();
        assert_eq!(detail.status(), StatusCode::OK);

        let by_code = app
            .clone()
            .oneshot(get("/api/v2/ontology/traits/by-code/PH"))
            .await
            .unwrap();
        assert_eq!(by_code.status(), StatusCode::OK);
        let by_code = body_json(by_code).await;
        assert_eq!(by_code["publicId"], public_id);

        let missing = app
            .clone()
            .oneshot(get(
                "/api/v2/ontology/traits/01999999-0000-7000-8000-000000000000",
            ))
            .await
            .unwrap();
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);

        let missing_code = app
            .oneshot(get("/api/v2/ontology/traits/by-code/NOPE"))
            .await
            .unwrap();
        assert_eq!(missing_code.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn variable_list_filters_by_trait_code() {
        let app = app(AppState::dev());
        let (trait_id, method_id, scale_id) = register_components(&app, "varlist").await;
        app.clone()
            .oneshot(post(
                "/api/v2/ontology/traits",
                &trait_body("varlist-t-02", "GY"),
            ))
            .await
            .unwrap();
        let gy_id = body_json(
            app.clone()
                .oneshot(get("/api/v2/ontology/traits/by-code/GY"))
                .await
                .unwrap(),
        )
        .await["publicId"]
            .as_str()
            .unwrap()
            .to_owned();
        app.clone()
            .oneshot(post(
                "/api/v2/ontology/variables",
                &variable_body("varlist-v-01", "V-PH", &trait_id, &method_id, &scale_id),
            ))
            .await
            .unwrap();
        app.clone()
            .oneshot(post(
                "/api/v2/ontology/variables",
                &variable_body("varlist-v-02", "V-GY", &gy_id, &method_id, &scale_id),
            ))
            .await
            .unwrap();

        let filtered = app
            .oneshot(get("/api/v2/ontology/variables?traitCode=GY"))
            .await
            .unwrap();
        assert_eq!(filtered.status(), StatusCode::OK);
        let body = body_json(filtered).await;
        assert_eq!(body["pagination"]["total"], 1);
        assert_eq!(body["data"][0]["code"], "V-GY");
    }

    #[tokio::test]
    async fn missing_identity_fails_closed() {
        let app = app(AppState::dev());
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/ontology/traits")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"code":"PH","name":"Plant height","traitClass":"Morphological","idempotencyKey":"noid-key-01"}"#,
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
                    .uri("/api/v2/ontology/traits")
                    .header("content-type", "application/json")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(Body::from(vec![b'x'; ONTOLOGY_MAX_BODY_BYTES + 1]))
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
                    "/api/v2/ontology/traits",
                    &trait_body(&format!("rate-key-{index:03}"), &format!("RATE-{index:03}")),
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
        assert_eq!(body["cellType"], "cell_type.ontology_vocabulary");

        let ready = app.clone().oneshot(get("/ready")).await.unwrap();
        assert_eq!(ready.status(), StatusCode::OK);

        let metrics = app.oneshot(get("/metrics")).await.unwrap();
        assert_eq!(metrics.status(), StatusCode::OK);
    }
}
