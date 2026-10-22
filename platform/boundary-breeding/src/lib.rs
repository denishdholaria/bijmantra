//! L6 HTTP wall for the breeding record cell.
//!
//! ## Purpose
//! Translate REST/JSON into breeding-cell registrations and reads. Identity
//! is verified at this wall (OIDC token, or development headers only under
//! the enabled development profile). Shared wall utilities
//! (correlation/metrics middleware, denial envelope) come from `bij-gateway`.
//!
//! ## Non-responsibilities
//! Breeding data lives in the cell's store, never here. No cross-cell
//! database access, no ref resolution, no scores, no event publication.
//! Unverifiable identity fails closed.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use bij_cell_breeding::{
    BREEDING_CAPABILITY, BREEDING_READ_PERMISSION, BREEDING_WRITE_PERMISSION, BreedingCell,
    BreedingStore, CrossRegister, LineageStatus, MemoryStore, PlannedCrossRegister,
    ProgenyRegister, ProjectRegister, PublicId, RecordCode, RegisterOutcome,
};
use bij_cell_breeding::{CELL_TYPE_ID, SelectionRegister};
use bij_gateway::{
    AuthContext, Metrics, RateLimiter, RequestScope, WallState, charge_write_budget, denial_status,
    health_json, ready_json, request_from_headers, wall, with_wall,
};
use bij_kernel::{Activation, Denial, IdempotencyKey, InstanceId, RequestContext};
use serde::{Deserialize, Serialize};

/// Frozen public route surface of this boundary (OpenAPI drift-tested).
pub const BREEDING_PUBLIC_ROUTES: &[(&str, &str)] = &[
    ("GET", "/health"),
    ("GET", "/ready"),
    ("GET", "/metrics"),
    ("POST", "/api/v2/breeding/projects"),
    ("GET", "/api/v2/breeding/projects"),
    ("GET", "/api/v2/breeding/projects/by-code/{code}"),
    ("GET", "/api/v2/breeding/projects/{publicId}"),
    ("POST", "/api/v2/breeding/planned-crosses"),
    ("GET", "/api/v2/breeding/planned-crosses"),
    ("GET", "/api/v2/breeding/planned-crosses/by-code/{code}"),
    ("GET", "/api/v2/breeding/planned-crosses/{publicId}"),
    ("POST", "/api/v2/breeding/crosses"),
    ("GET", "/api/v2/breeding/crosses"),
    ("GET", "/api/v2/breeding/crosses/by-code/{code}"),
    ("GET", "/api/v2/breeding/crosses/{publicId}"),
    ("POST", "/api/v2/breeding/selections"),
    ("GET", "/api/v2/breeding/selections"),
    ("GET", "/api/v2/breeding/selections/by-code/{code}"),
    ("GET", "/api/v2/breeding/selections/{publicId}"),
    ("POST", "/api/v2/breeding/progeny"),
    ("POST", "/api/v2/breeding/pedigree-lineage"),
];

/// Documented request body limit at this boundary.
pub const BREEDING_MAX_BODY_BYTES: usize = 16 * 1024;

/// Documented default page size; the cell clamps larger requests.
pub const BREEDING_DEFAULT_PAGE_SIZE: u64 = 50;

pub struct AppState<S: BreedingStore> {
    pub cell: tokio::sync::Mutex<BreedingCell<S>>,
    pub auth: AuthContext,
    pub metrics: Arc<Metrics>,
    pub rate_limiter: Arc<RateLimiter>,
}

/// The two admission scopes this boundary uses. The capability and the
/// permission strings are the cell's own; the request assembly, identity
/// resolution, and clock read are the shared shell's.
const READ_SCOPE: RequestScope =
    RequestScope::new(BREEDING_CAPABILITY, BREEDING_READ_PERMISSION, 1);
const WRITE_SCOPE: RequestScope =
    RequestScope::new(BREEDING_CAPABILITY, BREEDING_WRITE_PERMISSION, 1);

/// Short cell name, used to derive the development fixture instance id.
const BREEDING_CELL: &str = "breeding";

/// The development fixture instance, from the shared identity module.
pub fn dev_instance_id() -> InstanceId {
    bij_gateway::dev::dev_instance_id(BREEDING_CELL)
}

/// Development activation from the shared module: the fixture placement
/// plus any tenants an operator declared in the environment.
pub fn dev_activation() -> Activation {
    bij_gateway::dev::configured_dev_activation(CELL_TYPE_ID, dev_instance_id(), BREEDING_CAPABILITY)
}

/// Lets the shared wall middleware reach this boundary's metrics registry.
impl<S: BreedingStore + Send + Sync + 'static> WallState for AppState<S> {
    fn wall_metrics(&self) -> Arc<Metrics> {
        self.metrics.clone()
    }
}

impl<S: BreedingStore> AppState<S> {
    pub fn new(auth: AuthContext, cell: BreedingCell<S>) -> Arc<Self> {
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
            BreedingCell::new(dev_activation(), MemoryStore::default()),
        )
    }
}

impl AppState<bij_cell_breeding::PostgresBreedingStore> {
    pub fn postgres(pool: sqlx::PgPool, auth: AuthContext) -> Arc<Self> {
        Arc::new(Self {
            cell: tokio::sync::Mutex::new(BreedingCell::new(
                dev_activation(),
                bij_cell_breeding::PostgresBreedingStore::new(pool),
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

impl StoreReady for bij_cell_breeding::PostgresBreedingStore {
    async fn store_ready(&self) -> bool {
        self.ping().await
    }
}

pub fn app<S: BreedingStore + StoreReady + Send + Sync + 'static>(
    state: Arc<AppState<S>>,
) -> Router {
    let routes = Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/metrics", get(metrics))
        .route(
            "/api/v2/breeding/projects",
            get(list_projects).post(create_project),
        )
        .route(
            "/api/v2/breeding/projects/by-code/{code}",
            get(get_project_by_code),
        )
        .route("/api/v2/breeding/projects/{public_id}", get(get_project))
        .route(
            "/api/v2/breeding/planned-crosses",
            get(list_planned_crosses).post(create_planned_cross),
        )
        .route(
            "/api/v2/breeding/planned-crosses/by-code/{code}",
            get(get_planned_cross_by_code),
        )
        .route(
            "/api/v2/breeding/planned-crosses/{public_id}",
            get(get_planned_cross),
        )
        .route(
            "/api/v2/breeding/crosses",
            get(list_crosses).post(create_cross),
        )
        .route(
            "/api/v2/breeding/crosses/by-code/{code}",
            get(get_cross_by_code),
        )
        .route("/api/v2/breeding/crosses/{public_id}", get(get_cross))
        .route(
            "/api/v2/breeding/selections",
            get(list_selections).post(create_selection),
        )
        .route(
            "/api/v2/breeding/selections/by-code/{code}",
            get(get_selection_by_code),
        )
        .route(
            "/api/v2/breeding/selections/{public_id}",
            get(get_selection),
        )
        .route("/api/v2/breeding/progeny", post(create_progeny))
        .route("/api/v2/breeding/pedigree-lineage", post(resolve_lineage));
    with_wall(routes, state.clone(), BREEDING_MAX_BODY_BYTES).with_state(state)
}

async fn health() -> Json<serde_json::Value> {
    health_json(CELL_TYPE_ID, false)
}

async fn ready<S: BreedingStore + StoreReady + Send + Sync + 'static>(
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

async fn metrics<S: BreedingStore + Send + Sync + 'static>(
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
struct CreateProjectBody {
    code: String,
    name: String,
    description: Option<String>,
    crossing_year: Option<i64>,
    idempotency_key: String,
    public_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreatePlannedCrossBody {
    code: String,
    name: String,
    project_ref: String,
    female_parent: String,
    male_parent: String,
    crossing_method: Option<String>,
    idempotency_key: String,
    public_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateCrossBody {
    code: String,
    name: String,
    project_ref: String,
    planned_cross_ref: Option<String>,
    female_parent: String,
    male_parent: String,
    cross_type: Option<String>,
    generation: Option<String>,
    idempotency_key: String,
    public_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateSelectionBody {
    code: String,
    name: String,
    subject_ref: String,
    decision: String,
    trial_ref: Option<String>,
    notes: Option<String>,
    idempotency_key: String,
    public_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateProgenyBody {
    code: String,
    name: String,
    cross_ref: String,
    individual_ref: String,
    idempotency_key: String,
    public_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResolveLineageBody {
    /// Analysis individuals as public-id strings. 1 to 200; the cell
    /// validates bounds and uniqueness, malformed ids fail as 422.
    individuals: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListQuery {
    search: Option<String>,
    project_code: Option<String>,
    subject_ref: Option<String>,
    page: Option<u64>,
    page_size: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProjectView {
    public_id: String,
    code: String,
    name: String,
    description: Option<String>,
    crossing_year: Option<i64>,
    replayed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PlannedCrossView {
    public_id: String,
    code: String,
    name: String,
    project_ref: String,
    female_parent: String,
    male_parent: String,
    crossing_method: Option<String>,
    replayed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CrossView {
    public_id: String,
    code: String,
    name: String,
    project_ref: String,
    planned_cross_ref: Option<String>,
    female_parent: String,
    male_parent: String,
    cross_type: Option<String>,
    generation: Option<String>,
    replayed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SelectionView {
    public_id: String,
    code: String,
    name: String,
    subject_ref: String,
    decision: String,
    trial_ref: Option<String>,
    notes: Option<String>,
    replayed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProgenyView {
    public_id: String,
    code: String,
    name: String,
    cross_ref: String,
    individual_ref: String,
    replayed: bool,
}

/// Pedigree lineage resolution: canonical triples as parallel arrays over
/// the resolution's topological order (parents before offspring), plus
/// the producing actual cross per position. `status` is `AVAILABLE` when
/// at least one parent link exists in the closure, else
/// `NO_PEDIGREE_AVAILABLE` (a valid state, not an error). Null sire/dam
/// is an unknown founder. `observed` marks, per position, whether the
/// individual belongs to the requested analysis set (`true`) or was
/// added by ancestor expansion (`false`, ancestor only — callers must
/// not fabricate observations for these positions).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct LineageView {
    status: String,
    individuals: Vec<String>,
    sires: Vec<Option<String>>,
    dams: Vec<Option<String>>,
    cross_refs: Vec<Option<String>>,
    observed: Vec<bool>,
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

fn check_write_budget<S: BreedingStore>(
    state: &Arc<AppState<S>>,
    request: &RequestContext,
) -> Result<(), GatewayError> {
    if !charge_write_budget(&state.rate_limiter, request, bij_gateway::real_now_secs()) {
        return Err(GatewayError::RateLimited);
    }
    Ok(())
}

async fn create_project<S: BreedingStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<CreateProjectBody>,
) -> Result<Json<ProjectView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, WRITE_SCOPE).await?;
    check_write_budget(&state, &request)?;
    let command = ProjectRegister::parse(
        parse_public_id(&body.public_id)?,
        body.code,
        body.name,
        body.description,
        body.crossing_year,
        IdempotencyKey::parse(body.idempotency_key)?,
    )?;
    let mut cell = state.cell.lock().await;
    let outcome = cell.register_project(&request, command).await?;
    Ok(Json(match outcome {
        RegisterOutcome::Applied(entry) => project_view(entry, false),
        RegisterOutcome::Replayed(entry) => project_view(entry, true),
    }))
}

async fn list_projects<S: BreedingStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<RecordListView<ProjectView>>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let filter = bij_cell_breeding::RecordFilter {
        search: query.search,
        subject_ref: None,
    };
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(BREEDING_DEFAULT_PAGE_SIZE);
    let cell = state.cell.lock().await;
    let result = cell
        .read_project_page(&request, &filter, page, page_size)
        .await?;
    Ok(Json(RecordListView {
        data: result
            .entries
            .into_iter()
            .map(|entry| project_view(entry, false))
            .collect(),
        pagination: bij_gateway::PaginationView::new(page, page_size, result.total),
    }))
}

async fn get_project<S: BreedingStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(public_id): Path<String>,
) -> Result<Json<ProjectView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let public_id = PublicId::parse(&public_id)?;
    let cell = state.cell.lock().await;
    match cell.read_project(&request, public_id).await? {
        Some(entry) => Ok(Json(project_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

async fn get_project_by_code<S: BreedingStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Json<ProjectView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let code = RecordCode::parse(code)?;
    let cell = state.cell.lock().await;
    match cell.read_project_by_code(&request, &code).await? {
        Some(entry) => Ok(Json(project_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

fn project_view(entry: bij_cell_breeding::ProjectEntry, replayed: bool) -> ProjectView {
    ProjectView {
        public_id: entry.public_id.to_string(),
        code: entry.code.to_string(),
        name: entry.name,
        description: entry.description,
        crossing_year: entry.crossing_year,
        replayed,
    }
}

async fn create_planned_cross<S: BreedingStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<CreatePlannedCrossBody>,
) -> Result<Json<PlannedCrossView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, WRITE_SCOPE).await?;
    check_write_budget(&state, &request)?;
    let command = PlannedCrossRegister::parse(
        parse_public_id(&body.public_id)?,
        body.code,
        body.name,
        PublicId::parse(&body.project_ref)?,
        body.female_parent,
        body.male_parent,
        body.crossing_method,
        IdempotencyKey::parse(body.idempotency_key)?,
    )?;
    let mut cell = state.cell.lock().await;
    let outcome = cell.register_planned_cross(&request, command).await?;
    Ok(Json(match outcome {
        RegisterOutcome::Applied(entry) => planned_cross_view(entry, false),
        RegisterOutcome::Replayed(entry) => planned_cross_view(entry, true),
    }))
}

async fn list_planned_crosses<S: BreedingStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<RecordListView<PlannedCrossView>>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let filter = bij_cell_breeding::RecordFilter {
        search: query.search,
        subject_ref: None,
    };
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(BREEDING_DEFAULT_PAGE_SIZE);
    let cell = state.cell.lock().await;
    let result = cell
        .read_planned_cross_page(&request, &filter, page, page_size)
        .await?;
    Ok(Json(RecordListView {
        data: result
            .entries
            .into_iter()
            .map(|entry| planned_cross_view(entry, false))
            .collect(),
        pagination: bij_gateway::PaginationView::new(page, page_size, result.total),
    }))
}

async fn get_planned_cross<S: BreedingStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(public_id): Path<String>,
) -> Result<Json<PlannedCrossView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let public_id = PublicId::parse(&public_id)?;
    let cell = state.cell.lock().await;
    match cell.read_planned_cross(&request, public_id).await? {
        Some(entry) => Ok(Json(planned_cross_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

async fn get_planned_cross_by_code<S: BreedingStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Json<PlannedCrossView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let code = RecordCode::parse(code)?;
    let cell = state.cell.lock().await;
    match cell.read_planned_cross_by_code(&request, &code).await? {
        Some(entry) => Ok(Json(planned_cross_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

fn planned_cross_view(
    entry: bij_cell_breeding::PlannedCrossEntry,
    replayed: bool,
) -> PlannedCrossView {
    PlannedCrossView {
        public_id: entry.public_id.to_string(),
        code: entry.code.to_string(),
        name: entry.name,
        project_ref: entry.project_ref.to_string(),
        female_parent: entry.female_parent.to_string(),
        male_parent: entry.male_parent.to_string(),
        crossing_method: entry.crossing_method,
        replayed,
    }
}

async fn create_cross<S: BreedingStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<CreateCrossBody>,
) -> Result<Json<CrossView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, WRITE_SCOPE).await?;
    check_write_budget(&state, &request)?;
    let command = CrossRegister::parse(
        parse_public_id(&body.public_id)?,
        body.code,
        body.name,
        PublicId::parse(&body.project_ref)?,
        body.planned_cross_ref,
        body.female_parent,
        body.male_parent,
        body.cross_type,
        body.generation,
        IdempotencyKey::parse(body.idempotency_key)?,
    )?;
    let mut cell = state.cell.lock().await;
    let outcome = cell.register_cross(&request, command).await?;
    Ok(Json(match outcome {
        RegisterOutcome::Applied(entry) => cross_view(entry, false),
        RegisterOutcome::Replayed(entry) => cross_view(entry, true),
    }))
}

async fn list_crosses<S: BreedingStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<RecordListView<CrossView>>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let filter = bij_cell_breeding::CrossFilter {
        search: query.search,
        project_code: query.project_code,
    };
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(BREEDING_DEFAULT_PAGE_SIZE);
    let cell = state.cell.lock().await;
    let result = cell
        .read_cross_page(&request, &filter, page, page_size)
        .await?;
    Ok(Json(RecordListView {
        data: result
            .entries
            .into_iter()
            .map(|entry| cross_view(entry, false))
            .collect(),
        pagination: bij_gateway::PaginationView::new(page, page_size, result.total),
    }))
}

async fn get_cross<S: BreedingStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(public_id): Path<String>,
) -> Result<Json<CrossView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let public_id = PublicId::parse(&public_id)?;
    let cell = state.cell.lock().await;
    match cell.read_cross(&request, public_id).await? {
        Some(entry) => Ok(Json(cross_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

async fn get_cross_by_code<S: BreedingStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Json<CrossView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let code = RecordCode::parse(code)?;
    let cell = state.cell.lock().await;
    match cell.read_cross_by_code(&request, &code).await? {
        Some(entry) => Ok(Json(cross_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

fn cross_view(entry: bij_cell_breeding::CrossEntry, replayed: bool) -> CrossView {
    CrossView {
        public_id: entry.public_id.to_string(),
        code: entry.code.to_string(),
        name: entry.name,
        project_ref: entry.project_ref.to_string(),
        planned_cross_ref: entry.planned_cross_ref.map(|id| id.to_string()),
        female_parent: entry.female_parent.to_string(),
        male_parent: entry.male_parent.to_string(),
        cross_type: entry.cross_type,
        generation: entry.generation,
        replayed,
    }
}

async fn create_selection<S: BreedingStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<CreateSelectionBody>,
) -> Result<Json<SelectionView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, WRITE_SCOPE).await?;
    check_write_budget(&state, &request)?;
    let command = SelectionRegister::parse(
        parse_public_id(&body.public_id)?,
        body.code,
        body.name,
        body.subject_ref,
        body.decision,
        body.trial_ref,
        body.notes,
        IdempotencyKey::parse(body.idempotency_key)?,
    )?;
    let mut cell = state.cell.lock().await;
    let outcome = cell.register_selection(&request, command).await?;
    Ok(Json(match outcome {
        RegisterOutcome::Applied(entry) => selection_view(entry, false),
        RegisterOutcome::Replayed(entry) => selection_view(entry, true),
    }))
}

async fn list_selections<S: BreedingStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<RecordListView<SelectionView>>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    // Exact opaque subject match on the selection-owned column. Other kinds
    // ignore the field; no parsing, no resolution — garbage matches nothing.
    let filter = bij_cell_breeding::RecordFilter {
        search: query.search,
        subject_ref: query.subject_ref,
    };
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(BREEDING_DEFAULT_PAGE_SIZE);
    let cell = state.cell.lock().await;
    let result = cell
        .read_selection_page(&request, &filter, page, page_size)
        .await?;
    Ok(Json(RecordListView {
        data: result
            .entries
            .into_iter()
            .map(|entry| selection_view(entry, false))
            .collect(),
        pagination: bij_gateway::PaginationView::new(page, page_size, result.total),
    }))
}

async fn get_selection<S: BreedingStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(public_id): Path<String>,
) -> Result<Json<SelectionView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let public_id = PublicId::parse(&public_id)?;
    let cell = state.cell.lock().await;
    match cell.read_selection(&request, public_id).await? {
        Some(entry) => Ok(Json(selection_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

async fn get_selection_by_code<S: BreedingStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Json<SelectionView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let code = RecordCode::parse(code)?;
    let cell = state.cell.lock().await;
    match cell.read_selection_by_code(&request, &code).await? {
        Some(entry) => Ok(Json(selection_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

fn selection_view(entry: bij_cell_breeding::SelectionEntry, replayed: bool) -> SelectionView {
    SelectionView {
        public_id: entry.public_id.to_string(),
        code: entry.code.to_string(),
        name: entry.name,
        subject_ref: entry.subject_ref.to_string(),
        decision: entry.decision,
        trial_ref: entry.trial_ref.map(|id| id.to_string()),
        notes: entry.notes,
        replayed,
    }
}

async fn create_progeny<S: BreedingStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<CreateProgenyBody>,
) -> Result<Json<ProgenyView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, WRITE_SCOPE).await?;
    check_write_budget(&state, &request)?;
    let command = ProgenyRegister::parse(
        parse_public_id(&body.public_id)?,
        body.code,
        body.name,
        PublicId::parse(&body.cross_ref)?,
        body.individual_ref,
        IdempotencyKey::parse(body.idempotency_key)?,
    )?;
    let mut cell = state.cell.lock().await;
    let outcome = cell.register_progeny(&request, command).await?;
    Ok(Json(match outcome {
        RegisterOutcome::Applied(entry) => progeny_view(entry, false),
        RegisterOutcome::Replayed(entry) => progeny_view(entry, true),
    }))
}

fn progeny_view(entry: bij_cell_breeding::ProgenyEntry, replayed: bool) -> ProgenyView {
    ProgenyView {
        public_id: entry.public_id.to_string(),
        code: entry.code.to_string(),
        name: entry.name,
        cross_ref: entry.cross_ref.to_string(),
        individual_ref: entry.individual_ref.to_string(),
        replayed,
    }
}

/// Domain lineage resolution with full ancestor closure: a pure read
/// (derivation, no storage), so read permission and no write budget.
/// Referenced parents with authoritative progeny rows are expanded
/// recursively (bounded: 200 total individuals, 32 generations);
/// parents without records are founder endpoints. Malformed ids,
/// oversized or duplicate sets, self-reference, cycles, dangling
/// backing crosses, and budget exhaustion fail as 422; an unlinked
/// population resolves to `NO_PEDIGREE_AVAILABLE`, never an error.
async fn resolve_lineage<S: BreedingStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<ResolveLineageBody>,
) -> Result<Json<LineageView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let individuals = body
        .individuals
        .iter()
        .map(|raw| PublicId::parse(raw))
        .collect::<Result<Vec<_>, _>>()?;
    let cell = state.cell.lock().await;
    let resolved = cell.resolve_pedigree_lineage(&request, individuals).await?;
    let mut view = LineageView {
        status: match resolved.status {
            LineageStatus::Available => "AVAILABLE".to_owned(),
            LineageStatus::NoPedigree => "NO_PEDIGREE_AVAILABLE".to_owned(),
        },
        individuals: Vec::with_capacity(resolved.triples.len()),
        sires: Vec::with_capacity(resolved.triples.len()),
        dams: Vec::with_capacity(resolved.triples.len()),
        cross_refs: Vec::with_capacity(resolved.triples.len()),
        observed: resolved.observed.clone(),
    };
    for triple in resolved.triples {
        view.individuals.push(triple.individual.to_string());
        view.sires.push(triple.sire.map(|id| id.to_string()));
        view.dams.push(triple.dam.map(|id| id.to_string()));
        view.cross_refs
            .push(triple.cross_ref.map(|id| id.to_string()));
    }
    Ok(Json(view))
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
                "no breeding record with that id exists for this tenant".to_owned(),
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

    fn project_body(key: &str, code: &str) -> String {
        format!(
            r#"{{"code":"{code}","name":"Rainfed crossing block","crossingYear":2024,"idempotencyKey":"{key}"}}"#
        )
    }

    async fn body_json(response: Response) -> serde_json::Value {
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn register_project(app: &Router, tag: &str) -> String {
        body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/breeding/projects",
                    &project_body(&format!("{tag}-p-01"), "CB-24"),
                ))
                .await
                .unwrap(),
        )
        .await["publicId"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    fn planned_body(key: &str, code: &str, project_ref: &str) -> String {
        format!(
            r#"{{"code":"{code}","name":"IR8 x Peta","projectRef":"{project_ref}","femaleParent":"01999999-0000-7000-8000-000000000001","maleParent":"01999999-0000-7000-8000-000000000002","idempotencyKey":"{key}"}}"#
        )
    }

    fn cross_body(key: &str, code: &str, project_ref: &str, planned: Option<&str>) -> String {
        let planned_field = match planned {
            Some(id) => format!(r#","plannedCrossRef":"{id}""#),
            None => String::new(),
        };
        format!(
            r#"{{"code":"{code}","name":"IR8 x Peta F1","projectRef":"{project_ref}"{planned_field},"femaleParent":"01999999-0000-7000-8000-000000000001","maleParent":"01999999-0000-7000-8000-000000000002","crossType":"biparental","generation":"F1","idempotencyKey":"{key}"}}"#
        )
    }

    fn cross_parents_body(
        key: &str,
        code: &str,
        project_ref: &str,
        female: &str,
        male: &str,
    ) -> String {
        format!(
            r#"{{"code":"{code}","name":"multi-generation cross","projectRef":"{project_ref}","femaleParent":"{female}","maleParent":"{male}","idempotencyKey":"{key}"}}"#
        )
    }

    fn selection_body(key: &str, code: &str) -> String {
        format!(
            r#"{{"code":"{code}","name":"Advance row 12","subjectRef":"01999999-0000-7000-8000-000000000003","decision":"advance","idempotencyKey":"{key}"}}"#
        )
    }

    #[tokio::test]
    async fn accepted_chain_returns_views_with_execution_link() {
        let app = app(AppState::dev());
        let project_id = register_project(&app, "chain").await;
        let planned_id = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/breeding/planned-crosses",
                    &planned_body("chain-pc-01", "PC-1", &project_id),
                ))
                .await
                .unwrap(),
        )
        .await["publicId"]
            .as_str()
            .unwrap()
            .to_owned();
        let cross = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/breeding/crosses",
                    &cross_body("chain-c-0001", "X-1", &project_id, Some(&planned_id)),
                ))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(cross["plannedCrossRef"], planned_id);
        assert_eq!(cross["replayed"], false);
        let selection = app
            .clone()
            .oneshot(post(
                "/api/v2/breeding/selections",
                &selection_body("chain-s-0001", "SEL-1"),
            ))
            .await
            .unwrap();
        assert_eq!(selection.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn identical_replay_returns_same_public_id() {
        let app = app(AppState::dev());
        let first = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/breeding/projects",
                    &project_body("replay-key-01", "CB-24"),
                ))
                .await
                .unwrap(),
        )
        .await;
        let second = app
            .oneshot(post(
                "/api/v2/breeding/projects",
                &project_body("replay-key-01", "CB-24"),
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
                "/api/v2/breeding/projects",
                &project_body("conflict-key-01", "CB-24"),
            ))
            .await
            .unwrap();
        let conflicting = r#"{"code":"CB-24","name":"Irrigated crossing block","idempotencyKey":"conflict-key-01"}"#;
        let response = app
            .oneshot(post("/api/v2/breeding/projects", conflicting))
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
                "/api/v2/breeding/projects",
                &project_body("dup-key-0001", "CB-24"),
            ))
            .await
            .unwrap();
        let duplicate =
            r#"{"code":"CB-24","name":"Rainfed crossing block","idempotencyKey":"dup-key-0002"}"#;
        let response = app
            .oneshot(post("/api/v2/breeding/projects", duplicate))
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
                "/api/v2/breeding/projects",
                r#"{"code":"","name":"Rainfed crossing block","idempotencyKey":"bad-key-0001"}"#,
            ),
            (
                "/api/v2/breeding/planned-crosses",
                r#"{"code":"PC-1","name":"IR8 x Peta","projectRef":"01999999-0000-7000-8000-000000000001","femaleParent":"not-a-uuid","maleParent":"01999999-0000-7000-8000-000000000002","idempotencyKey":"bad-key-0002"}"#,
            ),
            (
                "/api/v2/breeding/selections",
                r#"{"code":"SEL-1","name":"Advance","subjectRef":"01999999-0000-7000-8000-000000000003","decision":"promote","idempotencyKey":"bad-key-0003"}"#,
            ),
        ] {
            let response = app.clone().oneshot(post(uri, body)).await.unwrap();
            assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        }
    }

    #[tokio::test]
    async fn missing_refs_are_denied() {
        let app = app(AppState::dev());
        let missing = "01999999-0000-7000-8000-000000000000";
        let plan_missing_project = format!(
            r#"{{"code":"PC-X","name":"Orphan plan","projectRef":"{missing}","femaleParent":"01999999-0000-7000-8000-000000000001","maleParent":"01999999-0000-7000-8000-000000000002","idempotencyKey":"miss-key-0001"}}"#
        );
        let response = app
            .clone()
            .oneshot(post(
                "/api/v2/breeding/planned-crosses",
                &plan_missing_project,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);

        let project_id = register_project(&app, "missref").await;
        let cross_missing_plan = format!(
            r#"{{"code":"X-X","name":"Orphan cross","projectRef":"{project_id}","plannedCrossRef":"{missing}","femaleParent":"01999999-0000-7000-8000-000000000001","maleParent":"01999999-0000-7000-8000-000000000002","idempotencyKey":"miss-key-0002"}}"#
        );
        let response = app
            .oneshot(post("/api/v2/breeding/crosses", &cross_missing_plan))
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
                    "/api/v2/breeding/projects",
                    &project_body("read-key-0001", "CB-24"),
                ))
                .await
                .unwrap(),
        )
        .await;
        let public_id = created["publicId"].as_str().unwrap();

        let detail = app
            .clone()
            .oneshot(get(&format!("/api/v2/breeding/projects/{public_id}")))
            .await
            .unwrap();
        assert_eq!(detail.status(), StatusCode::OK);

        let by_code = app
            .clone()
            .oneshot(get("/api/v2/breeding/projects/by-code/CB-24"))
            .await
            .unwrap();
        assert_eq!(by_code.status(), StatusCode::OK);
        let by_code = body_json(by_code).await;
        assert_eq!(by_code["publicId"], public_id);

        let missing = app
            .clone()
            .oneshot(get(
                "/api/v2/breeding/projects/01999999-0000-7000-8000-000000000000",
            ))
            .await
            .unwrap();
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);

        let missing_code = app
            .oneshot(get("/api/v2/breeding/projects/by-code/NOPE"))
            .await
            .unwrap();
        assert_eq!(missing_code.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn cross_list_filters_by_project_code() {
        let app = app(AppState::dev());
        let project_id = register_project(&app, "crossfilter").await;
        app.clone()
            .oneshot(post(
                "/api/v2/breeding/projects",
                &project_body("crossfilter-p-02", "CB-25"),
            ))
            .await
            .unwrap();
        let project2_id = body_json(
            app.clone()
                .oneshot(get("/api/v2/breeding/projects/by-code/CB-25"))
                .await
                .unwrap(),
        )
        .await["publicId"]
            .as_str()
            .unwrap()
            .to_owned();
        app.clone()
            .oneshot(post(
                "/api/v2/breeding/crosses",
                &cross_body("crossfilter-c-01", "X-CB24", &project_id, None),
            ))
            .await
            .unwrap();
        app.clone()
            .oneshot(post(
                "/api/v2/breeding/crosses",
                &cross_body("crossfilter-c-02", "X-CB25", &project2_id, None),
            ))
            .await
            .unwrap();

        let filtered = app
            .oneshot(get("/api/v2/breeding/crosses?projectCode=CB-25"))
            .await
            .unwrap();
        assert_eq!(filtered.status(), StatusCode::OK);
        let body = body_json(filtered).await;
        assert_eq!(body["pagination"]["total"], 1);
        assert_eq!(body["data"][0]["code"], "X-CB25");
    }

    #[tokio::test]
    async fn selection_list_filters_by_subject_ref_exact() {
        let app = app(AppState::dev());
        let subject = "01999999-0000-7000-8000-000000000003";
        let other = "01999999-0000-7000-8000-000000000004";
        let first = format!(
            r#"{{"code":"SEL-A","name":"Advance row 12","subjectRef":"{subject}","decision":"advance","idempotencyKey":"subj-g-01"}}"#
        );
        let second = format!(
            r#"{{"code":"SEL-B","name":"Hold row 13","subjectRef":"{other}","decision":"hold","idempotencyKey":"subj-g-02"}}"#
        );
        for body in [first, second] {
            let created = app
                .clone()
                .oneshot(post("/api/v2/breeding/selections", &body))
                .await
                .unwrap();
            assert_eq!(created.status(), StatusCode::OK);
        }

        // Exact opaque match: only the subject's own verdict.
        let filtered = app
            .clone()
            .oneshot(get(&format!(
                "/api/v2/breeding/selections?subjectRef={subject}"
            )))
            .await
            .unwrap();
        assert_eq!(filtered.status(), StatusCode::OK);
        let body = body_json(filtered).await;
        assert_eq!(body["pagination"]["total"], 1);
        assert_eq!(body["data"][0]["code"], "SEL-A");

        // Garbage is an empty 200, never a 422: the filter parses nothing.
        let garbage = app
            .oneshot(get("/api/v2/breeding/selections?subjectRef=not-a-uuid"))
            .await
            .unwrap();
        assert_eq!(garbage.status(), StatusCode::OK);
        assert_eq!(body_json(garbage).await["pagination"]["total"], 0);
    }

    #[tokio::test]
    async fn missing_identity_fails_closed() {
        let app = app(AppState::dev());
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/breeding/projects")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"code":"CB-24","name":"Rainfed crossing block","idempotencyKey":"noid-key-0001"}"#,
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
                    .uri("/api/v2/breeding/projects")
                    .header("content-type", "application/json")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(Body::from(vec![b'x'; BREEDING_MAX_BODY_BYTES + 1]))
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
                    "/api/v2/breeding/projects",
                    &project_body(&format!("rate-key-{index:03}"), &format!("RATE-{index:03}")),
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
        assert_eq!(body["cellType"], "cell_type.breeding_record");

        let ready = app.clone().oneshot(get("/ready")).await.unwrap();
        assert_eq!(ready.status(), StatusCode::OK);

        let metrics = app.oneshot(get("/metrics")).await.unwrap();
        assert_eq!(metrics.status(), StatusCode::OK);
    }

    fn progeny_body(key: &str, code: &str, cross_ref: &str, individual: &str) -> String {
        format!(
            r#"{{"code":"{code}","name":"progeny {code}","crossRef":"{cross_ref}","individualRef":"{individual}","idempotencyKey":"{key}"}}"#
        )
    }

    fn lineage_body(individuals: &[&str]) -> String {
        let ids = individuals
            .iter()
            .map(|id| format!(r#""{id}""#))
            .collect::<Vec<_>>()
            .join(",");
        format!(r#"{{"individuals":[{ids}]}}"#)
    }

    async fn register_cross_id(app: &Router, tag: &str) -> String {
        let project_id = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/breeding/projects",
                    &project_body(&format!("{tag}-p-01"), &format!("CB-{tag}")),
                ))
                .await
                .unwrap(),
        )
        .await["publicId"]
            .as_str()
            .unwrap()
            .to_owned();
        body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/breeding/crosses",
                    &cross_body(
                        &format!("{tag}-c-01"),
                        &format!("LX-{tag}"),
                        &project_id,
                        None,
                    ),
                ))
                .await
                .unwrap(),
        )
        .await["publicId"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    #[tokio::test]
    async fn progeny_registers_replays_and_rejects() {
        let app = app(AppState::dev());
        let cross_id = register_cross_id(&app, "prog").await;
        // Fixed test parents on every cross_body: female ...0001 (dam),
        // male ...0002 (sire). Use a fresh v7 offspring id.
        let kid = "01999999-0000-7000-8000-000000000101";
        let first = app
            .clone()
            .oneshot(post(
                "/api/v2/breeding/progeny",
                &progeny_body("prog-p-01", "PG-1", &cross_id, kid),
            ))
            .await
            .unwrap();
        assert_eq!(first.status(), StatusCode::OK);
        let first = body_json(first).await;
        assert_eq!(first["replayed"], false);
        assert_eq!(first["crossRef"], cross_id);
        // Identical resubmit replays.
        let second = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/breeding/progeny",
                    &progeny_body("prog-p-01", "PG-1", &cross_id, kid),
                ))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(second["replayed"], true);
        assert_eq!(second["publicId"], first["publicId"]);
        // Second claim on the same offspring: 422, never a merge.
        let rival = register_cross_id(&app, "prog-rival").await;
        let clash = app
            .clone()
            .oneshot(post(
                "/api/v2/breeding/progeny",
                &progeny_body("prog-p-02", "PG-2", &rival, kid),
            ))
            .await
            .unwrap();
        assert_eq!(clash.status(), StatusCode::UNPROCESSABLE_ENTITY);
        // Dangling cross: 422.
        let dangling = app
            .clone()
            .oneshot(post(
                "/api/v2/breeding/progeny",
                &progeny_body(
                    "prog-p-03",
                    "PG-3",
                    "01999999-0000-7000-8000-000000000099",
                    "01999999-0000-7000-8000-000000000102",
                ),
            ))
            .await
            .unwrap();
        assert_eq!(dangling.status(), StatusCode::UNPROCESSABLE_ENTITY);
        // Malformed individual ref: 422.
        let malformed = app
            .oneshot(post(
                "/api/v2/breeding/progeny",
                &progeny_body("prog-p-04", "PG-4", &cross_id, "not-a-uuid"),
            ))
            .await
            .unwrap();
        assert_eq!(malformed.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn lineage_resolves_trio_orders_canonically_and_marks_founders() {
        let app = app(AppState::dev());
        let cross_id = register_cross_id(&app, "lin").await;
        let (f1, f2, kid) = (
            "01999999-0000-7000-8000-000000000001",
            "01999999-0000-7000-8000-000000000002",
            "01999999-0000-7000-8000-000000000103",
        );
        app.clone()
            .oneshot(post(
                "/api/v2/breeding/progeny",
                &progeny_body("lin-p-01", "PL-1", &cross_id, kid),
            ))
            .await
            .unwrap();
        // Requested offspring-first; the resolution orders parents first.
        let resolved = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/breeding/pedigree-lineage",
                    &lineage_body(&[kid, f1, f2]),
                ))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(resolved["status"], "AVAILABLE");
        let individuals: Vec<&str> = resolved["individuals"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect();
        assert_eq!(individuals.len(), 3);
        assert!(
            individuals.iter().position(|id| *id == f1).unwrap()
                < individuals.iter().position(|id| *id == kid).unwrap()
        );
        let kid_pos = individuals.iter().position(|id| *id == kid).unwrap();
        // Sire = male_parent (...0002), dam = female_parent (...0001).
        assert_eq!(resolved["sires"][kid_pos], f2);
        assert_eq!(resolved["dams"][kid_pos], f1);
        assert_eq!(resolved["crossRefs"][kid_pos], cross_id);
        let f1_pos = individuals.iter().position(|id| *id == f1).unwrap();
        assert!(resolved["sires"][f1_pos].is_null());
        assert!(resolved["crossRefs"][f1_pos].is_null());
        // Requested individuals are observed; unlinked founders are not
        // ancestors here (no expansion happened), all requested.
        let observed = resolved["observed"].as_array().unwrap();
        assert_eq!(observed.len(), 3);
        assert!(observed.iter().all(|flag| flag.as_bool().unwrap()));
    }

    #[tokio::test]
    async fn lineage_no_pedigree_is_a_valid_empty_state() {
        let app = app(AppState::dev());
        let resolved = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/breeding/pedigree-lineage",
                    &lineage_body(&["01999999-0000-7000-8000-000000000104"]),
                ))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(resolved["status"], "NO_PEDIGREE_AVAILABLE");
        assert_eq!(resolved["individuals"].as_array().unwrap().len(), 0);
        assert_eq!(resolved["observed"].as_array().unwrap().len(), 0);
    }

    #[tokio::test]
    async fn lineage_expands_two_generations_with_observed_flags() {
        // Grandparents A,B -> P; P,Q -> X where Q is a founder: request
        // [X] must return the 4-individual closure with X observed only.
        let app = app(AppState::dev());
        let project_id = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/breeding/projects",
                    &project_body("exp2-p-01", "CB-EXP2"),
                ))
                .await
                .unwrap(),
        )
        .await["publicId"]
            .as_str()
            .unwrap()
            .to_owned();
        let (a, b, p, q, x) = (
            "01999999-0000-7000-8000-000000000201",
            "01999999-0000-7000-8000-000000000202",
            "01999999-0000-7000-8000-000000000203",
            "01999999-0000-7000-8000-000000000204",
            "01999999-0000-7000-8000-000000000205",
        );
        let cross_p = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/breeding/crosses",
                    &cross_parents_body("exp2-cp-01", "EXP2-P", &project_id, a, b),
                ))
                .await
                .unwrap(),
        )
        .await["publicId"]
            .as_str()
            .unwrap()
            .to_owned();
        let cross_x = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/breeding/crosses",
                    &cross_parents_body("exp2-cx-01", "EXP2-X", &project_id, p, q),
                ))
                .await
                .unwrap(),
        )
        .await["publicId"]
            .as_str()
            .unwrap()
            .to_owned();
        for (key, code, cross, kid) in [
            ("exp2-pp-01", "EXP2-PP", cross_p.as_str(), p),
            ("exp2-px-01", "EXP2-XX", cross_x.as_str(), x),
        ] {
            app.clone()
                .oneshot(post(
                    "/api/v2/breeding/progeny",
                    &progeny_body(key, code, cross, kid),
                ))
                .await
                .unwrap();
        }
        let resolved = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/breeding/pedigree-lineage",
                    &lineage_body(&[x]),
                ))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(resolved["status"], "AVAILABLE");
        let individuals: Vec<&str> = resolved["individuals"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect();
        // Closure {A, B, P, Q, X}: Q is a founder endpoint, never expanded.
        assert_eq!(individuals.len(), 5);
        let pos = |wanted: &str| individuals.iter().position(|id| *id == wanted).unwrap();
        assert!(pos(a) < pos(p) && pos(b) < pos(p));
        assert!(pos(p) < pos(x) && pos(q) < pos(x));
        let observed = resolved["observed"].as_array().unwrap();
        assert_eq!(observed.len(), 5);
        assert!(observed[pos(x)].as_bool().unwrap());
        for ancestor in [a, b, p, q] {
            assert!(
                !observed[pos(ancestor)].as_bool().unwrap(),
                "{ancestor} must be ancestor-only"
            );
        }
        // Sire/dam mapping through the expanded generation.
        assert_eq!(resolved["sires"][pos(p)], b);
        assert_eq!(resolved["dams"][pos(p)], a);
        assert_eq!(resolved["crossRefs"][pos(x)], cross_x);
    }

    #[tokio::test]
    async fn lineage_depth_budget_exceeded_is_422() {
        // A 33-generation chain over the 32-generation guard: explicit
        // 422, never silent truncation of the scientific input.
        let app = app(AppState::dev());
        let project_id = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/breeding/projects",
                    &project_body("expd-p-01", "CB-EXPD"),
                ))
                .await
                .unwrap(),
        )
        .await["publicId"]
            .as_str()
            .unwrap()
            .to_owned();
        let founder = "01999999-0000-7000-8000-000000000210";
        let mut child = founder.to_owned();
        for index in 0..=32 {
            let next = format!("01999999-0000-7000-8000-{index:012}");
            let cross = body_json(
                app.clone()
                    .oneshot(post(
                        "/api/v2/breeding/crosses",
                        &cross_parents_body(
                            &format!("expd-c-{index:02}"),
                            &format!("EXPD-{index:02}"),
                            &project_id,
                            &child,
                            founder,
                        ),
                    ))
                    .await
                    .unwrap(),
            )
            .await["publicId"]
                .as_str()
                .unwrap()
                .to_owned();
            app.clone()
                .oneshot(post(
                    "/api/v2/breeding/progeny",
                    &progeny_body(
                        &format!("expd-p-{index:02}"),
                        &format!("EXPD-P{index:02}"),
                        &cross,
                        &next,
                    ),
                ))
                .await
                .unwrap();
            child = next;
        }
        let response = app
            .oneshot(post(
                "/api/v2/breeding/pedigree-lineage",
                &lineage_body(&[child.as_str()]),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn lineage_malformed_inputs_are_422() {
        let app = app(AppState::dev());
        // Empty set.
        let empty = app
            .clone()
            .oneshot(post(
                "/api/v2/breeding/pedigree-lineage",
                r#"{"individuals":[]}"#,
            ))
            .await
            .unwrap();
        assert_eq!(empty.status(), StatusCode::UNPROCESSABLE_ENTITY);
        // Duplicate individuals.
        let dup = app
            .clone()
            .oneshot(post(
                "/api/v2/breeding/pedigree-lineage",
                &lineage_body(&[
                    "01999999-0000-7000-8000-000000000105",
                    "01999999-0000-7000-8000-000000000105",
                ]),
            ))
            .await
            .unwrap();
        assert_eq!(dup.status(), StatusCode::UNPROCESSABLE_ENTITY);
        // Malformed UUID.
        let malformed = app
            .clone()
            .oneshot(post(
                "/api/v2/breeding/pedigree-lineage",
                &lineage_body(&["ghost"]),
            ))
            .await
            .unwrap();
        assert_eq!(malformed.status(), StatusCode::UNPROCESSABLE_ENTITY);
        // Self-parent cycle: offspring names itself through its cross.
        let project_id = register_project(&app, "cyc").await;
        let ego = "01999999-0000-7000-8000-000000000106";
        let selfed = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/breeding/crosses",
                    &cross_body("cyc-c-01", "LX-S", &project_id, None)
                        .replace("01999999-0000-7000-8000-000000000001", ego),
                ))
                .await
                .unwrap(),
        )
        .await["publicId"]
            .as_str()
            .unwrap()
            .to_owned();
        app.clone()
            .oneshot(post(
                "/api/v2/breeding/progeny",
                &progeny_body("cyc-p-01", "PC-1", &selfed, ego),
            ))
            .await
            .unwrap();
        let cyclic = app
            .oneshot(post(
                "/api/v2/breeding/pedigree-lineage",
                &lineage_body(&[ego]),
            ))
            .await
            .unwrap();
        assert_eq!(cyclic.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn lineage_without_identity_is_401() {
        let app = app(AppState::dev());
        let request = Request::builder()
            .method("POST")
            .uri("/api/v2/breeding/pedigree-lineage")
            .header("content-type", "application/json")
            .body(Body::from(lineage_body(&[
                "01999999-0000-7000-8000-000000000107",
            ])))
            .unwrap();
        let response = app.oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }
}
