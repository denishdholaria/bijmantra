use aum_search::{PgSearchJobStore, SearchJobStore};
use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

fn env_url(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|s| !s.trim().is_empty())
}

async fn set_tenant(tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, tenant_id: Uuid) {
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tenant_id.to_string())
        .execute(&mut **tx)
        .await
        .unwrap();
}

async fn insert_runtime_result(app_pool: &PgPool, tenant_id: Uuid, job_id: Uuid, ordinal: i64) {
    let mut tx = app_pool.begin().await.unwrap();
    set_tenant(&mut tx, tenant_id).await;
    sqlx::query(
        "INSERT INTO brapi_search_results (job_id, tenant_id, ordinal, payload) VALUES ($1,$2,$3,$4)",
    )
    .bind(job_id)
    .bind(tenant_id)
    .bind(ordinal)
    .bind(serde_json::json!({"stale": true}))
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
}

async fn runtime_result_count(app_pool: &PgPool, tenant_id: Uuid, job_id: Uuid) -> i64 {
    let mut tx = app_pool.begin().await.unwrap();
    set_tenant(&mut tx, tenant_id).await;
    let count: (i64,) = sqlx::query_as("SELECT count(*) FROM brapi_search_results WHERE job_id=$1")
        .bind(job_id)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    count.0
}

async fn assert_ddl_denied(worker_pool: &PgPool, sql: &'static str) {
    let mut tx = worker_pool.begin().await.unwrap();
    let result = sqlx::query(sql).execute(&mut *tx).await;
    tx.rollback().await.unwrap();
    assert!(result.is_err(), "worker DDL unexpectedly succeeded: {sql}");
}

#[tokio::test]
#[ignore = "requires APP_DATABASE_URL and WORKER_DATABASE_URL"]
async fn restricted_role_boundary_and_worker_lifecycle() {
    let app_url = match env_url("APP_DATABASE_URL") {
        Some(v) => v,
        None => return,
    };
    let worker_url = match env_url("WORKER_DATABASE_URL") {
        Some(v) => v,
        None => return,
    };

    let app_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&app_url)
        .await
        .unwrap();
    let worker_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&worker_url)
        .await
        .unwrap();
    let store = PgSearchJobStore::with_worker_pool(app_pool.clone(), worker_pool);

    // A runtime connection cannot manufacture a worker identity with a GUC.
    let mut tx = app_pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.worker','true',true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    let count: (i64,) = sqlx::query_as("SELECT count(*) FROM brapi_search_jobs")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(count.0, 0, "missing tenant context must fail closed");

    // Job creation remains a runtime operation. The worker only claims and
    // processes jobs across tenants.
    let tenant = Uuid::now_v7();
    let job = store
        .create_job(
            tenant,
            "sub".into(),
            "iss".into(),
            "germplasm".into(),
            serde_json::json!({}),
            1000,
            2,
        )
        .await
        .unwrap();

    let mut tx = app_pool.begin().await.unwrap();
    set_tenant(&mut tx, Uuid::now_v7()).await;
    let row: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM brapi_search_jobs WHERE id=$1")
        .bind(job.id)
        .fetch_optional(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(row.is_none(), "runtime role must remain tenant-scoped");

    // Seed a stale result through the runtime path, then prove worker result
    // replacement atomically deletes it and writes the new result.
    insert_runtime_result(&app_pool, tenant, job.id, 0).await;
    let claimed = store
        .claim_job("worker-a".into(), 60, 2)
        .await
        .unwrap()
        .unwrap();
    store
        .renew_lease(job.id, claimed.lease_token, 60)
        .await
        .unwrap();
    store
        .complete_job(
            job.id,
            tenant,
            claimed.lease_token,
            2,
            vec![serde_json::json!({"x": 1}), serde_json::json!({"x": 2})],
        )
        .await
        .unwrap();
    assert_eq!(runtime_result_count(&app_pool, tenant, job.id).await, 2);
    assert!(
        store
            .complete_job(job.id, tenant, Some(Uuid::now_v7()), 1, vec![])
            .await
            .is_err()
    );

    // Retryable and terminal failures both use the restricted worker identity.
    let failed_job = store
        .create_job(
            tenant,
            "sub".into(),
            "iss".into(),
            "germplasm".into(),
            serde_json::json!({}),
            1000,
            2,
        )
        .await
        .unwrap();
    let first_claim = store
        .claim_job("worker-a".into(), 60, 2)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(first_claim.id, failed_job.id);
    store
        .fail_job(
            failed_job.id,
            first_claim.lease_token,
            serde_json::json!({"message": "retry"}),
            true,
        )
        .await
        .unwrap();
    let second_claim = store
        .claim_job("worker-a".into(), 60, 2)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(second_claim.id, failed_job.id);
    store
        .fail_job(
            failed_job.id,
            second_claim.lease_token,
            serde_json::json!({"message": "terminal"}),
            false,
        )
        .await
        .unwrap();

    // A different tenant's job is processed by the same worker identity;
    // BYPASSRLS is needed for this queue-wide operation, not for any other
    // application table.
    let tenant_b = Uuid::now_v7();
    let tenant_b_job = store
        .create_job(
            tenant_b,
            "sub".into(),
            "iss".into(),
            "germplasm".into(),
            serde_json::json!({}),
            1000,
            1,
        )
        .await
        .unwrap();
    let tenant_b_claim = store
        .claim_job("worker-a".into(), 60, 1)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(tenant_b_claim.id, tenant_b_job.id);
    assert_eq!(tenant_b_claim.tenant_id, tenant_b);
    store
        .complete_job(
            tenant_b_job.id,
            tenant_b,
            tenant_b_claim.lease_token,
            0,
            vec![],
        )
        .await
        .unwrap();

    // Recovery terminalizes an abandoned final-attempt lease using the worker
    // identity and the database clock.
    let abandoned_job = store
        .create_job(
            tenant,
            "sub".into(),
            "iss".into(),
            "germplasm".into(),
            serde_json::json!({}),
            1000,
            1,
        )
        .await
        .unwrap();
    let abandoned_claim = store
        .claim_job("worker-a".into(), 0, 1)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(abandoned_claim.id, abandoned_job.id);
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    assert!(store.recover_abandoned().await.unwrap() >= 1);
    assert_eq!(
        store
            .get_job_by_id(abandoned_job.id)
            .await
            .unwrap()
            .unwrap()
            .status,
        "failed"
    );

    // Expiry and cleanup are worker operations. A negative TTL is test-only
    // setup through the runtime API; production configuration validates TTL.
    let expired_job = store
        .create_job(
            tenant,
            "sub".into(),
            "iss".into(),
            "germplasm".into(),
            serde_json::json!({}),
            -1,
            1,
        )
        .await
        .unwrap();
    insert_runtime_result(&app_pool, tenant, expired_job.id, 0).await;
    assert!(store.expire_jobs().await.unwrap() >= 1);
    assert!(store.cleanup_expired().await.unwrap() >= 1);
    assert_eq!(
        runtime_result_count(&app_pool, tenant, expired_job.id).await,
        0
    );
}

#[tokio::test]
#[ignore = "requires APP_DATABASE_URL and WORKER_DATABASE_URL"]
async fn restricted_worker_role_has_only_search_privileges() {
    let app_url = match env_url("APP_DATABASE_URL") {
        Some(v) => v,
        None => return,
    };
    let worker_url = match env_url("WORKER_DATABASE_URL") {
        Some(v) => v,
        None => return,
    };

    let app_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&app_url)
        .await
        .unwrap();
    let worker_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&worker_url)
        .await
        .unwrap();

    let app_attrs: (bool, bool) =
        sqlx::query_as("SELECT rolsuper, rolbypassrls FROM pg_roles WHERE rolname = current_user")
            .fetch_one(&app_pool)
            .await
            .unwrap();
    assert!(!app_attrs.0, "application role must not be superuser");
    assert!(!app_attrs.1, "application role must not have BYPASSRLS");

    let worker_identity: (String,) = sqlx::query_as("SELECT current_user")
        .fetch_one(&worker_pool)
        .await
        .unwrap();
    assert_eq!(worker_identity.0, "aum_worker");
    let worker_attrs: (bool, bool, bool, bool, bool, bool) = sqlx::query_as(
        "SELECT rolsuper, rolbypassrls, rolcreatedb, rolcreaterole, rolreplication, rolinherit FROM pg_roles WHERE rolname = current_user",
    )
    .fetch_one(&worker_pool)
    .await
    .unwrap();
    assert_eq!(worker_attrs, (false, true, false, false, false, false));

    let app_identity: (String,) = sqlx::query_as("SELECT current_user")
        .fetch_one(&app_pool)
        .await
        .unwrap();
    assert_ne!(app_identity.0, worker_identity.0);

    let memberships: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_auth_members WHERE member = (SELECT oid FROM pg_roles WHERE rolname = current_user)",
    )
    .fetch_one(&worker_pool)
    .await
    .unwrap();
    assert_eq!(
        memberships, 0,
        "worker must not inherit any role membership"
    );

    let owned_objects: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_class relation JOIN pg_namespace schema ON schema.oid = relation.relnamespace WHERE schema.nspname = 'public' AND relation.relowner = (SELECT oid FROM pg_roles WHERE rolname = current_user)",
    )
    .fetch_one(&worker_pool)
    .await
    .unwrap();
    let owned_schemas: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_namespace WHERE nspname = 'public' AND nspowner = (SELECT oid FROM pg_roles WHERE rolname = current_user)",
    )
    .fetch_one(&worker_pool)
    .await
    .unwrap();
    assert_eq!(owned_objects, 0);
    assert_eq!(owned_schemas, 0);

    let jobs_privileges: (bool, bool, bool, bool, bool, bool) = sqlx::query_as(
        "SELECT has_table_privilege(current_user, 'brapi_search_jobs', 'SELECT'), has_table_privilege(current_user, 'brapi_search_jobs', 'UPDATE'), has_table_privilege(current_user, 'brapi_search_jobs', 'INSERT'), has_table_privilege(current_user, 'brapi_search_jobs', 'DELETE'), has_table_privilege(current_user, 'brapi_search_jobs', 'REFERENCES'), has_column_privilege(current_user, 'brapi_search_jobs', 'id', 'REFERENCES')",
    )
    .fetch_one(&worker_pool)
    .await
    .unwrap();
    assert_eq!(
        jobs_privileges,
        (true, false, false, false, false, false),
        "worker must have SELECT but not table-wide UPDATE/INSERT/DELETE/REFERENCES on jobs"
    );

    let jobs_update_columns: (bool, bool, bool, bool, bool, bool, bool, bool, bool) = sqlx::query_as(
        "SELECT has_column_privilege(current_user, 'brapi_search_jobs', 'status', 'UPDATE'), has_column_privilege(current_user, 'brapi_search_jobs', 'attempt_count', 'UPDATE'), has_column_privilege(current_user, 'brapi_search_jobs', 'started_at', 'UPDATE'), has_column_privilege(current_user, 'brapi_search_jobs', 'lease_owner', 'UPDATE'), has_column_privilege(current_user, 'brapi_search_jobs', 'lease_expires_at', 'UPDATE'), has_column_privilege(current_user, 'brapi_search_jobs', 'lease_token', 'UPDATE'), has_column_privilege(current_user, 'brapi_search_jobs', 'total_count', 'UPDATE'), has_column_privilege(current_user, 'brapi_search_jobs', 'completed_at', 'UPDATE'), has_column_privilege(current_user, 'brapi_search_jobs', 'error', 'UPDATE')",
    )
    .fetch_one(&worker_pool)
    .await
    .unwrap();
    assert_eq!(
        jobs_update_columns,
        (true, true, true, true, true, true, true, true, true),
        "worker must have column-level UPDATE on the exact lifecycle columns"
    );

    let jobs_denied_update_columns: (bool, bool, bool, bool, bool, bool, bool, bool) = sqlx::query_as(
        "SELECT has_column_privilege(current_user, 'brapi_search_jobs', 'id', 'UPDATE'), has_column_privilege(current_user, 'brapi_search_jobs', 'tenant_id', 'UPDATE'), has_column_privilege(current_user, 'brapi_search_jobs', 'subject', 'UPDATE'), has_column_privilege(current_user, 'brapi_search_jobs', 'issuer', 'UPDATE'), has_column_privilege(current_user, 'brapi_search_jobs', 'entity', 'UPDATE'), has_column_privilege(current_user, 'brapi_search_jobs', 'filter', 'UPDATE'), has_column_privilege(current_user, 'brapi_search_jobs', 'created_at', 'UPDATE'), has_column_privilege(current_user, 'brapi_search_jobs', 'expires_at', 'UPDATE')",
    )
    .fetch_one(&worker_pool)
    .await
    .unwrap();
    // max_attempts is also denied; check it separately below.
    assert_eq!(
        jobs_denied_update_columns,
        (false, false, false, false, false, false, false, false),
        "worker must not update identity/request/immutable job columns"
    );
    let max_attempts_update: (bool,) = sqlx::query_as(
        "SELECT has_column_privilege(current_user, 'brapi_search_jobs', 'max_attempts', 'UPDATE')",
    )
    .fetch_one(&worker_pool)
    .await
    .unwrap();
    assert!(
        !max_attempts_update.0,
        "worker must not update max_attempts"
    );

    let results_privileges: (bool, bool, bool, bool, bool) = sqlx::query_as(
        "SELECT has_table_privilege(current_user, 'brapi_search_results', 'INSERT'), has_table_privilege(current_user, 'brapi_search_results', 'DELETE'), has_table_privilege(current_user, 'brapi_search_results', 'SELECT'), has_table_privilege(current_user, 'brapi_search_results', 'UPDATE'), has_column_privilege(current_user, 'brapi_search_results', 'job_id', 'SELECT')",
    )
    .fetch_one(&worker_pool)
    .await
    .unwrap();
    assert_eq!(results_privileges, (true, true, false, false, true));

    let sequence_privileges: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_class WHERE relkind = 'S' AND relnamespace = 'public'::regnamespace AND (has_sequence_privilege(current_user, oid, 'USAGE') OR has_sequence_privilege(current_user, oid, 'SELECT') OR has_sequence_privilege(current_user, oid, 'UPDATE'))",
    )
    .fetch_one(&worker_pool)
    .await
    .unwrap();
    assert_eq!(
        sequence_privileges, 0,
        "worker requires no sequence privileges"
    );

    // Column-level UPDATE denial is enforced for request-defining and immutable
    // job columns, not merely absent from the catalog.
    for sql in [
        "UPDATE brapi_search_jobs SET tenant_id = tenant_id",
        "UPDATE brapi_search_jobs SET subject = subject",
        "UPDATE brapi_search_jobs SET issuer = issuer",
        "UPDATE brapi_search_jobs SET entity = entity",
        "UPDATE brapi_search_jobs SET filter = filter",
        "UPDATE brapi_search_jobs SET created_at = created_at",
        "UPDATE brapi_search_jobs SET expires_at = expires_at",
        "UPDATE brapi_search_jobs SET max_attempts = max_attempts",
    ] {
        let mut tx = worker_pool.begin().await.unwrap();
        let result = sqlx::query(sql).execute(&mut *tx).await;
        let _ = tx.rollback().await;
        assert!(
            result.is_err(),
            "worker column UPDATE should be denied: {sql}"
        );
    }

    // BYPASSRLS affects row-policy evaluation only. It does not create table
    // privileges on another capability's data.
    for sql in [
        "SELECT count(*) FROM accessions",
        "DELETE FROM accessions WHERE FALSE",
        "SELECT count(*) FROM observations",
    ] {
        let result = sqlx::query(sql).execute(&worker_pool).await;
        assert!(result.is_err(), "worker should be denied: {sql}");
    }

    assert_ddl_denied(
        &worker_pool,
        "CREATE TABLE aum_worker_must_not_create (id INT)",
    )
    .await;
    assert_ddl_denied(&worker_pool, "CREATE SCHEMA aum_worker_must_not_create").await;
    assert_ddl_denied(
        &worker_pool,
        "ALTER TABLE brapi_search_jobs ADD COLUMN aum_worker_must_not_migrate BOOLEAN",
    )
    .await;
}
