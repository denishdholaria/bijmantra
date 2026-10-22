//! L6 HTTP wall for the germplasm passport cell.
//!
//! ## Purpose
//! Translate REST/JSON into germplasm-cell registrations and reads. Identity
//! is verified at this wall (OIDC token, or development headers only under
//! the enabled development profile). Shared wall utilities
//! (correlation/metrics middleware, denial envelope) come from `bij-gateway`.
//!
//! ## Non-responsibilities
//! Accession data lives in the cell's store, never here. No cross-cell
//! database access, no pedigree resolution, no event publication.
//! Unverifiable identity fails closed.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use bij_cell_germplasm::{
    AccessionFilter, AccessionNumber, CELL_TYPE_ID, GERMPLASM_CAPABILITY,
    GERMPLASM_READ_PERMISSION, GERMPLASM_WRITE_PERMISSION, GermplasmCell, GermplasmRegister,
    GermplasmStore, MemoryStore, PublicId, RegisterOutcome,
};
use bij_gateway::{
    AuthContext, Metrics, RateLimiter, RequestScope, WallState, charge_write_budget, denial_status,
    health_json, ready_json, request_from_headers, wall, with_wall,
};
use bij_kernel::{Activation, Denial, IdempotencyKey, InstanceId};
use serde::{Deserialize, Serialize};

/// Frozen public route surface of this boundary (OpenAPI drift-tested).
pub const GERMPLASM_PUBLIC_ROUTES: &[(&str, &str)] = &[
    ("GET", "/health"),
    ("GET", "/ready"),
    ("GET", "/metrics"),
    ("POST", "/api/v2/germplasm/accessions"),
    ("GET", "/api/v2/germplasm/accessions"),
    ("GET", "/api/v2/germplasm/accessions/filters"),
    ("GET", "/api/v2/germplasm/accessions/by-number/{number}"),
    ("GET", "/api/v2/germplasm/accessions/{publicId}"),
];

/// Documented request body limit at this boundary.
pub const GERMPLASM_MAX_BODY_BYTES: usize = 16 * 1024;

/// Documented default page size; the cell clamps larger requests.
pub const GERMPLASM_DEFAULT_PAGE_SIZE: u64 = 50;

pub struct AppState<S: GermplasmStore> {
    pub cell: tokio::sync::Mutex<GermplasmCell<S>>,
    pub auth: AuthContext,
    pub metrics: Arc<Metrics>,
    pub rate_limiter: Arc<RateLimiter>,
}

/// The two admission scopes this boundary uses. The capability and the
/// permission strings are the cell's own; the request assembly, identity
/// resolution, and clock read are the shared shell's.
const READ_SCOPE: RequestScope =
    RequestScope::new(GERMPLASM_CAPABILITY, GERMPLASM_READ_PERMISSION, 1);
const WRITE_SCOPE: RequestScope =
    RequestScope::new(GERMPLASM_CAPABILITY, GERMPLASM_WRITE_PERMISSION, 1);

/// Short cell name, used to derive the development fixture instance id.
const GERMPLASM_CELL: &str = "germplasm";

/// The development fixture instance, from the shared identity module.
pub fn dev_instance_id() -> InstanceId {
    bij_gateway::dev::dev_instance_id(GERMPLASM_CELL)
}

/// Development activation from the shared module: the fixture placement
/// plus any tenants an operator declared in the environment.
pub fn dev_activation() -> Activation {
    bij_gateway::dev::configured_dev_activation(CELL_TYPE_ID, dev_instance_id(), GERMPLASM_CAPABILITY)
}

/// Lets the shared wall middleware reach this boundary's metrics registry.
impl<S: GermplasmStore + Send + Sync + 'static> WallState for AppState<S> {
    fn wall_metrics(&self) -> Arc<Metrics> {
        self.metrics.clone()
    }
}

impl<S: GermplasmStore> AppState<S> {
    pub fn new(auth: AuthContext, cell: GermplasmCell<S>) -> Arc<Self> {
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
            GermplasmCell::new(dev_activation(), MemoryStore::default()),
        )
    }
}

impl AppState<bij_cell_germplasm::PostgresGermplasmStore> {
    pub fn postgres(pool: sqlx::PgPool, auth: AuthContext) -> Arc<Self> {
        Arc::new(Self {
            cell: tokio::sync::Mutex::new(GermplasmCell::new(
                dev_activation(),
                bij_cell_germplasm::PostgresGermplasmStore::new(pool),
            )),
            auth,
            metrics: Arc::new(Metrics::default()),
            rate_limiter: Arc::new(RateLimiter::default()),
        })
    }
}

/// Store reachability for the readiness probe. Defined locally (not reused
/// from the seedlot boundary) so this boundary never depends on another
/// cell's types: the orphan rule forbids implementing a foreign trait for a
/// foreign type, and the cell crate must not depend on any gateway.
pub trait StoreReady {
    fn store_ready(&self) -> impl std::future::Future<Output = bool> + Send;
}

impl StoreReady for MemoryStore {
    async fn store_ready(&self) -> bool {
        true
    }
}

impl StoreReady for bij_cell_germplasm::PostgresGermplasmStore {
    async fn store_ready(&self) -> bool {
        self.ping().await
    }
}

pub fn app<S: GermplasmStore + StoreReady + Send + Sync + 'static>(
    state: Arc<AppState<S>>,
) -> Router {
    let routes = Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/metrics", get(metrics))
        .route(
            "/api/v2/germplasm/accessions",
            get(list_accessions).post(create_accession),
        )
        .route(
            "/api/v2/germplasm/accessions/filters",
            get(get_filter_values),
        )
        .route(
            "/api/v2/germplasm/accessions/by-number/{number}",
            get(get_by_number),
        )
        .route(
            "/api/v2/germplasm/accessions/{public_id}",
            get(get_accession),
        );
    with_wall(routes, state.clone(), GERMPLASM_MAX_BODY_BYTES).with_state(state)
}

async fn health() -> Json<serde_json::Value> {
    health_json(CELL_TYPE_ID, false)
}

async fn ready<S: GermplasmStore + StoreReady + Send + Sync + 'static>(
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

async fn metrics<S: GermplasmStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
) -> String {
    state.metrics.render()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateBody {
    accession_number: String,
    accession_name: Option<String>,
    genus: String,
    species: String,
    subtaxa: Option<String>,
    institute_code: Option<String>,
    origin_country: Option<String>,
    acquisition_date: Option<String>,
    biological_status: Option<String>,
    storage_type: Option<String>,
    pedigree_refs: Option<Vec<String>>,
    idempotency_key: String,
    public_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListQuery {
    search: Option<String>,
    genus: Option<String>,
    species: Option<String>,
    origin_country: Option<String>,
    page: Option<u64>,
    page_size: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AccessionView {
    public_id: String,
    accession_number: String,
    accession_name: Option<String>,
    genus: String,
    species: String,
    subtaxa: Option<String>,
    institute_code: Option<String>,
    origin_country: Option<String>,
    acquisition_date: Option<String>,
    biological_status: Option<String>,
    storage_type: Option<String>,
    pedigree_refs: Vec<String>,
    replayed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AccessionListView {
    data: Vec<AccessionView>,
    pagination: bij_gateway::PaginationView,
}

async fn create_accession<S: GermplasmStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<CreateBody>,
) -> Result<Json<AccessionView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, WRITE_SCOPE).await?;
    if !charge_write_budget(&state.rate_limiter, &request, bij_gateway::real_now_secs()) {
        return Err(GatewayError::RateLimited);
    }
    let command = GermplasmRegister::parse(
        match body.public_id {
            Some(value) => PublicId::parse(&value)?,
            None => PublicId::new_uuid7(),
        },
        body.accession_number,
        body.accession_name,
        body.genus,
        body.species,
        body.subtaxa,
        body.institute_code,
        body.origin_country,
        body.acquisition_date,
        body.biological_status,
        body.storage_type,
        body.pedigree_refs.unwrap_or_default(),
        IdempotencyKey::parse(body.idempotency_key)?,
    )?;
    let mut cell = state.cell.lock().await;
    let outcome = cell.register(&request, command).await?;
    Ok(Json(view_from_outcome(outcome)))
}

async fn list_accessions<S: GermplasmStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<AccessionListView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let filter = AccessionFilter {
        search: query.search,
        genus: query.genus,
        species: query.species,
        origin_country: query.origin_country,
    };
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(GERMPLASM_DEFAULT_PAGE_SIZE);
    let cell = state.cell.lock().await;
    let result = cell
        .read_accession_page(&request, &filter, page, page_size)
        .await?;
    Ok(Json(AccessionListView {
        data: result
            .entries
            .into_iter()
            .map(|entry| view_from_entry(entry, false))
            .collect(),
        pagination: bij_gateway::PaginationView::new(page, page_size, result.total),
    }))
}

async fn get_filter_values<S: GermplasmStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
) -> Result<Json<FilterValuesView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let cell = state.cell.lock().await;
    let values = cell.read_filter_values(&request).await?;
    Ok(Json(FilterValuesView {
        genus: values.genus,
        species: values.species,
        origins: values.origins,
        institutes: values.institutes,
    }))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct FilterValuesView {
    genus: Vec<String>,
    species: Vec<String>,
    origins: Vec<String>,
    institutes: Vec<String>,
}

async fn get_accession<S: GermplasmStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(public_id): Path<String>,
) -> Result<Json<AccessionView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let public_id = PublicId::parse(&public_id)?;
    let cell = state.cell.lock().await;
    match cell.read_accession(&request, public_id).await? {
        Some(entry) => Ok(Json(view_from_entry(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

async fn get_by_number<S: GermplasmStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(number): Path<String>,
) -> Result<Json<AccessionView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let number = AccessionNumber::parse(number)?;
    let cell = state.cell.lock().await;
    match cell.read_by_number(&request, &number).await? {
        Some(entry) => Ok(Json(view_from_entry(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

fn view_from_outcome(outcome: RegisterOutcome) -> AccessionView {
    match outcome {
        RegisterOutcome::Applied(entry) => view_from_entry(entry, false),
        RegisterOutcome::Replayed(entry) => view_from_entry(entry, true),
    }
}

fn view_from_entry(entry: bij_cell_germplasm::AccessionEntry, replayed: bool) -> AccessionView {
    AccessionView {
        public_id: entry.public_id.to_string(),
        accession_number: entry.accession_number.to_string(),
        accession_name: entry.accession_name,
        genus: entry.genus,
        species: entry.species,
        subtaxa: entry.subtaxa,
        institute_code: entry.institute_code,
        origin_country: entry.origin_country,
        acquisition_date: entry.acquisition_date,
        biological_status: entry.biological_status,
        storage_type: entry.storage_type,
        pedigree_refs: entry.pedigree_refs,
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
                "no accession with that id exists for this tenant".to_owned(),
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

    fn register_body(key: &str, number: &str) -> String {
        format!(
            r#"{{"accessionNumber":"{number}","accessionName":"IR64","genus":"Oryza","species":"sativa","instituteCode":"IRRI","originCountry":"PHL","acquisitionDate":"19680101","biologicalStatus":"400","storageType":"10","pedigreeRefs":["IR8"],"idempotencyKey":"{key}"}}"#
        )
    }

    async fn body_json(response: Response) -> serde_json::Value {
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[tokio::test]
    async fn accepted_registration_returns_view() {
        let app = app(AppState::dev());
        let response = app
            .oneshot(post(
                "/api/v2/germplasm/accessions",
                &register_body("accept-key-01", "ACC-1001"),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(body["accessionNumber"], "ACC-1001");
        assert_eq!(body["genus"], "Oryza");
        assert_eq!(body["replayed"], false);
    }

    #[tokio::test]
    async fn identical_replay_returns_same_public_id() {
        let app = app(AppState::dev());
        let first = app
            .clone()
            .oneshot(post(
                "/api/v2/germplasm/accessions",
                &register_body("replay-key-01", "ACC-2001"),
            ))
            .await
            .unwrap();
        let first = body_json(first).await;
        let second = app
            .oneshot(post(
                "/api/v2/germplasm/accessions",
                &register_body("replay-key-01", "ACC-2001"),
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
                "/api/v2/germplasm/accessions",
                &register_body("conflict-key-01", "ACC-3001"),
            ))
            .await
            .unwrap();
        let conflicting = r#"{"accessionNumber":"ACC-3001","genus":"Oryza","species":"glaberrima","idempotencyKey":"conflict-key-01"}"#;
        let response = app
            .oneshot(post("/api/v2/germplasm/accessions", conflicting))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
        let body = body_json(response).await;
        assert_eq!(body["error"]["code"], "idempotency_conflict");
    }

    #[tokio::test]
    async fn duplicate_accession_number_is_422_identity_collision() {
        let app = app(AppState::dev());
        app.clone()
            .oneshot(post(
                "/api/v2/germplasm/accessions",
                &register_body("dup-key-01", "ACC-4001"),
            ))
            .await
            .unwrap();
        let duplicate = r#"{"accessionNumber":"ACC-4001","genus":"Oryza","species":"glaberrima","idempotencyKey":"dup-key-02"}"#;
        let response = app
            .oneshot(post("/api/v2/germplasm/accessions", duplicate))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let body = body_json(response).await;
        assert_eq!(body["error"]["code"], "invalid_input");
    }

    #[tokio::test]
    async fn bad_passport_fields_are_422() {
        let app = app(AppState::dev());
        for body in [
            r#"{"accessionNumber":"","genus":"Oryza","species":"sativa","idempotencyKey":"bad-key-01"}"#,
            r#"{"accessionNumber":"ACC-1","genus":"","species":"sativa","idempotencyKey":"bad-key-02"}"#,
            r#"{"accessionNumber":"ACC-1","genus":"Oryza","species":"sativa","originCountry":"INDIA","idempotencyKey":"bad-key-03"}"#,
            r#"{"accessionNumber":"ACC-1","genus":"Oryza","species":"sativa","acquisitionDate":"15-01-2024","idempotencyKey":"bad-key-04"}"#,
            r#"{"accessionNumber":"ACC-1","genus":"Oryza","species":"sativa","biologicalStatus":"101","idempotencyKey":"bad-key-05"}"#,
        ] {
            let response = app
                .clone()
                .oneshot(post("/api/v2/germplasm/accessions", body))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        }
    }

    #[tokio::test]
    async fn detail_and_by_number_reads() {
        let app = app(AppState::dev());
        let created = app
            .clone()
            .oneshot(post(
                "/api/v2/germplasm/accessions",
                &register_body("read-key-01", "ACC-5001"),
            ))
            .await
            .unwrap();
        let created = body_json(created).await;
        let public_id = created["publicId"].as_str().unwrap();

        let detail = app
            .clone()
            .oneshot(get(&format!("/api/v2/germplasm/accessions/{public_id}")))
            .await
            .unwrap();
        assert_eq!(detail.status(), StatusCode::OK);

        let by_number = app
            .clone()
            .oneshot(get("/api/v2/germplasm/accessions/by-number/ACC-5001"))
            .await
            .unwrap();
        assert_eq!(by_number.status(), StatusCode::OK);
        let by_number = body_json(by_number).await;
        assert_eq!(by_number["publicId"], public_id);

        let missing = app
            .clone()
            .oneshot(get(
                "/api/v2/germplasm/accessions/01999999-0000-7000-8000-000000000000",
            ))
            .await
            .unwrap();
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);

        let missing_number = app
            .oneshot(get("/api/v2/germplasm/accessions/by-number/NOPE-1"))
            .await
            .unwrap();
        assert_eq!(missing_number.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn list_returns_paginated_envelope() {
        let app = app(AppState::dev());
        for (index, number) in ["LST-3", "LST-1", "LST-2"].iter().enumerate() {
            app.clone()
                .oneshot(post(
                    "/api/v2/germplasm/accessions",
                    &register_body(&format!("list-key-0{index}"), number),
                ))
                .await
                .unwrap();
        }
        let listed = app
            .oneshot(get("/api/v2/germplasm/accessions?page=1&pageSize=2"))
            .await
            .unwrap();
        assert_eq!(listed.status(), StatusCode::OK);
        let body = body_json(listed).await;
        assert_eq!(body["data"].as_array().unwrap().len(), 2);
        assert_eq!(body["pagination"]["total"], 3);
        assert_eq!(body["data"][0]["accessionNumber"], "LST-1");
        assert_eq!(body["data"][1]["accessionNumber"], "LST-2");
    }

    #[tokio::test]
    async fn missing_identity_fails_closed() {
        let app = app(AppState::dev());
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/germplasm/accessions")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"accessionNumber":"ACC-1","genus":"Oryza","species":"sativa","idempotencyKey":"noid-key-01"}"#,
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
                    .uri("/api/v2/germplasm/accessions")
                    .header("content-type", "application/json")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(Body::from(vec![b'x'; GERMPLASM_MAX_BODY_BYTES + 1]))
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
                    "/api/v2/germplasm/accessions",
                    &register_body(&format!("rate-key-{index:03}"), &format!("RATE-{index:03}")),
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
        assert_eq!(body["cellType"], "cell_type.germplasm_passport");

        let ready = app.clone().oneshot(get("/ready")).await.unwrap();
        assert_eq!(ready.status(), StatusCode::OK);

        let metrics = app.oneshot(get("/metrics")).await.unwrap();
        assert_eq!(metrics.status(), StatusCode::OK);
    }

    /// Discovery slice: substring search, origin filter, value lists.
    fn discovery_body(key: &str, number: &str, name: &str, origin: &str) -> String {
        format!(
            r#"{{"accessionNumber":"{number}","accessionName":"{name}","genus":"Oryza","species":"sativa","instituteCode":"IRRI","originCountry":"{origin}","biologicalStatus":"500","idempotencyKey":"{key}"}}"#
        )
    }

    async fn discovery_app() -> axum::Router {
        let app = app(AppState::dev());
        for (key, number, name, origin) in [
            ("disc-key-01", "DEMO-IRRI-001", "IR64", "PHL"),
            ("disc-key-02", "DEMO-CRRI-001", "Swarna", "IND"),
            ("disc-key-03", "DEMO-MP-001", "Sharbati", "IND"),
        ] {
            let response = app
                .clone()
                .oneshot(post(
                    "/api/v2/germplasm/accessions",
                    &discovery_body(key, number, name, origin),
                ))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
        }
        app
    }

    #[tokio::test]
    async fn discovery_search_is_substring_not_prefix() {
        let app = discovery_app().await;
        // Mid-string fragment: fails under prefix semantics.
        let response = app
            .clone()
            .oneshot(get("/api/v2/germplasm/accessions?search=MO-MP"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(body["pagination"]["total"], 1);
        assert_eq!(body["data"][0]["accessionNumber"], "DEMO-MP-001");
        // Name substring.
        let response = app
            .oneshot(get("/api/v2/germplasm/accessions?search=warna"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(body["pagination"]["total"], 1);
        assert_eq!(body["data"][0]["accessionNumber"], "DEMO-CRRI-001");
    }

    #[tokio::test]
    async fn discovery_search_folds_case_end_to_end() {
        let app = discovery_app().await;
        // Lowercase query over uppercase-stored numbers and capitalized names.
        let response = app
            .clone()
            .oneshot(get("/api/v2/germplasm/accessions?search=demo-mp-001"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(body["pagination"]["total"], 1);
        assert_eq!(body["data"][0]["accessionNumber"], "DEMO-MP-001");
        let response = app
            .oneshot(get("/api/v2/germplasm/accessions?search=SHARBATI"))
            .await
            .unwrap();
        let body = body_json(response).await;
        assert_eq!(body["pagination"]["total"], 1);
        assert_eq!(body["data"][0]["accessionNumber"], "DEMO-MP-001");
    }

    #[tokio::test]
    async fn discovery_origin_filter_combines_and_zero_result() {
        let app = discovery_app().await;
        let response = app
            .clone()
            .oneshot(get("/api/v2/germplasm/accessions?originCountry=IND"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(body["pagination"]["total"], 2);
        // Combined search + origin.
        let response = app
            .clone()
            .oneshot(get(
                "/api/v2/germplasm/accessions?search=DEMO&originCountry=PHL",
            ))
            .await
            .unwrap();
        let body = body_json(response).await;
        assert_eq!(body["pagination"]["total"], 1);
        assert_eq!(body["data"][0]["accessionNumber"], "DEMO-IRRI-001");
        // Zero-result is 200 with empty data, never 404.
        let response = app
            .oneshot(get("/api/v2/germplasm/accessions?search=ZZZ-NOPE"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(body["pagination"]["total"], 0);
        assert!(body["data"].as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn discovery_filters_endpoint_is_tenant_scoped() {
        let app = discovery_app().await;
        let response = app
            .clone()
            .oneshot(get("/api/v2/germplasm/accessions/filters"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(body["origins"], serde_json::json!(["IND", "PHL"]));
        assert_eq!(body["genus"], serde_json::json!(["Oryza"]));
        // The /filters path is a static route, not a publicId lookup.
        assert!(body.get("publicId").is_none());
        // Wrong tenant is denied, never an empty list.
        let foreign = Request::builder()
            .method("GET")
            .uri("/api/v2/germplasm/accessions/filters")
            .header("x-tenant-id", "tenant.99")
            .header("x-actor-id", "actor.1")
            .body(Body::empty())
            .unwrap();
        let denied = app.clone().oneshot(foreign).await.unwrap();
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);
        // Missing identity is unauthorized.
        let bare = Request::builder()
            .method("GET")
            .uri("/api/v2/germplasm/accessions")
            .body(Body::empty())
            .unwrap();
        let denied = app.oneshot(bare).await.unwrap();
        assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
    }
}
