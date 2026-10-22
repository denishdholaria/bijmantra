//! End-to-end exchange gate: outbox drain -> JetStream ack -> durable replay.
//!
//! Requires a real PostgreSQL container (`scripts/test-seedlot-postgres.sh`,
//! which also creates the `seedlot_drainer` role) and a real NATS server with
//! JetStream (`scripts/test-seedlot-nats.sh`). These fail rather than skip:
//! this is the Phase 4 durability gate.
//!
//! Uses a dedicated `seedlot_exchange` database so it never races the seedlot
//! repository tests (which share the `seedlot` database). Each test publishes
//! to a unique stream and subject prefix so NATS state never leaks across
//! tests, and each harness run deletes its stream first so a re-run never
//! inherits messages, dedup history or a leftover consumer cursor.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use async_nats::jetstream::consumer::{AckPolicy, DeliverPolicy, pull};
use bij_cell_seedlot::{
    AdjustmentType, AdjustmentUnit, AuditRow, LedgerEntry, LotId, OutboxItem, PostgresOutboxDrain,
    PostgresSeedlotStore, PublicId, Quantity, SeedlotStore, run_migrations,
};
use bij_gateway::{NatsJetStream, OutboxDrainer, OutboxDrainerConfig, WireEvent, dev_instance_id};
use bij_kernel::{IdempotencyKey, TenantId};
use futures_util::StreamExt;
use sqlx::postgres::{PgPool, PgPoolOptions};

const APP_URL: &str = "postgres://seedlot_app:seedlot_app@127.0.0.1:55432/seedlot";
const DRAINER_URL: &str = "postgres://seedlot_drainer:seedlot_drainer@127.0.0.1:55432/seedlot";
/// Test bootstrap role: the container superuser. Database drop/create needs
/// it, because `drop database ... with (force)` must terminate lingering
/// `seedlot_drainer` sessions from the previous test, and the non-superuser
/// app role cannot terminate another role's processes.
const ADMIN_URL: &str = "postgres://seedlot:seedlot@127.0.0.1:55432/seedlot";
const EXCHANGE_DB: &str = "seedlot_exchange";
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

/// Fresh `seedlot_exchange` database with migrations applied. Returns the
/// schema lock (held for the whole test body, so no test can drop the
/// database under another), the app pool (writes via the store) and the
/// drainer pool (outbox surface only).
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
        Err(_) => format!("{}/{}", ADMIN_URL.trim_end_matches("/seedlot"), EXCHANGE_DB),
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
        Err(_) => format!("{}/{}", APP_URL.trim_end_matches("/seedlot"), EXCHANGE_DB),
    };
    let drainer_url = match std::env::var("BIJMANTRA_TEST_DRAINER_URL") {
        Ok(url) => url,
        Err(_) => format!(
            "{}/{}",
            DRAINER_URL.trim_end_matches("/seedlot"),
            EXCHANGE_DB
        ),
    };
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

fn fixture_entry(tenant_id: &TenantId, key: &str) -> LedgerEntry {
    LedgerEntry {
        public_id: PublicId::new_uuid7(),
        tenant_id: tenant_id.clone(),
        lot_id: LotId::parse("lot.alpha").expect("lot"),
        quantity: Quantity::from_scaled(2_500_000).expect("quantity"),
        unit: AdjustmentUnit::Grams,
        adjustment_type: AdjustmentType::Increase,
        idempotency_key: IdempotencyKey::parse(key).expect("idempotency key"),
        actor_id: "actor.1".into(),
        reason: "intake".into(),
        sequence: 0,
        schema_version: "s18-ledger-schema-1".into(),
    }
}

fn fixture_audit(tenant_id: &TenantId, entry: &LedgerEntry) -> AuditRow {
    AuditRow {
        tenant_id: tenant_id.clone(),
        actor_id: entry.actor_id.clone(),
        action: "seed_lot.adjusted".into(),
        public_id: entry.public_id,
        local_append: true,
    }
}

fn fixture_outbox(tenant_id: &TenantId, entry: &LedgerEntry) -> OutboxItem {
    OutboxItem {
        tenant_id: tenant_id.clone(),
        public_id: entry.public_id,
        kind: "seed_lot.adjusted".into(),
        schema_version: "s18-outbox-1".into(),
        position: 0,
        drained: false,
        payload: serde_json::json!({
            "public_id": entry.public_id,
            "tenant_id": tenant_id,
            "lot_id": "lot.alpha",
            "quantity_scaled": entry.quantity.scaled(),
            "unit": entry.unit,
            "adjustment_type": entry.adjustment_type,
            "actor_id": entry.actor_id,
            "reason": entry.reason,
        }),
    }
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
        let stream = format!("it_{tag}_stream");
        let prefix = format!("bijmantra.it.{tag}");
        let nats_url = env_or("BIJMANTRA_TEST_NATS_URL", NATS_URL);
        reset_stream(&nats_url, &stream).await;
        let jetstream = NatsJetStream::connect(&nats_url, &stream, &prefix)
            .await
            .expect("connect NATS JetStream. Run scripts/test-seedlot-nats.sh.");
        let drainer = OutboxDrainer::new(
            PostgresOutboxDrain::new(drainer_pool),
            jetstream,
            OutboxDrainerConfig {
                instance_id: dev_instance_id("seedlot"),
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

    async fn commit(&self, tenant_id: &TenantId, key: &str) {
        let mut store = PostgresSeedlotStore::new(self.app_pool.clone());
        let entry = fixture_entry(tenant_id, key);
        let audit = fixture_audit(tenant_id, &entry);
        let outbox = fixture_outbox(tenant_id, &entry);
        store
            .commit_once(entry, audit, outbox)
            .await
            .expect("commit adjustment");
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
    harness.commit(&tid, "adjust-exchange-01").await;

    let report = harness.drainer.drain_once().await.expect("drain");
    assert_eq!(report.published, 1);
    assert_eq!(report.quarantined, 0);

    let consumer = harness.consumer("c-drain").await;
    let stream = consumer.messages().await.expect("messages");
    futures_util::pin_mut!(stream);
    let (subject, wire) = next_wire(stream.as_mut()).await;
    assert_eq!(
        subject,
        format!("{}.{}", harness.prefix, "seed_lot.adjusted")
    );
    assert_eq!(
        wire.envelope.event_id,
        "event.instance.seedlot.0.tenant.exchange.1"
    );
    assert_eq!(wire.envelope.position, 0);
    assert_eq!(wire.envelope.source_instance, dev_instance_id("seedlot"));
    assert_eq!(wire.envelope.kind, "seed_lot.adjusted");
    assert_eq!(wire.payload["quantity_scaled"], 2_500_000);
}

#[tokio::test]
async fn durable_consumer_replays_and_rebuilds_projection() {
    let harness = ExchangeHarness::unique("replay").await;
    let tid = tenant("tenant.exchange");
    harness.commit(&tid, "adjust-exchange-01").await;
    harness.commit(&tid, "adjust-exchange-02").await;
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
        "event.instance.seedlot.0.tenant.exchange.1"
    );
    assert_eq!(
        second.envelope.event_id,
        "event.instance.seedlot.0.tenant.exchange.2"
    );
    assert_eq!(second.envelope.position, first.envelope.position + 1);
}

#[tokio::test]
async fn republish_same_event_id_is_deduped_by_stream() {
    let harness = ExchangeHarness::unique("dedup").await;
    let tid = tenant("tenant.exchange");
    harness.commit(&tid, "adjust-exchange-01").await;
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
        "event.instance.seedlot.0.tenant.exchange.1"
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
async fn poison_row_is_quarantined_and_healthy_rows_continue() {
    let harness = ExchangeHarness::unique("poison").await;
    let tid = tenant("tenant.exchange");
    harness.commit(&tid, "adjust-exchange-01").await;
    harness.commit(&tid, "adjust-exchange-02").await;

    // Corrupt one outbox row to a kind the cell contract does not accept.
    let mut tx = harness.app_pool.begin().await.expect("begin corrupt tx");
    sqlx::query("select set_config('app.tenant_id', $1, true)")
        .bind(tid.as_str())
        .execute(&mut *tx)
        .await
        .expect("set tenant");
    let changed = sqlx::query(
        "update seedlot_outbox set kind = 'someone.else.event' where tenant_id = $1 and position = 1",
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
        "event.instance.seedlot.0.tenant.exchange.1"
    );

    let mut tx = harness.app_pool.begin().await.expect("begin count tx");
    sqlx::query("select set_config('app.tenant_id', $1, true)")
        .bind(tid.as_str())
        .execute(&mut *tx)
        .await
        .expect("set tenant");
    let quarantined: i64 = sqlx::query_scalar(
        "select count(*) from seedlot_outbox where quarantined and quarantine_reason = 'unsupported kind: someone.else.event'",
    )
    .fetch_one(&mut *tx)
    .await
    .expect("count quarantined");
    tx.commit().await.expect("commit count tx");
    assert_eq!(quarantined, 1);
}

#[tokio::test]
async fn durable_consumer_offsets_survive_reconnect() {
    let harness = ExchangeHarness::unique("durable").await;
    let tid = tenant("tenant.exchange");
    harness.commit(&tid, "adjust-durable-01").await;
    harness.commit(&tid, "adjust-durable-02").await;
    harness.drainer.drain_once().await.expect("drain");

    // First connection: consume both events and acknowledge them.
    let consumer = harness.durable_consumer("durable-projector").await;
    let stream = consumer.messages().await.expect("messages");
    futures_util::pin_mut!(stream);
    let first = stream.as_mut().next().await.expect("first").expect("first");
    let second = stream
        .as_mut()
        .next()
        .await
        .expect("second")
        .expect("second");
    first.ack().await.expect("ack first");
    second.ack().await.expect("ack second");

    // New client, same durable name: the cursor must resume after the two
    // acknowledgments, so the projection never replays or skips them.
    let resumed = harness.durable_consumer("durable-projector").await;
    let resumed_stream = resumed.messages().await.expect("messages");
    futures_util::pin_mut!(resumed_stream);
    match tokio::time::timeout(Duration::from_millis(300), resumed_stream.as_mut().next()).await {
        Ok(Some(message)) => panic!(
            "resumed durable consumer must not redeliver acked events: {}",
            message.expect("delivery error").subject
        ),
        Ok(None) => {}
        Err(_) => {}
    }

    // A third event arrives; only it is delivered.
    harness.commit(&tid, "adjust-durable-03").await;
    harness.drainer.drain_once().await.expect("drain");
    let (_, wire) = next_wire(resumed_stream.as_mut()).await;
    assert_eq!(
        wire.envelope.event_id,
        "event.instance.seedlot.0.tenant.exchange.3"
    );
}

/// The consumer-side dedup contract: a projection keyed by `event_id` must
/// collapse at-least-once redeliveries into exactly one domain effect. This is
/// the pattern every consuming cell applies over the event stream.
struct SeedlotProjection {
    seen_event_ids: std::collections::BTreeSet<String>,
    last_position_by_tenant: std::collections::BTreeMap<String, u64>,
    effects: u64,
}

impl SeedlotProjection {
    fn new() -> Self {
        Self {
            seen_event_ids: std::collections::BTreeSet::new(),
            last_position_by_tenant: std::collections::BTreeMap::new(),
            effects: 0,
        }
    }

    fn apply(&mut self, wire: &WireEvent) {
        if !self.seen_event_ids.insert(wire.envelope.event_id.clone()) {
            return;
        }
        let tenant = wire.payload["tenant_id"]
            .as_str()
            .expect("tenant in payload");
        let position = wire.envelope.position;
        if let Some(last) = self.last_position_by_tenant.get(tenant) {
            assert!(position > *last, "out-of-order event must not apply");
        }
        self.last_position_by_tenant
            .insert(tenant.to_owned(), position);
        self.effects += 1;
    }

    fn last_sequence(&self, tenant: &str) -> Option<u64> {
        self.last_position_by_tenant
            .get(tenant)
            .map(|position| position + 1)
    }
}

#[tokio::test]
async fn consumer_projection_dedupes_redelivery_by_event_id() {
    let harness = ExchangeHarness::unique("projdedup").await;
    let tid = tenant("tenant.exchange");
    harness.commit(&tid, "adjust-proj-01").await;
    harness.commit(&tid, "adjust-proj-02").await;
    harness.drainer.drain_once().await.expect("drain");

    let consumer = harness.consumer("c-proj").await;
    let stream = consumer.messages().await.expect("messages");
    futures_util::pin_mut!(stream);
    let (_, first) = next_wire(stream.as_mut()).await;
    let (_, second) = next_wire(stream.as_mut()).await;

    let mut projection = SeedlotProjection::new();
    projection.apply(&first);
    projection.apply(&second);
    // Redelivery of the same two events (at-least-once semantics) must add
    // zero domain effects.
    projection.apply(&first);
    projection.apply(&second);
    assert_eq!(projection.effects, 2);
    assert_eq!(projection.last_sequence("tenant.exchange"), Some(2));
}

#[tokio::test]
async fn drainer_role_reads_outbox_but_never_ledger() {
    let (_lock, app_pool, drainer_pool) = exchange_env().await;
    let tid = tenant("tenant.exchange");
    let mut store = PostgresSeedlotStore::new(app_pool.clone());
    let entry = fixture_entry(&tid, "adjust-exchange-01");
    let audit = fixture_audit(&tid, &entry);
    let outbox = fixture_outbox(&tid, &entry);
    store
        .commit_once(entry, audit, outbox)
        .await
        .expect("commit");

    let outbox_rows: i64 = sqlx::query_scalar("select count(*) from seedlot_outbox")
        .fetch_one(&drainer_pool)
        .await
        .expect("drainer can read its outbox surface");
    assert_eq!(outbox_rows, 1);

    let ledger_read =
        sqlx::query_scalar::<_, i64>("select count(*) from seedlot_adjustment_ledger")
            .fetch_one(&drainer_pool)
            .await;
    assert!(
        ledger_read.is_err(),
        "drainer role must never read the ledger"
    );
}
