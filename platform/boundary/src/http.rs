use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use bij_cell_seedlot::{
    AdjustOutcome, AdjustmentType, AdjustmentUnit, CELL_TYPE_ID, LedgerEntry, LotId, MemoryStore,
    PostgresSeedlotStore, PublicId, Quantity, SEEDLOT_CAPABILITY, SEEDLOT_READ_PERMISSION,
    SEEDLOT_WRITE_PERMISSION, SeedlotAdjust, SeedlotCell, SeedlotStore,
};
use bij_control::ControlPlane;
use bij_kernel::{
    Activation, ActorId, CapabilityId, Denial, IdempotencyKey, InstanceId, RequestContext, TenantId,
};
use serde::{Deserialize, Serialize};

use crate::auth::{AuthContext, OidcVerifier};
use crate::limits::RateLimiter;
use crate::metrics::Metrics;
use crate::time::real_now_secs;

/// Store reachability for the readiness probe. The memory adapter is always
/// ready; the PostgreSQL adapter pings the pool with a bounded timeout.
pub trait StoreReady {
    fn store_ready(&self) -> impl std::future::Future<Output = bool> + Send;
}

impl StoreReady for MemoryStore {
    async fn store_ready(&self) -> bool {
        true
    }
}

impl StoreReady for PostgresSeedlotStore {
    async fn store_ready(&self) -> bool {
        self.ping().await
    }
}

/// Frozen public route surface of this boundary. The OpenAPI contract test
/// (`tests/openapi_contract.rs`) asserts the checked-in OpenAPI 3.1 document
/// describes exactly these paths and methods, so a route added or removed
/// without touching the document fails the drift test.
pub const SEEDLOT_PUBLIC_ROUTES: &[(&str, &str)] = &[
    ("GET", "/health"),
    ("GET", "/ready"),
    ("GET", "/metrics"),
    ("POST", "/api/v2/seed-inventory/adjustments"),
    ("GET", "/api/v2/seed-inventory/adjustments"),
    ("GET", "/api/v2/seed-inventory/adjustments/{publicId}"),
];

/// Documented maximum page size; the cell clamps larger requests.
pub const SEEDLOT_MAX_PAGE_SIZE: u64 = 200;
/// Documented default page size.
pub const SEEDLOT_DEFAULT_PAGE_SIZE: u64 = 50;
/// Documented request body limit at the boundary.
pub const SEEDLOT_MAX_BODY_BYTES: usize = 16 * 1024;

/// Short cell name, used to derive the development fixture instance id.
const SEEDLOT_CELL: &str = "seedlot";

pub struct AppState<S = MemoryStore> {
    pub cell: tokio::sync::Mutex<SeedlotCell<S>>,
    pub auth: AuthContext,
    /// Raised by the outbox drainer when the event backlog bound is exceeded;
    /// the write path then fails closed with `event_backlog_exceeded`.
    pub backpressure: Arc<AtomicBool>,
    /// Placement authority. `None` keeps the static development activation
    /// (infinite lease); `Some` refreshes the cell's authority snapshot from
    /// the control plane on every request.
    pub control: Option<Arc<tokio::sync::Mutex<ControlPlane>>>,
    /// Bounded-label request and denial counters.
    pub metrics: Arc<Metrics>,
    /// Per-(address, method) fixed-window boundary rate limiter.
    pub rate_limiter: Arc<RateLimiter>,
}

impl<S: SeedlotStore> AppState<S> {
    fn with_cell(auth: AuthContext, cell: SeedlotCell<S>) -> Arc<Self> {
        Arc::new(Self {
            cell: tokio::sync::Mutex::new(cell),
            auth,
            backpressure: Arc::new(AtomicBool::new(false)),
            control: None,
            metrics: Arc::new(Metrics::default()),
            rate_limiter: Arc::new(RateLimiter::default()),
        })
    }

    /// Authority snapshot for the next request: the control plane's live
    /// placement state, or the static development activation when no control
    /// plane is attached.
    async fn activation_snapshot(&self) -> Activation {
        match &self.control {
            Some(control) => control.lock().await.activation_snapshot(),
            None => dev_activation(),
        }
    }

    /// Data plane admission against the latest placement authority. Locks the
    /// cell, refreshes its activation, and returns the request context the
    /// kernel gate will check.
    async fn admit(&self, headers: &HeaderMap, permission: &str) -> Result<RequestContext, Denial> {
        let activation = self.activation_snapshot().await;
        self.cell.lock().await.activate(activation.clone());
        request_from_headers(headers, &self.auth, permission, &activation).await
    }
}

impl AppState<MemoryStore> {
    pub fn seedlot_dev() -> Arc<Self> {
        Self::with_cell(
            AuthContext::DevHeaders,
            SeedlotCell::new(dev_activation(), MemoryStore::default()),
        )
    }

    pub fn seedlot_oidc(verifier: Arc<OidcVerifier>) -> Arc<Self> {
        Self::with_cell(
            AuthContext::Oidc(verifier),
            SeedlotCell::new(dev_activation(), MemoryStore::default()),
        )
    }

    pub fn with_auth(auth: AuthContext) -> Arc<Self> {
        Self::with_cell(
            auth,
            SeedlotCell::new(dev_activation(), MemoryStore::default()),
        )
    }

    /// Dev store with a live placement control plane attached, so gateway
    /// tests can prove lease/epoch enforcement over HTTP.
    pub fn seedlot_dev_with_control(control: Arc<tokio::sync::Mutex<ControlPlane>>) -> Arc<Self> {
        Arc::new(Self {
            cell: tokio::sync::Mutex::new(SeedlotCell::new(
                dev_activation(),
                MemoryStore::default(),
            )),
            auth: AuthContext::DevHeaders,
            backpressure: Arc::new(AtomicBool::new(false)),
            control: Some(control),
            metrics: Arc::new(Metrics::default()),
            rate_limiter: Arc::new(RateLimiter::default()),
        })
    }
}

impl AppState<PostgresSeedlotStore> {
    /// Durable store + shared backpressure gate + placement authority. The
    /// gate starts closed; the drainer owns it and raises it when the backlog
    /// bound is exceeded.
    pub fn seedlot_postgres(
        pool: sqlx::PgPool,
        auth: AuthContext,
        gate: Arc<AtomicBool>,
        control: Arc<tokio::sync::Mutex<ControlPlane>>,
    ) -> Arc<Self> {
        Arc::new(Self {
            cell: tokio::sync::Mutex::new(SeedlotCell::new(
                dev_activation(),
                PostgresSeedlotStore::new(pool),
            )),
            auth,
            backpressure: gate,
            control: Some(control),
            metrics: Arc::new(Metrics::default()),
            rate_limiter: Arc::new(RateLimiter::default()),
        })
    }
}

/// The seedlot fixture instance, from the shared development identity module.
pub fn dev_instance_id() -> InstanceId {
    crate::dev::dev_instance_id(SEEDLOT_CELL)
}

/// The seedlot fixture activation, from the shared development identity module.
fn dev_activation() -> Activation {
    crate::dev::dev_activation(CELL_TYPE_ID, dev_instance_id(), SEEDLOT_CAPABILITY)
}

pub fn app<S: SeedlotStore + StoreReady + Send + Sync + 'static>(
    state: Arc<AppState<S>>,
) -> Router {
    let state_for_middleware = state.clone();
    Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/metrics", get(metrics))
        .route(
            "/api/v2/seed-inventory/adjustments",
            get(list_adjustments).post(create_adjustment),
        )
        .route(
            "/api/v2/seed-inventory/adjustments/{public_id}",
            get(get_adjustment),
        )
        .layer(axum::middleware::from_fn_with_state(
            state_for_middleware,
            |State(state): State<Arc<AppState<S>>>,
             request: axum::extract::Request,
             next: Next| async move {
                crate::wall::correlation_metrics(state.metrics.clone(), request, next).await
            },
        ))
        .layer(axum::extract::DefaultBodyLimit::max(SEEDLOT_MAX_BODY_BYTES))
        .layer(tower_http::trace::TraceLayer::new_for_http())
        .with_state(state)
}

async fn health<S: SeedlotStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
) -> Json<serde_json::Value> {
    let activation = state.activation_snapshot().await;
    let lease_ok = real_now_secs() < activation.lease_expires_at;
    Json(serde_json::json!({
        "status": "ok",
        "cellType": CELL_TYPE_ID,
        "productionAuthority": false,
        "writer": activation.writer,
        "epoch": activation.epoch,
        "leaseOk": lease_ok,
        "backlogOk": !state.backpressure.load(Ordering::SeqCst),
    }))
}

/// Readiness: serving is safe when the store is reachable and the event
/// backlog gate is not tripped. Placement authority is reported, not checked
/// here — a non-writer instance is still ready to serve reads.
async fn ready<S: SeedlotStore + StoreReady + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
) -> Result<Json<serde_json::Value>, GatewayError> {
    let backlog_ok = !state.backpressure.load(Ordering::SeqCst);
    let store_ok = state.cell.lock().await.store().store_ready().await;
    let activation = state.activation_snapshot().await;
    if !backlog_ok || !store_ok {
        return Err(GatewayError::NotReady {
            backlog_ok,
            store_ok,
        });
    }
    Ok(Json(serde_json::json!({
        "status": "ready",
        "writer": activation.writer,
        "epoch": activation.epoch,
    })))
}

async fn metrics<S: SeedlotStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
) -> String {
    state.metrics.render()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateBody {
    seed_lot_db_id: String,
    quantity_scaled: i64,
    unit: String,
    adjustment_type: String,
    idempotency_key: String,
    reason: String,
    public_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListQuery {
    seed_lot_db_id: Option<String>,
    adjustment_type: Option<String>,
    page: Option<u64>,
    page_size: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AdjustmentView {
    public_id: String,
    seed_lot_db_id: String,
    quantity_scaled: i64,
    unit: String,
    adjustment_type: String,
    sequence: u64,
    replayed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PaginationView {
    page: u64,
    page_size: u64,
    total: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AdjustmentListView {
    data: Vec<AdjustmentView>,
    pagination: PaginationView,
}

async fn create_adjustment<S: SeedlotStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Json(body): Json<CreateBody>,
) -> Result<Json<AdjustmentView>, GatewayError> {
    if state.backpressure.load(Ordering::SeqCst) {
        return Err(Denial::BacklogExceeded.into());
    }
    let request = state.admit(&headers, SEEDLOT_WRITE_PERMISSION).await?;
    // Write rate limit keyed by verified identity (tenant.actor), applied
    // after admission: unverified requests never reach this check.
    let key = format!("{}.{}", request.tenant_id, request.actor_id);
    if !state.rate_limiter.check(&key, real_now_secs()) {
        return Err(GatewayError::RateLimited);
    }
    let command = SeedlotAdjust {
        public_id: match body.public_id {
            Some(value) => PublicId::parse(&value)?,
            None => PublicId::new_uuid7(),
        },
        lot_id: LotId::parse(body.seed_lot_db_id)?,
        quantity: Quantity::from_scaled(body.quantity_scaled)?,
        unit: body.unit.parse::<AdjustmentUnit>()?,
        adjustment_type: body.adjustment_type.parse::<AdjustmentType>()?,
        idempotency_key: IdempotencyKey::parse(body.idempotency_key)?,
        reason: body.reason,
    };
    let mut cell = state.cell.lock().await;
    let outcome = cell.adjust(&request, command).await?;
    Ok(Json(view_from_outcome(outcome)))
}

async fn list_adjustments<S: SeedlotStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<AdjustmentListView>, GatewayError> {
    let request = state.admit(&headers, SEEDLOT_READ_PERMISSION).await?;
    let lot = match &query.seed_lot_db_id {
        Some(value) => LotId::parse(value)?,
        None => return Err(Denial::InvalidInput.into()),
    };
    let filter = match &query.adjustment_type {
        Some(value) => Some(value.parse::<AdjustmentType>()?),
        None => None,
    };
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(SEEDLOT_DEFAULT_PAGE_SIZE);
    let cell = state.cell.lock().await;
    let result = cell
        .read_lot_page(&request, &lot, filter, page, page_size)
        .await?;
    Ok(Json(AdjustmentListView {
        data: result
            .entries
            .into_iter()
            .map(|entry| view_from_entry(entry, false))
            .collect(),
        pagination: PaginationView {
            page,
            page_size: page_size.clamp(1, SEEDLOT_MAX_PAGE_SIZE),
            total: result.total,
        },
    }))
}

async fn get_adjustment<S: SeedlotStore + Send + Sync + 'static>(
    State(state): State<Arc<AppState<S>>>,
    headers: HeaderMap,
    Path(public_id): Path<String>,
) -> Result<Json<AdjustmentView>, GatewayError> {
    let request = state.admit(&headers, SEEDLOT_READ_PERMISSION).await?;
    let public_id = PublicId::parse(&public_id)?;
    let cell = state.cell.lock().await;
    let entry = cell.read_adjustment(&request, public_id).await?;
    match entry {
        Some(entry) => Ok(Json(view_from_entry(entry, false))),
        None => Err(GatewayError::NotFound),
    }
}

async fn request_from_headers(
    headers: &HeaderMap,
    auth: &AuthContext,
    permission: &str,
    activation: &Activation,
) -> Result<RequestContext, Denial> {
    let (tenant_id, actor_id) = match auth {
        AuthContext::DevHeaders => (
            TenantId::parse(header(headers, "x-tenant-id")?)?,
            ActorId::parse(header(headers, "x-actor-id")?)?,
        ),
        AuthContext::Oidc(verifier) => {
            let identity = verifier.verify_bearer(bearer(headers)?).await?;
            (identity.tenant_id, identity.actor_id)
        }
    };
    Ok(RequestContext {
        tenant_id,
        actor_id,
        capability_id: CapabilityId::parse(SEEDLOT_CAPABILITY)?,
        permission: permission.into(),
        data_scopes: BTreeSet::from(["organization".into(), "lot".into()]),
        // Epoch comes from the placement authority; the clock is real so the
        // kernel gate compares lease and autonomy deadlines against it.
        epoch: activation.epoch,
        now_secs: real_now_secs(),
    })
}

fn bearer(headers: &HeaderMap) -> Result<&str, Denial> {
    let value = header(headers, "authorization")?;
    let token = value
        .strip_prefix("Bearer ")
        .or_else(|| value.strip_prefix("bearer "))
        .ok_or(Denial::Unauthorized)?;
    if token.trim().is_empty() {
        Err(Denial::Unauthorized)
    } else {
        Ok(token)
    }
}

fn header<'a>(headers: &'a HeaderMap, name: &'static str) -> Result<&'a str, Denial> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .ok_or(Denial::Unauthorized)
}

fn view_from_outcome(outcome: AdjustOutcome) -> AdjustmentView {
    match outcome {
        AdjustOutcome::Applied(entry) => view_from_entry(entry, false),
        AdjustOutcome::Replayed(entry) => view_from_entry(entry, true),
    }
}

fn view_from_entry(entry: LedgerEntry, replayed: bool) -> AdjustmentView {
    AdjustmentView {
        public_id: entry.public_id.to_string(),
        seed_lot_db_id: entry.lot_id.as_str().to_owned(),
        quantity_scaled: entry.quantity.scaled(),
        unit: entry.unit.as_str().to_owned(),
        adjustment_type: entry.adjustment_type.as_str().to_owned(),
        sequence: entry.sequence,
        replayed,
    }
}

enum GatewayError {
    Denial(Denial),
    /// A well-formed read addressed a public id this tenant cannot see.
    NotFound,
    /// The verified actor exceeded the boundary write rate budget.
    RateLimited,
    /// The readiness probe found a component not safe to serve behind.
    NotReady {
        backlog_ok: bool,
        store_ok: bool,
    },
}

impl From<Denial> for GatewayError {
    fn from(value: Denial) -> Self {
        Self::Denial(value)
    }
}

impl IntoResponse for GatewayError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::Denial(denial) => {
                let status = match denial {
                    Denial::InvalidInput => StatusCode::UNPROCESSABLE_ENTITY,
                    Denial::IdempotencyConflict => StatusCode::CONFLICT,
                    Denial::LeaseExpired
                    | Denial::AutonomyWindowExpired
                    | Denial::ControlPlaneUnreachable
                    | Denial::Storage
                    | Denial::BacklogExceeded => StatusCode::SERVICE_UNAVAILABLE,
                    Denial::Unauthorized => StatusCode::UNAUTHORIZED,
                    _ => StatusCode::FORBIDDEN,
                };
                (status, denial.code(), denial.to_string())
            }
            Self::NotFound => (
                StatusCode::NOT_FOUND,
                "not_found",
                "no adjustment with that public id exists for this tenant".to_owned(),
            ),
            Self::RateLimited => (
                StatusCode::TOO_MANY_REQUESTS,
                "rate_limited",
                "write rate budget exhausted; retry in the next window".to_owned(),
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
        crate::wall::denial_response(status, code, message)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use bij_kernel::{CellTypeId, ShardId};
    use http_body_util::BodyExt;
    use jsonwebtoken::jwk::{Jwk, JwkSet};
    use jsonwebtoken::{Algorithm, EncodingKey, Header};
    use tower::ServiceExt;

    use bij_kernel::ActivationManifest;

    use crate::auth::{OidcConfig, OidcVerifier, StaticJwks};

    use super::*;

    const PRIVATE_PEM: &[u8] = include_bytes!("../tests/fixtures/rsa_private_test.pem");

    fn oidc_verifier() -> Arc<OidcVerifier> {
        let signing = EncodingKey::from_rsa_pem(PRIVATE_PEM).expect("fixture signing key");
        let mut jwk = Jwk::from_encoding_key(&signing, Algorithm::RS256).expect("jwk from key");
        jwk.common.key_id = Some("test-key".into());
        Arc::new(OidcVerifier::new(
            OidcConfig {
                issuer: "http://idp.test/realms/bijmantra".into(),
                audience: "bijmantra-api".into(),
                tenant_claim: "tenant_id".into(),
                jwks_uri: None,
            },
            Arc::new(StaticJwks(Arc::new(JwkSet { keys: vec![jwk] }))),
        ))
    }

    fn oidc_app() -> Arc<AppState> {
        AppState::seedlot_oidc(oidc_verifier())
    }

    fn bearer_token(tenant: &str) -> String {
        let signing = EncodingKey::from_rsa_pem(PRIVATE_PEM).expect("fixture signing key");
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some("test-key".into());
        jsonwebtoken::encode(
            &header,
            &serde_json::json!({
                "iss": "http://idp.test/realms/bijmantra",
                "aud": "bijmantra-api",
                "sub": "actor.7",
                "exp": 4_102_444_800u64,
                "tenant_id": tenant,
            }),
            &signing,
        )
        .expect("sign token")
    }

    fn create_body() -> Body {
        Body::from(
            r#"{"seedLotDbId":"lot.alpha","quantityScaled":2500000,"unit":"g","adjustmentType":"increase","idempotencyKey":"adjust-oidc-01","reason":"intake"}"#,
        )
    }

    fn post(uri: &str, headers: &[(&str, &str)]) -> Request<Body> {
        let mut builder = Request::builder()
            .method("POST")
            .uri(uri)
            .header("content-type", "application/json");
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        builder.body(create_body()).unwrap()
    }

    #[tokio::test]
    async fn missing_tenant_header_fails_closed() {
        let app = app(AppState::seedlot_dev());
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/seed-inventory/adjustments")
                    .header("content-type", "application/json")
                    .body(create_body())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn accepted_adjustment_returns_view() {
        let app = app(AppState::seedlot_dev());
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/seed-inventory/adjustments")
                    .header("content-type", "application/json")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(create_body())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["seedLotDbId"], "lot.alpha");
        assert_eq!(body["replayed"], false);
    }

    #[tokio::test]
    async fn backpressure_gate_fails_writes_closed() {
        let state = AppState::seedlot_dev();
        let app = app(state.clone());
        state.backpressure.store(true, Ordering::SeqCst);
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/seed-inventory/adjustments")
                    .header("content-type", "application/json")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(create_body())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["error"]["code"], "event_backlog_exceeded");
    }

    #[tokio::test]
    async fn control_plane_lease_gates_the_write_path() {
        let manifest = ActivationManifest {
            manifest_version: bij_kernel::ACTIVATION_MANIFEST_VERSION,
            cell_type_id: CellTypeId::parse("cell_type.seedlot_transactional").unwrap(),
            instance_id: dev_instance_id(),
            shard_id: ShardId::parse("shard.00").unwrap(),
            owned_capabilities: BTreeSet::from([CapabilityId::parse(SEEDLOT_CAPABILITY).unwrap()]),
            tenant_home: BTreeMap::from([(
                TenantId::parse("tenant.00").unwrap(),
                ShardId::parse("shard.00").unwrap(),
            )]),
            writer: true,
            epoch: 1,
        };
        let control = Arc::new(tokio::sync::Mutex::new(
            ControlPlane::in_memory(manifest).unwrap(),
        ));
        let app = app(AppState::seedlot_dev_with_control(control.clone()));

        // No lease has ever been issued: lease_expires_at is 0 and the real
        // clock is past it, so the write fails closed with lease_expired.
        let denied = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/seed-inventory/adjustments")
                    .header("content-type", "application/json")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(create_body())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(denied.status(), StatusCode::SERVICE_UNAVAILABLE);
        let bytes = denied.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["error"]["code"], "lease_expired");

        // After the control plane renews the lease, the same write is
        // admitted through the kernel gate.
        let now = real_now_secs();
        control.lock().await.renew_lease(now).unwrap();
        let admitted = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/seed-inventory/adjustments")
                    .header("content-type", "application/json")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(create_body())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(admitted.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn denial_responses_carry_x_denial_code_and_are_counted() {
        let state = AppState::seedlot_dev();
        let app = app(state.clone());
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/seed-inventory/adjustments")
                    .header("content-type", "application/json")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .header("x-request-id", "metric-probe")
                    .body(create_body())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        // Trigger a denial on the same route.
        let denied = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/seed-inventory/adjustments")
                    .header("content-type", "application/json")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(Body::from(
                        r#"{"seedLotDbId":"lot.alpha","quantityScaled":2500000,"unit":"g","adjustmentType":"increase","idempotencyKey":"metric-probe-01","reason":"intake"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let conflict = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/seed-inventory/adjustments")
                    .header("content-type", "application/json")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(Body::from(
                        r#"{"seedLotDbId":"lot.alpha","quantityScaled":999999,"unit":"g","adjustmentType":"increase","idempotencyKey":"metric-probe-01","reason":"intake"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(denied.status(), StatusCode::OK);
        assert_eq!(conflict.status(), StatusCode::CONFLICT);
        assert_eq!(
            conflict.headers().get("x-denial-code").unwrap(),
            "idempotency_conflict"
        );

        let rendered = state.metrics.render();
        assert!(
            rendered.contains("bijmantra_denials_total{denial_code=\"idempotency_conflict\"} 1")
        );
        assert!(rendered.contains("status=\"200\"} 2"));
    }

    #[tokio::test]
    async fn write_rate_limit_returns_429_with_stable_code() {
        let state = AppState::seedlot_dev();
        let app = app(state.clone());
        // Exhaust the default 120-per-window budget for tenant.00/actor.1,
        // then the next write must fail closed with rate_limited.
        let mut last = None;
        for index in 0..130 {
            let response = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("POST")
                        .uri("/api/v2/seed-inventory/adjustments")
                        .header("content-type", "application/json")
                        .header("x-tenant-id", "tenant.00")
                        .header("x-actor-id", "actor.1")
                        .body(Body::from(format!(
                            r#"{{"seedLotDbId":"lot.alpha","quantityScaled":1,"unit":"g","adjustmentType":"increase","idempotencyKey":"rate-key-{index:03}","reason":"x"}}"#
                        )))
                        .unwrap(),
                )
                .await
                .unwrap();
            last = Some(response.status());
        }
        assert_eq!(last, Some(StatusCode::TOO_MANY_REQUESTS));
    }

    #[tokio::test]
    async fn oversized_body_is_rejected_at_the_boundary() {
        let app = app(AppState::seedlot_dev());
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/seed-inventory/adjustments")
                    .header("content-type", "application/json")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(Body::from(vec![b'x'; SEEDLOT_MAX_BODY_BYTES + 1]))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn ready_reports_store_and_backlog_state() {
        let state = AppState::seedlot_dev();
        let app = app(state.clone());

        let ready = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/ready")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ready.status(), StatusCode::OK);

        // A tripped backlog gate makes readiness fail closed with not_ready.
        state.backpressure.store(true, Ordering::SeqCst);
        let not_ready = app
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/ready")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(not_ready.status(), StatusCode::SERVICE_UNAVAILABLE);
        let bytes = not_ready.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["error"]["code"], "not_ready");
    }

    #[tokio::test]
    async fn health_reports_placement_and_backlog_fields() {
        let app = app(AppState::seedlot_dev());
        let response = app
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["status"], "ok");
        assert_eq!(body["writer"], true);
        assert_eq!(body["epoch"], 1);
        assert_eq!(body["leaseOk"], true);
        assert_eq!(body["backlogOk"], true);
    }

    #[tokio::test]
    async fn oidc_missing_bearer_fails_closed() {
        let app = app(oidc_app());
        let response = app
            .oneshot(post(
                "/api/v2/seed-inventory/adjustments",
                &[("x-tenant-id", "tenant.00"), ("x-actor-id", "actor.1")],
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn oidc_forged_bearer_fails_closed() {
        let app = app(oidc_app());
        let response = app
            .oneshot(post(
                "/api/v2/seed-inventory/adjustments",
                &[("authorization", "Bearer not-a-token")],
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn oidc_valid_bearer_admits_adjustment() {
        let app = app(oidc_app());
        let response = app
            .oneshot(post(
                "/api/v2/seed-inventory/adjustments",
                &[(
                    "authorization",
                    &format!("Bearer {}", bearer_token("tenant.00")),
                )],
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["replayed"], false);
    }

    #[tokio::test]
    async fn oidc_ignores_client_identity_headers() {
        // The token names tenant.99 (not homed on this instance). A client that
        // also sends x-tenant-id/tenant.00 must not redirect the request; the
        // verified token's tenant wins and the admission gate denies.
        let app = app(oidc_app());
        let response = app
            .oneshot(post(
                "/api/v2/seed-inventory/adjustments",
                &[
                    (
                        "authorization",
                        &format!("Bearer {}", bearer_token("tenant.99")),
                    ),
                    ("x-tenant-id", "tenant.00"),
                    ("x-actor-id", "actor.1"),
                ],
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn oidc_rejected_adjustment_creates_no_rows() {
        let app = app(oidc_app());
        let rejected = app
            .clone()
            .oneshot(post(
                "/api/v2/seed-inventory/adjustments",
                &[("authorization", "Bearer forged")],
            ))
            .await
            .unwrap();
        assert_eq!(rejected.status(), StatusCode::UNAUTHORIZED);
        let listed = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/api/v2/seed-inventory/adjustments?seedLotDbId=lot.alpha")
                    .header(
                        "authorization",
                        &format!("Bearer {}", bearer_token("tenant.00")),
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(listed.status(), StatusCode::OK);
        let bytes = listed.into_body().collect().await.unwrap().to_bytes();
        let rows: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(rows["data"].as_array().unwrap().len(), 0);
        assert_eq!(rows["pagination"]["total"], 0);
    }

    #[tokio::test]
    async fn list_returns_paginated_envelope_in_sequence_order() {
        let app = app(AppState::seedlot_dev());
        for index in 0..3 {
            let response = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("POST")
                        .uri("/api/v2/seed-inventory/adjustments")
                        .header("content-type", "application/json")
                        .header("x-tenant-id", "tenant.00")
                        .header("x-actor-id", "actor.1")
                        .body(Body::from(format!(
                            r#"{{"seedLotDbId":"lot.alpha","quantityScaled":100,"unit":"g","adjustmentType":"increase","idempotencyKey":"adjust-page-0{index}","reason":"intake"}}"#
                        )))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
        }
        let listed = app
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/api/v2/seed-inventory/adjustments?seedLotDbId=lot.alpha&page=1&pageSize=2")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(listed.status(), StatusCode::OK);
        let bytes = listed.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["data"].as_array().unwrap().len(), 2);
        assert_eq!(body["pagination"]["page"], 1);
        assert_eq!(body["pagination"]["pageSize"], 2);
        assert_eq!(body["pagination"]["total"], 3);
        assert_eq!(body["data"][0]["sequence"], 1);
        assert_eq!(body["data"][1]["sequence"], 2);
    }

    #[tokio::test]
    async fn detail_returns_view_and_missing_is_not_found() {
        let app = app(AppState::seedlot_dev());
        let created = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/seed-inventory/adjustments")
                    .header("content-type", "application/json")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(create_body())
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = created.into_body().collect().await.unwrap().to_bytes();
        let created: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let public_id = created["publicId"].as_str().unwrap();

        let detail = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/api/v2/seed-inventory/adjustments/{public_id}"))
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(detail.status(), StatusCode::OK);
        let bytes = detail.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["publicId"], public_id);

        let missing = app
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/api/v2/seed-inventory/adjustments/01999999-0000-7000-8000-000000000000")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        let bytes = missing.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["error"]["code"], "not_found");
    }

    #[tokio::test]
    async fn correlation_id_is_echoed_or_minted_on_success_and_error() {
        let app = app(AppState::seedlot_dev());
        let accepted = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/seed-inventory/adjustments")
                    .header("content-type", "application/json")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .header("x-request-id", "trace.accept-01")
                    .body(create_body())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(accepted.status(), StatusCode::OK);
        assert_eq!(
            accepted.headers().get("x-request-id").unwrap(),
            "trace.accept-01"
        );

        let denied = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v2/seed-inventory/adjustments")
                    .header("content-type", "application/json")
                    .header("x-tenant-id", "tenant.00")
                    .header("x-actor-id", "actor.1")
                    .header("x-request-id", "trace with spaces!")
                    .body(create_body())
                    .unwrap(),
            )
            .await
            .unwrap();
        // Unsafe client value is replaced by a server-minted id; the header
        // is always present so the trace never breaks.
        let minted = denied
            .headers()
            .get("x-request-id")
            .unwrap()
            .to_str()
            .unwrap();
        assert!(!minted.contains(' ') && !minted.contains('\n'));
        assert!(uuid::Uuid::parse_str(minted).is_ok());
    }
}
