//! Destructive PostgreSQL tests require an explicit disposable test DSN.

use bij_cell_phenotype::{
    CELL_TYPE_ID, ObservationFilter, ObservationRegister, PHENOTYPE_CAPABILITY,
    PHENOTYPE_WRITE_PERMISSION, PhenotypeCell, PostgresPhenotypeStore, PublicId, RecordFilter,
    UnitRegister,
};
use bij_db::test_support::{TestDatabase, exclusive};
use bij_kernel::test_support::CellIdentity;
use bij_kernel::{Denial, IdempotencyKey, RequestContext, TenantId};
const MARKER: &str = "phenotype";
const MIGRATIONS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");
use sqlx::postgres::PgPool;

const TEST_DSN_ENV: &str = "BIJMANTRA_TEST_POSTGRES_DSN";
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
    CellIdentity::new(
        CELL_TYPE_ID,
        PHENOTYPE_CAPABILITY,
        PHENOTYPE_WRITE_PERMISSION,
    )
}
fn unit_command(key: &str, code: &str) -> UnitRegister {
    UnitRegister::parse(
        PublicId::new_uuid7(),
        code,
        "Northwest plot 12",
        Some("plot".into()),
        None,
        None,
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

fn observation_command(
    key: &str,
    code: &str,
    variable_ref: PublicId,
    unit_ref: PublicId,
) -> ObservationRegister {
    ObservationRegister::parse(
        PublicId::new_uuid7(),
        code,
        variable_ref.as_uuid().to_string(),
        unit_ref.as_uuid().to_string(),
        "12.5",
        Some("2024-06-15T08:30:00Z".into()),
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

async fn unit_id(
    cell: &mut PhenotypeCell<PostgresPhenotypeStore>,
    request: &RequestContext,
    tag: &str,
) -> PublicId {
    match cell
        .register_unit(request, unit_command(&format!("{tag}-u-01"), "PLOT-12"))
        .await
        .unwrap()
    {
        bij_cell_phenotype::RegisterOutcome::Applied(entry) => entry.public_id,
        bij_cell_phenotype::RegisterOutcome::Replayed(_) => panic!("fresh unit must apply"),
    }
}

#[tokio::test]
async fn register_apply_replay_conflict() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let store = PostgresPhenotypeStore::new(pool);
    let mut cell = PhenotypeCell::new(identity().activation_for_tenant(&tid), store);
    let request = identity().request_for_tenant(&tid);

    let outcome = cell
        .register_unit(&request, unit_command("pg-key-0001", "PLOT-12"))
        .await
        .unwrap();
    let public_id = match outcome {
        bij_cell_phenotype::RegisterOutcome::Applied(entry) => entry.public_id,
        bij_cell_phenotype::RegisterOutcome::Replayed(_) => panic!("first write must apply"),
    };

    let replayed = cell
        .register_unit(&request, unit_command("pg-key-0001", "PLOT-12"))
        .await
        .unwrap();
    match replayed {
        bij_cell_phenotype::RegisterOutcome::Replayed(entry) => {
            assert_eq!(entry.public_id, public_id)
        }
        bij_cell_phenotype::RegisterOutcome::Applied(_) => panic!("same key must replay"),
    }

    let mut conflicting = unit_command("pg-key-0001", "PLOT-12");
    conflicting.name = "Southeast plot 3".into();
    assert_eq!(
        cell.register_unit(&request, conflicting).await.unwrap_err(),
        Denial::IdempotencyConflict
    );
}

#[tokio::test]
async fn observation_requires_existing_unit() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = PhenotypeCell::new(
        identity().activation_for_tenant(&tid),
        PostgresPhenotypeStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);
    let unit_id = unit_id(&mut cell, &request, "pgobs").await;
    let variable_ref = PublicId::new_uuid7();

    // Unknown unit ref is denied before any write lands.
    let missing = PublicId::new_uuid7();
    assert_eq!(
        cell.register_observation(
            &request,
            observation_command("pgobs-miss-01", "OBS-MISS", variable_ref, missing)
        )
        .await
        .unwrap_err(),
        Denial::InvalidInput
    );

    let applied = cell
        .register_observation(
            &request,
            observation_command("pgobs-ok-00001", "OBS-OK", variable_ref, unit_id),
        )
        .await
        .unwrap();
    assert!(matches!(
        applied,
        bij_cell_phenotype::RegisterOutcome::Applied(_)
    ));

    // Cross-tenant unit refs do not satisfy the existence gate: the foreign
    // unit lives in another tenant's scope.
    let tid_b = TenantId::parse("tenant.pg.b").expect("tenant fixture");
    let mut cell_b = PhenotypeCell::new(
        identity().activation_for_tenant(&tid_b),
        PostgresPhenotypeStore::new(connect().await),
    );
    let request_b = identity().request_for_tenant(&tid_b);
    assert_eq!(
        cell_b
            .register_observation(
                &request_b,
                observation_command("pgobs-xeno-01", "OBS-XENO", variable_ref, unit_id)
            )
            .await
            .unwrap_err(),
        Denial::InvalidInput
    );
}

#[tokio::test]
async fn code_identity_is_database_enforced() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = PhenotypeCell::new(
        identity().activation_for_tenant(&tid),
        PostgresPhenotypeStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);

    cell.register_unit(&request, unit_command("pg-code-0001", "PLOT-12"))
        .await
        .unwrap();
    // Fresh key, same code, different payload: identity collision.
    let mut colliding = unit_command("pg-code-0002", "PLOT-12");
    colliding.name = "Southeast plot 3".into();
    assert_eq!(
        cell.register_unit(&request, colliding).await.unwrap_err(),
        Denial::InvalidInput
    );

    // Direct SQL attempt at the same identity also fails at the database,
    // independent of the application code above.
    let duplicate: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into phenotype_unit (
            public_id, tenant_id, code, name,
            idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'PLOT-12', 'Other',
                   'pg-code-00003', 'actor.1', 'phenotype-observation-1');",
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
    let mut cell_a = PhenotypeCell::new(
        identity().activation_for_tenant(&tid_a),
        PostgresPhenotypeStore::new(pool.clone()),
    );
    cell_a
        .register_unit(
            &identity().request_for_tenant(&tid_a),
            unit_command("rls-key-0001", "PLOT-12"),
        )
        .await
        .unwrap();

    // Tenant B sees nothing of tenant A's registry.
    let mut cell_b = PhenotypeCell::new(
        identity().activation_for_tenant(&tid_b),
        PostgresPhenotypeStore::new(pool.clone()),
    );
    let request_b = identity().request_for_tenant(&tid_b);
    let page = cell_b
        .read_unit_page(&request_b, &RecordFilter::default(), 1, 50)
        .await
        .unwrap();
    assert_eq!(page.total, 0);

    // Same code in another tenant is a different identity.
    cell_b
        .register_unit(&request_b, unit_command("rls-key-0002", "PLOT-12"))
        .await
        .unwrap();
    let page = cell_b
        .read_unit_page(&request_b, &RecordFilter::default(), 1, 50)
        .await
        .unwrap();
    assert_eq!(page.total, 1);
}

#[tokio::test]
async fn list_search_and_observation_filters() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = PhenotypeCell::new(
        identity().activation_for_tenant(&tid),
        PostgresPhenotypeStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);
    let unit_a = unit_id(&mut cell, &request, "pglist").await;
    let unit_b = match cell
        .register_unit(&request, unit_command("pglist-u-002", "PLOT-13"))
        .await
        .unwrap()
    {
        bij_cell_phenotype::RegisterOutcome::Applied(entry) => entry.public_id,
        bij_cell_phenotype::RegisterOutcome::Replayed(_) => panic!("fresh unit must apply"),
    };
    let variable_a = PublicId::new_uuid7();
    let variable_b = PublicId::new_uuid7();
    cell.register_observation(
        &request,
        observation_command("pglist-o-001", "OBS-A", variable_a, unit_a),
    )
    .await
    .unwrap();
    cell.register_observation(
        &request,
        observation_command("pglist-o-002", "OBS-B", variable_b, unit_b),
    )
    .await
    .unwrap();

    // Unit-code filter narrows to PLOT-13's observation only.
    let page = cell
        .read_observation_page(
            &request,
            &ObservationFilter {
                search: None,
                unit_code: Some("PLOT-13".into()),
                variable_ref: None,
            },
            1,
            50,
        )
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.entries[0].code.as_str(), "OBS-B");

    // LIKE metacharacters in search stay literal: `OBS%` matches nothing.
    let page = cell
        .read_observation_page(
            &request,
            &ObservationFilter {
                search: Some("OBS%".into()),
                unit_code: None,
                variable_ref: None,
            },
            1,
            50,
        )
        .await
        .unwrap();
    assert_eq!(page.total, 0);
}

#[tokio::test]
async fn check_constraints_reject_bad_records_at_the_database() {
    let (_guard, pool) = fresh_pool().await;
    // Tenant is set so RLS passes and the CHECK is what fires.
    let bad_value: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into phenotype_observation (
            public_id, tenant_id, code, variable_ref, unit_ref, value,
            idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'O-1', gen_random_uuid(),
                   gen_random_uuid(), '', 'check-key-0001', 'actor.1',
                   'phenotype-observation-1');",
    )
    .execute(&pool)
    .await
    .map(|_| ());
    assert!(bad_value.is_err());

    let bad_code: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into phenotype_unit (
            public_id, tenant_id, code, name,
            idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'BAD CODE!', 'Bad',
                   'check-key-0002', 'actor.1', 'phenotype-observation-1');",
    )
    .execute(&pool)
    .await
    .map(|_| ());
    assert!(bad_code.is_err());
}

#[tokio::test]
async fn unit_study_ref_filter_is_exact_and_tenant_scoped() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = PhenotypeCell::new(
        identity().activation_for_tenant(&tid),
        PostgresPhenotypeStore::new(pool.clone()),
    );
    let request = identity().request_for_tenant(&tid);
    let study_a = PublicId::new_uuid7();

    // Unit in study A, unit with no study ref.
    let mut in_study = unit_command("pg-sf-001", "PLOT-A");
    in_study.study_ref = Some(study_a);
    cell.register_unit(&request, in_study).await.unwrap();
    cell.register_unit(&request, unit_command("pg-sf-002", "PLOT-B"))
        .await
        .unwrap();

    // Exact match on the stored opaque ref.
    let page = cell
        .read_unit_page(
            &request,
            &RecordFilter {
                search: None,
                study_ref: Some(study_a.to_string()),
            },
            1,
            50,
        )
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.entries[0].code.as_str(), "PLOT-A");

    // Garbage matches nothing, without error (raw passthrough, like the
    // sibling variableRef filter — never validated, never resolved).
    let page = cell
        .read_unit_page(
            &request,
            &RecordFilter {
                search: None,
                study_ref: Some("not-a-uuid".into()),
            },
            1,
            50,
        )
        .await
        .unwrap();
    assert_eq!(page.total, 0);

    // Same study UUID in another tenant is a different scope: no leak.
    let tid_b = TenantId::parse("tenant.pg.b").expect("tenant fixture");
    let mut cell_b = PhenotypeCell::new(
        identity().activation_for_tenant(&tid_b),
        PostgresPhenotypeStore::new(pool.clone()),
    );
    let mut foreign = unit_command("pg-sf-003", "PLOT-A");
    foreign.study_ref = Some(study_a);
    cell_b
        .register_unit(&identity().request_for_tenant(&tid_b), foreign)
        .await
        .unwrap();
    let page = cell
        .read_unit_page(
            &request,
            &RecordFilter {
                search: None,
                study_ref: Some(study_a.to_string()),
            },
            1,
            50,
        )
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.entries[0].code.as_str(), "PLOT-A");
}

/// The disposable database this suite destroys.
///
/// `TestDatabase` refuses a name that is not a `bijmantra_test_` database
/// identifying this cell, and refuses a superuser role, so the isolation is
/// explicit rather than assumed.
fn test_database() -> TestDatabase {
    TestDatabase::from_env(TEST_DSN_ENV, MARKER)
}
