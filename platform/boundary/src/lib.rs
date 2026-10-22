//! L6 HTTP wall for the cell gateways.
//!
//! ## Purpose
//! Translate REST/JSON into cell commands and map [`bij_kernel::Denial`] to
//! HTTP status. Tenant, capability, and data-scope travel in the request
//! context — they are not inferred from the URL. Identity comes from a verified
//! OIDC token, or from explicit development headers only under the enabled
//! development profile. The durable event exchange (JetStream) lives here as
//! exchange infrastructure; the cell still owns the outbox rows and the
//! produced event contract.
//!
//! ## Ownership
//!
//! This crate is the shared gateway shell. It owns the mechanisms every cell
//! boundary repeats, so that they cannot drift apart:
//!
//! - [`request`] — identity resolution and request-context assembly,
//! - [`response`] — denial-to-status mapping, pagination, list envelopes,
//! - [`lifecycle`] — one cancellation signal, task ownership, graceful stop;
//! - [`serve`] — the middleware chain, router layers, bootstrap guards,
//! - [`time`] — the single wall-clock read,
//! - [`dev`] — development-only identity fixtures,
//! - [`auth`], [`wall`], [`limits`], [`metrics`], [`jetstream`] — identity,
//!   the response envelope, rate limiting, counters, and the broker.
//!
//! A domain boundary crate (`boundary-germplasm`, `boundary-trial`, ...) owns
//! its routes, its request and response bodies, its cell construction, and its
//! own readiness trait. It does not own any of the above.
//!
//! `http` is the seedlot boundary itself. It is the one domain gateway still
//! living in this crate, and it is expected to move to its own crate; until it
//! does, this crate depends on the seedlot cell and every boundary inherits
//! that dependency.
//!
//! ## Non-responsibilities
//! Ledger writes, idempotency storage, and placement. Those stay in the cell.
//! User/organization/role persistence stays in the deferred identity_tenancy
//! cell. Missing or unverifiable identity fails closed.

pub mod auth;
pub mod dev;
pub mod env;
pub mod http;
pub mod jetstream;
pub mod lifecycle;
pub mod limits;
pub mod metrics;
pub mod outbox;
pub mod request;
pub mod response;
pub mod serve;
pub mod time;
pub mod wall;

pub use auth::{AuthContext, OidcConfig, OidcVerifier, StaticJwks, TrustMode};
pub use dev::{dev_activation, dev_instance_id};
pub use env::{
    ENABLE_TOKEN, MalformedNumber, authority_u64, explicit_enable, number, optional_str,
    optional_u64, string,
};
pub use http::{
    AppState, SEEDLOT_DEFAULT_PAGE_SIZE, SEEDLOT_MAX_BODY_BYTES, SEEDLOT_MAX_PAGE_SIZE,
    SEEDLOT_PUBLIC_ROUTES, StoreReady, app,
};
pub use jetstream::{JetStreamPublisher, NatsJetStream, PublishReceipt, WireEvent};
pub use lifecycle::{GatewayRuntime, sleep_until_or_shutdown};
pub use limits::{RateLimitPolicy, RateLimiter};
pub use metrics::Metrics;
pub use outbox::{DrainReport, OutboxDrainer, OutboxDrainerConfig};
pub use request::{RequestScope, authenticated_actor, bearer, header, request_from_headers};
pub use response::{
    MAX_PAGE_SIZE, PaginationView, RecordListView, denial_status, health_json, ready_json,
};
pub use serve::{
    STORE_ACQUIRE_TIMEOUT, STORE_POOL_CONNECTIONS, WallState, bind_listener, charge_write_budget,
    configured_database_url, init_tracing, require_explicit_memory_store, with_wall,
};
pub use time::real_now_secs;
