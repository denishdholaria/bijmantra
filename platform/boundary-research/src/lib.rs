//! L6 HTTP wall for the research asset cell.
//!
//! ## Purpose
//! Translate REST/JSON into research-cell registrations and reads. Identity
//! is verified at this wall (OIDC token, or development headers only under
//! the enabled development profile). Shared wall utilities
//! (correlation/metrics middleware, denial envelope) come from `bij-gateway`.
//!
//! ## Non-responsibilities
//! Asset data lives in the cell's store, never here. No cross-cell database
//! access, no ref resolution, no DOI minting, no event publication.
//! Unverifiable identity fails closed.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use bij_cell_research::{
    AssetRegister, CELL_TYPE_ID, MemoryStore, PromotionRegister, PublicId, RESEARCH_CAPABILITY,
    RESEARCH_READ_PERMISSION, RESEARCH_WRITE_PERMISSION, RecordCode, RegisterOutcome, ResearchCell,
    ResearchStore,
};
use bij_gateway::{
    AuthContext, Metrics, RateLimiter, RequestScope, WallState, charge_write_budget, denial_status,
    health_json, ready_json, request_from_headers, wall, with_wall,
};
use bij_kernel::{Activation, Denial, IdempotencyKey, InstanceId, RequestContext};
use serde::{Deserialize, Serialize};

/// Frozen public route surface of this boundary (OpenAPI drift-tested).
pub const RESEARCH_PUBLIC_ROUTES: &[(&str, &str)] = &[
    ("GET", "/health"),
    ("GET", "/ready"),
    ("GET", "/metrics"),
    ("POST", "/api/v2/research/assets"),
    ("GET", "/api/v2/research/assets"),
    ("GET", "/api/v2/research/assets/by-code/{code}"),
    ("GET", "/api/v2/research/assets/{publicId}"),
    ("POST", "/api/v2/research/promotions"),
    ("GET", "/api/v2/research/promotions"),
    ("GET", "/api/v2/research/promotions/by-code/{code}"),
    ("GET", "/api/v2/research/promotions/{publicId}"),
];

/// Documented request body limit at this boundary.
pub const RESEARCH_MAX_BODY_BYTES: usize = 16 * 1024;

/// Documented default page size; the cell clamps larger requests.
pub const RESEARCH_DEFAULT_PAGE_SIZE: u64 = 50;

pub struct AppState<S: ResearchStore> {
    pub cell: tokio::sync::Mutex<ResearchCell<S>>,
    pub auth: AuthContext,
    pub metrics: Arc<Metrics>,
    pub rate_limiter: Arc<RateLimiter>,
}

/// The two admission scopes this boundary uses. The capability and the
/// permission strings are the cell's own; the request assembly, identity
/// resolution, and clock read are the shared shell's.
const READ_SCOPE: RequestScope =
    RequestScope::new(RESEARCH_CAPABILITY, RESEARCH_READ_PERMISSION, 1);
const WRITE_SCOPE: RequestScope =
    RequestScope::new(RESEARCH_CAPABILITY, RESEARCH_WRITE_PERMISSION, 1);

/// Short cell name, used to derive the development fixture instance id.
const RESEARCH_CELL: &str = "research";

/// The development fixture instance, from the shared identity module.
pub fn dev_instance_id() -> InstanceId {
    bij_gateway::dev::dev_instance_id(RESEARCH_CELL)
}

/// Development activation from the shared module: the fixture placement
/// plus any tenants an operator declared in the environment.
pub fn dev_activation() -> Activation {
    bij_gateway::dev::configured_dev_activation(CELL_TYPE_ID, dev_instance_id(), RESEARCH_CAPABILITY)
}

/// Lets the shared wall middleware reach this boundary's metrics registry.
impl<S: ResearchStore + Send + Sync + 'static> WallState for AppState<S> {
    fn wall_metrics(&self) -> Arc<Metrics> {
        self.metrics.clone()
    }
}

impl<S: ResearchStore> AppState<S> {
    pub fn new(auth: AuthContext, cell: ResearchCell<S>) -> Arc<Self> {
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
            ResearchCell::new(dev_activation(), MemoryStore::default()),
        )
    }
}

impl AppState<bij_cell_research::PostgresResearchStore> {
    pub fn postgres(pool: sqlx::PgPool, auth: AuthContext) -> Arc<Self> {
        Arc::new(Self {
            cell: tokio::sync::Mutex::new(ResearchCell::new(
                dev_activation(),
                bij_cell_research::PostgresResearchStore::new(pool),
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

impl StoreReady for bij_cell_research::PostgresResearchStore {
    async fn store_ready(&self) -> bool {
        self.ping().await
    }
}

pub fn app<S: ResearchStore + StoreReady + Send + Sync + 'static>(
    state: Arc<AppState<S>>,
) -> Router {
    let routes = Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/metrics", get(metrics))
        .route(
            "/api/v2/research/assets",
            get(list_assets).post(create_asset),
        )
        .route(
            "/api/v2/research/assets/by-code/{code}",
            get(get_asset_by_code),
        )
        .route("/api/v2/research/assets/{public_id}", get(get_asset))
        .route(
            "/api/v2/research/promotions",
            get(list_promotions).post(create_promotion),
        )
        .route(
            "/api/v2/research/promotions/by-code/{code}",
            get(get_promotion_by_code),
        )
        .route(
            "/api/v2/research/promotions/{public_id}",
            get(get_promotion),
        );
    with_wall(routes, state.clone(), RESEARCH_MAX_BODY_BYTES).with_state(state)
}

async fn health() -> Json<serde_json::Value> {
    health_json(CELL_TYPE_ID, false)
}

async fn ready<S: ResearchStore + StoreReady + Send + Sync + 'static>(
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

async fn metrics<S: ResearchStore + Send + Sync + 'static>(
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
struct CreateAssetBody {
    code: String,
    title: String,
    description: Option<String>,
    asset_kind: String,
    license: Option<String>,
    access: Option<String>,
    creators: Option<Vec<String>>,
    keywords: Option<Vec<String>>,
    version: Option<String>,
    data_standard: Option<String>,
    source_refs: Option<Vec<String>>,
    idempotency_key: String,
    public_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreatePromotionBody {
    code: String,
    name: String,
    asset_ref: String,
    decision: String,
    notes: Option<String>,
    idempotency_key: String,
    public_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListQuery {
    search: Option<String>,
    asset_code: Option<String>,
    page: Option<u64>,
    page_size: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AssetView {
    public_id: String,
    code: String,
    title: String,
    description: Option<String>,
    asset_kind: String,
    license: Option<String>,
    access: String,
    creators: Vec<String>,
    keywords: Vec<String>,
    version: Option<String>,
    data_standard: Option<String>,
    source_refs: Vec<String>,
    replayed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PromotionView {
    public_id: String,
    code: String,
    name: String,
    asset_ref: String,
    decision: String,
    notes: Option<String>,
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

fn check_write_budget<S: ResearchStore>(
    state: &Arc<AppState<S>>,
    request: &RequestContext,
) -> Result<(), GatewayError> {
    if !charge_write_budget(&state.rate_limiter, request, bij_gateway::real_now_secs()) {
        return Err(GatewayError::RateLimited);
    }
    Ok(())
}

async fn create_asset<S: ResearchStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<CreateAssetBody>,
) -> Result<Json<AssetView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, WRITE_SCOPE).await?;
    check_write_budget(&state, &request)?;
    let command = AssetRegister::parse(
        parse_public_id(&body.public_id)?,
        body.code,
        body.title,
        body.description,
        body.asset_kind,
        body.license,
        body.access,
        body.creators.unwrap_or_default(),
        body.keywords.unwrap_or_default(),
        body.version,
        body.data_standard,
        body.source_refs.unwrap_or_default(),
        IdempotencyKey::parse(body.idempotency_key)?,
    )?;
    let mut cell = state.cell.lock().await;
    let outcome = cell.register_asset(&request, command).await?;
    Ok(Json(match outcome {
        RegisterOutcome::Applied(entry) => asset_view(entry, false),
        RegisterOutcome::Replayed(entry) => asset_view(entry, true),
    }))
}

async fn list_assets<S: ResearchStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<RecordListView<AssetView>>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let filter = bij_cell_research::RecordFilter {
        search: query.search,
    };
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(RESEARCH_DEFAULT_PAGE_SIZE);
    let cell = state.cell.lock().await;
    let result = cell
        .read_asset_page(&request, &filter, page, page_size)
        .await?;
    Ok(Json(RecordListView {
        data: result
            .entries
            .into_iter()
            .map(|entry| asset_view(entry, false))
            .collect(),
        pagination: bij_gateway::PaginationView::new(page, page_size, result.total),
    }))
}

async fn get_asset<S: ResearchStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(public_id): Path<String>,
) -> Result<Json<AssetView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let public_id = PublicId::parse(&public_id)?;
    let cell = state.cell.lock().await;
    match cell.read_asset(&request, public_id).await? {
        Some(entry) => Ok(Json(asset_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

async fn get_asset_by_code<S: ResearchStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Json<AssetView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let code = RecordCode::parse(code)?;
    let cell = state.cell.lock().await;
    match cell.read_asset_by_code(&request, &code).await? {
        Some(entry) => Ok(Json(asset_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

fn asset_view(entry: bij_cell_research::AssetEntry, replayed: bool) -> AssetView {
    AssetView {
        public_id: entry.public_id.to_string(),
        code: entry.code.to_string(),
        title: entry.title,
        description: entry.description,
        asset_kind: entry.asset_kind,
        license: entry.license,
        access: entry.access,
        creators: entry.creators,
        keywords: entry.keywords,
        version: entry.version,
        data_standard: entry.data_standard,
        source_refs: entry.source_refs,
        replayed,
    }
}

async fn create_promotion<S: ResearchStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<CreatePromotionBody>,
) -> Result<Json<PromotionView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, WRITE_SCOPE).await?;
    check_write_budget(&state, &request)?;
    let command = PromotionRegister::parse(
        parse_public_id(&body.public_id)?,
        body.code,
        body.name,
        PublicId::parse(&body.asset_ref)?,
        body.decision,
        body.notes,
        IdempotencyKey::parse(body.idempotency_key)?,
    )?;
    let mut cell = state.cell.lock().await;
    let outcome = cell.register_promotion(&request, command).await?;
    Ok(Json(match outcome {
        RegisterOutcome::Applied(entry) => promotion_view(entry, false),
        RegisterOutcome::Replayed(entry) => promotion_view(entry, true),
    }))
}

async fn list_promotions<S: ResearchStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<RecordListView<PromotionView>>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let filter = bij_cell_research::PromotionFilter {
        search: query.search,
        asset_code: query.asset_code,
    };
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(RESEARCH_DEFAULT_PAGE_SIZE);
    let cell = state.cell.lock().await;
    let result = cell
        .read_promotion_page(&request, &filter, page, page_size)
        .await?;
    Ok(Json(RecordListView {
        data: result
            .entries
            .into_iter()
            .map(|entry| promotion_view(entry, false))
            .collect(),
        pagination: bij_gateway::PaginationView::new(page, page_size, result.total),
    }))
}

async fn get_promotion<S: ResearchStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(public_id): Path<String>,
) -> Result<Json<PromotionView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let public_id = PublicId::parse(&public_id)?;
    let cell = state.cell.lock().await;
    match cell.read_promotion(&request, public_id).await? {
        Some(entry) => Ok(Json(promotion_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

async fn get_promotion_by_code<S: ResearchStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Json<PromotionView>, GatewayError> {
    let request = request_from_headers(&headers, &state.auth, READ_SCOPE).await?;
    let code = RecordCode::parse(code)?;
    let cell = state.cell.lock().await;
    match cell.read_promotion_by_code(&request, &code).await? {
        Some(entry) => Ok(Json(promotion_view(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

fn promotion_view(entry: bij_cell_research::PromotionEntry, replayed: bool) -> PromotionView {
    PromotionView {
        public_id: entry.public_id.to_string(),
        code: entry.code.to_string(),
        name: entry.name,
        asset_ref: entry.asset_ref.to_string(),
        decision: entry.decision,
        notes: entry.notes,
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
                "no research record with that id exists for this tenant".to_owned(),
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

    fn asset_body(key: &str, code: &str) -> String {
        format!(
            r#"{{"code":"{code}","title":"Kharif 2024 yield dataset","assetKind":"dataset","license":"CC-BY-4.0","creators":["Dr. Rao"],"keywords":["yield"],"version":"v1","dataStandard":"BrAPI v2.1","sourceRefs":["01999999-0000-7000-8000-000000000001"],"idempotencyKey":"{key}"}}"#
        )
    }

    async fn body_json(response: Response) -> serde_json::Value {
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn register_asset(app: &Router, tag: &str) -> String {
        body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/research/assets",
                    &asset_body(&format!("{tag}-a-01"), "FAIR-24-001"),
                ))
                .await
                .unwrap(),
        )
        .await["publicId"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    fn promotion_body(key: &str, code: &str, asset_ref: &str) -> String {
        format!(
            r#"{{"code":"{code}","name":"Publish v1","assetRef":"{asset_ref}","decision":"approve","notes":"Reviewed by curator","idempotencyKey":"{key}"}}"#
        )
    }

    #[tokio::test]
    async fn accepted_asset_registration_returns_view() {
        let app = app(AppState::dev());
        let response = app
            .oneshot(post(
                "/api/v2/research/assets",
                &asset_body("accept-key-01", "FAIR-24-001"),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(body["code"], "FAIR-24-001");
        assert_eq!(body["assetKind"], "dataset");
        assert_eq!(body["access"], "public");
        assert_eq!(body["replayed"], false);
    }

    #[tokio::test]
    async fn accepted_chain_links_promotion_to_asset() {
        let app = app(AppState::dev());
        let asset_id = register_asset(&app, "chain").await;
        let response = app
            .clone()
            .oneshot(post(
                "/api/v2/research/promotions",
                &promotion_body("chain-p-0001", "PUB-1", &asset_id),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(body["decision"], "approve");
        assert_eq!(body["assetRef"], asset_id);
        assert_eq!(body["replayed"], false);
    }

    #[tokio::test]
    async fn identical_replay_returns_same_public_id() {
        let app = app(AppState::dev());
        let first = body_json(
            app.clone()
                .oneshot(post(
                    "/api/v2/research/assets",
                    &asset_body("replay-key-01", "FAIR-24-001"),
                ))
                .await
                .unwrap(),
        )
        .await;
        let second = app
            .oneshot(post(
                "/api/v2/research/assets",
                &asset_body("replay-key-01", "FAIR-24-001"),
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
                "/api/v2/research/assets",
                &asset_body("conflict-key-01", "FAIR-24-001"),
            ))
            .await
            .unwrap();
        let conflicting = r#"{"code":"FAIR-24-001","title":"Rabi 2024 yield dataset","assetKind":"dataset","idempotencyKey":"conflict-key-01"}"#;
        let response = app
            .oneshot(post("/api/v2/research/assets", conflicting))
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
                "/api/v2/research/assets",
                &asset_body("dup-key-0001", "FAIR-24-001"),
            ))
            .await
            .unwrap();
        let duplicate = r#"{"code":"FAIR-24-001","title":"Kharif 2024 yield dataset","assetKind":"dataset","idempotencyKey":"dup-key-0002"}"#;
        let response = app
            .oneshot(post("/api/v2/research/assets", duplicate))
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
                "/api/v2/research/assets",
                r#"{"code":"","title":"Dataset","assetKind":"dataset","idempotencyKey":"bad-key-0001"}"#,
            ),
            (
                "/api/v2/research/assets",
                r#"{"code":"A-1","title":"Dataset","assetKind":"spreadsheet","idempotencyKey":"bad-key-0002"}"#,
            ),
            (
                "/api/v2/research/assets",
                r#"{"code":"A-1","title":"Dataset","assetKind":"dataset","access":"embargoed","idempotencyKey":"bad-key-0003"}"#,
            ),
            (
                "/api/v2/research/promotions",
                r#"{"code":"P-1","name":"Publish","assetRef":"01999999-0000-7000-8000-000000000001","decision":"promote","idempotencyKey":"bad-key-0004"}"#,
            ),
        ] {
            let response = app.clone().oneshot(post(uri, body)).await.unwrap();
            assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        }
    }

    #[tokio::test]
    async fn promotion_with_missing_asset_is_denied() {
        let app = app(AppState::dev());
        let missing = "01999999-0000-7000-8000-000000000000";
        let body = format!(
            r#"{{"code":"PUB-X","name":"Publish","assetRef":"{missing}","decision":"approve","idempotencyKey":"miss-key-0001"}}"#
        );
        let response = app
            .oneshot(post("/api/v2/research/promotions", &body))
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
                    "/api/v2/research/assets",
                    &asset_body("read-key-0001", "FAIR-24-001"),
                ))
                .await
                .unwrap(),
        )
        .await;
        let public_id = created["publicId"].as_str().unwrap();

        let detail = app
            .clone()
            .oneshot(get(&format!("/api/v2/research/assets/{public_id}")))
            .await
            .unwrap();
        assert_eq!(detail.status(), StatusCode::OK);

        let by_code = app
            .clone()
            .oneshot(get("/api/v2/research/assets/by-code/FAIR-24-001"))
            .await
            .unwrap();
        assert_eq!(by_code.status(), StatusCode::OK);
        let by_code = body_json(by_code).await;
        assert_eq!(by_code["publicId"], public_id);

        let missing = app
            .clone()
            .oneshot(get(
                "/api/v2/research/assets/01999999-0000-7000-8000-000000000000",
            ))
            .await
            .unwrap();
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);

        let missing_code = app
            .oneshot(get("/api/v2/research/assets/by-code/NOPE"))
            .await
            .unwrap();
        assert_eq!(missing_code.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn promotion_list_filters_by_asset_code() {
        let app = app(AppState::dev());
        let asset_id = register_asset(&app, "promofilter").await;
        app.clone()
            .oneshot(post(
                "/api/v2/research/assets",
                &asset_body("promofilter-a-02", "FAIR-24-002"),
            ))
            .await
            .unwrap();
        let asset2_id = body_json(
            app.clone()
                .oneshot(get("/api/v2/research/assets/by-code/FAIR-24-002"))
                .await
                .unwrap(),
        )
        .await["publicId"]
            .as_str()
            .unwrap()
            .to_owned();
        app.clone()
            .oneshot(post(
                "/api/v2/research/promotions",
                &promotion_body("promofilter-p-01", "PUB-A", &asset_id),
            ))
            .await
            .unwrap();
        app.clone()
            .oneshot(post(
                "/api/v2/research/promotions",
                &promotion_body("promofilter-p-02", "PUB-B", &asset2_id),
            ))
            .await
            .unwrap();

        let filtered = app
            .oneshot(get("/api/v2/research/promotions?assetCode=FAIR-24-002"))
            .await
            .unwrap();
        assert_eq!(filtered.status(), StatusCode::OK);
        let body = body_json(filtered).await;
        assert_eq!(body["pagination"]["total"], 1);
        assert_eq!(body["data"][0]["code"], "PUB-B");
    }

    #[tokio::test]
    async fn missing_identity_fails_closed() {
        let app = app(AppState::dev());
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/research/assets")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"code":"FAIR-24-001","title":"Dataset","assetKind":"dataset","idempotencyKey":"noid-key-0001"}"#,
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
                    .uri("/api/v2/research/assets")
                    .header("content-type", "application/json")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(Body::from(vec![b'x'; RESEARCH_MAX_BODY_BYTES + 1]))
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
                    "/api/v2/research/assets",
                    &asset_body(&format!("rate-key-{index:03}"), &format!("RATE-{index:03}")),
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
        assert_eq!(body["cellType"], "cell_type.research_asset");

        let ready = app.clone().oneshot(get("/ready")).await.unwrap();
        assert_eq!(ready.status(), StatusCode::OK);

        let metrics = app.oneshot(get("/metrics")).await.unwrap();
        assert_eq!(metrics.status(), StatusCode::OK);
    }
}
