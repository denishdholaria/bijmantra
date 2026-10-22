//! Destructive PostgreSQL tests require an explicit disposable test DSN.

use bij_cell_trial::{
    CELL_TYPE_ID, LocationRegister, PostgresTrialStore, ProgramRegister, PublicId, RecordFilter,
    SeasonRegister, StudyFilter, StudyRegister, TRIAL_CAPABILITY, TRIAL_WRITE_PERMISSION,
    TrialCell, TrialCode, TrialRegister,
};
use bij_db::test_support::{TestDatabase, exclusive};
use bij_kernel::test_support::CellIdentity;
use bij_kernel::{Denial, IdempotencyKey, RequestContext, TenantId};
const MARKER: &str = "trial";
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

/// The identity this suite's fixtures act as, built from the trial cell's own
/// exported constants rather than string literals.
///
/// Before `bij_kernel::test_support` each suite re-typed these three strings,
/// so a change to a cell constant left the fixture describing an authority the
/// cell no longer holds — and the test went green, because it asserted against
/// its own fixture instead of against the gate.
fn identity() -> CellIdentity {
    CellIdentity::new(CELL_TYPE_ID, TRIAL_CAPABILITY, TRIAL_WRITE_PERMISSION)
}

fn program_command(key: &str, code: &str) -> ProgramRegister {
    ProgramRegister::parse(
        PublicId::new_uuid7(),
        code,
        "Rainfed Rice Program",
        None,
        None,
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

fn location_command(key: &str, code: &str) -> LocationRegister {
    LocationRegister::parse(
        PublicId::new_uuid7(),
        code,
        "Hyderabad Station",
        Some("research station".into()),
        Some("IND".into()),
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

fn season_command(key: &str, code: &str) -> SeasonRegister {
    SeasonRegister::parse(
        PublicId::new_uuid7(),
        code,
        "Kharif 2024",
        Some(2024),
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

fn trial_command(key: &str, code: &str, program_id: PublicId) -> TrialRegister {
    TrialRegister::parse(
        PublicId::new_uuid7(),
        code,
        "Drought trial 2024",
        program_id,
        None,
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

async fn chain(
    cell: &mut TrialCell<PostgresTrialStore>,
    request: &RequestContext,
    tag: &str,
) -> (PublicId, PublicId, PublicId, PublicId) {
    let program_id = match cell
        .register_program(request, program_command(&format!("{tag}-p-01"), "PRG"))
        .await
        .unwrap()
    {
        bij_cell_trial::RegisterOutcome::Applied(entry) => entry.public_id,
        bij_cell_trial::RegisterOutcome::Replayed(_) => panic!("fresh program must apply"),
    };
    let location_id = match cell
        .register_location(request, location_command(&format!("{tag}-l-01"), "HYD"))
        .await
        .unwrap()
    {
        bij_cell_trial::RegisterOutcome::Applied(entry) => entry.public_id,
        bij_cell_trial::RegisterOutcome::Replayed(_) => panic!("fresh location must apply"),
    };
    let season_id = match cell
        .register_season(request, season_command(&format!("{tag}-s-01"), "K24"))
        .await
        .unwrap()
    {
        bij_cell_trial::RegisterOutcome::Applied(entry) => entry.public_id,
        bij_cell_trial::RegisterOutcome::Replayed(_) => panic!("fresh season must apply"),
    };
    let trial_id = match cell
        .register_trial(
            request,
            trial_command(&format!("{tag}-t-01"), "T24", program_id),
        )
        .await
        .unwrap()
    {
        bij_cell_trial::RegisterOutcome::Applied(entry) => entry.public_id,
        bij_cell_trial::RegisterOutcome::Replayed(_) => panic!("fresh trial must apply"),
    };
    (program_id, location_id, season_id, trial_id)
}

fn study_command(
    key: &str,
    code: &str,
    trial_id: PublicId,
    location_id: PublicId,
    season_id: PublicId,
) -> StudyRegister {
    StudyRegister::parse(
        PublicId::new_uuid7(),
        code,
        "Hyderabad kharif study",
        trial_id,
        location_id,
        season_id,
        Some("phenotyping".into()),
        None,
        vec!["LAYOUT-1".into()],
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

#[tokio::test]
async fn register_apply_replay_conflict() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let store = PostgresTrialStore::new(pool);
    let mut cell = TrialCell::new(identity().activation_for_tenant(&tid), store);
    let request = identity().request_for_tenant(&tid);

    let outcome = cell
        .register_program(&request, program_command("pg-key-01", "PRG"))
        .await
        .unwrap();
    let public_id = match outcome {
        bij_cell_trial::RegisterOutcome::Applied(entry) => entry.public_id,
        bij_cell_trial::RegisterOutcome::Replayed(_) => panic!("first write must apply"),
    };

    let replayed = cell
        .register_program(&request, program_command("pg-key-01", "PRG"))
        .await
        .unwrap();
    match replayed {
        bij_cell_trial::RegisterOutcome::Replayed(entry) => {
            assert_eq!(entry.public_id, public_id)
        }
        bij_cell_trial::RegisterOutcome::Applied(_) => panic!("same key must replay"),
    }

    let mut conflicting = program_command("pg-key-01", "PRG");
    conflicting.name = "Irrigated Wheat Program".into();
    assert_eq!(
        cell.register_program(&request, conflicting)
            .await
            .unwrap_err(),
        Denial::IdempotencyConflict
    );
}

#[tokio::test]
async fn study_requires_existing_chain() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = TrialCell::new(
        identity().activation_for_tenant(&tid),
        PostgresTrialStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);
    let (_, location_id, season_id, trial_id) = chain(&mut cell, &request, "pgstudy").await;

    // Unknown trial ref is denied before any write lands.
    let missing = PublicId::new_uuid7();
    assert_eq!(
        cell.register_study(
            &request,
            study_command("pgstudy-miss-01", "S-MISS", missing, location_id, season_id)
        )
        .await
        .unwrap_err(),
        Denial::InvalidInput
    );

    let applied = cell
        .register_study(
            &request,
            study_command("pgstudy-ok-0001", "S-OK", trial_id, location_id, season_id),
        )
        .await
        .unwrap();
    assert!(matches!(
        applied,
        bij_cell_trial::RegisterOutcome::Applied(_)
    ));

    // Cross-tenant component refs do not satisfy the existence gate: the
    // foreign trial lives in another tenant's scope.
    let tid_b = TenantId::parse("tenant.pg.b").expect("tenant fixture");
    let mut cell_b = TrialCell::new(
        identity().activation_for_tenant(&tid_b),
        PostgresTrialStore::new(connect().await),
    );
    let request_b = identity().request_for_tenant(&tid_b);
    assert_eq!(
        cell_b
            .register_study(
                &request_b,
                study_command(
                    "pgstudy-xeno-01",
                    "S-XENO",
                    trial_id,
                    location_id,
                    season_id
                )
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
    let mut cell = TrialCell::new(
        identity().activation_for_tenant(&tid),
        PostgresTrialStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);

    cell.register_program(&request, program_command("pg-code-01", "PRG"))
        .await
        .unwrap();
    // Fresh key, same code, different payload: identity collision.
    let mut colliding = program_command("pg-code-02", "PRG");
    colliding.name = "Irrigated Wheat Program".into();
    assert_eq!(
        cell.register_program(&request, colliding)
            .await
            .unwrap_err(),
        Denial::InvalidInput
    );

    // Direct SQL attempt at the same identity also fails at the database,
    // independent of the application code above.
    let duplicate: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into trial_program (
            public_id, tenant_id, code, name,
            idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'PRG', 'Other',
                   'pg-code-0003', 'actor.1', 'trial-study-1');",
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
    let mut cell_a = TrialCell::new(
        identity().activation_for_tenant(&tid_a),
        PostgresTrialStore::new(pool.clone()),
    );
    cell_a
        .register_program(
            &identity().request_for_tenant(&tid_a),
            program_command("rls-key-01", "PRG"),
        )
        .await
        .unwrap();

    // Tenant B sees nothing of tenant A's registry.
    let mut cell_b = TrialCell::new(
        identity().activation_for_tenant(&tid_b),
        PostgresTrialStore::new(pool.clone()),
    );
    let request_b = identity().request_for_tenant(&tid_b);
    let page = cell_b
        .read_program_page(&request_b, &RecordFilter::default(), 1, 50)
        .await
        .unwrap();
    assert_eq!(page.total, 0);

    // Same code in another tenant is a different identity.
    cell_b
        .register_program(&request_b, program_command("rls-key-02", "PRG"))
        .await
        .unwrap();
    let page = cell_b
        .read_program_page(&request_b, &RecordFilter::default(), 1, 50)
        .await
        .unwrap();
    assert_eq!(page.total, 1);
}

#[tokio::test]
async fn list_search_and_study_trial_filter() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = TrialCell::new(
        identity().activation_for_tenant(&tid),
        PostgresTrialStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);
    let (program_id, location_id, season_id, trial_id) = chain(&mut cell, &request, "pglist").await;

    cell.register_trial(&request, trial_command("pglist-t-02", "T2", program_id))
        .await
        .unwrap();
    let trial2_id = cell
        .read_trial_by_code(&request, &TrialCode::parse("T2").unwrap())
        .await
        .unwrap()
        .unwrap()
        .public_id;
    cell.register_study(
        &request,
        study_command("pglist-s-01", "S-T24", trial_id, location_id, season_id),
    )
    .await
    .unwrap();
    cell.register_study(
        &request,
        study_command("pglist-s-02", "S-T2", trial2_id, location_id, season_id),
    )
    .await
    .unwrap();

    // `S` would match more; the trial filter narrows to T2's study only.
    let page = cell
        .read_study_page(
            &request,
            &StudyFilter {
                search: None,
                trial_code: Some("T2".into()),
            },
            1,
            50,
        )
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.entries[0].code.as_str(), "S-T2");

    // LIKE metacharacters in search stay literal: `S%` matches nothing.
    let page = cell
        .read_study_page(
            &request,
            &StudyFilter {
                search: Some("S%".into()),
                trial_code: None,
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
    let bad_year: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into trial_season (
            public_id, tenant_id, code, name, year,
            idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'S-1', 'Bad', 1700,
                   'check-key-01', 'actor.1', 'trial-study-1');",
    )
    .execute(&pool)
    .await
    .map(|_| ());
    assert!(bad_year.is_err());

    let bad_country: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into trial_location (
            public_id, tenant_id, code, name, country_code,
            idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'L-1', 'Bad', 'INDIA',
                   'check-key-02', 'actor.1', 'trial-study-1');",
    )
    .execute(&pool)
    .await
    .map(|_| ());
    assert!(bad_country.is_err());
}

/// The disposable database this suite destroys.
///
/// `TestDatabase` refuses a name that is not a `bijmantra_test_` database
/// identifying this cell, and refuses a superuser role, so the isolation is
/// explicit rather than assumed.
fn test_database() -> TestDatabase {
    TestDatabase::from_env(TEST_DSN_ENV, MARKER)
}
