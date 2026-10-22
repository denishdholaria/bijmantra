//! Repository integration tests for the PostgreSQL compute store.
//!
//! These run against a real PostgreSQL container (Podman) in the cell's own
//! `compute` database — never the other cells' databases, whose harnesses
//! drop the whole public schema under their own locks. Prepare it with
//! `scripts/test-compute-postgres.sh`. Without a reachable database they
//! fail rather than skip: this is the Phase 9 durability gate.

use bij_cell_compute::{
    CELL_TYPE_ID, COMPUTE_CAPABILITY, COMPUTE_WRITE_PERMISSION, ComputeCell, ComputeSubmit,
    JobFilter, PostgresComputeStore, PublicId, ScientificSubmit,
};
use bij_db::test_support::{TestDatabase, exclusive};
use bij_kernel::test_support::CellIdentity;
use bij_kernel::{Denial, IdempotencyKey, TenantId};
const MARKER: &str = "compute";
const MIGRATIONS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");
use sqlx::postgres::PgPool;

const DEFAULT_URL: &str =
    "postgres://seedlot_app:seedlot_app@127.0.0.1:55432/bijmantra_test_compute";

async fn acquire() -> tokio::sync::MutexGuard<'static, ()> {
    exclusive().await
}

async fn connect() -> PgPool {
    test_database().connect().await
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
    CellIdentity::new(CELL_TYPE_ID, COMPUTE_CAPABILITY, COMPUTE_WRITE_PERMISSION)
}
fn submit_command(key: &str, code: &str) -> ComputeSubmit {
    ComputeSubmit::parse(
        PublicId::new_uuid7(),
        code,
        "mcmaster-wilhelm",
        10_000,
        None,
        vec![(25_000, 15_000), (8_000, 2_000), (30_000, 20_000)],
        vec![],
        None,
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

fn submit_scientific_command(key: &str, code: &str) -> ScientificSubmit {
    let body = serde_json::json!({"kind": "diversity",
        "genotypes": [0, 1, 1, 2, 2, 0, 1, 2, 0],
        "nSamples": 3, "nMarkers": 3});
    ScientificSubmit::parse(
        PublicId::new_uuid7(),
        code,
        "diversity",
        body,
        vec![],
        None,
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

#[tokio::test]
async fn submit_apply_replay_conflict() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let store = PostgresComputeStore::new(pool);
    let mut cell = ComputeCell::new(identity().activation_for_tenant(&tid), store);
    let request = identity().request_for_tenant(&tid);

    let outcome = cell
        .submit(&request, submit_command("pg-key-0001", "GDD-KHARIF-24"))
        .await
        .unwrap();
    let public_id = match outcome {
        bij_cell_compute::SubmitOutcome::Applied(entry) => entry.public_id,
        bij_cell_compute::SubmitOutcome::Replayed(_) => panic!("first write must apply"),
    };

    let replayed = cell
        .submit(&request, submit_command("pg-key-0001", "GDD-KHARIF-24"))
        .await
        .unwrap();
    match replayed {
        bij_cell_compute::SubmitOutcome::Replayed(entry) => {
            assert_eq!(entry.public_id, public_id)
        }
        bij_cell_compute::SubmitOutcome::Applied(_) => panic!("same key must replay"),
    }

    let mut conflicting = submit_command("pg-key-0001", "GDD-KHARIF-24");
    conflicting.base_temp_milli = 12_000;
    assert_eq!(
        cell.submit(&request, conflicting).await.unwrap_err(),
        Denial::IdempotencyConflict
    );
}

#[tokio::test]
async fn stored_result_recomputes_exactly() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = ComputeCell::new(
        identity().activation_for_tenant(&tid),
        PostgresComputeStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);

    let outcome = cell
        .submit(&request, submit_command("pg-verify-01", "GDD-VERIFY"))
        .await
        .unwrap();
    let entry = match outcome {
        bij_cell_compute::SubmitOutcome::Applied(entry) => entry,
        bij_cell_compute::SubmitOutcome::Replayed(_) => panic!("first write must apply"),
    };
    // The Phase 9 drift detector: recomputation of the stored inputs
    // reproduces the stored result bit-for-bit, no tolerance band.
    assert!(bij_cell_compute::ComputeCell::<bij_cell_compute::MemoryStore>::verify(&entry));
    assert_eq!(entry.total_gdd_milli, 25_000);

    // The database round-trip preserves every integer exactly.
    let reloaded = cell
        .read_job_by_code(
            &request,
            &bij_cell_compute::JobCode::parse("GDD-VERIFY").unwrap(),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(reloaded, entry);
    assert!(bij_cell_compute::ComputeCell::<bij_cell_compute::MemoryStore>::verify(&reloaded));
}

#[tokio::test]
async fn code_identity_is_database_enforced() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = ComputeCell::new(
        identity().activation_for_tenant(&tid),
        PostgresComputeStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);

    cell.submit(&request, submit_command("pg-code-0001", "GDD-KHARIF-24"))
        .await
        .unwrap();
    // Fresh key, same code, different payload: identity collision.
    let mut colliding = submit_command("pg-code-0002", "GDD-KHARIF-24");
    colliding.base_temp_milli = 12_000;
    assert_eq!(
        cell.submit(&request, colliding).await.unwrap_err(),
        Denial::InvalidInput
    );

    // Direct SQL attempt at the same identity also fails at the database,
    // independent of the application code above.
    let duplicate: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into compute_job (
            public_id, tenant_id, code, method, kernel_version,
            base_temp_milli, daily, assumptions,
            total_gdd_milli, days_total, days_positive,
            inputs_digest, idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'GDD-KHARIF-24',
                   'mcmaster-wilhelm', 'thermal-time-gdd-1', 10000,
                   '[]', 'assumptions',
                   0, 1, 0,
                   '0000000000000000000000000000000000000000000000000000000000000000',
                   'pg-code-00003', 'actor.1', 'scientific-compute-1');",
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
    let mut cell_a = ComputeCell::new(
        identity().activation_for_tenant(&tid_a),
        PostgresComputeStore::new(pool.clone()),
    );
    cell_a
        .submit(
            &identity().request_for_tenant(&tid_a),
            submit_command("rls-key-0001", "GDD-KHARIF-24"),
        )
        .await
        .unwrap();

    // Tenant B sees nothing of tenant A's registry.
    let mut cell_b = ComputeCell::new(
        identity().activation_for_tenant(&tid_b),
        PostgresComputeStore::new(pool.clone()),
    );
    let request_b = identity().request_for_tenant(&tid_b);
    let page = cell_b
        .read_job_page(&request_b, &JobFilter::default(), 1, 50)
        .await
        .unwrap();
    assert_eq!(page.total, 0);

    // Same code in another tenant is a different identity.
    cell_b
        .submit(&request_b, submit_command("rls-key-0002", "GDD-KHARIF-24"))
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
    let mut cell = ComputeCell::new(
        identity().activation_for_tenant(&tid),
        PostgresComputeStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);

    cell.submit(&request, submit_command("pglist-j-01", "GDD-A"))
        .await
        .unwrap();
    cell.submit(&request, submit_command("pglist-j-02", "GDD-B"))
        .await
        .unwrap();
    let mut corn = submit_command("pglist-j-03", "GDD_C");
    corn.method = bij_cell_compute::GddMethod::CornSpecific;
    cell.submit(&request, corn).await.unwrap();

    // Method filter narrows to the corn job only.
    let page = cell
        .read_job_page(
            &request,
            &JobFilter {
                search: None,
                method: Some("corn-specific".into()),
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
         insert into compute_job (
            public_id, tenant_id, code, method, kernel_version,
            base_temp_milli, daily, assumptions,
            total_gdd_milli, days_total, days_positive,
            inputs_digest, idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'J-1', 'degree-days',
                   'thermal-time-gdd-1', 10000, '[]', 'assumptions',
                   0, 1, 0,
                   '0000000000000000000000000000000000000000000000000000000000000000',
                   'check-key-0001', 'actor.1', 'scientific-compute-1');",
    )
    .execute(&pool)
    .await
    .map(|_| ());
    assert!(bad_method.is_err());

    let bad_digest: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into compute_job (
            public_id, tenant_id, code, method, kernel_version,
            base_temp_milli, daily, assumptions,
            total_gdd_milli, days_total, days_positive,
            inputs_digest, idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'J-2', 'mcmaster-wilhelm',
                   'thermal-time-gdd-1', 10000, '[]', 'assumptions',
                   0, 1, 0, 'not-a-digest',
                   'check-key-0002', 'actor.1', 'scientific-compute-1');",
    )
    .execute(&pool)
    .await
    .map(|_| ());
    assert!(bad_digest.is_err());
}

#[tokio::test]
async fn scientific_submit_apply_replay_conflict() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let store = PostgresComputeStore::new(pool);
    let mut cell = ComputeCell::new(identity().activation_for_tenant(&tid), store);
    let request = identity().request_for_tenant(&tid);

    let outcome = cell
        .submit_scientific(
            &request,
            submit_scientific_command("sci-pg-0001", "DIV-PG-1"),
        )
        .await
        .unwrap();
    let public_id = match outcome {
        bij_cell_compute::SubmitOutcome::Applied(entry) => {
            assert_eq!(entry.method, "diversity");
            assert_eq!(entry.kernel_version, "diversity-1");
            assert!(entry.result.get("observed_heterozygosity").is_some());
            entry.public_id
        }
        bij_cell_compute::SubmitOutcome::Replayed(_) => panic!("first write must apply"),
    };

    let replayed = cell
        .submit_scientific(
            &request,
            submit_scientific_command("sci-pg-0001", "DIV-PG-1"),
        )
        .await
        .unwrap();
    match replayed {
        bij_cell_compute::SubmitOutcome::Replayed(entry) => {
            assert_eq!(entry.public_id, public_id)
        }
        bij_cell_compute::SubmitOutcome::Applied(_) => panic!("same key must replay"),
    }

    // Stored scientific rows verify within tolerance after a PG round-trip.
    let read = cell
        .read_scientific_job(&request, public_id)
        .await
        .unwrap()
        .expect("scientific job reads back");
    assert!(ComputeCell::<PostgresComputeStore>::verify_scientific(
        &read
    ));

    let mut conflicting = submit_scientific_command("sci-pg-0001", "DIV-PG-1");
    conflicting.code = bij_cell_compute::JobCode::parse("DIV-PG-2").unwrap();
    assert_eq!(
        cell.submit_scientific(&request, conflicting)
            .await
            .unwrap_err(),
        Denial::IdempotencyConflict
    );
}

#[tokio::test]
async fn scientific_rls_isolates_tenants() {
    let (_guard, pool) = fresh_pool().await;
    let home = TenantId::parse("tenant.pg").expect("tenant fixture");
    let away = TenantId::parse("tenant.away").expect("tenant fixture");
    let store = PostgresComputeStore::new(pool);
    let mut cell = ComputeCell::new(identity().activation_for_tenant(&home), store);
    cell.submit_scientific(
        &identity().request_for_tenant(&home),
        submit_scientific_command("sci-pg-rls", "DIV-RLS-1"),
    )
    .await
    .unwrap();

    let page = cell
        .read_scientific_job_page(
            &identity().request_for_tenant(&away),
            &JobFilter::default(),
            1,
            50,
        )
        .await;
    // Foreign tenant is outside this cell's authority: denial, not an
    // empty page.
    assert_eq!(page.unwrap_err(), Denial::TenantScope);
}

#[tokio::test]
async fn scientific_check_constraints_reject_bad_jobs_at_the_database() {
    let (_guard, pool) = fresh_pool().await;
    let bad_method: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into scientific_job (
            public_id, tenant_id, code, method, kernel_version,
            inputs_digest, inputs, result, assumptions, tolerance,
            idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'S-1', 'degree-days',
                   'kinship-1',
                   '0000000000000000000000000000000000000000000000000000000000000000',
                   '{}', '{}', 'assumptions', 'rel 1e-9 abs 1e-12',
                   'sci-check-0001', 'actor.1', 'scientific-compute-1');",
    )
    .execute(&pool)
    .await
    .map(|_| ());
    assert!(bad_method.is_err());
}

#[tokio::test]
async fn scientific_float_payloads_replay_after_jsonb_round_trip() {
    // Regression: JSONB normalizes integral floats (100.0 reads back as
    // 100), so replay compares digests, never stored payloads. Integer
    // phenotypes exercise exactly that normalization.
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let store = PostgresComputeStore::new(pool);
    let mut cell = ComputeCell::new(identity().activation_for_tenant(&tid), store);
    let request = identity().request_for_tenant(&tid);

    let body = serde_json::json!({"kind": "gblup",
        "genotypes": [0, 1, 2, 1, 2, 0, 1, 0],
        "nSamples": 4, "nMarkers": 2,
        "phenotypes": [100, 105, 98, 102], "heritability": 0.5});
    let first = ScientificSubmit::parse(
        PublicId::new_uuid7(),
        "GBLUP-PG-1",
        "gblup",
        body.clone(),
        vec![],
        None,
        IdempotencyKey::parse("sci-pg-float-01").unwrap(),
    )
    .unwrap();
    let applied = cell.submit_scientific(&request, first).await.unwrap();
    let public_id = match applied {
        bij_cell_compute::SubmitOutcome::Applied(entry) => entry.public_id,
        bij_cell_compute::SubmitOutcome::Replayed(_) => panic!("first write must apply"),
    };

    let second = ScientificSubmit::parse(
        PublicId::new_uuid7(),
        "GBLUP-PG-1",
        "gblup",
        body,
        vec![],
        None,
        IdempotencyKey::parse("sci-pg-float-01").unwrap(),
    )
    .unwrap();
    match cell.submit_scientific(&request, second).await.unwrap() {
        bij_cell_compute::SubmitOutcome::Replayed(entry) => {
            assert_eq!(entry.public_id, public_id)
        }
        bij_cell_compute::SubmitOutcome::Applied(_) => panic!("same payload must replay"),
    }
}

/// Fixed-literal REML fixture shared by the persistence test below: 12
/// observations with a strong group signal (same shape as the cell's
/// `reml_ai_converges_on_structured_data` unit test), not sampled data.
fn reml_body() -> serde_json::Value {
    let x: Vec<f64> = (0..12)
        .flat_map(|i| {
            if (i / 3) % 2 == 0 {
                [1.0, 0.0]
            } else {
                [0.0, 1.0]
            }
        })
        .collect();
    let z: Vec<f64> = (0..12)
        .flat_map(|i| {
            let mut row = [0.0, 0.0, 0.0];
            row[i % 3] = 1.0;
            row
        })
        .collect();
    serde_json::json!({"kind": "reml-ai",
        "phenotypes": [13.2, 10.9, 9.3, 10.8, 9.1, 6.7, 13.1, 11.2, 8.9, 10.9, 8.8, 7.2],
        "fixedEffects": {"rows": 12, "cols": 2, "valuesRowMajor": x},
        "randomEffects": {"rows": 12, "cols": 3, "valuesRowMajor": z},
        "relationship": {"rows": 3, "cols": 3,
            "valuesRowMajor": [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]},
        "initVarA": 1.0, "initVarE": 1.0,
        "tolerance": 0.00000001, "maxIterations": 100})
}

#[tokio::test]
async fn scientific_reml_ai_persists_replays_and_verifies() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let store = PostgresComputeStore::new(pool);
    let mut cell = ComputeCell::new(identity().activation_for_tenant(&tid), store);
    let request = identity().request_for_tenant(&tid);

    let first = ScientificSubmit::parse(
        PublicId::new_uuid7(),
        "REML-PG-1",
        "reml-ai",
        reml_body(),
        vec![],
        Some("pg test: identity relationship".to_owned()),
        IdempotencyKey::parse("sci-pg-reml-01").unwrap(),
    )
    .unwrap();
    let applied = cell.submit_scientific(&request, first).await.unwrap();
    let (public_id, digest) = match applied {
        bij_cell_compute::SubmitOutcome::Applied(entry) => {
            assert_eq!(entry.method, "reml-ai");
            assert_eq!(entry.kernel_version, "reml-1");
            assert_eq!(entry.result["converged"], true);
            let h2 = entry.result["heritability"].as_f64().unwrap();
            assert!(h2 > 0.9 && h2 < 1.0);
            (entry.public_id, entry.inputs_digest.clone())
        }
        bij_cell_compute::SubmitOutcome::Replayed(_) => panic!("first write must apply"),
    };

    // Same intent replays the stored estimate, including across fresh
    // public ids; the read-back row verifies within tolerance after the
    // JSONB round-trip of float inputs.
    let second = ScientificSubmit::parse(
        PublicId::new_uuid7(),
        "REML-PG-1",
        "reml-ai",
        reml_body(),
        vec![],
        Some("pg test: identity relationship".to_owned()),
        IdempotencyKey::parse("sci-pg-reml-01").unwrap(),
    )
    .unwrap();
    match cell.submit_scientific(&request, second).await.unwrap() {
        bij_cell_compute::SubmitOutcome::Replayed(entry) => {
            assert_eq!(entry.public_id, public_id);
            assert_eq!(entry.inputs_digest, digest);
        }
        bij_cell_compute::SubmitOutcome::Applied(_) => panic!("same intent must replay"),
    }
    let read = cell
        .read_scientific_job(&request, public_id)
        .await
        .unwrap()
        .expect("reml job reads back");
    assert!(ComputeCell::<PostgresComputeStore>::verify_scientific(
        &read
    ));
}

/// Zero-signal phenotypes on the shared 12-observation design: the
/// constrained optimum sits on the varA = 0 wall.
fn reml_weak_body() -> serde_json::Value {
    let mut body = reml_body();
    body["phenotypes"] = serde_json::json!([
        12.0, 10.2, 8.0, 8.0, 9.8, 12.0, 12.0, 10.2, 8.0, 8.0, 9.8, 12.0
    ]);
    body["initVarA"] = serde_json::json!(0.5);
    body["initVarE"] = serde_json::json!(0.5);
    body
}

#[tokio::test]
async fn scientific_reml_ai_boundary_persists_replays_and_verifies() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let store = PostgresComputeStore::new(pool);
    let mut cell = ComputeCell::new(identity().activation_for_tenant(&tid), store);
    let request = identity().request_for_tenant(&tid);

    let first = ScientificSubmit::parse(
        PublicId::new_uuid7(),
        "REML-PG-B1",
        "reml-ai",
        reml_weak_body(),
        vec![],
        Some("pg test: boundary optimum".to_owned()),
        IdempotencyKey::parse("sci-pg-reml-b1").unwrap(),
    )
    .unwrap();
    let applied = cell.submit_scientific(&request, first).await.unwrap();
    let public_id = match applied {
        bij_cell_compute::SubmitOutcome::Applied(entry) => {
            assert_eq!(entry.method, "reml-ai");
            assert_eq!(entry.result["varA"], 0.0);
            assert_eq!(entry.result["heritability"], 0.0);
            assert_eq!(entry.result["boundarySolution"], true);
            entry.public_id
        }
        bij_cell_compute::SubmitOutcome::Replayed(_) => panic!("first write must apply"),
    };

    let second = ScientificSubmit::parse(
        PublicId::new_uuid7(),
        "REML-PG-B1",
        "reml-ai",
        reml_weak_body(),
        vec![],
        Some("pg test: boundary optimum".to_owned()),
        IdempotencyKey::parse("sci-pg-reml-b1").unwrap(),
    )
    .unwrap();
    match cell.submit_scientific(&request, second).await.unwrap() {
        bij_cell_compute::SubmitOutcome::Replayed(entry) => {
            assert_eq!(entry.public_id, public_id)
        }
        bij_cell_compute::SubmitOutcome::Applied(_) => panic!("same intent must replay"),
    }
    let read = cell
        .read_scientific_job(&request, public_id)
        .await
        .unwrap()
        .expect("boundary job reads back");
    assert!(ComputeCell::<PostgresComputeStore>::verify_scientific(
        &read
    ));
}

fn blup_body() -> serde_json::Value {
    serde_json::json!({"kind": "blup-mme",
        "phenotypes": [3.0, 1.0],
        "fixedEffects": {"rows": 2, "cols": 1, "valuesRowMajor": [1.0, 1.0]},
        "randomEffects": {"rows": 2, "cols": 2,
            "valuesRowMajor": [1.0, 0.0, 0.0, 1.0]},
        "relationshipInverse": {"rows": 2, "cols": 2,
            "valuesRowMajor": [1.0, 0.0, 0.0, 1.0]},
        "aDiagonal": [1.0, 1.0],
        "varA": 1.0, "varE": 1.0})
}

#[tokio::test]
async fn scientific_blup_mme_persists_replays_and_verifies() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let store = PostgresComputeStore::new(pool);
    let mut cell = ComputeCell::new(identity().activation_for_tenant(&tid), store);
    let request = identity().request_for_tenant(&tid);

    let first = ScientificSubmit::parse(
        PublicId::new_uuid7(),
        "BLUP-PG-1",
        "blup-mme",
        blup_body(),
        vec![],
        Some("pg test: hand-solved tiny MME".to_owned()),
        IdempotencyKey::parse("sci-pg-blup-01").unwrap(),
    )
    .unwrap();
    let applied = cell.submit_scientific(&request, first).await.unwrap();
    let public_id = match applied {
        bij_cell_compute::SubmitOutcome::Applied(entry) => {
            assert_eq!(entry.method, "blup-mme");
            assert_eq!(entry.kernel_version, "blup-1");
            assert_eq!(entry.result["boundarySolution"], false);
            let u0 = entry.result["breedingValues"][0].as_f64().unwrap();
            assert!((u0 - 0.5).abs() < 1e-9);
            // Hand-verified PEV/reliability ride the stored result and
            // survive the JSONB round-trip below.
            let pev0 = entry.result["predictionErrorVariance"][0].as_f64().unwrap();
            assert!((pev0 - 0.75).abs() < 1e-9);
            let r0 = entry.result["reliability"][0].as_f64().unwrap();
            assert!((r0 - 0.25).abs() < 1e-9);
            assert_eq!(entry.result["reliabilityStatus"], "DEFINED");
            entry.public_id
        }
        bij_cell_compute::SubmitOutcome::Replayed(_) => panic!("first write must apply"),
    };

    let second = ScientificSubmit::parse(
        PublicId::new_uuid7(),
        "BLUP-PG-1",
        "blup-mme",
        blup_body(),
        vec![],
        Some("pg test: hand-solved tiny MME".to_owned()),
        IdempotencyKey::parse("sci-pg-blup-01").unwrap(),
    )
    .unwrap();
    match cell.submit_scientific(&request, second).await.unwrap() {
        bij_cell_compute::SubmitOutcome::Replayed(entry) => {
            assert_eq!(entry.public_id, public_id)
        }
        bij_cell_compute::SubmitOutcome::Applied(_) => panic!("same intent must replay"),
    }
    let read = cell
        .read_scientific_job(&request, public_id)
        .await
        .unwrap()
        .expect("blup job reads back");
    assert!(ComputeCell::<PostgresComputeStore>::verify_scientific(
        &read
    ));
}

fn pedigree_body() -> serde_json::Value {
    let none: Option<String> = None;
    serde_json::json!({"kind": "pedigree-relationship",
        "individuals": ["P1", "P2", "C"],
        "sires": [none.clone(), none.clone(), Some("P1".to_owned())],
        "dams": [none.clone(), none.clone(), Some("P2".to_owned())]})
}

#[tokio::test]
async fn scientific_pedigree_persists_replays_and_verifies() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let store = PostgresComputeStore::new(pool);
    let mut cell = ComputeCell::new(identity().activation_for_tenant(&tid), store);
    let request = identity().request_for_tenant(&tid);

    let first = ScientificSubmit::parse(
        PublicId::new_uuid7(),
        "PED-PG-1",
        "pedigree-relationship",
        pedigree_body(),
        vec![],
        Some("pg test: trio pedigree".to_owned()),
        IdempotencyKey::parse("sci-pg-ped-01").unwrap(),
    )
    .unwrap();
    let applied = cell.submit_scientific(&request, first).await.unwrap();
    let public_id = match applied {
        bij_cell_compute::SubmitOutcome::Applied(entry) => {
            assert_eq!(entry.method, "pedigree-relationship");
            assert_eq!(entry.kernel_version, "pedigree-1");
            assert_eq!(entry.result["relationshipInverse"]["rows"], 3);
            // The canonical A ships in the same stored result (trio
            // golden): one persisted computation defines both downstream
            // representations.
            let a: Vec<f64> = entry.result["relationship"]["valuesRowMajor"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_f64().unwrap())
                .collect();
            assert_eq!(a, vec![1.0, 0.0, 0.5, 0.0, 1.0, 0.5, 0.5, 0.5, 1.0]);
            entry.public_id
        }
        bij_cell_compute::SubmitOutcome::Replayed(_) => panic!("first write must apply"),
    };

    let second = ScientificSubmit::parse(
        PublicId::new_uuid7(),
        "PED-PG-1",
        "pedigree-relationship",
        pedigree_body(),
        vec![],
        Some("pg test: trio pedigree".to_owned()),
        IdempotencyKey::parse("sci-pg-ped-01").unwrap(),
    )
    .unwrap();
    match cell.submit_scientific(&request, second).await.unwrap() {
        bij_cell_compute::SubmitOutcome::Replayed(entry) => {
            assert_eq!(entry.public_id, public_id)
        }
        bij_cell_compute::SubmitOutcome::Applied(_) => panic!("same intent must replay"),
    }
    let read = cell
        .read_scientific_job(&request, public_id)
        .await
        .unwrap()
        .expect("pedigree job reads back");
    assert!(ComputeCell::<PostgresComputeStore>::verify_scientific(
        &read
    ));
}

/// Trio-pedigree A (P1, P2 founders + C offspring) over the shared
/// 12-observation design: the relationship-backed REML body the
/// orchestration layer builds from a persisted pedigree job's shipped A.
fn reml_pedigree_backed_body() -> serde_json::Value {
    let mut body = reml_body();
    body["relationship"] = serde_json::json!({"rows": 3, "cols": 3,
        "valuesRowMajor": [1.0, 0.0, 0.5, 0.0, 1.0, 0.5, 0.5, 0.5, 1.0]});
    body
}

#[tokio::test]
async fn scientific_pedigree_backed_reml_persists_replays_and_verifies() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let store = PostgresComputeStore::new(pool);
    let mut cell = ComputeCell::new(identity().activation_for_tenant(&tid), store);
    let request = identity().request_for_tenant(&tid);

    let first = ScientificSubmit::parse(
        PublicId::new_uuid7(),
        "REML-PG-PED-1",
        "reml-ai",
        reml_pedigree_backed_body(),
        vec![],
        Some("pg test: pedigree-backed relationship".to_owned()),
        IdempotencyKey::parse("sci-pg-reml-ped-01").unwrap(),
    )
    .unwrap();
    let applied = cell.submit_scientific(&request, first).await.unwrap();
    let (public_id, ped_digest) = match applied {
        bij_cell_compute::SubmitOutcome::Applied(entry) => {
            assert_eq!(entry.method, "reml-ai");
            assert_eq!(entry.result["converged"], true);
            // The pedigree covariance moves the answer off the identity
            // run: same observations, different K = ZAZ'.
            let var_a = entry.result["varA"].as_f64().unwrap();
            assert!(var_a.is_finite() && var_a >= 0.0);
            (entry.public_id, entry.inputs_digest.clone())
        }
        bij_cell_compute::SubmitOutcome::Replayed(_) => panic!("first write must apply"),
    };

    // Relationship semantics are part of the scientific identity:
    // pedigree-backed and identity inputs must never share a digest.
    let identity = ScientificSubmit::parse(
        PublicId::new_uuid7(),
        "REML-PG-1",
        "reml-ai",
        reml_body(),
        vec![],
        Some("pg test: identity relationship".to_owned()),
        IdempotencyKey::parse("sci-pg-reml-01").unwrap(),
    )
    .unwrap();
    let identity_digest =
        bij_cell_compute::methods::inputs_digest(identity.method, &identity.inputs);
    assert_ne!(ped_digest, identity_digest);

    // Replay across a process-equivalent fresh submit returns the stored
    // pedigree-backed estimate (no second execution, same identity).
    let second = ScientificSubmit::parse(
        PublicId::new_uuid7(),
        "REML-PG-PED-1",
        "reml-ai",
        reml_pedigree_backed_body(),
        vec![],
        Some("pg test: pedigree-backed relationship".to_owned()),
        IdempotencyKey::parse("sci-pg-reml-ped-01").unwrap(),
    )
    .unwrap();
    match cell.submit_scientific(&request, second).await.unwrap() {
        bij_cell_compute::SubmitOutcome::Replayed(entry) => {
            assert_eq!(entry.public_id, public_id);
            assert_eq!(entry.inputs_digest, ped_digest);
        }
        bij_cell_compute::SubmitOutcome::Applied(_) => panic!("same intent must replay"),
    }
    // JSONB round-trip of the fractional relationship entries (0.5s and
    // exact zeros) preserves the result within the declared tolerance.
    let read = cell
        .read_scientific_job(&request, public_id)
        .await
        .unwrap()
        .expect("pedigree-backed reml job reads back");
    assert!(ComputeCell::<PostgresComputeStore>::verify_scientific(
        &read
    ));
}

/// The disposable database this suite destroys.
///
/// `TestDatabase` refuses a name that is not a `bijmantra_test_` database
/// identifying this cell, and refuses a superuser role, so the isolation is
/// explicit rather than assumed.
fn test_database() -> TestDatabase {
    {
        match std::env::var("COMPUTE_TEST_DATABASE_URL") {
            Ok(url) => TestDatabase::from_url(url, MARKER),
            Err(_) => TestDatabase::from_url(DEFAULT_URL, MARKER),
        }
    }
}
