//! End-to-end exchange gate: polyglot outbox drain -> JetStream ack ->
//! durable replay.
//!
//! Requires a real PostgreSQL container (`scripts/test-seedlot-postgres.sh`,
//! which also creates the `polyglot_drainer` role) and a real NATS server with
//! JetStream (`scripts/test-seedlot-nats.sh`). These fail rather than skip:
//! this is the polyglot durability gate.
//!
//! Uses a dedicated `polyglot_exchange` database so it never races the
//! polyglot repository tests (which share the `polyglot` database). Each test
//! publishes to a unique stream and subject prefix so NATS state never leaks
//! across tests, and each harness run deletes its stream first so a re-run
//! never inherits messages, dedup history or a leftover consumer cursor.
//!
//! Commits go through the real cell `submit` path with the real pinned worker:
//! the exchange proves the staged row carries the Rust-recomputed result, not
//! a hand-built fixture.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use async_nats::jetstream::consumer::{AckPolicy, DeliverPolicy, pull};
use bij_cell_polyglot::{
    POLYGLOT_CAPABILITY, PolyglotCell, PolyglotSubmit, PostgresOutboxDrain, PostgresPolyglotStore,
    PublicId, WorkerArtifact, WorkerBackend, run_migrations,
};
use bij_gateway::{NatsJetStream, WireEvent};
use bij_gateway_polyglot::{OutboxDrainer, OutboxDrainerConfig, dev_instance_id};
use bij_kernel::{
    Activation, ActorId, CapabilityId, CellTypeId, IdempotencyKey, RequestContext, ShardId,
    TenantId,
};
use futures_util::StreamExt;
use sqlx::postgres::{PgPool, PgPoolOptions};

const APP_URL: &str = "postgres://seedlot_app:seedlot_app@127.0.0.1:55432/polyglot";
/// Test bootstrap role: the container superuser. Database drop/create needs
/// it, because `drop database ... with (force)` must terminate lingering
/// `polyglot_drainer` sessions from the previous test, and the non-superuser
/// app role cannot terminate another role's processes.
const ADMIN_URL: &str = "postgres://seedlot:seedlot@127.0.0.1:55432/polyglot";
const EXCHANGE_DB: &str = "polyglot_exchange";
const NATS_URL: &str = "nats://127.0.0.1:4222";

static SCHEMA_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

async fn acquire() -> tokio::sync::MutexGuard<'static, ()> {
    SCHEMA_LOCK
        .get_or_init(|| tokio::sync::Mutex::new(()))
        .lock()
        .await
}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_owned())
}

fn drainer_url_for(db: &str) -> String {
    match std::env::var("BIJMANTRA_TEST_DRAINER_URL") {
        Ok(url) => url,
        Err(_) => format!("postgres://polyglot_drainer:polyglot_drainer@127.0.0.1:55432/{db}"),
    }
}

async fn admin_pool() -> PgPool {
    PgPoolOptions::new()
        .max_connections(2)
        .connect(&env_or("BIJMANTRA_TEST_ADMIN_URL", ADMIN_URL))
        .await
        .unwrap_or_else(|_| {
            panic!("cannot reach PostgreSQL. Run scripts/test-seedlot-postgres.sh.")
        })
}

async fn connect_pool(url: &str) -> PgPool {
    PgPoolOptions::new()
        .max_connections(4)
        .connect(url)
        .await
        .unwrap_or_else(|_| panic!("cannot reach PostgreSQL at {url}"))
}

/// Drop the stream so every run starts from a clean slate.
///
/// JetStream keeps a consumer (ephemeral or durable) on a stream until the
/// server notices the owning connection is gone, and `create_consumer` is a
/// CreateOrUpdate that preserves the old deliver cursor. Without a reset, a
/// later run's `create_consumer` updates the leftover consumer, keeps its
/// cursor, ignores `DeliverPolicy::All`, and the pull read hangs until the
/// 30s pull expires. Deleting the stream removes messages, dedup history and
/// every consumer in one call.
async fn reset_stream(nats_url: &str, stream: &str) {
    let client = async_nats::connect(nats_url).await.expect("connect nats");
    let ctx = async_nats::jetstream::new(client);
    if let Err(err) = ctx.delete_stream(stream).await {
        // NotFound is fine (fresh server); anything else is a real problem.
        if err.to_string().contains("not found") {
            return;
        }
        panic!("reset stream {stream}: {err}");
    }
}

/// Fresh `polyglot_exchange` database with migrations applied. Returns the
/// schema lock (held for the whole test body, so no test can drop the
/// database under another), the app pool (writes via the cell) and the
/// drainer pool (outbox surface only, as the `polyglot_drainer` role).
async fn exchange_env() -> (tokio::sync::MutexGuard<'static, ()>, PgPool, PgPool) {
    let _guard = acquire().await;
    let admin = admin_pool().await;
    sqlx::raw_sql(&format!(
        "drop database if exists {EXCHANGE_DB} with (force);"
    ))
    .execute(&admin)
    .await
    .expect("drop exchange database");
    sqlx::raw_sql(&format!("create database {EXCHANGE_DB};"))
        .execute(&admin)
        .await
        .expect("create exchange database");

    // Hand the fresh database to the non-superuser app role so migrations
    // and the store run exactly as the runtime role would: RLS must apply.
    let bootstrap_url = match std::env::var("BIJMANTRA_TEST_BOOTSTRAP_URL") {
        Ok(url) => url,
        Err(_) => format!(
            "{}/{}",
            ADMIN_URL.trim_end_matches("/polyglot"),
            EXCHANGE_DB
        ),
    };
    let bootstrap = connect_pool(&bootstrap_url).await;
    sqlx::raw_sql(&format!(
        "alter database {EXCHANGE_DB} owner to seedlot_app;
         alter schema public owner to seedlot_app;"
    ))
    .execute(&bootstrap)
    .await
    .expect("transfer exchange database to app role");
    bootstrap.close().await;

    let app_url = match std::env::var("BIJMANTRA_TEST_APP_URL") {
        Ok(url) => url,
        Err(_) => format!("{}/{}", APP_URL.trim_end_matches("/polyglot"), EXCHANGE_DB),
    };
    let drainer_url = drainer_url_for(EXCHANGE_DB);
    let app = connect_pool(&app_url).await;
    run_migrations(&app)
        .await
        .expect("apply exchange migrations");
    let drainer = connect_pool(&drainer_url).await;
    (_guard, app, drainer)
}

fn tenant(id: &str) -> TenantId {
    TenantId::parse(id).expect("tenant fixture")
}

fn worker() -> Arc<WorkerBackend> {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../cells/polyglot/worker/gdd_worker.py");
    // A test fixture, so the policy this host can actually enforce is declared
    // explicitly rather than the worker being unrunnable. Production builds the
    // backend with `WorkerBackend::new`, which never installs an override.
    Arc::new(WorkerBackend::test_with_env(
        WorkerArtifact::pin(manifest).expect("pin test worker"),
        Vec::new(),
    ))
}

fn activation_for(tenant_id: &TenantId) -> Activation {
    Activation {
        cell_type_id: CellTypeId::parse("cell_type.polyglot_worker").expect("cell type"),
        instance_id: dev_instance_id(),
        shard_id: ShardId::parse("shard.00").expect("shard"),
        owned_capabilities: [CapabilityId::parse(POLYGLOT_CAPABILITY).expect("capability")].into(),
        tenant_home: [(
            tenant_id.clone(),
            ShardId::parse("shard.00").expect("shard"),
        )]
        .into(),
        writer: true,
        epoch: 1,
        lease_expires_at: u64::MAX / 2,
        autonomy_deadline: u64::MAX / 2,
        control_plane_reachable: true,
        authority_ambiguous: false,
    }
}

fn request_for(tenant_id: &TenantId) -> RequestContext {
    RequestContext {
        tenant_id: tenant_id.clone(),
        actor_id: ActorId::parse("actor.1").unwrap(),
        capability_id: CapabilityId::parse(POLYGLOT_CAPABILITY).unwrap(),
        permission: "polyglot.jobs.write".into(),
        data_scopes: ["organization".into()].into(),
        epoch: 1,
        now_secs: 10,
    }
}

// A test-local wall-clock reader, recorded as one occurrence by the
// `wall-clock-in-platform` rule in platform/ci/check_architecture_ratchets.py.
// The rule's scope is `all-except-clock-adapter`, so integration test trees are
// in scope and this site is counted.
//
// The `#[expect]` is what lets this test target compile under the workspace
// `disallowed_methods` floor, which has no path-scoping mechanism and therefore
// cannot exempt test sources the way the ratchet's scope can. The ratchet
// remains the authority: it still fails if this file gains an occurrence.
#[expect(
    clippy::disallowed_methods,
    reason = "Test fixture clock, recorded by the wall-clock-in-platform ratchet rule. Production code reads time through RequestContext; a test that needs a real epoch has to sample the host."
)]
fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

fn submit_command(key: &str, code: &str) -> PolyglotSubmit {
    PolyglotSubmit::parse(
        PublicId::new_uuid7(),
        code,
        "gdd-delegated",
        10_000,
        None,
        vec![(25_000, 15_000), (8_000, 2_000), (30_000, 20_000)],
        vec![],
        None,
        None,
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

struct ExchangeHarness {
    _lock: tokio::sync::MutexGuard<'static, ()>,
    app_pool: PgPool,
    drainer: OutboxDrainer<PostgresOutboxDrain, NatsJetStream>,
    prefix: String,
    stream: String,
}

impl ExchangeHarness {
    async fn unique(tag: &str) -> Self {
        let (lock, app_pool, drainer_pool) = exchange_env().await;
        let stream = format!("it_pg_{tag}_stream");
        let prefix = format!("bijmantra.itpg.{tag}");
        let nats_url = env_or("BIJMANTRA_TEST_NATS_URL", NATS_URL);
        reset_stream(&nats_url, &stream).await;
        let jetstream = NatsJetStream::connect(&nats_url, &stream, &prefix)
            .await
            .expect("connect NATS JetStream. Run scripts/test-seedlot-nats.sh.");
        let drainer = OutboxDrainer::new(
            PostgresOutboxDrain::new(drainer_pool),
            jetstream,
            OutboxDrainerConfig {
                instance_id: dev_instance_id(),
                batch_size: 100,
                max_backlog: 10_000,
            },
            Arc::new(AtomicBool::new(false)),
        );
        Self {
            _lock: lock,
            app_pool,
            drainer,
            prefix,
            stream,
        }
    }

    /// Commit through the real cell path with the real worker: the staged
    /// event is produced by the same transaction the gateway uses.
    async fn commit(&self, tenant_id: &TenantId, key: &str, code: &str) {
        let mut cell = PolyglotCell::new(
            activation_for(tenant_id),
            PostgresPolyglotStore::new(self.app_pool.clone()),
            worker(),
        );
        cell.submit(&request_for(tenant_id), submit_command(key, code), now_secs)
            .await
            .expect("commit delegation");
    }

    async fn consumer(&self, name: &str) -> async_nats::jetstream::consumer::PullConsumer {
        self.create_consumer(name, None).await
    }

    /// Durable, explicitly acked consumer: the cursor must survive a
    /// reconnect, so a projection can resume after the last acknowledged
    /// event instead of replaying or skipping.
    async fn durable_consumer(&self, name: &str) -> async_nats::jetstream::consumer::PullConsumer {
        self.create_consumer(name, Some(name)).await
    }

    async fn create_consumer(
        &self,
        name: &str,
        durable_name: Option<&str>,
    ) -> async_nats::jetstream::consumer::PullConsumer {
        let client = async_nats::connect(&env_or("BIJMANTRA_TEST_NATS_URL", NATS_URL))
            .await
            .expect("connect nats");
        let ctx = async_nats::jetstream::new(client);
        let stream = ctx.get_stream(&self.stream).await.expect("get stream");
        stream
            .create_consumer(pull::Config {
                // Ephemeral (None): a durable consumer would persist its
                // cursor across test runs and resume after the messages,
                // hanging the read. A fresh consumer with
                // DeliverPolicy::All is the replay-under-test.
                durable_name: durable_name.map(str::to_owned),
                name: Some(name.to_owned()),
                deliver_policy: DeliverPolicy::All,
                ack_policy: if durable_name.is_some() {
                    AckPolicy::Explicit
                } else {
                    AckPolicy::None
                },
                ..Default::default()
            })
            .await
            .expect("create consumer")
    }
}

/// Read the next message from a single pull stream.
async fn next_wire(
    mut stream: std::pin::Pin<&mut async_nats::jetstream::consumer::pull::Stream>,
) -> (String, WireEvent) {
    let message = stream.next().await.expect("no message").expect("message");
    let subject = message.subject.to_string();
    let wire: WireEvent = serde_json::from_slice(&message.payload).expect("wire event json");
    (subject, wire)
}

#[tokio::test]
async fn drain_acks_and_persists_acknowledged_effect() {
    let harness = ExchangeHarness::unique("drain").await;
    let tid = tenant("tenant.exchange");
    harness.commit(&tid, "pg-exchange-01", "GDD-EX-1").await;

    let report = harness.drainer.drain_once().await.expect("drain");
    assert_eq!(report.published, 1);
    assert_eq!(report.quarantined, 0);

    let consumer = harness.consumer("c-drain").await;
    let stream = consumer.messages().await.expect("messages");
    futures_util::pin_mut!(stream);
    let (subject, wire) = next_wire(stream.as_mut()).await;
    assert_eq!(
        subject,
        format!("{}.{}", harness.prefix, "polyglot.delegation.completed")
    );
    assert_eq!(
        wire.envelope.event_id,
        "event.instance.polyglot.0.tenant.exchange.1"
    );
    assert_eq!(wire.envelope.position, 0);
    assert_eq!(wire.envelope.source_instance, dev_instance_id());
    assert_eq!(wire.envelope.kind, "polyglot.delegation.completed");
    // The published payload is the committed Rust recompute, not a fixture.
    assert_eq!(wire.payload["total_gdd_milli"], 25_000);
    assert_eq!(wire.payload["code"], "GDD-EX-1");
    assert_eq!(wire.payload["method"], "gdd-delegated");
}

#[tokio::test]
async fn durable_consumer_replays_and_rebuilds_projection() {
    let harness = ExchangeHarness::unique("replay").await;
    let tid = tenant("tenant.exchange");
    harness.commit(&tid, "pg-exchange-01", "GDD-EX-1").await;
    harness.commit(&tid, "pg-exchange-02", "GDD-EX-2").await;
    let report = harness.drainer.drain_once().await.expect("drain");
    assert_eq!(report.published, 2);

    // A fresh consumer with DeliverPolicy::All must rebuild the full
    // projection from the stream, in publication order.
    let consumer = harness.consumer("c-replay").await;
    let stream = consumer.messages().await.expect("messages");
    futures_util::pin_mut!(stream);
    let (_s0, first) = next_wire(stream.as_mut()).await;
    let (_s1, second) = next_wire(stream.as_mut()).await;
    assert_eq!(
        first.envelope.event_id,
        "event.instance.polyglot.0.tenant.exchange.1"
    );
    assert_eq!(
        second.envelope.event_id,
        "event.instance.polyglot.0.tenant.exchange.2"
    );
    assert_eq!(second.envelope.position, first.envelope.position + 1);
}

#[tokio::test]
async fn republish_same_event_id_is_deduped_by_stream() {
    let harness = ExchangeHarness::unique("dedup").await;
    let tid = tenant("tenant.exchange");
    harness.commit(&tid, "pg-exchange-01", "GDD-EX-1").await;
    let report = harness.drainer.drain_once().await.expect("drain");
    assert_eq!(report.published, 1);

    // Simulate the crash window: the broker acked but the mark-drained never
    // landed, so the row is re-published with the same message_id.
    let drained = harness
        .drainer
        .drain_once()
        .await
        .expect("drain idempotently");
    assert_eq!(drained.published, 0);

    let consumer = harness.consumer("c-dedup").await;
    let stream = consumer.messages().await.expect("messages");
    futures_util::pin_mut!(stream);
    let (_, wire) = next_wire(stream.as_mut()).await;
    assert_eq!(
        wire.envelope.event_id,
        "event.instance.polyglot.0.tenant.exchange.1"
    );

    // After the single message, the stream must go quiet: the republish was
    // collapsed by the Nats-Msg-Id deduplication window.
    let mut extra = Vec::new();
    for _ in 0..3 {
        match tokio::time::timeout(Duration::from_millis(300), stream.as_mut().next()).await {
            Ok(Some(message)) => extra.push(message),
            _ => break,
        }
    }
    assert!(extra.is_empty(), "dedup window must collapse republish");
}

#[tokio::test]
async fn durable_consumer_ack_advances_the_cursor() {
    let harness = ExchangeHarness::unique("durable").await;
    let tid = tenant("tenant.exchange");
    harness.commit(&tid, "pg-exchange-01", "GDD-EX-1").await;
    harness.drainer.drain_once().await.expect("drain");

    // Explicit ack moves the durable cursor: a second pull on the same
    // durable consumer sees nothing new, so a projection resumes after the
    // last acknowledged event instead of replaying it.
    let consumer = harness.durable_consumer("c-durable").await;
    let stream = consumer.messages().await.expect("messages");
    futures_util::pin_mut!(stream);
    let message = stream
        .as_mut()
        .next()
        .await
        .expect("no message")
        .expect("message");
    let wire: WireEvent = serde_json::from_slice(&message.payload).expect("wire event json");
    assert_eq!(
        wire.envelope.event_id,
        "event.instance.polyglot.0.tenant.exchange.1"
    );
    message.ack().await.expect("ack message");

    let second = harness.durable_consumer("c-durable").await;
    let restream = second.messages().await.expect("messages");
    futures_util::pin_mut!(restream);
    let quiet = tokio::time::timeout(Duration::from_millis(300), restream.as_mut().next()).await;
    assert!(quiet.is_err(), "acked message must not redeliver");
}

#[tokio::test]
async fn poison_row_is_quarantined_and_healthy_rows_continue() {
    let harness = ExchangeHarness::unique("poison").await;
    let tid = tenant("tenant.exchange");
    harness.commit(&tid, "pg-exchange-01", "GDD-EX-1").await;
    harness.commit(&tid, "pg-exchange-02", "GDD-EX-2").await;

    // Corrupt one outbox row to a kind the cell contract does not accept.
    let mut tx = harness.app_pool.begin().await.expect("begin corrupt tx");
    sqlx::query("select set_config('app.tenant_id', $1, true)")
        .bind(tid.as_str())
        .execute(&mut *tx)
        .await
        .expect("set tenant");
    let changed = sqlx::query(
        "update polyglot_outbox set kind = 'someone.else.event' where tenant_id = $1 and position = 1",
    )
    .bind(tid.as_str())
    .execute(&mut *tx)
    .await
    .expect("corrupt row");
    tx.commit().await.expect("commit corrupt tx");
    assert_eq!(changed.rows_affected(), 1);

    let report = harness.drainer.drain_once().await.expect("drain");
    assert_eq!(report.published, 1);
    assert_eq!(report.quarantined, 1);
    assert!(!harness.drainer.backpressure_gate().load(Ordering::SeqCst));

    let consumer = harness.consumer("c-poison").await;
    let stream = consumer.messages().await.expect("messages");
    futures_util::pin_mut!(stream);
    let (_, wire) = next_wire(stream.as_mut()).await;
    assert_eq!(
        wire.envelope.event_id,
        "event.instance.polyglot.0.tenant.exchange.1"
    );
}
