//! Repository integration tests for the PostgreSQL polyglot store.
//!
//! These run against a real PostgreSQL container (Podman) in the cell's own
//! `polyglot` database — never the other cells' databases, whose harnesses
//! drop the whole public schema under their own locks. Prepare it with
//! `scripts/test-polyglot-postgres.sh`. Without a reachable database they
//! fail rather than skip: this is the Phase 10 durability gate.
//!
//! The worker subprocess runs for real here (the pinned `gdd_worker.py` in
//! normal mode): the store tests prove the committed row carries the
//! Rust-recomputed result, not merely whatever the worker printed.

use std::sync::Arc;

use bij_cell_polyglot::{
    CELL_TYPE_ID, DelegationCompletedEvent, JobFilter, OutboxDrain, POLYGLOT_CAPABILITY,
    POLYGLOT_DELEGATION_COMPLETED_EVENT_KIND, POLYGLOT_OUTBOX_SCHEMA, POLYGLOT_WRITE_PERMISSION,
    PolyglotCell, PolyglotSubmit, PostgresOutboxDrain, PostgresPolyglotStore, PublicId,
    WorkerArtifact, WorkerBackend,
};
use bij_db::test_support::{TestDatabase, exclusive};
use bij_kernel::test_support::CellIdentity;
use bij_kernel::{Denial, IdempotencyKey, TenantId};
const MARKER: &str = "polyglot";
const MIGRATIONS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");
use sqlx::postgres::{PgPool, PgPoolOptions};

const DEFAULT_URL: &str =
    "postgres://seedlot_app:seedlot_app@127.0.0.1:55432/bijmantra_test_polyglot";
/// The drainer role's URL, derived from this suite's own disposable database.
///
/// It used to be a compile-time constant naming the *runtime* `polyglot`
/// database, so the suite could not be pointed at disposable state and its
/// drainer assertions ran against a different database from the one under test.
/// Deriving it from the app DSN keeps the two in the same database, which is
/// what makes the drainer round-trip assertions mean anything, and keeps the
/// whole suite disposable.
fn drainer_url() -> String {
    let database = test_database();
    // postgres://<userinfo>@<host>:<port>/<database>
    let (_, after_scheme) = database.url().split_once("://").expect("test DSN is a URL");
    let (userinfo, host_and_database) = after_scheme
        .split_once('@')
        .expect("test DSN has an authority");
    let _ = userinfo;
    let (host, name) = host_and_database
        .rsplit_once('/')
        .expect("test DSN has a database path");
    format!("postgres://polyglot_drainer:polyglot_drainer@{host}/{name}")
}

async fn acquire() -> tokio::sync::MutexGuard<'static, ()> {
    exclusive().await
}

async fn connect() -> PgPool {
    test_database().connect().await
}

fn worker() -> Arc<WorkerBackend> {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("worker/gdd_worker.py");
    // A test fixture, so the policy this host can actually enforce is declared
    // explicitly rather than the worker being unrunnable. Production builds the
    // backend with `WorkerBackend::new`, which never installs an override.
    Arc::new(WorkerBackend::test_with_env(
        WorkerArtifact::pin(manifest).expect("pin test worker"),
        Vec::new(),
    ))
}

async fn fresh_pool() -> (tokio::sync::MutexGuard<'static, ()>, PgPool) {
    let guard = acquire().await;
    let database = test_database();
    let pool = database.connect().await;
    // Reset and migrate as one step: resetting the schema also drops sqlx's
    // bookkeeping table, so a caller able to stop between the two would leave
    // tables in place with their migrations unrecorded.
    database.reset_and_migrate(&pool, MIGRATIONS_DIR).await;
    (guard, pool)
}

/// The identity this suite's fixtures act as, built from the cell's own
/// exported constants rather than string literals.
fn identity() -> CellIdentity {
    CellIdentity::new(CELL_TYPE_ID, POLYGLOT_CAPABILITY, POLYGLOT_WRITE_PERMISSION)
}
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

#[tokio::test]
async fn submit_apply_replay_conflict() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let store = PostgresPolyglotStore::new(pool);
    let mut cell = PolyglotCell::new(identity().activation_for_tenant(&tid), store, worker());
    let request = identity().request_for_tenant(&tid);

    let outcome = cell
        .submit(
            &request,
            submit_command("pg-key-0001", "GDD-WORKER-24"),
            now_secs,
        )
        .await
        .unwrap();
    let public_id = match outcome {
        bij_cell_polyglot::SubmitOutcome::Applied(entry) => entry.public_id,
        bij_cell_polyglot::SubmitOutcome::Replayed(_) => panic!("first write must apply"),
    };

    let replayed = cell
        .submit(
            &request,
            submit_command("pg-key-0001", "GDD-WORKER-24"),
            now_secs,
        )
        .await
        .unwrap();
    match replayed {
        bij_cell_polyglot::SubmitOutcome::Replayed(entry) => {
            assert_eq!(entry.public_id, public_id)
        }
        bij_cell_polyglot::SubmitOutcome::Applied(_) => panic!("same key must replay"),
    }

    let mut conflicting = submit_command("pg-key-0001", "GDD-WORKER-24");
    conflicting.base_temp_milli = 12_000;
    assert_eq!(
        cell.submit(&request, conflicting, now_secs)
            .await
            .unwrap_err(),
        Denial::IdempotencyConflict
    );
}

#[tokio::test]
async fn stored_result_recomputes_exactly() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = PolyglotCell::new(
        identity().activation_for_tenant(&tid),
        PostgresPolyglotStore::new(pool),
        worker(),
    );
    let request = identity().request_for_tenant(&tid);

    let outcome = cell
        .submit(
            &request,
            submit_command("pg-verify-01", "GDD-VERIFY"),
            now_secs,
        )
        .await
        .unwrap();
    let entry = match outcome {
        bij_cell_polyglot::SubmitOutcome::Applied(entry) => entry,
        bij_cell_polyglot::SubmitOutcome::Replayed(_) => panic!("first write must apply"),
    };
    // The Phase 10 drift detector: recomputation of the stored inputs
    // reproduces the stored result bit-for-bit, no tolerance band.
    assert!(bij_cell_polyglot::PolyglotCell::<
        bij_cell_polyglot::MemoryStore,
    >::verify(&entry));
    assert_eq!(entry.total_gdd_milli, 25_000);

    // The database round-trip preserves every integer exactly.
    let reloaded = cell
        .read_job_by_code(
            &request,
            &bij_cell_polyglot::JobCode::parse("GDD-VERIFY").unwrap(),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(reloaded, entry);
    assert!(bij_cell_polyglot::PolyglotCell::<
        bij_cell_polyglot::MemoryStore,
    >::verify(&reloaded));
}

#[tokio::test]
async fn code_identity_is_database_enforced() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = PolyglotCell::new(
        identity().activation_for_tenant(&tid),
        PostgresPolyglotStore::new(pool),
        worker(),
    );
    let request = identity().request_for_tenant(&tid);

    cell.submit(
        &request,
        submit_command("pg-code-0001", "GDD-WORKER-24"),
        now_secs,
    )
    .await
    .unwrap();
    // Fresh key, same code, different payload: identity collision.
    let mut colliding = submit_command("pg-code-0002", "GDD-WORKER-24");
    colliding.base_temp_milli = 12_000;
    assert_eq!(
        cell.submit(&request, colliding, now_secs)
            .await
            .unwrap_err(),
        Denial::InvalidInput
    );

    // Direct SQL attempt at the same identity also fails at the database,
    // independent of the application code above.
    let duplicate: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into polyglot_job (
            public_id, tenant_id, code, method, worker_contract,
            base_temp_milli, daily, assumptions,
            total_gdd_milli, days_total, days_positive,
            inputs_digest, worker_digest, attempts, duration_ms,
            idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'GDD-WORKER-24',
                   'gdd-delegated', 'python-worker-gdd-1', 10000,
                   '[]', 'assumptions',
                   0, 1, 0,
                   '0000000000000000000000000000000000000000000000000000000000000000',
                   '0000000000000000000000000000000000000000000000000000000000000000',
                   1, 0,
                   'pg-code-00003', 'actor.1', 'polyglot-worker-1');",
    )
    .execute(&connect().await)
    .await
    .map(|_| ());
    assert!(duplicate.is_err());
}

#[tokio::test]
async fn rls_isolates_tenants() {
    let (_guard, pool) = fresh_pool().await;
    let tid_a = TenantId::parse("tenant.rls.a").expect("tenant fixture");
    let tid_b = TenantId::parse("tenant.rls.b").expect("tenant fixture");
    let mut cell_a = PolyglotCell::new(
        identity().activation_for_tenant(&tid_a),
        PostgresPolyglotStore::new(pool.clone()),
        worker(),
    );
    cell_a
        .submit(
            &identity().request_for_tenant(&tid_a),
            submit_command("rls-key-0001", "GDD-WORKER-24"),
            now_secs,
        )
        .await
        .unwrap();

    // Tenant B sees nothing of tenant A's registry.
    let mut cell_b = PolyglotCell::new(
        identity().activation_for_tenant(&tid_b),
        PostgresPolyglotStore::new(pool.clone()),
        worker(),
    );
    let request_b = identity().request_for_tenant(&tid_b);
    let page = cell_b
        .read_job_page(&request_b, &JobFilter::default(), 1, 50)
        .await
        .unwrap();
    assert_eq!(page.total, 0);

    // Same code in another tenant is a different identity.
    cell_b
        .submit(
            &request_b,
            submit_command("rls-key-0002", "GDD-WORKER-24"),
            now_secs,
        )
        .await
        .unwrap();
    let page = cell_b
        .read_job_page(&request_b, &JobFilter::default(), 1, 50)
        .await
        .unwrap();
    assert_eq!(page.total, 1);
}

#[tokio::test]
async fn list_search_and_method_filter() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = PolyglotCell::new(
        identity().activation_for_tenant(&tid),
        PostgresPolyglotStore::new(pool),
        worker(),
    );
    let request = identity().request_for_tenant(&tid);

    cell.submit(&request, submit_command("pglist-j-01", "GDD-A"), now_secs)
        .await
        .unwrap();
    cell.submit(&request, submit_command("pglist-j-02", "GDD-B"), now_secs)
        .await
        .unwrap();
    // Rewrite through parse to keep validation honest.
    let corn = PolyglotSubmit::parse(
        PublicId::new_uuid7(),
        "GDD_C",
        "gdd-delegated-corn",
        10_000,
        None,
        vec![(25_000, 15_000)],
        vec![],
        None,
        None,
        IdempotencyKey::parse("pglist-j-03").unwrap(),
    )
    .unwrap();
    cell.submit(&request, corn, now_secs).await.unwrap();

    // Method filter narrows to the corn job only.
    let page = cell
        .read_job_page(
            &request,
            &JobFilter {
                search: None,
                method: Some("gdd-delegated-corn".into()),
            },
            1,
            50,
        )
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.entries[0].code.as_str(), "GDD_C");

    // LIKE metacharacters in search stay literal: `GDD%` matches nothing.
    let page = cell
        .read_job_page(
            &request,
            &JobFilter {
                search: Some("GDD%".into()),
                method: None,
            },
            1,
            50,
        )
        .await
        .unwrap();
    assert_eq!(page.total, 0);
}

#[tokio::test]
async fn check_constraints_reject_bad_jobs_at_the_database() {
    let (_guard, pool) = fresh_pool().await;
    // Tenant is set so RLS passes and the CHECK is what fires.
    let bad_method: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into polyglot_job (
            public_id, tenant_id, code, method, worker_contract,
            base_temp_milli, daily, assumptions,
            total_gdd_milli, days_total, days_positive,
            inputs_digest, worker_digest, attempts, duration_ms,
            idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'J-1', 'linear-model',
                   'python-worker-gdd-1', 10000, '[]', 'assumptions',
                   0, 1, 0,
                   '0000000000000000000000000000000000000000000000000000000000000000',
                   '0000000000000000000000000000000000000000000000000000000000000000',
                   1, 0,
                   'check-key-0001', 'actor.1', 'polyglot-worker-1');",
    )
    .execute(&pool)
    .await
    .map(|_| ());
    assert!(bad_method.is_err());

    let bad_digest: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into polyglot_job (
            public_id, tenant_id, code, method, worker_contract,
            base_temp_milli, daily, assumptions,
            total_gdd_milli, days_total, days_positive,
            inputs_digest, worker_digest, attempts, duration_ms,
            idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'J-2', 'gdd-delegated',
                   'python-worker-gdd-1', 10000, '[]', 'assumptions',
                   0, 1, 0, 'not-a-digest',
                   '0000000000000000000000000000000000000000000000000000000000000000',
                   1, 0,
                   'check-key-0002', 'actor.1', 'polyglot-worker-1');",
    )
    .execute(&pool)
    .await
    .map(|_| ());
    assert!(bad_digest.is_err());
}

async fn connect_drainer() -> PgPool {
    let url = drainer_url();
    PgPoolOptions::new()
        .max_connections(bij_db::PgPoolConfig::drainer().max_connections)
        .acquire_timeout(bij_db::PgPoolConfig::drainer().acquire_timeout)
        .connect(&url)
        .await
        .unwrap_or_else(|_| {
            panic!(
                "cannot reach PostgreSQL as the drainer role at {url}. Provision it with `platform/ci/run-workspace-tests.sh`."
            )
        })
}

async fn outbox_count(pool: &PgPool, tenant_id: &str) -> i64 {
    // Explicit transaction on one connection: set_config(..., true) is
    // transaction-local, so the setting and the read must share it.
    let mut tx = pool.begin().await.expect("begin read transaction");
    sqlx::query("select set_config('app.tenant_id', $1, true)")
        .bind(tenant_id)
        .execute(&mut *tx)
        .await
        .expect("set tenant");
    let count: i64 = sqlx::query_scalar("select count(*) from polyglot_outbox")
        .fetch_one(&mut *tx)
        .await
        .expect("count staged outbox rows");
    tx.rollback().await.expect("rollback read transaction");
    count
}

async fn staged_row(pool: &PgPool) -> (String, String, String, serde_json::Value) {
    let mut tx = pool.begin().await.expect("begin read transaction");
    sqlx::query("select set_config('app.tenant_id', 'tenant.pg', true)")
        .execute(&mut *tx)
        .await
        .expect("set tenant");
    let row = sqlx::query_as(
        "select kind, schema_version, public_id::text, payload from polyglot_outbox;",
    )
    .fetch_one(&mut *tx)
    .await
    .expect("read staged row");
    tx.rollback().await.expect("rollback read transaction");
    row
}

#[tokio::test]
async fn commit_stages_one_event_atomically() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = PolyglotCell::new(
        identity().activation_for_tenant(&tid),
        PostgresPolyglotStore::new(pool.clone()),
        worker(),
    );
    let request = identity().request_for_tenant(&tid);

    let outcome = cell
        .submit(
            &request,
            submit_command("pg-out-0001", "GDD-OUT-1"),
            now_secs,
        )
        .await
        .unwrap();
    let entry = match outcome {
        bij_cell_polyglot::SubmitOutcome::Applied(entry) => entry,
        bij_cell_polyglot::SubmitOutcome::Replayed(_) => panic!("first write must apply"),
    };
    assert_eq!(outbox_count(&pool, "tenant.pg").await, 1);

    // The staged row carries the cell-owned contract and the committed,
    // Rust-recomputed result — never the worker's raw word.
    let staged = staged_row(&pool).await;
    assert_eq!(staged.0, POLYGLOT_DELEGATION_COMPLETED_EVENT_KIND);
    assert_eq!(staged.1, POLYGLOT_OUTBOX_SCHEMA);
    assert_eq!(staged.2, entry.public_id.to_string());
    let event: DelegationCompletedEvent =
        serde_json::from_value(staged.3).expect("staged payload deserializes");
    assert_eq!(event.total_gdd_milli, 25_000);
    assert_eq!(event.inputs_digest, entry.inputs_digest);
    assert_eq!(event.worker_digest, entry.worker_digest);
}

#[tokio::test]
async fn replay_stages_no_second_event() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = PolyglotCell::new(
        identity().activation_for_tenant(&tid),
        PostgresPolyglotStore::new(pool.clone()),
        worker(),
    );
    let request = identity().request_for_tenant(&tid);

    cell.submit(
        &request,
        submit_command("pg-out-0001", "GDD-OUT-1"),
        now_secs,
    )
    .await
    .unwrap();
    cell.submit(
        &request,
        submit_command("pg-out-0001", "GDD-OUT-1"),
        now_secs,
    )
    .await
    .unwrap();
    // One effect, one event: the replay wrote nothing, including no row.
    assert_eq!(outbox_count(&pool, "tenant.pg").await, 1);
}

#[tokio::test]
async fn drainer_adapter_round_trip() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = PolyglotCell::new(
        identity().activation_for_tenant(&tid),
        PostgresPolyglotStore::new(pool.clone()),
        worker(),
    );
    let request = identity().request_for_tenant(&tid);
    cell.submit(&request, submit_command("pg-dr-0001", "GDD-DR-1"), now_secs)
        .await
        .unwrap();
    cell.submit(&request, submit_command("pg-dr-0002", "GDD-DR-2"), now_secs)
        .await
        .unwrap();

    // The drainer role reads across tenants without any session setting.
    let drain = PostgresOutboxDrain::new(connect_drainer().await);
    assert_eq!(drain.undrained_count().await.unwrap(), 2);
    let rows = drain.undrained(10).await.unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows[0].position < rows[1].position);

    drain.mark_drained(&[rows[0].id]).await.unwrap();
    assert_eq!(drain.undrained_count().await.unwrap(), 1);

    drain
        .quarantine(rows[1].id, "test rejection")
        .await
        .unwrap();
    assert_eq!(drain.undrained_count().await.unwrap(), 0);
}

#[tokio::test]
async fn drainer_role_sees_no_job_or_audit_tables() {
    let (_guard, _pool) = fresh_pool().await;
    let drainer = connect_drainer().await;
    // Least privilege: the drainer role must fail on the job registry and
    // audit, which are tenant-facing data, not produced events.
    for table in ["polyglot_job", "polyglot_audit"] {
        let denied: Result<i64, sqlx::Error> =
            sqlx::query_scalar(&format!("select count(*) from {table}"))
                .fetch_one(&drainer)
                .await;
        assert!(denied.is_err(), "drainer role must not read {table}");
    }
}

/// The disposable database this suite destroys.
///
/// `TestDatabase` refuses a name that is not a `bijmantra_test_` database
/// identifying this cell, and refuses a superuser role, so the isolation is
/// explicit rather than assumed.
fn test_database() -> TestDatabase {
    {
        match std::env::var("POLYGLOT_TEST_DATABASE_URL") {
            Ok(url) => TestDatabase::from_url(url, MARKER),
            Err(_) => TestDatabase::from_url(DEFAULT_URL, MARKER),
        }
    }
}
