//! Repository integration tests for the PostgreSQL seedlot store.
//!
//! These run against a real PostgreSQL container (Podman). Start it with
//! `scripts/test-seedlot-postgres.sh`; the default connection matches that
//! script. Without a reachable database they fail rather than skip: this is
//! the Phase 2 durability gate.

use bij_cell_seedlot::{
    AdjustmentType, AdjustmentUnit, AuditRow, CELL_TYPE_ID, CommitOutcome, LedgerEntry, LotId,
    PostgresSeedlotStore, PublicId, Quantity, SEEDLOT_CAPABILITY, SEEDLOT_WRITE_PERMISSION,
    SeedlotAdjust, SeedlotCell, SeedlotStore,
};
use bij_db::test_support::{TestDatabase, exclusive};
use bij_kernel::test_support::CellIdentity;
use bij_kernel::{
    Activation, ActorId, CapabilityId, CellTypeId, Denial, IdempotencyKey, InstanceId,
    RequestContext, ShardId, TenantId,
};
use sqlx::postgres::{PgPool, PgPoolOptions};

const DEFAULT_URL: &str =
    "postgres://seedlot_app:seedlot_app@127.0.0.1:55432/bijmantra_test_seedlot";
const TEST_DSN_ENV: &str = "TEST_DATABASE_URL";
const SEEDLOT_MARKER: &str = "seedlot";
const MIGRATIONS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");
const DEFAULT_CONTAINER: &str = "bijmantra-seedlot-postgres";
const DEFAULT_APP_USER: &str = "seedlot_app";
const RESTORE_DB: &str = "seedlot_restore";

/// The disposable database this suite destroys.
///
/// `TestDatabase` refuses a name that is not a `bijmantra_test_` database
/// identifying this cell, and refuses a superuser role. The previous version of
/// this helper read `TEST_DATABASE_URL` with no such check and fell back to the
/// *runtime* `seedlot` database, so an unset variable meant the suite dropped
/// the live schema. The isolation is now explicit rather than assumed.
fn test_database() -> TestDatabase {
    match std::env::var(TEST_DSN_ENV) {
        Ok(url) => TestDatabase::from_url(url, SEEDLOT_MARKER),
        Err(_) => TestDatabase::from_url(DEFAULT_URL, SEEDLOT_MARKER),
    }
}

/// Fresh database for one test. The schema lock is returned so the caller can
/// hold it for the whole test body: the tests share one disposable database and
/// `drop schema` must not race with a running test.
async fn fresh_pool() -> (tokio::sync::MutexGuard<'static, ()>, PgPool) {
    let guard = exclusive().await;
    let database = test_database();
    let pool = database.connect().await;
    // Reset and migrate as one step: resetting the schema also drops sqlx's
    // bookkeeping, so a caller that could stop between the two would leave a
    // database whose tables exist but whose migrations are unrecorded.
    database.reset_and_migrate(&pool, MIGRATIONS_DIR).await;
    (guard, pool)
}

/// The identity this suite's fixtures act as, built from the cell's own
/// exported constants rather than string literals.
fn identity() -> CellIdentity {
    CellIdentity::new(CELL_TYPE_ID, SEEDLOT_CAPABILITY, SEEDLOT_WRITE_PERMISSION)
}
fn fixture_activation(tenant_id: &TenantId) -> Activation {
    Activation {
        cell_type_id: CellTypeId::parse("cell_type.seedlot_transactional").expect("cell type"),
        instance_id: InstanceId::parse("instance.seedlot.0").expect("instance"),
        shard_id: ShardId::parse("shard.00").expect("shard"),
        owned_capabilities: [CapabilityId::parse(
            "seedops_commercialization.seed_lot_traceability",
        )
        .expect("capability")]
        .into(),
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

fn fixture_request(tenant_id: &TenantId, now_secs: u64) -> RequestContext {
    RequestContext {
        tenant_id: tenant_id.clone(),
        actor_id: ActorId::parse("actor.1").expect("actor"),
        capability_id: CapabilityId::parse("seedops_commercialization.seed_lot_traceability")
            .expect("capability"),
        permission: "seedops.seed_lots.adjust".into(),
        data_scopes: ["organization".into(), "lot".into()].into(),
        epoch: 1,
        now_secs,
    }
}

fn fixture_command(key: &str) -> SeedlotAdjust {
    SeedlotAdjust {
        public_id: PublicId::new_uuid7(),
        lot_id: LotId::parse("lot.alpha").expect("lot"),
        quantity: Quantity::from_scaled(2_500_000).expect("quantity"),
        unit: AdjustmentUnit::Grams,
        adjustment_type: AdjustmentType::Increase,
        idempotency_key: IdempotencyKey::parse(key).expect("idempotency key"),
        reason: "intake".into(),
    }
}

fn fixture_entry(tenant_id: &TenantId, key: &str) -> LedgerEntry {
    let command = fixture_command(key);
    LedgerEntry {
        public_id: command.public_id,
        tenant_id: tenant_id.clone(),
        lot_id: command.lot_id,
        quantity: command.quantity,
        unit: command.unit,
        adjustment_type: command.adjustment_type,
        idempotency_key: command.idempotency_key,
        actor_id: "actor.1".into(),
        reason: command.reason,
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

fn fixture_outbox(tenant_id: &TenantId, entry: &LedgerEntry) -> bij_cell_seedlot::OutboxItem {
    bij_cell_seedlot::OutboxItem {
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

async fn ledger_count(pool: &PgPool, tenant_id: &str, table: &str) -> i64 {
    let mut tx = pool.begin().await.expect("begin count tx");
    sqlx::query("select set_config('app.tenant_id', $1, true)")
        .bind(tenant_id)
        .execute(&mut *tx)
        .await
        .expect("set tenant");
    let count: i64 = sqlx::query_scalar(&format!("select count(*) from {table}"))
        .fetch_one(&mut *tx)
        .await
        .expect("count rows");
    tx.commit().await.expect("commit count tx");
    count
}

#[tokio::test]
async fn accepted_commit_lands_three_rows() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.accepted").expect("tenant fixture");
    let mut store = PostgresSeedlotStore::new(pool.clone());

    let entry = fixture_entry(&tid, "adjust-accepted-01");
    let audit = fixture_audit(&tid, &entry);
    let outbox = fixture_outbox(&tid, &entry);
    let outcome = store.commit_once(entry, audit, outbox).await.unwrap();
    assert!(matches!(outcome, CommitOutcome::Applied(_)));

    assert_eq!(
        ledger_count(&pool, "tenant.accepted", "seedlot_adjustment_ledger").await,
        1
    );
    assert_eq!(
        ledger_count(&pool, "tenant.accepted", "seedlot_audit").await,
        1
    );
    assert_eq!(
        ledger_count(&pool, "tenant.accepted", "seedlot_outbox").await,
        1
    );
}

#[tokio::test]
async fn identical_replay_returns_existing_and_adds_no_rows() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.replay").expect("tenant fixture");
    let mut store = PostgresSeedlotStore::new(pool.clone());

    let entry = fixture_entry(&tid, "adjust-replay-01");
    let expected_id = entry.public_id;
    let audit = fixture_audit(&tid, &entry);
    let outbox = fixture_outbox(&tid, &entry);
    let first = store
        .commit_once(entry.clone(), audit, outbox)
        .await
        .unwrap();
    assert!(matches!(first, CommitOutcome::Applied(_)));

    let replay_audit = fixture_audit(&tid, &entry);
    let replay_outbox = fixture_outbox(&tid, &entry);
    let second = store
        .commit_once(entry, replay_audit, replay_outbox)
        .await
        .unwrap();
    let CommitOutcome::Replayed(existing) = second else {
        panic!("expected replay");
    };
    assert_eq!(existing.public_id, expected_id);

    assert_eq!(
        ledger_count(&pool, "tenant.replay", "seedlot_adjustment_ledger").await,
        1
    );
    assert_eq!(
        ledger_count(&pool, "tenant.replay", "seedlot_audit").await,
        1
    );
    assert_eq!(
        ledger_count(&pool, "tenant.replay", "seedlot_outbox").await,
        1
    );
}

#[tokio::test]
async fn conflicting_payload_same_key_fails_closed_and_adds_no_rows() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.conflict").expect("tenant fixture");
    let mut store = PostgresSeedlotStore::new(pool.clone());

    let entry = fixture_entry(&tid, "adjust-conflict-01");
    let audit = fixture_audit(&tid, &entry);
    let outbox = fixture_outbox(&tid, &entry);
    store
        .commit_once(entry.clone(), audit, outbox)
        .await
        .unwrap();

    let mut conflicting = entry.clone();
    conflicting.quantity = Quantity::from_scaled(1_000_000).expect("quantity");
    let conflicting_audit = fixture_audit(&tid, &conflicting);
    let conflicting_outbox = fixture_outbox(&tid, &conflicting);
    let err = store
        .commit_once(conflicting, conflicting_audit, conflicting_outbox)
        .await
        .unwrap_err();
    assert_eq!(err, Denial::IdempotencyConflict);

    assert_eq!(
        ledger_count(&pool, "tenant.conflict", "seedlot_adjustment_ledger").await,
        1
    );
    assert_eq!(
        ledger_count(&pool, "tenant.conflict", "seedlot_audit").await,
        1
    );
}

#[tokio::test]
async fn failure_after_ledger_insert_rolls_back_all_rows() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.rollback").expect("tenant fixture");
    let mut store = PostgresSeedlotStore::new(pool.clone());

    let entry = fixture_entry(&tid, "adjust-rollback-01");
    let mut bad_audit = fixture_audit(&tid, &entry);
    bad_audit.action = String::new();
    let outbox = fixture_outbox(&tid, &entry);

    let err = store
        .commit_once(entry, bad_audit, outbox)
        .await
        .unwrap_err();
    assert_eq!(err, Denial::InvalidInput);

    assert_eq!(
        ledger_count(&pool, "tenant.rollback", "seedlot_adjustment_ledger").await,
        0
    );
    assert_eq!(
        ledger_count(&pool, "tenant.rollback", "seedlot_audit").await,
        0
    );
    assert_eq!(
        ledger_count(&pool, "tenant.rollback", "seedlot_outbox").await,
        0
    );
}

#[tokio::test]
async fn rls_hides_other_tenants_rows() {
    let (_guard, pool) = fresh_pool().await;
    let tid_a = TenantId::parse("tenant.rls.a").expect("tenant fixture");
    let tid_b = TenantId::parse("tenant.rls.b").expect("tenant fixture");
    let mut store = PostgresSeedlotStore::new(pool.clone());

    let entry = fixture_entry(&tid_a, "adjust-rls-01");
    let audit = fixture_audit(&tid_a, &entry);
    let outbox = fixture_outbox(&tid_a, &entry);
    store
        .commit_once(entry.clone(), audit, outbox)
        .await
        .unwrap();

    let rows = store
        .list_for_lot(&tid_b, &LotId::parse("lot.alpha").unwrap(), None, 100, 0)
        .await
        .unwrap();
    assert!(rows.is_empty());

    let rows = store
        .list_for_lot(&tid_a, &LotId::parse("lot.alpha").unwrap(), None, 100, 0)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);

    let mut tx = pool.begin().await.expect("begin rls tx");
    sqlx::query("select set_config('app.tenant_id', 'tenant.rls.b', true)")
        .execute(&mut *tx)
        .await
        .expect("set tenant");
    let hidden: i64 = sqlx::query_scalar("select count(*) from seedlot_adjustment_ledger")
        .fetch_one(&mut *tx)
        .await
        .expect("count as tenant b");
    assert_eq!(hidden, 0, "RLS must hide tenant A rows from tenant B");
    tx.commit().await.expect("commit rls tx");
}

#[tokio::test]
async fn concurrent_same_key_commits_once() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.race").expect("tenant fixture");
    let entry = fixture_entry(&tid, "adjust-race-01");
    let audit = fixture_audit(&tid, &entry);
    let outbox = fixture_outbox(&tid, &entry);

    let mut store_a = PostgresSeedlotStore::new(pool.clone());
    let mut store_b = PostgresSeedlotStore::new(pool.clone());

    let (a, b) = tokio::join!(
        store_a.commit_once(entry.clone(), audit.clone(), outbox.clone()),
        store_b.commit_once(entry.clone(), audit, outbox),
    );
    let a = a.expect("store a commit");
    let b = b.expect("store b commit");
    let applied = usize::from(matches!(&a, CommitOutcome::Applied(_)))
        + usize::from(matches!(&b, CommitOutcome::Applied(_)));
    let replayed = usize::from(matches!(&a, CommitOutcome::Replayed(_)))
        + usize::from(matches!(&b, CommitOutcome::Replayed(_)));
    assert_eq!((applied, replayed), (1, 1));

    assert_eq!(
        ledger_count(&pool, "tenant.race", "seedlot_adjustment_ledger").await,
        1
    );
    assert_eq!(ledger_count(&pool, "tenant.race", "seedlot_audit").await, 1);
    assert_eq!(
        ledger_count(&pool, "tenant.race", "seedlot_outbox").await,
        1
    );
}

#[tokio::test]
async fn admission_denials_create_no_rows() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.denial").expect("tenant fixture");
    let request = fixture_request(&tid, 10);

    let cases: Vec<(String, RequestContext, Activation)> = vec![
        (
            "stale_epoch".into(),
            {
                let mut r = request.clone();
                r.epoch = 99;
                r
            },
            fixture_activation(&tid),
        ),
        ("non_writer".into(), request.clone(), {
            let mut a = fixture_activation(&tid);
            a.writer = false;
            a
        }),
        ("expired_lease".into(), request.clone(), {
            let mut a = fixture_activation(&tid);
            a.lease_expires_at = 1;
            a
        }),
        (
            "cross_tenant".into(),
            {
                let mut r = request.clone();
                r.tenant_id = TenantId::parse("tenant.other").expect("tenant fixture");
                r
            },
            fixture_activation(&tid),
        ),
    ];

    for (name, req, activation) in cases {
        let mut cell = SeedlotCell::new(activation, PostgresSeedlotStore::new(pool.clone()));
        let command = fixture_command(&format!("adjust-{name}-01"));
        assert!(
            cell.adjust(&req, command).await.is_err(),
            "case {name} must be denied"
        );
        assert_eq!(
            ledger_count(&pool, "tenant.denial", "seedlot_adjustment_ledger").await,
            0,
            "case {name} must leave no rows"
        );
    }
}

#[tokio::test]
async fn v1_to_v2_migration_preserves_reads_and_replay() {
    let _guard = exclusive().await;
    let database = test_database();
    let pool = database.connect().await;
    database.reset(&pool).await;
    sqlx::raw_sql(include_str!("../migrations/0001_seedlot_v1.sql"))
        .execute(&pool)
        .await
        .expect("apply v1");

    let tid = TenantId::parse("tenant.migrate").expect("tenant fixture");
    let mut store = PostgresSeedlotStore::new(pool.clone());
    let entry = fixture_entry(&tid, "adjust-migrate-01");

    // Write the row the way a v1 store would: the v1 outbox table has no
    // payload column, and the ledger carries the full v1 column set. RLS is
    // FORCEd, so the writes happen in one transaction that sets app.tenant_id.
    let public_id = entry.public_id.as_uuid();
    let mut tx = pool.begin().await.expect("begin v1 insert tx");
    sqlx::query("select set_config('app.tenant_id', $1, true)")
        .bind(entry.tenant_id.as_str())
        .execute(&mut *tx)
        .await
        .expect("set v1 tenant");
    sqlx::query(
        "insert into seedlot_adjustment_ledger (
            public_id, tenant_id, lot_id, quantity_scaled, unit, adjustment_type,
            idempotency_key, actor_id, reason, sequence, schema_version
         ) values ($1, $2, $3, $4, $5, $6, $7, $8, $9, 1, $10)",
    )
    .bind(public_id)
    .bind(entry.tenant_id.as_str())
    .bind(entry.lot_id.as_str())
    .bind(entry.quantity.scaled())
    .bind(entry.unit.as_str())
    .bind(entry.adjustment_type.as_str())
    .bind(entry.idempotency_key.as_str())
    .bind(entry.actor_id.as_str())
    .bind(entry.reason.as_str())
    .bind(entry.schema_version.as_str())
    .execute(&mut *tx)
    .await
    .expect("insert v1 ledger row");
    sqlx::query(
        "insert into seedlot_audit (tenant_id, actor_id, action, public_id, local_append)
         values ($1, $2, $3, $4, $5)",
    )
    .bind(entry.tenant_id.as_str())
    .bind(entry.actor_id.as_str())
    .bind("seed_lot.adjusted")
    .bind(public_id)
    .bind(true)
    .execute(&mut *tx)
    .await
    .expect("insert v1 audit row");
    sqlx::query(
        "insert into seedlot_outbox (tenant_id, public_id, kind, schema_version, position, drained)
         values ($1, $2, $3, $4, 0, false)",
    )
    .bind(entry.tenant_id.as_str())
    .bind(public_id)
    .bind("seed_lot.adjusted")
    .bind("s18-outbox-1")
    .execute(&mut *tx)
    .await
    .expect("insert v1 outbox row");
    tx.commit().await.expect("commit v1 insert tx");

    // The store now writes the v3 outbox payload column, so the full migration
    // chain (as in production) applies before the store touches the database.
    sqlx::raw_sql(include_str!("../migrations/0002_seedlot_v2_expand.sql"))
        .execute(&pool)
        .await
        .expect("apply v2");
    sqlx::raw_sql(include_str!(
        "../migrations/0003_seedlot_v3_outbox_payload.sql"
    ))
    .execute(&pool)
    .await
    .expect("apply v3");

    let rows = store
        .list_for_lot(&tid, &LotId::parse("lot.alpha").unwrap(), None, 100, 0)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].public_id, entry.public_id);

    let replay_audit = fixture_audit(&tid, &entry);
    let replay_outbox = fixture_outbox(&tid, &entry);
    let outcome = store
        .commit_once(entry.clone(), replay_audit, replay_outbox)
        .await
        .unwrap();
    assert!(matches!(outcome, CommitOutcome::Replayed(_)));
    assert_eq!(
        ledger_count(&pool, "tenant.migrate", "seedlot_adjustment_ledger").await,
        1
    );
}

#[tokio::test]
async fn backup_restore_preserves_acknowledged_entries() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.backup").expect("tenant fixture");
    let mut store = PostgresSeedlotStore::new(pool.clone());
    let entry = fixture_entry(&tid, "adjust-backup-01");
    let audit = fixture_audit(&tid, &entry);
    let outbox = fixture_outbox(&tid, &entry);
    store
        .commit_once(entry.clone(), audit, outbox)
        .await
        .unwrap();

    let container =
        std::env::var("SEEDLOT_PG_CONTAINER").unwrap_or_else(|_| DEFAULT_CONTAINER.into());
    let admin_user = std::env::var("SEEDLOT_PG_USER").unwrap_or_else(|_| "seedlot".into());
    let app_user = std::env::var("SEEDLOT_PG_APP_USER").unwrap_or_else(|_| DEFAULT_APP_USER.into());
    let db = std::env::var("SEEDLOT_PG_DB").unwrap_or_else(|_| "seedlot".into());
    let backup = "/tmp/seedlot_backup.dump";

    // pg_dump as the admin superuser: FORCE row level security would otherwise
    // block pg_dump's own read queries under the app role.
    podman(&[
        "exec",
        &container,
        "pg_dump",
        "-U",
        &admin_user,
        "-d",
        &db,
        "--format=custom",
        &format!("--file={backup}"),
    ]);
    podman(&[
        "exec",
        &container,
        "dropdb",
        "--if-exists",
        "-U",
        &admin_user,
        RESTORE_DB,
    ]);
    podman(&["exec", &container, "createdb", "-U", &app_user, RESTORE_DB]);
    podman(&[
        "exec",
        &container,
        "pg_restore",
        "-U",
        &app_user,
        "-d",
        RESTORE_DB,
        "--no-owner",
        "--no-privileges",
        backup,
    ]);

    let mut restore_url = std::env::var(TEST_DSN_ENV).unwrap_or_else(|_| DEFAULT_URL.to_owned());
    restore_url.truncate(restore_url.rfind('/').expect("database URL has a path"));
    restore_url.push('/');
    restore_url.push_str(RESTORE_DB);
    let restore_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&restore_url)
        .await
        .expect("connect to restored database");

    let mut restored = PostgresSeedlotStore::new(restore_pool.clone());
    let rows = restored
        .list_for_lot(&tid, &LotId::parse("lot.alpha").unwrap(), None, 100, 0)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1, "restore must preserve acknowledged entries");
    assert_eq!(rows[0].public_id, entry.public_id);

    let replay_audit = fixture_audit(&tid, &entry);
    let replay_outbox = fixture_outbox(&tid, &entry);
    let outcome = restored
        .commit_once(entry.clone(), replay_audit, replay_outbox)
        .await
        .unwrap();
    assert!(matches!(outcome, CommitOutcome::Replayed(_)));

    drop(restored);
    restore_pool.close().await;
    podman(&[
        "exec",
        &container,
        "psql",
        "-U",
        &admin_user,
        "-d",
        "postgres",
        "-c",
        &format!(
            "select pg_terminate_backend(pid) from pg_stat_activity where datname = '{RESTORE_DB}' and pid <> pg_backend_pid();"
        ),
    ]);
    podman(&["exec", &container, "dropdb", "-U", &admin_user, RESTORE_DB]);
}

// The single approved subprocess spawn in the seedlot test suite, and the one
// occurrence counted by the `test-subprocess-spawn` rule in
// platform/ci/check_architecture_ratchets.py.
//
// It drives `podman` for a destructive container-level backup/restore check.
// That has a different authority model from a production worker: it is not
// running untrusted delegated work, it is verifying that a restored database is
// byte-correct. Routing it through the worker sandbox would be the wrong shape,
// and counting it as production would force the worker invariant to be
// weakened to accommodate it. It is counted separately by the ratchet so the
// distinction stays visible.
//
// The `#[expect]` is what lets this test target compile under the workspace
// `disallowed_methods` floor, which has no path-scoping mechanism and therefore
// cannot exempt integration test trees the way the ratchet's scope can.
#[expect(
    clippy::disallowed_methods,
    reason = "This is the approved test-infrastructure subprocess site recorded by the test-subprocess-spawn ratchet rule. It drives a container runtime to verify a restored database, which is not the production worker authority model."
)]
fn podman(args: &[&str]) {
    let output = std::process::Command::new("podman")
        .args(args)
        .output()
        .expect("podman must be installed");
    if !output.status.success() {
        panic!(
            "podman {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
