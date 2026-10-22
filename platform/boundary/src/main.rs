use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use bij_cell_seedlot::{PostgresOutboxDrain, run_migrations};
use bij_control::ControlPlane;
use bij_gateway::{
    AppState, AuthContext, GatewayRuntime, NatsJetStream, OutboxDrainer, OutboxDrainerConfig, app,
    dev::dev_instance_id, real_now_secs, sleep_until_or_shutdown,
};
use bij_kernel::{ActivationManifest, CapabilityId, CellTypeId, InstanceId, ShardId};
use sqlx::postgres::PgPoolOptions;

const DEFAULT_DRAINER_URL: &str =
    "postgres://seedlot_drainer:seedlot_drainer@127.0.0.1:55432/seedlot";
const DEFAULT_NATS_URL: &str = "nats://127.0.0.1:4222";
const DEFAULT_STREAM: &str = "bijmantra_seedlot_events";
const DEFAULT_PREFIX: &str = "bijmantra.seedlot";

/// Build the placement control plane for this instance from environment
/// values, falling back to the development identity. The manifest is
/// validated fail-closed before the process serves anything.
fn build_control_plane() -> ControlPlane {
    let manifest = ActivationManifest {
        manifest_version: bij_kernel::ACTIVATION_MANIFEST_VERSION,
        cell_type_id: CellTypeId::parse(bij_gateway::env::string(
            "BIJMANTRA_CELL_TYPE_ID",
            "cell_type.seedlot_transactional",
        ))
        .expect("cell type id"),
        instance_id: InstanceId::parse(bij_gateway::env::string(
            "BIJMANTRA_INSTANCE_ID",
            &dev_instance_id("seedlot").to_string(),
        ))
        .expect("instance id"),
        shard_id: ShardId::parse(bij_gateway::env::string("BIJMANTRA_SHARD_ID", "shard.00"))
            .expect("shard id"),
        owned_capabilities: std::collections::BTreeSet::from([CapabilityId::parse(
            "seedops_commercialization.seed_lot_traceability",
        )
        .expect("seedlot capability")]),
        // Placement: the development fixture tenant plus any tenant an
        // operator declared. Same helper the other boundaries use, so a token
        // that verifies against the identity cell can also be placed here
        // without any cell knowing where tenants come from.
        tenant_home: bij_gateway::dev::dev_tenant_home(),
        // Writer status is an authority switch and uses the one explicit-enable
        // rule. Its default stays `true` because this manifest is a development
        // bootstrap; that posture is a deployment-policy question and is
        // recorded as debt rather than changed here.
        // An *absent* variable keeps the development default of writer, while
        // a variable that is present — even blank — is decided by the
        // explicit-enable rule. Same behaviour as before, one shared rule.
        writer: match std::env::var("BIJMANTRA_WRITER").ok().as_deref() {
            Some(raw) => bij_gateway::env::explicit_enable(Some(raw)),
            None => true,
        },

        // Epoch is authority, so a supplied-but-unparseable value stops the
        // process instead of quietly becoming 1. Two instances both believing
        // they hold epoch 1 is the ambiguity the admission gate refuses to
        // guess at, so configuration must not manufacture it either.
        epoch: bij_gateway::env::authority_u64(std::env::var("BIJMANTRA_EPOCH").ok().as_deref())
            .unwrap_or_else(|bad| {
                panic!(
                    "BIJMANTRA_EPOCH must be a non-negative integer, got {:?}",
                    bad.value
                )
            })
            .unwrap_or(1),
    };
    ControlPlane::in_memory(manifest).expect("validated placement authority")
}

#[tokio::main]
async fn main() {
    bij_gateway::init_tracing("bij_gateway");
    let (addr, listener) = bij_gateway::bind_listener("seedlot", 8080).await;
    let auth = AuthContext::from_env().await;
    let dev_headers = bij_gateway::env::flag("BIJMANTRA_DEV_TRUST_HEADERS");

    // One runtime owns the server and every long-lived task. Tasks are
    // registered at the same points in the boot sequence as before; only their
    // ownership changed.
    let mut runtime = GatewayRuntime::new();
    let router = match bij_gateway::configured_database_url() {
        Some(url) => {
            let pool = PgPoolOptions::new()
                .max_connections(8)
                // Store outage must fail closed fast (503), not hang
                // requests on connection acquisition. Found by the Phase 7C
                // failure campaign: without this bound, a stopped store
                // turned writes into client timeouts instead of denials.
                .acquire_timeout(Duration::from_secs(5))
                .connect(&url)
                .await
                .unwrap_or_else(|_| panic!("cannot reach PostgreSQL at {url}"));
            run_migrations(&pool).await.expect("apply migrations");

            let drainer_url =
                bij_gateway::env::string("BIJMANTRA_DRAINER_DATABASE_URL", DEFAULT_DRAINER_URL);
            let drainer_pool = PgPoolOptions::new()
                .max_connections(2)
                .acquire_timeout(Duration::from_secs(5))
                .connect(&drainer_url)
                .await
                .unwrap_or_else(|_| panic!("cannot reach drainer database at {drainer_url}"));

            let nats_url = bij_gateway::env::string("BIJMANTRA_NATS_URL", DEFAULT_NATS_URL);
            if std::env::var("BIJMANTRA_NATS_URL").is_err() {
                eprintln!("note: BIJMANTRA_NATS_URL unset, using {DEFAULT_NATS_URL}");
            }
            let stream = bij_gateway::env::string("BIJMANTRA_JETSTREAM_STREAM", DEFAULT_STREAM);
            let prefix = bij_gateway::env::string("BIJMANTRA_JETSTREAM_PREFIX", DEFAULT_PREFIX);
            let batch_size = bij_gateway::env::number("BIJMANTRA_OUTBOX_BATCH", 100);
            let max_backlog = bij_gateway::env::number("BIJMANTRA_OUTBOX_MAX_BACKLOG", 10_000);
            let poll =
                Duration::from_millis(bij_gateway::env::number("BIJMANTRA_OUTBOX_POLL_MS", 500));
            let retry =
                Duration::from_millis(bij_gateway::env::number("BIJMANTRA_NATS_RETRY_MS", 5000));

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
                runtime.spawn("outbox-drainer", async move {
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
                            instance_id: dev_instance_id("seedlot"),
                            batch_size,
                            max_backlog,
                        },
                        gate.clone(),
                    );
                    loop {
                        // drain_once runs to completion; cancellation is only
                        // observed between drains, so a committed publication
                        // is never abandoned before it is acknowledged.
                        if let Err(denial) = drainer.drain_once().await {
                            tracing::warn!(%denial, "outbox drain failed");
                        }
                        if sleep_until_or_shutdown(&token, poll).await {
                            return;
                        }
                    }
                });
            }

            let control = Arc::new(tokio::sync::Mutex::new(build_control_plane()));
            // Hold a fresh lease before serving: a just-started instance
            // must not serve its first request with lease_expires_at == 0.
            control
                .lock()
                .await
                .renew_lease(real_now_secs())
                .expect("initial lease");
            {
                let token = runtime.token();
                let control = control.clone();
                let lease = control.lock().await.policy();
                let half_lease = Duration::from_secs((lease.lease_secs / 2).max(1));
                runtime.spawn("lease-renewer", async move {
                    loop {
                        // Shutdown stops renewal. The lease is not extended to
                        // make stopping easier; it simply lapses.
                        if sleep_until_or_shutdown(&token, half_lease).await {
                            return;
                        }
                        if let Err(denial) = control.lock().await.renew_lease(real_now_secs()) {
                            tracing::warn!(%denial, "lease renewal failed");
                        }
                    }
                });
            }

            app(AppState::seedlot_postgres(pool, auth, gate, control))
        }
        None => {
            bij_gateway::require_explicit_memory_store("seedlot");
            eprintln!(
                "note: BIJMANTRA_DATABASE_URL unset; serving the in-memory store (test adapter only)"
            );
            app(AppState::with_auth(auth))
        }
    };

    eprintln!(
        "bij-gateway listening on {addr} (seedlot cell, production_authority=false, auth={}, durable={})",
        if dev_headers { "dev-headers" } else { "oidc" },
        bij_gateway::configured_database_url().is_some()
    );
    runtime
        .serve("seedlot", listener, router)
        .await
        .expect("gateway server");
}
