use bij_cell_compute::{ComputeCell, MemoryStore};
use bij_gateway::AuthContext;
use bij_gateway_compute::{AppState, app, dev_activation, dev_instance_id};
use sqlx::postgres::PgPoolOptions;

const DEFAULT_DATABASE_URL: &str = "postgres://seedlot_app:seedlot_app@127.0.0.1:55432/compute";

#[tokio::main]
async fn main() {
    bij_gateway::init_tracing("bij_gateway_compute");
    let (addr, listener) = bij_gateway::bind_listener("compute", 8086).await;
    let auth = AuthContext::from_env().await;
    let dev_headers = bij_gateway::env::flag("BIJMANTRA_DEV_TRUST_HEADERS");

    // The runtime owns the server. This gateway registers no background
    // task, so shutdown is the server draining and releasing the listener.
    let runtime = bij_gateway::GatewayRuntime::new();
    let router = match bij_gateway::configured_database_url() {
        Some(url) => {
            let pool = PgPoolOptions::new()
                .max_connections(bij_gateway::STORE_POOL_CONNECTIONS)
                // Store outage must fail closed fast (503), not hang
                // requests on connection acquisition.
                .acquire_timeout(bij_gateway::STORE_ACQUIRE_TIMEOUT)
                .connect(&url)
                .await
                .unwrap_or_else(|_| panic!("cannot reach PostgreSQL at {url}"));
            bij_cell_compute::run_migrations(&pool)
                .await
                .expect("apply migrations");
            app(AppState::postgres(pool, auth))
        }
        None => {
            bij_gateway::require_explicit_memory_store("compute");
            eprintln!(
                "note: BIJMANTRA_DATABASE_URL unset (default {DEFAULT_DATABASE_URL}); serving the in-memory store (test adapter only)"
            );
            app(AppState::new(
                auth,
                ComputeCell::new(dev_activation(), MemoryStore::default()),
            ))
        }
    };

    eprintln!(
        "bij-gateway-compute listening on {addr} (compute cell, production_authority=false, auth={}, instance={})",
        if dev_headers { "dev-headers" } else { "oidc" },
        dev_instance_id()
    );
    runtime
        .serve("compute", listener, router)
        .await
        .expect("compute boundary server");
}
