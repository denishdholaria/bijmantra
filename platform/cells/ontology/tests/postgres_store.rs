//! Destructive PostgreSQL tests require an explicit disposable test DSN.

use bij_cell_ontology::{
    CELL_TYPE_ID, MethodRegister, ONTOLOGY_CAPABILITY, ONTOLOGY_WRITE_PERMISSION, OntologyCell,
    PostgresOntologyStore, PublicId, ScaleRegister, TraitRegister, VariableFilter,
    VariableRegister,
};
use bij_db::test_support::{TestDatabase, exclusive};
use bij_kernel::test_support::CellIdentity;
use bij_kernel::{Denial, IdempotencyKey, RequestContext, TenantId};
const MARKER: &str = "ontology";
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
    CellIdentity::new(CELL_TYPE_ID, ONTOLOGY_CAPABILITY, ONTOLOGY_WRITE_PERMISSION)
}
fn trait_command(key: &str, code: &str) -> TraitRegister {
    TraitRegister::parse(
        PublicId::new_uuid7(),
        code,
        "Plant height",
        "Morphological",
        None,
        vec!["CO_334:000001".into()],
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

fn scale_command(key: &str, code: &str) -> ScaleRegister {
    ScaleRegister::parse(
        PublicId::new_uuid7(),
        code,
        "Centimetres",
        "numeric",
        Some(2),
        None,
        Some("cm".into()),
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

fn method_command(key: &str, code: &str) -> MethodRegister {
    MethodRegister::parse(
        PublicId::new_uuid7(),
        code,
        "Measuring tape",
        "Measurement",
        None,
        None,
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

async fn components(
    cell: &mut OntologyCell<PostgresOntologyStore>,
    request: &RequestContext,
    tag: &str,
) -> (PublicId, PublicId, PublicId) {
    let t = match cell
        .register_trait(request, trait_command(&format!("{tag}-t-01"), "PH"))
        .await
        .unwrap()
    {
        bij_cell_ontology::RegisterOutcome::Applied(entry) => entry.public_id,
        bij_cell_ontology::RegisterOutcome::Replayed(_) => panic!("fresh trait must apply"),
    };
    let m = match cell
        .register_method(request, method_command(&format!("{tag}-m-01"), "TAPE"))
        .await
        .unwrap()
    {
        bij_cell_ontology::RegisterOutcome::Applied(entry) => entry.public_id,
        bij_cell_ontology::RegisterOutcome::Replayed(_) => panic!("fresh method must apply"),
    };
    let s = match cell
        .register_scale(request, scale_command(&format!("{tag}-s-01"), "CM"))
        .await
        .unwrap()
    {
        bij_cell_ontology::RegisterOutcome::Applied(entry) => entry.public_id,
        bij_cell_ontology::RegisterOutcome::Replayed(_) => panic!("fresh scale must apply"),
    };
    (t, m, s)
}

fn variable_command(
    key: &str,
    code: &str,
    trait_id: PublicId,
    method_id: PublicId,
    scale_id: PublicId,
) -> VariableRegister {
    VariableRegister::parse(
        PublicId::new_uuid7(),
        code,
        "Plant height in cm by tape",
        trait_id,
        method_id,
        scale_id,
        None,
        None,
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

#[tokio::test]
async fn register_apply_replay_conflict_across_kinds() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let store = PostgresOntologyStore::new(pool);
    let mut cell = OntologyCell::new(identity().activation_for_tenant(&tid), store);
    let request = identity().request_for_tenant(&tid);

    let outcome = cell
        .register_trait(&request, trait_command("pg-trait-01", "PH"))
        .await
        .unwrap();
    let public_id = match outcome {
        bij_cell_ontology::RegisterOutcome::Applied(entry) => entry.public_id,
        bij_cell_ontology::RegisterOutcome::Replayed(_) => panic!("first write must apply"),
    };

    let replayed = cell
        .register_trait(&request, trait_command("pg-trait-01", "PH"))
        .await
        .unwrap();
    match replayed {
        bij_cell_ontology::RegisterOutcome::Replayed(entry) => {
            assert_eq!(entry.public_id, public_id)
        }
        bij_cell_ontology::RegisterOutcome::Applied(_) => panic!("same key must replay"),
    }

    let mut conflicting = trait_command("pg-trait-01", "PH");
    conflicting.name = "Grain yield".into();
    assert_eq!(
        cell.register_trait(&request, conflicting)
            .await
            .unwrap_err(),
        Denial::IdempotencyConflict
    );

    // Codes are per kind: the same code in another kind is a different
    // identity, not a collision.
    cell.register_scale(&request, scale_command("pg-scale-01", "PH"))
        .await
        .unwrap();
}

#[tokio::test]
async fn variable_requires_existing_components() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = OntologyCell::new(
        identity().activation_for_tenant(&tid),
        PostgresOntologyStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);
    let (trait_id, method_id, scale_id) = components(&mut cell, &request, "pgvar").await;

    // Unknown trait ref is denied before any write lands.
    let missing = PublicId::new_uuid7();
    assert_eq!(
        cell.register_variable(
            &request,
            variable_command("pgvar-miss-01", "V-MISS", missing, method_id, scale_id)
        )
        .await
        .unwrap_err(),
        Denial::InvalidInput
    );

    let applied = cell
        .register_variable(
            &request,
            variable_command("pgvar-ok-0001", "V-OK", trait_id, method_id, scale_id),
        )
        .await
        .unwrap();
    assert!(matches!(
        applied,
        bij_cell_ontology::RegisterOutcome::Applied(_)
    ));

    // Cross-tenant component refs do not satisfy the existence gate: the
    // foreign trait lives in another tenant's scope.
    let tid_b = TenantId::parse("tenant.pg.b").expect("tenant fixture");
    let mut cell_b = OntologyCell::new(
        identity().activation_for_tenant(&tid_b),
        PostgresOntologyStore::new(connect().await),
    );
    let request_b = identity().request_for_tenant(&tid_b);
    assert_eq!(
        cell_b
            .register_variable(
                &request_b,
                variable_command("pgvar-xeno-01", "V-XENO", trait_id, method_id, scale_id)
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
    let mut cell = OntologyCell::new(
        identity().activation_for_tenant(&tid),
        PostgresOntologyStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);

    cell.register_trait(&request, trait_command("pg-code-01", "PH"))
        .await
        .unwrap();
    // Fresh key, same code, different payload: identity collision.
    let mut colliding = trait_command("pg-code-02", "PH");
    colliding.name = "Grain yield".into();
    assert_eq!(
        cell.register_trait(&request, colliding).await.unwrap_err(),
        Denial::InvalidInput
    );

    // Direct SQL attempt at the same identity also fails at the database,
    // independent of the application code above.
    let duplicate: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into ontology_trait (
            public_id, tenant_id, code, name, trait_class,
            idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'PH', 'Other', 'Other',
                   'pg-code-0003', 'actor.1', 'ontology-vocabulary-1');",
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
    let mut cell_a = OntologyCell::new(
        identity().activation_for_tenant(&tid_a),
        PostgresOntologyStore::new(pool.clone()),
    );
    cell_a
        .register_trait(
            &identity().request_for_tenant(&tid_a),
            trait_command("rls-key-01", "PH"),
        )
        .await
        .unwrap();

    // Tenant B sees nothing of tenant A's registry.
    let mut cell_b = OntologyCell::new(
        identity().activation_for_tenant(&tid_b),
        PostgresOntologyStore::new(pool.clone()),
    );
    let request_b = identity().request_for_tenant(&tid_b);
    let page = cell_b
        .read_trait_page(&request_b, &bij_cell_ontology::TermFilter::default(), 1, 50)
        .await
        .unwrap();
    assert_eq!(page.total, 0);

    // Same code in another tenant is a different identity.
    cell_b
        .register_trait(&request_b, trait_command("rls-key-02", "PH"))
        .await
        .unwrap();
    let page = cell_b
        .read_trait_page(&request_b, &bij_cell_ontology::TermFilter::default(), 1, 50)
        .await
        .unwrap();
    assert_eq!(page.total, 1);
}

#[tokio::test]
async fn list_search_and_variable_trait_filter() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = OntologyCell::new(
        identity().activation_for_tenant(&tid),
        PostgresOntologyStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);
    let (trait_id, method_id, scale_id) = components(&mut cell, &request, "pglist").await;

    cell.register_trait(&request, trait_command("pglist-t-02", "GY"))
        .await
        .unwrap();
    let gy_id = cell
        .read_trait_by_code(&request, &bij_cell_ontology::TermCode::parse("GY").unwrap())
        .await
        .unwrap()
        .unwrap()
        .public_id;
    cell.register_variable(
        &request,
        variable_command("pglist-v-01", "V-PH", trait_id, method_id, scale_id),
    )
    .await
    .unwrap();
    cell.register_variable(
        &request,
        variable_command("pglist-v-02", "V-GY", gy_id, method_id, scale_id),
    )
    .await
    .unwrap();

    // `V` matches both; trait filter narrows to GY's variable only.
    let page = cell
        .read_variable_page(
            &request,
            &VariableFilter {
                search: None,
                trait_code: Some("GY".into()),
            },
            1,
            50,
        )
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.entries[0].code.as_str(), "V-GY");

    // LIKE metacharacters in search stay literal: `V_` matches only V-PH's
    // sibling set start... here it matches nothing extra; prove `V%` does
    // not become a wildcard.
    let page = cell
        .read_variable_page(
            &request,
            &VariableFilter {
                search: Some("V%".into()),
                trait_code: None,
            },
            1,
            50,
        )
        .await
        .unwrap();
    assert_eq!(page.total, 0);
}

#[tokio::test]
async fn check_constraints_reject_bad_definitions_at_the_database() {
    let (_guard, pool) = fresh_pool().await;
    // Tenant is set so RLS passes and the CHECK is what fires.
    let bad_datatype: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into ontology_scale (
            public_id, tenant_id, code, name, datatype,
            idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'S-1', 'Weird', 'float',
                   'check-key-01', 'actor.1', 'ontology-vocabulary-1');",
    )
    .execute(&pool)
    .await
    .map(|_| ());
    assert!(bad_datatype.is_err());

    let bad_status: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into ontology_variable (
            public_id, tenant_id, code, name, trait_id, method_id, scale_id,
            status, idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'V-1', 'V', gen_random_uuid(),
                   gen_random_uuid(), gen_random_uuid(), 'archived',
                   'check-key-02', 'actor.1', 'ontology-vocabulary-1');",
    )
    .execute(&pool)
    .await
    .map(|_| ());
    assert!(bad_status.is_err());
}

/// The disposable database this suite destroys.
///
/// `TestDatabase` refuses a name that is not a `bijmantra_test_` database
/// identifying this cell, and refuses a superuser role, so the isolation is
/// explicit rather than assumed.
fn test_database() -> TestDatabase {
    TestDatabase::from_env(TEST_DSN_ENV, MARKER)
}
