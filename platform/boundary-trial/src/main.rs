use bij_cell_trial::{MemoryStore, TrialCell};
use bij_gateway::AuthContext;
use bij_gateway_trial::{AppState, app, dev_activation, dev_instance_id};
use sqlx::postgres::PgPoolOptions;

#[tokio::main]
async fn main() {
    bij_gateway::init_tracing("bij_gateway_trial");
    let (addr, listener) = bij_gateway::bind_listener("trial", 8084).await;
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
                .unwrap_or_else(|_| panic!("cannot reach configured PostgreSQL database"));
            bij_cell_trial::run_migrations(&pool)
                .await
                .expect("apply migrations");
            app(AppState::postgres(pool, auth))
        }
        None => {
            bij_gateway::require_explicit_memory_store("trial");
            eprintln!("note: serving the explicitly enabled in-memory test store");
            app(AppState::new(
                auth,
                TrialCell::new(dev_activation(), MemoryStore::default()),
            ))
        }
    };

    eprintln!(
        "bij-gateway-trial listening on {addr} (trial cell, production_authority=false, auth={}, instance={})",
        if dev_headers { "dev-headers" } else { "oidc" },
        dev_instance_id()
    );
    runtime
        .serve("trial", listener, router)
        .await
        .expect("trial boundary server");
}
