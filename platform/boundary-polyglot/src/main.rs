use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use bij_cell_polyglot::{
    MemoryStore, PolyglotCell, PostgresOutboxDrain, WorkerArtifact, WorkerBackend,
};
use bij_gateway::{AuthContext, NatsJetStream, sleep_until_or_shutdown};
use bij_gateway_polyglot::{
    AppState, OutboxDrainer, OutboxDrainerConfig, app, dev_activation, dev_instance_id,
};
use sqlx::postgres::PgPoolOptions;

const DEFAULT_DATABASE_URL: &str = "postgres://seedlot_app:seedlot_app@127.0.0.1:55432/polyglot";
const DEFAULT_DRAINER_URL: &str =
    "postgres://polyglot_drainer:polyglot_drainer@127.0.0.1:55432/polyglot";
const DEFAULT_NATS_URL: &str = "nats://127.0.0.1:4222";
const DEFAULT_STREAM: &str = "bijmantra_polyglot_events";
const DEFAULT_PREFIX: &str = "bijmantra.polyglot";

#[tokio::main]
async fn main() {
    bij_gateway::init_tracing("bij_gateway_polyglot");
    let (addr, listener) = bij_gateway::bind_listener("polyglot", 8089).await;
    let auth = AuthContext::from_env().await;
    let dev_headers = bij_gateway::env::flag("BIJMANTRA_DEV_TRUST_HEADERS");

    // The worker artifact is pinned at startup: the script bytes are hashed
    // here, and the digest is re-verified before every dispatch. A changed
    // script fails closed instead of running unverified code.
    let script_path = std::env::var("BIJMANTRA_WORKER_SCRIPT").unwrap_or_else(|_| {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../cells/polyglot/worker/gdd_worker.py");
        manifest.to_string_lossy().into_owned()
    });
    // The interpreter is named separately from the script, and must be an
    // absolute path the sandbox can pin. A relative name would let the child's
    // `PATH` decide which program runs, which is the authority the sandbox
    // exists to remove.
    let python =
        bij_gateway::env::string("BIJMANTRA_WORKER_PYTHON", WorkerArtifact::DEFAULT_PYTHON);
    let worker = Arc::new(WorkerBackend::new(
        WorkerArtifact::pin_with_python(&script_path, python.clone()).unwrap_or_else(|error| {
            panic!("cannot pin worker artifact: interpreter {python} unusable: {error}")
        }),
    ));

    // One runtime owns the server and the drainer. Registered at the same
    // point in the boot sequence as before; only ownership changed.
    let mut runtime = bij_gateway::GatewayRuntime::new();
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
            bij_cell_polyglot::run_migrations(&pool)
                .await
                .expect("apply migrations");

            let drainer_url = std::env::var("BIJMANTRA_DRAINER_DATABASE_URL")
                .unwrap_or_else(|_| DEFAULT_DRAINER_URL.to_owned());
            let drainer_pool = PgPoolOptions::new()
                .max_connections(2)
                .acquire_timeout(bij_gateway::STORE_ACQUIRE_TIMEOUT)
                .connect(&drainer_url)
                .await
                .unwrap_or_else(|_| panic!("cannot reach drainer database at {drainer_url}"));

            let nats_url = std::env::var("BIJMANTRA_NATS_URL").unwrap_or_else(|_| {
                eprintln!("note: BIJMANTRA_NATS_URL unset, using {DEFAULT_NATS_URL}");
                DEFAULT_NATS_URL.to_owned()
            });
            let stream = std::env::var("BIJMANTRA_JETSTREAM_STREAM")
                .unwrap_or_else(|_| DEFAULT_STREAM.to_owned());
            let prefix = std::env::var("BIJMANTRA_JETSTREAM_PREFIX")
                .unwrap_or_else(|_| DEFAULT_PREFIX.to_owned());
            let batch_size = bij_gateway::env::number("BIJMANTRA_OUTBOX_BATCH", 100);
            let max_backlog = bij_gateway::env::number("BIJMANTRA_OUTBOX_MAX_BACKLOG", 10_000);
            let poll = std::time::Duration::from_millis(bij_gateway::env::number(
                "BIJMANTRA_OUTBOX_POLL_MS",
                500,
            ));
            let retry = std::time::Duration::from_millis(bij_gateway::env::number(
                "BIJMANTRA_NATS_RETRY_MS",
                5000,
            ));

            // Boot without a broker degrades instead of crashing: the gate
            // starts raised so no write is accepted before the first
            // successful drain proves events can leave this instance. Reads
            // serve throughout; the broker retry runs in the background and
            // the first passing drain clears the gate. (The store stays a
            // hard boot dependency — migrations and reads cannot run without
            // it — while broker absence is a designed degraded mode: the
            // backlog exists precisely for broker outages.)
            let gate = Arc::new(AtomicBool::new(true));
            {
                let token = runtime.token();
                let gate = gate.clone();
                runtime.spawn("polyglot-outbox-drainer", async move {
                    let jetstream = loop {
                        match NatsJetStream::connect(&nats_url, &stream, &prefix).await {
                            Ok(jetstream) => break jetstream,
                            Err(_) => {
                                tracing::warn!(
                                    nats_url,
                                    "JetStream unreachable; serving reads only until the broker returns"
                                );
                                if sleep_until_or_shutdown(&token, retry).await {
                                    return;
                                }
                            }
                        }
                    };
                    let drainer = OutboxDrainer::new(
                        PostgresOutboxDrain::new(drainer_pool),
                        jetstream,
                        OutboxDrainerConfig {
                            instance_id: dev_instance_id(),
                            batch_size,
                            max_backlog,
                        },
                        gate.clone(),
                    );
                    loop {
                        // Runs to completion; cancellation is observed between
                        // drains, never inside one.
                        if let Err(denial) = drainer.drain_once().await {
                            tracing::warn!(%denial, "polyglot outbox drain failed");
                        }
                        if sleep_until_or_shutdown(&token, poll).await {
                            return;
                        }
                    }
                });
            }

            app(AppState::postgres(pool, auth, worker, gate))
        }
        None => {
            bij_gateway::require_explicit_memory_store("polyglot");
            eprintln!(
                "note: BIJMANTRA_DATABASE_URL unset (default {DEFAULT_DATABASE_URL}); serving the in-memory store (test adapter only)"
            );
            app(AppState::new(
                auth,
                PolyglotCell::new(dev_activation(), MemoryStore::default(), worker),
            ))
        }
    };

    eprintln!(
        "bij-gateway-polyglot listening on {addr} (polyglot cell, production_authority=false, auth={}, instance={}, durable={})",
        if dev_headers { "dev-headers" } else { "oidc" },
        dev_instance_id(),
        bij_gateway::configured_database_url().is_some()
    );
    runtime
        .serve("polyglot", listener, router)
        .await
        .expect("polyglot boundary server");
}
