//! L6 HTTP wall for the trial/study cell.
//!
//! ## Purpose
//! Translate REST/JSON into trial-cell registrations and reads. Identity
//! is verified at this wall (OIDC token, or development headers only under
//! the enabled development profile). Shared wall utilities
//! (correlation/metrics middleware, denial envelope) come from `bij-gateway`.
//!
//! ## Non-responsibilities
//! Trial data lives in the cell's store, never here. No cross-cell database
//! access, no ref resolution, no observation values, no event publication.
//! Unverifiable identity fails closed.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use bij_cell_trial::{
    CELL_TYPE_ID, LocationRegister, MemoryStore, ProgramRegister, PublicId, RegisterOutcome,
    SeasonRegister, StudyRegister, TRIAL_CAPABILITY, TRIAL_READ_PERMISSION, TRIAL_WRITE_PERMISSION,
    TrialCell, TrialCode, TrialRegister, TrialStore,
};
// The wire shapes live in the contract crate, not in this boundary. See the
// section header above and `bij-contract-trial`'s module documentation for why
// a contract is a separate concern from a router.
use bij_contract_trial::{
    CreateLocationBody, CreateProgramBody, CreateSeasonBody, CreateStudyBody, CreateTrialBody,
    ListQuery, LocationView, Pagination, ProgramView, RecordListView, SeasonView, StudyView,
    TrialView,
};
use bij_gateway::{
    AuthContext, Metrics, RateLimiter, RequestScope, WallState, charge_write_budget, denial_status,
    health_json, ready_json, request_from_headers, wall, with_wall,
};
use bij_kernel::{Activation, Denial, IdempotencyKey, InstanceId, RequestContext};

/// Frozen public route surface of this boundary (OpenAPI drift-tested).
pub const TRIAL_PUBLIC_ROUTES: &[(&str, &str)] = &[
    ("GET", "/health"),
    ("GET", "/ready"),
    ("GET", "/metrics"),
    ("POST", "/api/v2/trials/programs"),
    ("GET", "/api/v2/trials/programs"),
    ("GET", "/api/v2/trials/programs/by-code/{code}"),
    ("GET", "/api/v2/trials/programs/{publicId}"),
    ("POST", "/api/v2/trials/locations"),
    ("GET", "/api/v2/trials/locations"),
    ("GET", "/api/v2/trials/locations/by-code/{code}"),
    ("GET", "/api/v2/trials/locations/{publicId}"),
    ("POST", "/api/v2/trials/seasons"),
    ("GET", "/api/v2/trials/seasons"),
    ("GET", "/api/v2/trials/seasons/by-code/{code}"),
    ("GET", "/api/v2/trials/seasons/{publicId}"),
    ("POST", "/api/v2/trials/trials"),
    ("GET", "/api/v2/trials/trials"),
    ("GET", "/api/v2/trials/trials/by-code/{code}"),
    ("GET", "/api/v2/trials/trials/{publicId}"),
    ("POST", "/api/v2/trials/studies"),
    ("GET", "/api/v2/trials/studies"),
    ("GET", "/api/v2/trials/studies/by-code/{code}"),
    ("GET", "/api/v2/trials/studies/{publicId}"),
];

/// Documented request body limit at this boundary.
pub const TRIAL_MAX_BODY_BYTES: usize = 16 * 1024;

/// Documented default page size; the cell clamps larger requests.
pub const TRIAL_DEFAULT_PAGE_SIZE: u64 = 50;

pub struct AppState<S: TrialStore> {
    pub cell: tokio::sync::Mutex<TrialCell<S>>,
    pub auth: AuthContext,
    pub metrics: Arc<Metrics>,
    pub rate_limiter: Arc<RateLimiter>,
}

/// The two admission scopes this boundary uses. The capability and the
/// permission strings are the cell's own; the request assembly, identity
/// resolution, and clock read are the shared shell's.
const READ_SCOPE: RequestScope = RequestScope::new(TRIAL_CAPABILITY, TRIAL_READ_PERMISSION, 1);
const WRITE_SCOPE: RequestScope = RequestScope::new(TRIAL_CAPABILITY, TRIAL_WRITE_PERMISSION, 1);

/// Short cell name, used to derive the development fixture instance id.
const TRIAL_CELL: &str = "trial";

/// The development fixture instance, from the shared identity module.
pub fn dev_instance_id() -> InstanceId {
    bij_gateway::dev::dev_instance_id(TRIAL_CELL)
}

/// Development activation from the shared module: the fixture placement
/// plus any tenants an operator declared in the environment.
pub fn dev_activation() -> Activation {
    bij_gateway::dev::configured_dev_activation(CELL_TYPE_ID, dev_instance_id(), TRIAL_CAPABILITY)
}

/// Lets the shared wall middleware reach this boundary's metrics registry.
impl<S: TrialStore + Send + Sync + 'static> WallState for AppState<S> {
    fn wall_metrics(&self) -> Arc<Metrics> {
        self.metrics.clone()
    }
}

impl<S: TrialStore> AppState<S> {
    pub fn new(auth: AuthContext, cell: TrialCell<S>) -> Arc<Self> {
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
            TrialCell::new(dev_activation(), MemoryStore::default()),
        )
    }
}

impl AppState<bij_cell_trial::PostgresTrialStore> {
    pub fn postgres(pool: sqlx::PgPool, auth: AuthContext) -> Arc<Self> {
        Arc::new(Self {
            cell: tokio::sync::Mutex::new(TrialCell::new(
                dev_activation(),
                bij_cell_trial::PostgresTrialStore::new(pool),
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

impl StoreReady for bij_cell_trial::PostgresTrialStore {
    async fn store_ready(&self) -> bool {
        self.ping().await
    }
}

pub fn app<S: TrialStore + StoreReady + Send + Sync + 'static>(state: Arc<AppState<S>>) -> Router {
    let routes = Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/metrics", get(metrics))
        .route(
            "/api/v2/trials/programs",
            get(list_programs).post(create_program),
        )
        .route(
            "/api/v2/trials/programs/by-code/{code}",
            get(get_program_by_code),
        )
        .route("/api/v2/trials/programs/{public_id}", get(get_program))
        .route(
            "/api/v2/trials/locations",
            get(list_locations).post(create_location),
        )
        .route(
            "/api/v2/trials/locations/by-code/{code}",
            get(get_location_by_code),
        )
        .route("/api/v2/trials/locations/{public_id}", get(get_location))
        .route(
            "/api/v2/trials/seasons",
            get(list_seasons).post(create_season),
        )
        .route(
            "/api/v2/trials/seasons/by-code/{code}",
            get(get_season_by_code),
        )
        .route("/api/v2/trials/seasons/{public_id}", get(get_season))
        .route("/api/v2/trials/trials", get(list_trials).post(create_trial))
        .route(
            "/api/v2/trials/trials/by-code/{code}",
            get(get_trial_by_code),
        )
        .route("/api/v2/trials/trials/{public_id}", get(get_trial))
        .route(
            "/api/v2/trials/studies",
            get(list_studies).post(create_study),
        )
        .route(
            "/api/v2/trials/studies/by-code/{code}",
            get(get_study_by_code),
        )
        .route("/api/v2/trials/studies/{public_id}", get(get_study));
    with_wall(routes, state.clone(), TRIAL_MAX_BODY_BYTES).with_state(state)
}

async fn health() -> Json<serde_json::Value> {
    health_json(CELL_TYPE_ID, false)
}

async fn ready<S: TrialStore + StoreReady + Send + Sync + 'static>(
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

async fn metrics<S: TrialStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
) -> String {
    state.metrics.render()
}

// Request/response bodies.
//
// These live in `bij-contract-trial`, not here. The shapes are the wire
// contract, and a contract is a separate concern from a router: that crate
// owns them as transport-independent types, which is also what makes them
// generatable into JSON Schema and TypeScript. `tests/contract_parity.rs`
// proves those two descriptions agree with the frozen
// `openapi/trial-v1.json`.
//
// The bodies remain cell-owned shapes and never BrAPI-shaped.
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Pagination.
//
// The clamp lives in `bij_gateway::PaginationView::new`, which is the shared
// shell and therefore the enforced bound. `bij_contract_trial::Pagination` is
// the shape only: it cannot clamp, because a data type that silently changed a
// caller's page size would be a contract violation hiding inside a value. The
// conversion is written here, at the seam, so the enforced bound and the
// documented bound are compared in one place.
// ---------------------------------------------------------------------------

fn pagination(envelope: bij_gateway::PaginationView) -> Pagination {
    Pagination {
        page: envelope.page,
        page_size: envelope.page_size,
        total: envelope.total,
    }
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

fn check_write_budget<S: TrialStore>(
    state: &Arc<AppState<S>>,
    request: &RequestContext,
) -> Result<(), GatewayError> {
    if !charge_write_budget(&state.rate_limiter, request, bij_gateway::real_now_secs()) {
        return Err(GatewayError::RateLimited);
    }
    Ok(())
}

async fn create_program<S: TrialStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<CreateProgramBody>,
) -> Result<Json<ProgramView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, WRITE_SCOPE).await?;
    check_write_budget(&state, &request)?;
    let command = ProgramRegister::parse(
        parse_public_id(&body.public_id)?,
        body.code,
        body.name,
        body.objective,
        body.lead_person,
        IdempotencyKey::parse(body.idempotency_key)?,
    )?;
    let mut cell = state.cell.lock().await;
    let outcome = cell.register_program(&request, command).await?;
    Ok(Json(match outcome {
        RegisterOutcome::Applied(entry) => program_view(entry, false),
        RegisterOutcome::Replayed(entry) => program_view(entry, true),
    }))
}

async fn list_programs<S: TrialStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<RecordListView<ProgramView>>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let filter = bij_cell_trial::RecordFilter {
        search: query.search,
    };
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(TRIAL_DEFAULT_PAGE_SIZE);
    let cell = state.cell.lock().await;
    let result = cell
        .read_program_page(&request, &filter, page, page_size)
        .await?;
    Ok(Json(RecordListView {
        data: result
            .entries
            .into_iter()
            .map(|entry| program_view(entry, false))
            .collect(),
        pagination: pagination(bij_gateway::PaginationView::new(
            page,
            page_size,
            result.total,
        )),
    }))
}

async fn get_program<S: TrialStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(public_id): Path<String>,
) -> Result<Json<ProgramView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let public_id = PublicId::parse(&public_id)?;
    let cell = state.cell.lock().await;
    match cell.read_program(&request, public_id).await? {
        Some(entry) => Ok(Json(program_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

async fn get_program_by_code<S: TrialStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Json<ProgramView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let code = TrialCode::parse(code)?;
    let cell = state.cell.lock().await;
    match cell.read_program_by_code(&request, &code).await? {
        Some(entry) => Ok(Json(program_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

fn program_view(entry: bij_cell_trial::ProgramEntry, replayed: bool) -> ProgramView {
    ProgramView {
        public_id: entry.public_id.to_string(),
        code: entry.code.to_string(),
        name: entry.name,
        objective: entry.objective,
        lead_person: entry.lead_person,
        replayed,
    }
}

async fn create_location<S: TrialStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<CreateLocationBody>,
) -> Result<Json<LocationView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, WRITE_SCOPE).await?;
    check_write_budget(&state, &request)?;
    let command = LocationRegister::parse(
        parse_public_id(&body.public_id)?,
        body.code,
        body.name,
        body.location_type,
        body.country_code,
        IdempotencyKey::parse(body.idempotency_key)?,
    )?;
    let mut cell = state.cell.lock().await;
    let outcome = cell.register_location(&request, command).await?;
    Ok(Json(match outcome {
        RegisterOutcome::Applied(entry) => location_view(entry, false),
        RegisterOutcome::Replayed(entry) => location_view(entry, true),
    }))
}

async fn list_locations<S: TrialStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<RecordListView<LocationView>>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let filter = bij_cell_trial::RecordFilter {
        search: query.search,
    };
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(TRIAL_DEFAULT_PAGE_SIZE);
    let cell = state.cell.lock().await;
    let result = cell
        .read_location_page(&request, &filter, page, page_size)
        .await?;
    Ok(Json(RecordListView {
        data: result
            .entries
            .into_iter()
            .map(|entry| location_view(entry, false))
            .collect(),
        pagination: pagination(bij_gateway::PaginationView::new(
            page,
            page_size,
            result.total,
        )),
    }))
}

async fn get_location<S: TrialStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(public_id): Path<String>,
) -> Result<Json<LocationView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let public_id = PublicId::parse(&public_id)?;
    let cell = state.cell.lock().await;
    match cell.read_location(&request, public_id).await? {
        Some(entry) => Ok(Json(location_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

async fn get_location_by_code<S: TrialStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Json<LocationView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let code = TrialCode::parse(code)?;
    let cell = state.cell.lock().await;
    match cell.read_location_by_code(&request, &code).await? {
        Some(entry) => Ok(Json(location_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

fn location_view(entry: bij_cell_trial::LocationEntry, replayed: bool) -> LocationView {
    LocationView {
        public_id: entry.public_id.to_string(),
        code: entry.code.to_string(),
        name: entry.name,
        location_type: entry.location_type,
        country_code: entry.country_code,
        replayed,
    }
}

async fn create_season<S: TrialStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<CreateSeasonBody>,
) -> Result<Json<SeasonView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, WRITE_SCOPE).await?;
    check_write_budget(&state, &request)?;
    let command = SeasonRegister::parse(
        parse_public_id(&body.public_id)?,
        body.code,
        body.name,
        body.year,
        IdempotencyKey::parse(body.idempotency_key)?,
    )?;
    let mut cell = state.cell.lock().await;
    let outcome = cell.register_season(&request, command).await?;
    Ok(Json(match outcome {
        RegisterOutcome::Applied(entry) => season_view(entry, false),
        RegisterOutcome::Replayed(entry) => season_view(entry, true),
    }))
}

async fn list_seasons<S: TrialStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<RecordListView<SeasonView>>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let filter = bij_cell_trial::RecordFilter {
        search: query.search,
    };
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(TRIAL_DEFAULT_PAGE_SIZE);
    let cell = state.cell.lock().await;
    let result = cell
        .read_season_page(&request, &filter, page, page_size)
        .await?;
    Ok(Json(RecordListView {
        data: result
            .entries
            .into_iter()
            .map(|entry| season_view(entry, false))
            .collect(),
        pagination: pagination(bij_gateway::PaginationView::new(
            page,
            page_size,
            result.total,
        )),
    }))
}

async fn get_season<S: TrialStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(public_id): Path<String>,
) -> Result<Json<SeasonView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let public_id = PublicId::parse(&public_id)?;
    let cell = state.cell.lock().await;
    match cell.read_season(&request, public_id).await? {
        Some(entry) => Ok(Json(season_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

async fn get_season_by_code<S: TrialStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Json<SeasonView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let code = TrialCode::parse(code)?;
    let cell = state.cell.lock().await;
    match cell.read_season_by_code(&request, &code).await? {
        Some(entry) => Ok(Json(season_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

fn season_view(entry: bij_cell_trial::SeasonEntry, replayed: bool) -> SeasonView {
    SeasonView {
        public_id: entry.public_id.to_string(),
        code: entry.code.to_string(),
        name: entry.name,
        year: entry.year,
        replayed,
    }
}

async fn create_trial<S: TrialStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<CreateTrialBody>,
) -> Result<Json<TrialView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, WRITE_SCOPE).await?;
    check_write_budget(&state, &request)?;
    let command = TrialRegister::parse(
        parse_public_id(&body.public_id)?,
        body.code,
        body.name,
        PublicId::parse(&body.program_id)?,
        body.description,
        IdempotencyKey::parse(body.idempotency_key)?,
    )?;
    let mut cell = state.cell.lock().await;
    let outcome = cell.register_trial(&request, command).await?;
    Ok(Json(match outcome {
        RegisterOutcome::Applied(entry) => trial_view(entry, false),
        RegisterOutcome::Replayed(entry) => trial_view(entry, true),
    }))
}

async fn list_trials<S: TrialStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<RecordListView<TrialView>>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let filter = bij_cell_trial::RecordFilter {
        search: query.search,
    };
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(TRIAL_DEFAULT_PAGE_SIZE);
    let cell = state.cell.lock().await;
    let result = cell
        .read_trial_page(&request, &filter, page, page_size)
        .await?;
    Ok(Json(RecordListView {
        data: result
            .entries
            .into_iter()
            .map(|entry| trial_view(entry, false))
            .collect(),
        pagination: pagination(bij_gateway::PaginationView::new(
            page,
            page_size,
            result.total,
        )),
    }))
}

async fn get_trial<S: TrialStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(public_id): Path<String>,
) -> Result<Json<TrialView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let public_id = PublicId::parse(&public_id)?;
    let cell = state.cell.lock().await;
    match cell.read_trial(&request, public_id).await? {
        Some(entry) => Ok(Json(trial_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

async fn get_trial_by_code<S: TrialStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Json<TrialView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let code = TrialCode::parse(code)?;
    let cell = state.cell.lock().await;
    match cell.read_trial_by_code(&request, &code).await? {
        Some(entry) => Ok(Json(trial_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

fn trial_view(entry: bij_cell_trial::TrialEntry, replayed: bool) -> TrialView {
    TrialView {
        public_id: entry.public_id.to_string(),
        code: entry.code.to_string(),
        name: entry.name,
        program_id: entry.program_id.to_string(),
        description: entry.description,
        replayed,
    }
}

async fn create_study<S: TrialStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<CreateStudyBody>,
) -> Result<Json<StudyView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, WRITE_SCOPE).await?;
    check_write_budget(&state, &request)?;
    let command = StudyRegister::parse(
        parse_public_id(&body.public_id)?,
        body.code,
        body.name,
        PublicId::parse(&body.trial_id)?,
        PublicId::parse(&body.location_id)?,
        PublicId::parse(&body.season_id)?,
        body.study_type,
        body.description,
        body.layout_refs.unwrap_or_default(),
        IdempotencyKey::parse(body.idempotency_key)?,
    )?;
    let mut cell = state.cell.lock().await;
    let outcome = cell.register_study(&request, command).await?;
    Ok(Json(match outcome {
        RegisterOutcome::Applied(entry) => study_view(entry, false),
        RegisterOutcome::Replayed(entry) => study_view(entry, true),
    }))
}

async fn list_studies<S: TrialStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<RecordListView<StudyView>>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let filter = bij_cell_trial::StudyFilter {
        search: query.search,
        trial_code: query.trial_code,
    };
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(TRIAL_DEFAULT_PAGE_SIZE);
    let cell = state.cell.lock().await;
    let result = cell
        .read_study_page(&request, &filter, page, page_size)
        .await?;
    Ok(Json(RecordListView {
        data: result
            .entries
            .into_iter()
            .map(|entry| study_view(entry, false))
            .collect(),
        pagination: pagination(bij_gateway::PaginationView::new(
            page,
            page_size,
            result.total,
        )),
    }))
}

async fn get_study<S: TrialStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(public_id): Path<String>,
) -> Result<Json<StudyView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let public_id = PublicId::parse(&public_id)?;
    let cell = state.cell.lock().await;
    match cell.read_study(&request, public_id).await? {
        Some(entry) => Ok(Json(study_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

async fn get_study_by_code<S: TrialStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Json<StudyView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let code = TrialCode::parse(code)?;
    let cell = state.cell.lock().await;
    match cell.read_study_by_code(&request, &code).await? {
        Some(entry) => Ok(Json(study_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

fn study_view(entry: bij_cell_trial::StudyEntry, replayed: bool) -> StudyView {
    StudyView {
        public_id: entry.public_id.to_string(),
        code: entry.code.to_string(),
        name: entry.name,
        trial_id: entry.trial_id.to_string(),
        location_id: entry.location_id.to_string(),
        season_id: entry.season_id.to_string(),
        study_type: entry.study_type,
        description: entry.description,
        layout_refs: entry.layout_refs,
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
                "no trial record with that id exists for this tenant".to_owned(),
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

    fn program_body(key: &str, code: &str) -> String {
        format!(
            r#"{{"code":"{code}","name":"Rainfed Rice Program","objective":"Drought tolerance","leadPerson":"Dr. Rao","idempotencyKey":"{key}"}}"#
        )
    }

    async fn body_json(response: Response) -> serde_json::Value {
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn register_chain(app: &Router) -> (String, String, String, String) {
        let program = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/trials/programs",
                    &program_body("chain-p-01", "PRG"),
                ))
                .await
                .unwrap(),
        )
        .await;
        let location = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/trials/locations",
                    r#"{"code":"HYD","name":"Hyderabad Station","locationType":"research station","countryCode":"IND","idempotencyKey":"chain-l-01"}"#,
                ))
                .await
                .unwrap(),
        )
        .await;
        let season = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/trials/seasons",
                    r#"{"code":"K24","name":"Kharif 2024","year":2024,"idempotencyKey":"chain-s-01"}"#,
                ))
                .await
                .unwrap(),
        )
        .await;
        let trial = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/trials/trials",
                    &format!(
                        r#"{{"code":"T24","name":"Drought trial 2024","programId":"{}","idempotencyKey":"chain-t-01"}}"#,
                        program["publicId"].as_str().unwrap()
                    ),
                ))
                .await
                .unwrap(),
        )
        .await;
        (
            program["publicId"].as_str().unwrap().to_owned(),
            location["publicId"].as_str().unwrap().to_owned(),
            season["publicId"].as_str().unwrap().to_owned(),
            trial["publicId"].as_str().unwrap().to_owned(),
        )
    }

    fn study_body(
        key: &str,
        code: &str,
        trial_id: &str,
        location_id: &str,
        season_id: &str,
    ) -> String {
        format!(
            r#"{{"code":"{code}","name":"Hyderabad kharif study","trialId":"{trial_id}","locationId":"{location_id}","seasonId":"{season_id}","studyType":"phenotyping","layoutRefs":["LAYOUT-1"],"idempotencyKey":"{key}"}}"#
        )
    }

    #[tokio::test]
    async fn accepted_chain_returns_views() {
        let app = app(AppState::dev());
        let (program_id, location_id, season_id, trial_id) = register_chain(&app).await;
        let response = app
            .clone()
            .oneshot(post(
                "/api/v2/trials/studies",
                &study_body("study-01", "ST24-HYD", &trial_id, &location_id, &season_id),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(body["code"], "ST24-HYD");
        assert_eq!(body["trialId"], trial_id);
        assert_eq!(body["replayed"], false);
        let _ = program_id;
    }

    #[tokio::test]
    async fn identical_replay_returns_same_public_id() {
        let app = app(AppState::dev());
        let first = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/trials/programs",
                    &program_body("replay-key-01", "PRG"),
                ))
                .await
                .unwrap(),
        )
        .await;
        let second = app
            .oneshot(post(
                "/api/v2/trials/programs",
                &program_body("replay-key-01", "PRG"),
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
                "/api/v2/trials/programs",
                &program_body("conflict-key-01", "PRG"),
            ))
            .await
            .unwrap();
        let conflicting =
            r#"{"code":"PRG","name":"Irrigated Wheat Program","idempotencyKey":"conflict-key-01"}"#;
        let response = app
            .oneshot(post("/api/v2/trials/programs", conflicting))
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
                "/api/v2/trials/programs",
                &program_body("dup-key-01", "PRG"),
            ))
            .await
            .unwrap();
        let duplicate =
            r#"{"code":"PRG","name":"Rainfed Rice Program","idempotencyKey":"dup-key-02"}"#;
        let response = app
            .oneshot(post("/api/v2/trials/programs", duplicate))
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
                "/api/v2/trials/programs",
                r#"{"code":"","name":"Rainfed Rice Program","idempotencyKey":"bad-key-01"}"#,
            ),
            (
                "/api/v2/trials/locations",
                r#"{"code":"HYD","name":"Hyderabad","countryCode":"INDIA","idempotencyKey":"bad-key-02"}"#,
            ),
            (
                "/api/v2/trials/seasons",
                r#"{"code":"K24","name":"Kharif 2024","year":1700,"idempotencyKey":"bad-key-03"}"#,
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
        let trial_missing_program = format!(
            r#"{{"code":"TX","name":"Orphan trial","programId":"{missing}","idempotencyKey":"miss-key-01"}}"#
        );
        let response = app
            .clone()
            .oneshot(post("/api/v2/trials/trials", &trial_missing_program))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);

        let (_, _location_id, season_id, trial_id) = register_chain(&app).await;
        let study_missing_location = format!(
            r#"{{"code":"SX","name":"Orphan study","trialId":"{trial_id}","locationId":"{missing}","seasonId":"{season_id}","idempotencyKey":"miss-key-02"}}"#
        );
        let response = app
            .oneshot(post("/api/v2/trials/studies", &study_missing_location))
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
                    "/api/v2/trials/programs",
                    &program_body("read-key-01", "PRG"),
                ))
                .await
                .unwrap(),
        )
        .await;
        let public_id = created["publicId"].as_str().unwrap();

        let detail = app
            .clone()
            .oneshot(get(&format!("/api/v2/trials/programs/{public_id}")))
            .await
            .unwrap();
        assert_eq!(detail.status(), StatusCode::OK);

        let by_code = app
            .clone()
            .oneshot(get("/api/v2/trials/programs/by-code/PRG"))
            .await
            .unwrap();
        assert_eq!(by_code.status(), StatusCode::OK);
        let by_code = body_json(by_code).await;
        assert_eq!(by_code["publicId"], public_id);

        let missing = app
            .clone()
            .oneshot(get(
                "/api/v2/trials/programs/01999999-0000-7000-8000-000000000000",
            ))
            .await
            .unwrap();
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);

        let missing_code = app
            .oneshot(get("/api/v2/trials/programs/by-code/NOPE"))
            .await
            .unwrap();
        assert_eq!(missing_code.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn study_list_filters_by_trial_code() {
        let app = app(AppState::dev());
        let (program_id, location_id, season_id, trial_id) = register_chain(&app).await;
        app.clone()
            .oneshot(post(
                "/api/v2/trials/trials",
                &format!(
                    r#"{{"code":"T2","name":"Second trial","programId":"{program_id}","idempotencyKey":"sf-trial-02"}}"#
                ),
            ))
            .await
            .unwrap();
        let trial2_id = body_json(
            app.clone()
                .oneshot(get("/api/v2/trials/trials/by-code/T2"))
                .await
                .unwrap(),
        )
        .await["publicId"]
            .as_str()
            .unwrap()
            .to_owned();
        app.clone()
            .oneshot(post(
                "/api/v2/trials/studies",
                &study_body("sf-study-01", "S-T24", &trial_id, &location_id, &season_id),
            ))
            .await
            .unwrap();
        app.clone()
            .oneshot(post(
                "/api/v2/trials/studies",
                &study_body("sf-study-02", "S-T2", &trial2_id, &location_id, &season_id),
            ))
            .await
            .unwrap();

        let filtered = app
            .oneshot(get("/api/v2/trials/studies?trialCode=T2"))
            .await
            .unwrap();
        assert_eq!(filtered.status(), StatusCode::OK);
        let body = body_json(filtered).await;
        assert_eq!(body["pagination"]["total"], 1);
        assert_eq!(body["data"][0]["code"], "S-T2");
    }

    #[tokio::test]
    async fn programs_list_is_paginated_and_ordered() {
        let app = app(AppState::dev());
        for (index, code) in ["ZZ-9", "AA-1", "MM-5"].iter().enumerate() {
            app.clone()
                .oneshot(post(
                    "/api/v2/trials/programs",
                    &program_body(&format!("pg-key-0{index}"), code),
                ))
                .await
                .unwrap();
        }
        let listed = app
            .oneshot(get("/api/v2/trials/programs?page=1&pageSize=2"))
            .await
            .unwrap();
        assert_eq!(listed.status(), StatusCode::OK);
        let body = body_json(listed).await;
        assert_eq!(body["data"].as_array().unwrap().len(), 2);
        assert_eq!(body["pagination"]["total"], 3);
        assert_eq!(body["data"][0]["code"], "AA-1");
        assert_eq!(body["data"][1]["code"], "MM-5");
    }

    #[tokio::test]
    async fn missing_identity_fails_closed() {
        let app = app(AppState::dev());
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/trials/programs")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"code":"PRG","name":"Rainfed Rice Program","idempotencyKey":"noid-key-01"}"#,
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
                    .uri("/api/v2/trials/programs")
                    .header("content-type", "application/json")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(Body::from(vec![b'x'; TRIAL_MAX_BODY_BYTES + 1]))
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
                    "/api/v2/trials/programs",
                    &program_body(&format!("rate-key-{index:03}"), &format!("RATE-{index:03}")),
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
        assert_eq!(body["cellType"], "cell_type.trial_study");

        let ready = app.clone().oneshot(get("/ready")).await.unwrap();
        assert_eq!(ready.status(), StatusCode::OK);

        let metrics = app.oneshot(get("/metrics")).await.unwrap();
        assert_eq!(metrics.status(), StatusCode::OK);
    }
}
