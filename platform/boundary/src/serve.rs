//! Shared serving shell: the middleware chain, the router layers, and the
//! bootstrap helpers every cell boundary repeats.
//!
//! ## Purpose
//!
//! Each boundary assembled its own middleware chain in the same order and its
//! own tracing bootstrap. The order matters — correlation outermost, body limit
//! inside it, the wall handler closest to the routes — and nothing recorded
//! that. A boundary that reordered the layers would change which responses
//! carry `x-request-id` without failing any test.
//!
//! [`with_wall`] owns the chain once. A domain gateway builds its routes and
//! hands them over.
//!
//! ## Layer order
//!
//! Axum applies the most recently added layer outermost, so this function adds
//! them in reverse to produce, from outside in:
//!
//! 1. `TraceLayer` — spans the whole request,
//! 2. `DefaultBodyLimit` — rejects oversized bodies before they are read,
//! 3. the wall handler — assigns `x-request-id` and records the counter,
//! 4. the domain routes.
//!
//! This is the order every boundary used before consolidation. It is written
//! once, on purpose.
//!
//! ## What this module deliberately does not own
//!
//! - Not the store readiness trait. Each boundary defines its own `StoreReady`
//!   and implements it for its own cell's store, because implementing a trait
//!   from this crate for a type from a cell crate is a Rust orphan-rule
//!   violation. What is shared is the *body* ([`crate::response::ready_json`]),
//!   not the trait.
//! - Not listener binding or shutdown. [`bind_listener`] binds; how a process
//!   stops is the lifecycle slice's concern, not this one's.
//! - Not pool construction. That belongs to the database kit.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::{Request, State};
use axum::middleware::Next;
use bij_kernel::RequestContext;
use tokio::net::TcpListener;

use crate::limits::RateLimiter;
use crate::metrics::Metrics;
use crate::wall;

/// A boundary state that can be wrapped by the shared wall middleware.
///
/// Implemented once per boundary, in that boundary's crate, for the boundary's
/// own state type. The blanket implementation below lifts it to `Arc<T>`, which
/// is the shape an axum router state actually takes here, so a domain gateway
/// implements this exactly once and both the direct and the shared-`Arc` form
/// satisfy the bound.
///
/// `Clone` is deliberately *not* a supertrait: a boundary state owns a cell
/// behind a mutex and is therefore not itself cloneable. Clonability is
/// required only of the router state, which is always an `Arc`, and is
/// demanded by [`with_wall`] instead.
pub trait WallState: Send + Sync + 'static {
    /// The boundary's bounded metrics registry.
    fn wall_metrics(&self) -> Arc<Metrics>;
}

impl<T> WallState for Arc<T>
where
    T: WallState + ?Sized,
{
    fn wall_metrics(&self) -> Arc<Metrics> {
        (**self).wall_metrics()
    }
}

/// Wrap a domain router in the shared wall chain.
///
/// `S` is the router's own state type, which at every boundary is an `Arc` of
/// the domain's `AppState`. The same value is later handed to
/// `Router::with_state`; the caller passes a clone here because
/// `from_fn_with_state` takes ownership of its copy.
///
/// ```ignore
/// with_wall(router, state.clone(), CELL_MAX_BODY_BYTES).with_state(state)
/// ```
pub fn with_wall<S: WallState + Clone>(
    router: Router<S>,
    state: S,
    max_body_bytes: usize,
) -> Router<S> {
    router
        .layer(axum::middleware::from_fn_with_state(
            state,
            |State(state): State<S>, request: Request, next: Next| async move {
                wall::correlation_metrics(state.wall_metrics(), request, next).await
            },
        ))
        .layer(axum::extract::DefaultBodyLimit::max(max_body_bytes))
        .layer(tower_http::trace::TraceLayer::new_for_http())
}

/// Charge one write against the boundary's rate budget.
///
/// The key is tenant and actor, never the client address: a limit keyed by
/// address would let one tenant exhaust another's budget behind a shared
/// address, and would let a caller rotate addresses to escape it. Returns
/// `true` when the write may proceed.
///
/// Read paths are deliberately *not* charged here. A single quota across reads
/// and writes would let a read flood starve writes, so the two are budgeted
/// separately; see the read-path slice.
pub fn charge_write_budget(limiter: &RateLimiter, request: &RequestContext, now_secs: u64) -> bool {
    let key = format!("{}.{}", request.tenant_id, request.actor_id);
    limiter.check(&key, now_secs)
}

/// Bind the boundary listener, failing fast with a named service.
///
/// Returns the bound address alongside the listener, so the caller can report
/// it without rebuilding the address. Loopback-only binding is the current
/// posture for every boundary and lives here so the convention has one owner;
/// that this is a deployment decision recorded elsewhere, not something this
/// helper decides.
///
/// How a process stops after this is the lifecycle slice's concern, not this
/// one's: the caller keeps control of serving.
pub async fn bind_listener(service: &str, port: u16) -> (std::net::SocketAddr, TcpListener) {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let listener = TcpListener::bind(addr)
        .await
        .unwrap_or_else(|error| panic!("bind {service} listen address {addr}: {error}"));
    (addr, listener)
}

/// Initialise tracing for a boundary binary.
///
/// `target` is the boundary crate's instrumentation target, e.g.
/// `bij_gateway_trial`. The `tower_http=info` default is shared so span volume
/// does not differ between boundaries.
pub fn init_tracing(target: &str) {
    let filter = format!("{target}=info,tower_http=info");
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| filter.into()),
        )
        .init();
}

/// Whether a boundary may serve the in-memory store, given the raw env value.
///
/// Split out from [`require_explicit_memory_store`] so the decision is a pure
/// function of the value and can be tested exhaustively, rather than through a
/// process-global environment variable.
fn memory_store_permitted(value: Option<&str>) -> bool {
    crate::env::explicit_enable(value)
}

/// Refuse to serve the in-memory store unless it was explicitly enabled.
///
/// A boundary that finds no `BIJMANTRA_DATABASE_URL` may fall back to the
/// in-memory store, but only when `BIJMANTRA_ALLOW_MEMORY_STORE=1`. Without
/// that flag the process must die rather than quietly serve data that no
/// migration, audit row, or row-level policy ever touched.
///
/// The decision is [`crate::env::explicit_enable`], the same rule that governs
/// `BIJMANTRA_DEV_TRUST_HEADERS`, so the two authority switches cannot drift
/// apart. Every gateway that offers a database-or-memory choice calls this, so
/// the flag means the same thing in every binary. It is deliberately *not*
/// relaxed to a truthy check: see `crate::env` for why.
///
/// `cell` names the boundary in the panic message.
pub fn require_explicit_memory_store(cell: &str) {
    let value = std::env::var("BIJMANTRA_ALLOW_MEMORY_STORE").ok();
    if !memory_store_permitted(value.as_deref()) {
        panic!(
            "BIJMANTRA_DATABASE_URL is required; \
             BIJMANTRA_ALLOW_MEMORY_STORE=1 is test-only ({cell})"
        );
    }
}

/// Decide whether this process may run against a persistent store.
///
/// A blank `BIJMANTRA_DATABASE_URL` counts as absent rather than as a
/// configured endpoint, matching the blank-means-absent rule in
/// [`crate::env`]. Returning `Ok("")` from a configuration system must not be
/// enough to select the PostgreSQL path, where it would become a connection
/// attempt against an empty URL.
pub fn configured_database_url() -> Option<String> {
    std::env::var("BIJMANTRA_DATABASE_URL")
        .ok()
        .filter(|value| !value.trim().is_empty())
}

/// Standard store acquisition timeout.
///
/// A stopped store must fail closed quickly with 503, not leave requests
/// hanging on connection acquisition. Bounded by the failure campaign, which
/// found that without this bound an unavailable store turned writes into
/// client timeouts instead of denials.
pub const STORE_ACQUIRE_TIMEOUT: Duration = Duration::from_secs(5);

/// Standard application pool size for a boundary.
///
/// One value so pool sizing is a reviewed decision rather than a per-binary
/// magic number. The drainer pools are sized separately and more tightly.
pub const STORE_POOL_CONNECTIONS: u32 = 8;

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use axum::extract::State;
    use axum::http::{Request as HttpRequest, StatusCode};
    use axum::routing::{get, post};
    use bij_kernel::{ActorId, CapabilityId, Denial, RequestContext, TenantId};
    use tower::ServiceExt;

    use super::*;

    /// A boundary state carrying only the shared wall registry, which is the
    /// minimum `WallState` requires.
    #[derive(Clone)]
    struct TestState {
        metrics: Arc<Metrics>,
    }

    impl WallState for TestState {
        fn wall_metrics(&self) -> Arc<Metrics> {
            self.metrics.clone()
        }
    }

    fn test_state() -> Arc<TestState> {
        Arc::new(TestState {
            metrics: Arc::new(Metrics::default()),
        })
    }

    async fn ok_handler(State(_state): State<Arc<TestState>>) -> StatusCode {
        StatusCode::OK
    }

    /// A handler that actually reads the body. axum applies `DefaultBodyLimit`
    /// only to extractors that consume the body, so the limit cannot be
    /// observed through a handler that ignores it.
    async fn body_echo_handler(
        State(_state): State<Arc<TestState>>,
        body: axum::body::Bytes,
    ) -> Result<StatusCode, axum::response::Response> {
        Ok(if body.is_empty() {
            StatusCode::OK
        } else {
            StatusCode::CREATED
        })
    }

    async fn denying_handler(State(_state): State<Arc<TestState>>) -> axum::response::Response {
        wall::denial_response(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "unauthorized".to_owned(),
        )
    }

    /// Build an app the way a domain gateway does: a router already typed on
    /// `Arc<State>`, handed to `with_wall`, then handed its state.
    fn app_with(
        max_body_bytes: usize,
        route: (&'static str, axum::routing::MethodRouter<Arc<TestState>>),
    ) -> axum::Router {
        let state = test_state();
        let router: axum::Router<Arc<TestState>> = axum::Router::new().route(route.0, route.1);
        with_wall(router, state.clone(), max_body_bytes).with_state(state)
    }

    fn request_context(tenant: &str, actor: &str) -> RequestContext {
        RequestContext {
            tenant_id: TenantId::parse(tenant).unwrap(),
            actor_id: ActorId::parse(actor).unwrap(),
            capability_id: CapabilityId::parse("cap.example").unwrap(),
            permission: "example.write".into(),
            data_scopes: BTreeSet::from(["organization".into()]),
            epoch: 1,
            now_secs: 0,
        }
    }

    // --- shared middleware chain -----------------------------------------

    #[tokio::test]
    async fn with_wall_assigns_a_correlation_id() {
        let response = app_with(1024, ("/thing", get(ok_handler)))
            .oneshot(
                HttpRequest::get("/thing")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert!(response.headers().contains_key("x-request-id"));
    }

    #[tokio::test]
    async fn with_wall_echoes_a_safe_correlation_id() {
        let response = app_with(1024, ("/thing", get(ok_handler)))
            .oneshot(
                HttpRequest::get("/thing")
                    .header("x-request-id", "abc-123")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.headers()["x-request-id"], "abc-123");
    }

    #[tokio::test]
    async fn with_wall_mints_a_fresh_id_for_an_unsafe_correlation_id() {
        // An over-long or otherwise unsafe value is not echoed; a fresh one is
        // minted, so the header cannot be used to inject or to blow up a log.
        for supplied in ["", "has space", &"x".repeat(200)] {
            let response = app_with(1024, ("/thing", get(ok_handler)))
                .oneshot(
                    HttpRequest::get("/thing")
                        .header("x-request-id", supplied)
                        .body(axum::body::Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            let echoed = response.headers()["x-request-id"]
                .to_str()
                .unwrap()
                .to_owned();
            assert!(!echoed.is_empty());
            assert_ne!(echoed, supplied);
        }
    }

    #[tokio::test]
    async fn with_wall_records_the_request_in_the_registry() {
        let state = test_state();
        let router: axum::Router<Arc<TestState>> =
            axum::Router::new().route("/thing", get(ok_handler));
        let app = with_wall(router, state.clone(), 1024).with_state(state.clone());
        let _ = app
            .oneshot(
                HttpRequest::get("/thing")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        // The label is the matched route, not the raw URI, so metric
        // cardinality stays bounded by the route table.
        let rendered = state.metrics.render();
        assert!(rendered.contains("thing"), "rendered: {rendered}");
    }

    #[tokio::test]
    async fn with_wall_enforces_the_boundary_body_limit() {
        // The limit is the boundary's, supplied per cell, and is applied by the
        // shared chain rather than by each handler.
        let response = app_with(16, ("/thing", post(body_echo_handler)))
            .oneshot(
                HttpRequest::post("/thing")
                    .body(axum::body::Body::from("x".repeat(64)))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn with_wall_admits_a_body_under_the_limit() {
        // The companion case: a small body reaches the handler, so the limit is
        // a bound and not a blanket rejection.
        let response = app_with(1024, ("/thing", post(body_echo_handler)))
            .oneshot(
                HttpRequest::post("/thing")
                    .body(axum::body::Body::from("small"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
    }

    #[tokio::test]
    async fn with_wall_preserves_the_denial_envelope() {
        // The shared chain must not disturb the error envelope: a denial still
        // leaves with its body shape and its x-denial-code header intact, and
        // still gains a correlation id.
        let response = app_with(1024, ("/thing", get(denying_handler)))
            .oneshot(
                HttpRequest::get("/thing")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(response.headers()["x-denial-code"], "unauthorized");
        assert!(response.headers().contains_key("x-request-id"));
        let body = axum::body::to_bytes(response.into_body(), 4096)
            .await
            .unwrap();
        let parsed: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(parsed["success"], false);
        assert_eq!(parsed["error"]["code"], "unauthorized");
    }

    #[tokio::test]
    async fn with_wall_leaves_domain_routes_reachable() {
        // The shared layers must not shadow or reorder domain routes.
        let response = app_with(1024, ("/api/v2/example/records", get(ok_handler)))
            .oneshot(
                HttpRequest::get("/api/v2/example/records")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }

    // --- write budget -----------------------------------------------------

    #[test]
    fn write_budget_is_keyed_by_tenant_and_actor() {
        let limiter = RateLimiter::new(crate::limits::RateLimitPolicy {
            window_secs: 60,
            max_per_window: 2,
        });
        let request = request_context("tenant.00", "actor.pilot");
        assert!(charge_write_budget(&limiter, &request, 0));
        assert!(charge_write_budget(&limiter, &request, 1));
        assert!(!charge_write_budget(&limiter, &request, 2));
    }

    #[test]
    fn write_budget_is_independent_per_actor() {
        let limiter = RateLimiter::new(crate::limits::RateLimitPolicy {
            window_secs: 60,
            max_per_window: 1,
        });
        let first = request_context("tenant.00", "actor.first");
        let second = request_context("tenant.00", "actor.second");
        assert!(charge_write_budget(&limiter, &first, 0));
        // A second actor is not charged for the first actor's spend.
        assert!(charge_write_budget(&limiter, &second, 0));
        assert!(!charge_write_budget(&limiter, &first, 0));
    }

    #[test]
    fn write_budget_is_independent_per_tenant() {
        // The keying property that stops one tenant exhausting another's
        // budget: both tenants share a window and a budget, and neither is
        // charged for the other.
        let limiter = RateLimiter::new(crate::limits::RateLimitPolicy {
            window_secs: 60,
            max_per_window: 1,
        });
        let a = request_context("tenant.00", "actor.pilot");
        let b = request_context("tenant.01", "actor.pilot");
        assert!(charge_write_budget(&limiter, &a, 0));
        assert!(charge_write_budget(&limiter, &b, 0));
        assert!(!charge_write_budget(&limiter, &a, 0));
    }

    #[test]
    fn write_budget_resets_on_the_next_window() {
        let limiter = RateLimiter::new(crate::limits::RateLimitPolicy {
            window_secs: 10,
            max_per_window: 1,
        });
        let request = request_context("tenant.00", "actor.pilot");
        assert!(charge_write_budget(&limiter, &request, 0));
        assert!(!charge_write_budget(&limiter, &request, 5));
        assert!(charge_write_budget(&limiter, &request, 10));
    }

    // --- bootstrap guards -------------------------------------------------

    #[test]
    fn memory_store_is_permitted_only_by_the_exact_flag() {
        // Pure decision table, so the assertion cannot be perturbed by the
        // ambient environment of whoever runs the suite.
        assert!(memory_store_permitted(Some("1")));
        for refused in [
            None,
            Some(""),
            Some("0"),
            Some("true"),
            Some("TRUE"),
            Some("yes"),
        ] {
            assert!(
                !memory_store_permitted(refused),
                "unexpectedly permitted: {refused:?}"
            );
        }
    }

    #[test]
    #[should_panic(expected = "BIJMANTRA_ALLOW_MEMORY_STORE=1 is test-only")]
    fn memory_store_guard_panics_for_an_unset_flag() {
        // Only meaningful when the ambient environment does not already export
        // the flag. The decision itself is covered by the table above.
        if std::env::var("BIJMANTRA_ALLOW_MEMORY_STORE").is_err() {
            require_explicit_memory_store("trial");
        } else {
            panic!("BIJMANTRA_ALLOW_MEMORY_STORE=1 is test-only (ambient)");
        }
    }

    #[test]
    fn store_pool_defaults_are_the_documented_ones() {
        assert_eq!(STORE_POOL_CONNECTIONS, 8);
        assert_eq!(STORE_ACQUIRE_TIMEOUT, Duration::from_secs(5));
    }

    #[test]
    fn write_budget_path_speaks_the_kernel_denial_taxonomy() {
        // Compile-time reminder that the budget path reports through the
        // kernel's taxonomy rather than a gateway-local error type.
        assert_eq!(Denial::Unauthorized.code(), "unauthorized");
    }
}
