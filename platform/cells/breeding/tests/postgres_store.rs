//! Destructive PostgreSQL tests require an explicit disposable test DSN.

use bij_cell_breeding::{
    BREEDING_CAPABILITY, BREEDING_WRITE_PERMISSION, BreedingCell, CELL_TYPE_ID, CrossFilter,
    CrossRegister, LineageStatus, PlannedCrossRegister, PostgresBreedingStore, ProgenyRegister,
    ProjectRegister, PublicId, RecordCode, RecordFilter, SelectionRegister,
};
use bij_db::test_support::{TestDatabase, exclusive};
use bij_kernel::test_support::CellIdentity;
use bij_kernel::{Denial, IdempotencyKey, RequestContext, TenantId};
const MARKER: &str = "breeding";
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
    CellIdentity::new(CELL_TYPE_ID, BREEDING_CAPABILITY, BREEDING_WRITE_PERMISSION)
}
fn project_command(key: &str, code: &str) -> ProjectRegister {
    ProjectRegister::parse(
        PublicId::new_uuid7(),
        code,
        "Rainfed crossing block",
        None,
        Some(2024),
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

fn parent_pair() -> (String, String) {
    (
        "01999999-0000-7000-8000-000000000001".to_owned(),
        "01999999-0000-7000-8000-000000000002".to_owned(),
    )
}

fn planned_command(key: &str, code: &str, project_ref: PublicId) -> PlannedCrossRegister {
    let (female, male) = parent_pair();
    PlannedCrossRegister::parse(
        PublicId::new_uuid7(),
        code,
        "IR8 x Peta",
        project_ref,
        female,
        male,
        None,
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

fn cross_command(
    key: &str,
    code: &str,
    project_ref: PublicId,
    planned: Option<PublicId>,
) -> CrossRegister {
    let (female, male) = parent_pair();
    CrossRegister::parse(
        PublicId::new_uuid7(),
        code,
        "IR8 x Peta F1",
        project_ref,
        planned.map(|id| id.to_string()),
        female,
        male,
        Some("biparental".into()),
        Some("F1".into()),
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

async fn project_id(
    cell: &mut BreedingCell<PostgresBreedingStore>,
    request: &RequestContext,
    tag: &str,
) -> PublicId {
    match cell
        .register_project(request, project_command(&format!("{tag}-p-01"), "CB-24"))
        .await
        .unwrap()
    {
        bij_cell_breeding::RegisterOutcome::Applied(entry) => entry.public_id,
        bij_cell_breeding::RegisterOutcome::Replayed(_) => panic!("fresh project must apply"),
    }
}

fn selection_command(key: &str, code: &str, subject: PublicId) -> SelectionRegister {
    SelectionRegister::parse(
        PublicId::new_uuid7(),
        code,
        "Advance row 12",
        subject.to_string(),
        "advance",
        None,
        None,
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

#[tokio::test]
async fn register_apply_replay_conflict() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let store = PostgresBreedingStore::new(pool);
    let mut cell = BreedingCell::new(identity().activation_for_tenant(&tid), store);
    let request = identity().request_for_tenant(&tid);

    let outcome = cell
        .register_project(&request, project_command("pg-key-0001", "CB-24"))
        .await
        .unwrap();
    let public_id = match outcome {
        bij_cell_breeding::RegisterOutcome::Applied(entry) => entry.public_id,
        bij_cell_breeding::RegisterOutcome::Replayed(_) => panic!("first write must apply"),
    };

    let replayed = cell
        .register_project(&request, project_command("pg-key-0001", "CB-24"))
        .await
        .unwrap();
    match replayed {
        bij_cell_breeding::RegisterOutcome::Replayed(entry) => {
            assert_eq!(entry.public_id, public_id)
        }
        bij_cell_breeding::RegisterOutcome::Applied(_) => panic!("same key must replay"),
    }

    let mut conflicting = project_command("pg-key-0001", "CB-24");
    conflicting.name = "Irrigated crossing block".into();
    assert_eq!(
        cell.register_project(&request, conflicting)
            .await
            .unwrap_err(),
        Denial::IdempotencyConflict
    );
}

#[tokio::test]
async fn chain_with_execution_link_and_cross_tenant_refs() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = BreedingCell::new(
        identity().activation_for_tenant(&tid),
        PostgresBreedingStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);
    let project_id = project_id(&mut cell, &request, "pgchain").await;

    let planned_id = match cell
        .register_planned_cross(
            &request,
            planned_command("pgchain-pc-01", "PC-1", project_id),
        )
        .await
        .unwrap()
    {
        bij_cell_breeding::RegisterOutcome::Applied(entry) => entry.public_id,
        bij_cell_breeding::RegisterOutcome::Replayed(_) => panic!("fresh plan must apply"),
    };
    let cross_outcome = cell
        .register_cross(
            &request,
            cross_command("pgchain-c-0001", "X-1", project_id, Some(planned_id)),
        )
        .await
        .unwrap();
    match cross_outcome {
        bij_cell_breeding::RegisterOutcome::Applied(entry) => {
            assert_eq!(entry.planned_cross_ref, Some(planned_id))
        }
        bij_cell_breeding::RegisterOutcome::Replayed(_) => panic!("fresh cross must apply"),
    };

    // Cross-tenant project refs do not satisfy the existence gate: the
    // foreign project lives in another tenant's scope.
    let tid_b = TenantId::parse("tenant.pg.b").expect("tenant fixture");
    let mut cell_b = BreedingCell::new(
        identity().activation_for_tenant(&tid_b),
        PostgresBreedingStore::new(connect().await),
    );
    let request_b = identity().request_for_tenant(&tid_b);
    assert_eq!(
        cell_b
            .register_planned_cross(
                &request_b,
                planned_command("pgchain-xeno-01", "PC-X", project_id)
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
    let mut cell = BreedingCell::new(
        identity().activation_for_tenant(&tid),
        PostgresBreedingStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);

    cell.register_project(&request, project_command("pg-code-0001", "CB-24"))
        .await
        .unwrap();
    // Fresh key, same code, different payload: identity collision.
    let mut colliding = project_command("pg-code-0002", "CB-24");
    colliding.name = "Irrigated crossing block".into();
    assert_eq!(
        cell.register_project(&request, colliding)
            .await
            .unwrap_err(),
        Denial::InvalidInput
    );

    // Direct SQL attempt at the same identity also fails at the database,
    // independent of the application code above.
    let duplicate: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into breeding_project (
            public_id, tenant_id, code, name,
            idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'CB-24', 'Other',
                   'pg-code-00003', 'actor.1', 'breeding-record-1');",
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
    let mut cell_a = BreedingCell::new(
        identity().activation_for_tenant(&tid_a),
        PostgresBreedingStore::new(pool.clone()),
    );
    cell_a
        .register_project(
            &identity().request_for_tenant(&tid_a),
            project_command("rls-key-0001", "CB-24"),
        )
        .await
        .unwrap();

    // Tenant B sees nothing of tenant A's registry.
    let mut cell_b = BreedingCell::new(
        identity().activation_for_tenant(&tid_b),
        PostgresBreedingStore::new(pool.clone()),
    );
    let request_b = identity().request_for_tenant(&tid_b);
    let page = cell_b
        .read_project_page(&request_b, &RecordFilter::default(), 1, 50)
        .await
        .unwrap();
    assert_eq!(page.total, 0);

    // Same code in another tenant is a different identity.
    cell_b
        .register_project(&request_b, project_command("rls-key-0002", "CB-24"))
        .await
        .unwrap();
    let page = cell_b
        .read_project_page(&request_b, &RecordFilter::default(), 1, 50)
        .await
        .unwrap();
    assert_eq!(page.total, 1);
}

#[tokio::test]
async fn list_search_and_cross_project_filter() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = BreedingCell::new(
        identity().activation_for_tenant(&tid),
        PostgresBreedingStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);
    let project_id = project_id(&mut cell, &request, "pglist").await;

    cell.register_project(&request, project_command("pglist-p-02", "CB-25"))
        .await
        .unwrap();
    let project2_id = cell
        .read_project_by_code(&request, &RecordCode::parse("CB-25").unwrap())
        .await
        .unwrap()
        .unwrap()
        .public_id;
    cell.register_cross(
        &request,
        cross_command("pglist-c-01", "X-CB24", project_id, None),
    )
    .await
    .unwrap();
    cell.register_cross(
        &request,
        cross_command("pglist-c-02", "X-CB25", project2_id, None),
    )
    .await
    .unwrap();

    // Project filter narrows to CB-25's cross only.
    let page = cell
        .read_cross_page(
            &request,
            &CrossFilter {
                search: None,
                project_code: Some("CB-25".into()),
            },
            1,
            50,
        )
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.entries[0].code.as_str(), "X-CB25");

    // LIKE metacharacters in search stay literal: `X%` matches nothing.
    let page = cell
        .read_cross_page(
            &request,
            &CrossFilter {
                search: Some("X%".into()),
                project_code: None,
            },
            1,
            50,
        )
        .await
        .unwrap();
    assert_eq!(page.total, 0);
}

#[tokio::test]
async fn selection_subject_ref_filter_is_exact_and_tenant_scoped() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = BreedingCell::new(
        identity().activation_for_tenant(&tid),
        PostgresBreedingStore::new(pool.clone()),
    );
    let request = identity().request_for_tenant(&tid);
    let subject = PublicId::new_uuid7();
    let other = PublicId::new_uuid7();
    cell.register_selection(&request, selection_command("pgsubj-s-01", "SEL-A", subject))
        .await
        .unwrap();
    cell.register_selection(&request, selection_command("pgsubj-s-02", "SEL-B", other))
        .await
        .unwrap();

    // Exact opaque match returns only the subject's own verdict.
    let page = cell
        .read_selection_page(
            &request,
            &RecordFilter {
                search: None,
                subject_ref: Some(subject.to_string()),
            },
            1,
            50,
        )
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.entries[0].code.as_str(), "SEL-A");

    // Garbage matches nothing; it never errors the filter.
    let page = cell
        .read_selection_page(
            &request,
            &RecordFilter {
                search: None,
                subject_ref: Some("not-a-uuid".into()),
            },
            1,
            50,
        )
        .await
        .unwrap();
    assert_eq!(page.total, 0);

    // Another tenant filtering by the same subject sees nothing.
    let tid_b = TenantId::parse("tenant.pg.subj.b").expect("tenant fixture");
    let cell_b = BreedingCell::new(
        identity().activation_for_tenant(&tid_b),
        PostgresBreedingStore::new(pool.clone()),
    );
    let request_b = identity().request_for_tenant(&tid_b);
    let page = cell_b
        .read_selection_page(
            &request_b,
            &RecordFilter {
                search: None,
                subject_ref: Some(subject.to_string()),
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
    let bad_decision: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into breeding_selection (
            public_id, tenant_id, code, name, subject_ref, decision,
            idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'S-1', 'Bad',
                   gen_random_uuid(), 'promote',
                   'check-key-0001', 'actor.1', 'breeding-record-1');",
    )
    .execute(&pool)
    .await
    .map(|_| ());
    assert!(bad_decision.is_err());

    let bad_code: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into breeding_project (
            public_id, tenant_id, code, name,
            idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'BAD CODE!', 'Bad',
                   'check-key-0002', 'actor.1', 'breeding-record-1');",
    )
    .execute(&pool)
    .await
    .map(|_| ());
    assert!(bad_code.is_err());
}

fn progeny_command(
    key: &str,
    code: &str,
    cross_ref: PublicId,
    individual: &str,
) -> ProgenyRegister {
    ProgenyRegister::parse(
        PublicId::new_uuid7(),
        code,
        format!("progeny {code}"),
        cross_ref,
        individual,
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

async fn cross_id(
    cell: &mut BreedingCell<PostgresBreedingStore>,
    request: &RequestContext,
    project: PublicId,
    key: &str,
    code: &str,
) -> PublicId {
    use bij_cell_breeding::RegisterOutcome;
    match cell
        .register_cross(request, cross_command(key, code, project, None))
        .await
        .unwrap()
    {
        RegisterOutcome::Applied(entry) => entry.public_id,
        RegisterOutcome::Replayed(_) => panic!("fresh cross must apply"),
    }
}

#[tokio::test]
async fn progeny_persists_replays_and_enforces_individual_uniqueness() {
    use bij_cell_breeding::RegisterOutcome;
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let store = PostgresBreedingStore::new(pool);
    let mut cell = BreedingCell::new(identity().activation_for_tenant(&tid), store);
    let request = identity().request_for_tenant(&tid);

    let project = project_id(&mut cell, &request, "pg-lin").await;
    let cross = cross_id(&mut cell, &request, project, "pg-lin-c-01", "PG-LX-1").await;
    let kid = PublicId::new_uuid7();
    let applied = cell
        .register_progeny(
            &request,
            progeny_command("pg-lin-p-01", "PG-G-1", cross, &kid.to_string()),
        )
        .await
        .unwrap();
    assert!(matches!(applied, RegisterOutcome::Applied(_)));

    // Identical resubmit replays.
    let replayed = cell
        .register_progeny(
            &request,
            progeny_command("pg-lin-p-01", "PG-G-1", cross, &kid.to_string()),
        )
        .await
        .unwrap();
    assert!(matches!(replayed, RegisterOutcome::Replayed(_)));

    // A second cross claiming the same offspring collides (never merges).
    let rival = cross_id(&mut cell, &request, project, "pg-lin-c-02", "PG-LX-2").await;
    assert_eq!(
        cell.register_progeny(
            &request,
            progeny_command("pg-lin-p-02", "PG-G-2", rival, &kid.to_string())
        )
        .await
        .unwrap_err(),
        Denial::InvalidInput
    );

    // A planned cross cannot back a progeny row: only actual crosses are
    // parentage evidence.
    let planned = match cell
        .register_planned_cross(
            &request,
            planned_command("pg-lin-pc-01", "PG-PC-1", project),
        )
        .await
        .unwrap()
    {
        RegisterOutcome::Applied(entry) => entry.public_id,
        RegisterOutcome::Replayed(_) => panic!("fresh plan must apply"),
    };
    assert_eq!(
        cell.register_progeny(
            &request,
            progeny_command(
                "pg-lin-p-03",
                "PG-G-3",
                planned,
                &PublicId::new_uuid7().to_string()
            )
        )
        .await
        .unwrap_err(),
        Denial::InvalidInput
    );

    // Dangling cross reference fails closed.
    assert_eq!(
        cell.register_progeny(
            &request,
            progeny_command(
                "pg-lin-p-04",
                "PG-G-4",
                PublicId::new_uuid7(),
                &PublicId::new_uuid7().to_string()
            )
        )
        .await
        .unwrap_err(),
        Denial::InvalidInput
    );
}

#[tokio::test]
async fn lineage_resolves_trio_and_is_tenant_isolated() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let store = PostgresBreedingStore::new(pool.clone());
    let mut cell = BreedingCell::new(identity().activation_for_tenant(&tid), store);
    let request = identity().request_for_tenant(&tid);

    let project = project_id(&mut cell, &request, "pg-lin").await;
    let cross = cross_id(&mut cell, &request, project, "pg-lin-c-11", "PG-LX-11").await;
    let (f1, f2) = (
        PublicId::parse("01999999-0000-7000-8000-000000000001").unwrap(),
        PublicId::parse("01999999-0000-7000-8000-000000000002").unwrap(),
    );
    let kid = PublicId::new_uuid7();
    cell.register_progeny(
        &request,
        progeny_command("pg-lin-p-11", "PG-G-11", cross, &kid.to_string()),
    )
    .await
    .unwrap();

    let resolved = cell
        .resolve_pedigree_lineage(&request, vec![kid, f1, f2])
        .await
        .unwrap();
    assert_eq!(resolved.status, LineageStatus::Available);
    assert_eq!(resolved.triples.len(), 3);
    let kid_triple = resolved
        .triples
        .iter()
        .find(|triple| triple.individual == kid)
        .expect("offspring triple");
    assert_eq!(kid_triple.sire, Some(f2));
    assert_eq!(kid_triple.dam, Some(f1));
    assert_eq!(kid_triple.cross_ref, Some(cross));
    // Repeated reads resolve identically (restart-equivalent stability
    // comes from the byte-ordered Kahn, not from row order).
    let again = cell
        .resolve_pedigree_lineage(&request, vec![f2, kid, f1])
        .await
        .unwrap();
    assert_eq!(again, resolved);

    // Another tenant sees none of these rows: same individual resolves
    // to NO_PEDIGREE, and the tenant may claim the individual itself
    // (per-tenant uniqueness fence).
    let tid_b = TenantId::parse("tenant.pg.lin.b").expect("tenant fixture");
    let mut cell_b = BreedingCell::new(
        identity().activation_for_tenant(&tid_b),
        PostgresBreedingStore::new(pool.clone()),
    );
    let request_b = identity().request_for_tenant(&tid_b);
    let foreign = cell_b
        .resolve_pedigree_lineage(&request_b, vec![kid])
        .await
        .unwrap();
    assert_eq!(foreign.status, LineageStatus::NoPedigree);
    let project_b = match cell_b
        .register_project(&request_b, project_command("pg-lin-p-b1", "PG-CB-B"))
        .await
        .unwrap()
    {
        bij_cell_breeding::RegisterOutcome::Applied(entry) => entry.public_id,
        bij_cell_breeding::RegisterOutcome::Replayed(_) => panic!("fresh project must apply"),
    };
    let cross_b = cross_id(&mut cell_b, &request_b, project_b, "pg-lin-c-b1", "PG-LX-B").await;
    cell_b
        .register_progeny(
            &request_b,
            progeny_command("pg-lin-p-b1", "PG-G-B", cross_b, &kid.to_string()),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn lineage_visible_progeny_with_foreign_cross_fails_closed() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let store = PostgresBreedingStore::new(pool.clone());
    let mut cell = BreedingCell::new(identity().activation_for_tenant(&tid), store);
    let request = identity().request_for_tenant(&tid);

    let project = project_id(&mut cell, &request, "pg-lin").await;
    let own_cross = cross_id(&mut cell, &request, project, "pg-lin-c-21", "PG-LX-21").await;
    // Smuggle a progeny row that names a cross from another tenant's
    // namespace (direct SQL: the register gate would refuse it). The
    // tenant-scoped cross read misses, so resolution fails explicitly
    // instead of degrading the offspring to a founder.
    let kid = PublicId::new_uuid7();
    let foreign_cross = PublicId::new_uuid7();
    let smuggled = PublicId::new_uuid7();
    sqlx::raw_sql(&format!(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into breeding_progeny (
            public_id, tenant_id, code, name, cross_ref,
            individual_ref, idempotency_key, actor_id, schema_version
         ) values ('{smuggled}', 'tenant.pg', 'PG-G-SMUG', 'smuggled',
                   '{foreign_cross}', '{kid}',
                   'smuggle-key-0001', 'actor.1', 'breeding-record-1');"
    ))
    .execute(&pool)
    .await
    .expect("smuggle foreign-backed progeny");
    // Sanity: the tenant's own cross still resolves for other offspring.
    let other = PublicId::new_uuid7();
    cell.register_progeny(
        &request,
        progeny_command("pg-lin-p-21", "PG-G-21", own_cross, &other.to_string()),
    )
    .await
    .unwrap();
    assert_eq!(
        cell.resolve_pedigree_lineage(&request, vec![other, kid])
            .await
            .unwrap_err(),
        Denial::InvalidInput
    );
}

fn cross_with_parents(
    key: &str,
    code: &str,
    project_ref: PublicId,
    female: &str,
    male: &str,
) -> CrossRegister {
    CrossRegister::parse(
        PublicId::new_uuid7(),
        code,
        "multi-generation cross",
        project_ref,
        None,
        female,
        male,
        Some("biparental".into()),
        Some("F1".into()),
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

async fn register_cross_with(
    cell: &mut BreedingCell<PostgresBreedingStore>,
    request: &RequestContext,
    project: PublicId,
    key: &str,
    code: &str,
    female: &str,
    male: &str,
) -> PublicId {
    match cell
        .register_cross(
            request,
            cross_with_parents(key, code, project, female, male),
        )
        .await
        .unwrap()
    {
        bij_cell_breeding::RegisterOutcome::Applied(entry) => entry.public_id,
        bij_cell_breeding::RegisterOutcome::Replayed(_) => panic!("fresh cross must apply"),
    }
}

async fn register_progeny_for(
    cell: &mut BreedingCell<PostgresBreedingStore>,
    request: &RequestContext,
    key: &str,
    code: &str,
    cross: PublicId,
    individual: PublicId,
) {
    cell.register_progeny(
        request,
        progeny_command(key, code, cross, &individual.to_string()),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn lineage_expands_two_generations_with_observed_flags() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let store = PostgresBreedingStore::new(pool);
    let mut cell = BreedingCell::new(identity().activation_for_tenant(&tid), store);
    let request = identity().request_for_tenant(&tid);

    // Grandparents A,B -> P; C,D -> Q; P,Q -> X. Progeny registered
    // offspring-first (insertion-order reversal): resolution must not
    // depend on it.
    let project = project_id(&mut cell, &request, "pg-exp").await;
    let (a, b, c, d, p, q, x) = (
        PublicId::new_uuid7(),
        PublicId::new_uuid7(),
        PublicId::new_uuid7(),
        PublicId::new_uuid7(),
        PublicId::new_uuid7(),
        PublicId::new_uuid7(),
        PublicId::new_uuid7(),
    );
    let cross_x = register_cross_with(
        &mut cell,
        &request,
        project,
        "pg-exp-cx-01",
        "PG-EXP-X",
        &p.to_string(),
        &q.to_string(),
    )
    .await;
    let cross_p = register_cross_with(
        &mut cell,
        &request,
        project,
        "pg-exp-cp-01",
        "PG-EXP-P",
        &a.to_string(),
        &b.to_string(),
    )
    .await;
    let cross_q = register_cross_with(
        &mut cell,
        &request,
        project,
        "pg-exp-cq-01",
        "PG-EXP-Q",
        &c.to_string(),
        &d.to_string(),
    )
    .await;
    register_progeny_for(&mut cell, &request, "pg-exp-px-01", "PG-EXP-XX", cross_x, x).await;
    register_progeny_for(&mut cell, &request, "pg-exp-pp-01", "PG-EXP-PP", cross_p, p).await;
    register_progeny_for(&mut cell, &request, "pg-exp-pq-01", "PG-EXP-QQ", cross_q, q).await;

    let resolved = cell
        .resolve_pedigree_lineage(&request, vec![x])
        .await
        .unwrap();
    assert_eq!(resolved.status, LineageStatus::Available);
    assert_eq!(resolved.triples.len(), 7);
    assert_eq!(resolved.observed.len(), 7);
    let pos = |wanted: PublicId| {
        resolved
            .triples
            .iter()
            .position(|triple| triple.individual == wanted)
            .unwrap()
    };
    for (parent, kid) in [(a, p), (b, p), (c, q), (d, q), (p, x), (q, x)] {
        assert!(pos(parent) < pos(kid));
    }
    assert!(resolved.observed[pos(x)]);
    for ancestor in [a, b, c, d, p, q] {
        assert!(!resolved.observed[pos(ancestor)]);
    }
    // Sexed roles survive the PG round-trip through two generations.
    let triple_x = &resolved.triples[pos(x)];
    assert_eq!(triple_x.sire, Some(q));
    assert_eq!(triple_x.dam, Some(p));
    // Deterministic reread against real PostgreSQL row order.
    let again = cell
        .resolve_pedigree_lineage(&request, vec![x])
        .await
        .unwrap();
    assert_eq!(again, resolved);
}

#[tokio::test]
async fn lineage_expansion_is_tenant_isolated_at_the_database() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let store = PostgresBreedingStore::new(pool.clone());
    let mut cell = BreedingCell::new(identity().activation_for_tenant(&tid), store);
    let request = identity().request_for_tenant(&tid);

    // Tenant A: grandparent G -> parent P -> offspring X (two levels).
    let project = project_id(&mut cell, &request, "pg-expa").await;
    let (f, g, p, x) = (
        PublicId::new_uuid7(),
        PublicId::new_uuid7(),
        PublicId::new_uuid7(),
        PublicId::new_uuid7(),
    );
    let cross_p = register_cross_with(
        &mut cell,
        &request,
        project,
        "pg-expa-cp-01",
        "PG-EXPA-P",
        &g.to_string(),
        &f.to_string(),
    )
    .await;
    let cross_x = register_cross_with(
        &mut cell,
        &request,
        project,
        "pg-expa-cx-01",
        "PG-EXPA-X",
        &p.to_string(),
        &f.to_string(),
    )
    .await;
    register_progeny_for(
        &mut cell,
        &request,
        "pg-expa-pp-01",
        "PG-EXPA-PP",
        cross_p,
        p,
    )
    .await;
    register_progeny_for(
        &mut cell,
        &request,
        "pg-expa-px-01",
        "PG-EXPA-XX",
        cross_x,
        x,
    )
    .await;
    let resolved = cell
        .resolve_pedigree_lineage(&request, vec![x])
        .await
        .unwrap();
    assert_eq!(resolved.triples.len(), 4);

    // Tenant B under RLS sees none of it: same ids resolve empty, and
    // B's own same-shaped pedigree resolves fully and independently.
    let tid_b = TenantId::parse("tenant.pg.expb").expect("tenant fixture");
    let mut cell_b = BreedingCell::new(
        identity().activation_for_tenant(&tid_b),
        PostgresBreedingStore::new(pool.clone()),
    );
    let request_b = identity().request_for_tenant(&tid_b);
    let foreign = cell_b
        .resolve_pedigree_lineage(&request_b, vec![x])
        .await
        .unwrap();
    assert_eq!(foreign.status, LineageStatus::NoPedigree);
    let project_b = project_id(&mut cell_b, &request_b, "pg-expb").await;
    let cross_b = register_cross_with(
        &mut cell_b,
        &request_b,
        project_b,
        "pg-expb-cx-01",
        "PG-EXPB-X",
        &p.to_string(),
        &f.to_string(),
    )
    .await;
    register_progeny_for(
        &mut cell_b,
        &request_b,
        "pg-expb-px-01",
        "PG-EXPB-XX",
        cross_b,
        x,
    )
    .await;
    let own = cell_b
        .resolve_pedigree_lineage(&request_b, vec![x])
        .await
        .unwrap();
    assert_eq!(own.status, LineageStatus::Available);
    // B reused A's parent ids as opaque endpoints: B's closure holds X
    // plus two founder endpoints, never A's rows.
    assert_eq!(own.triples.len(), 3);
}

#[tokio::test]
async fn lineage_expansion_smuggled_depth_cross_fails_closed() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let store = PostgresBreedingStore::new(pool.clone());
    let mut cell = BreedingCell::new(identity().activation_for_tenant(&tid), store);
    let request = identity().request_for_tenant(&tid);

    // Honest first level: F x G -> P, P x F -> X.
    let project = project_id(&mut cell, &request, "pg-exps").await;
    let (f, g, p, x) = (
        PublicId::new_uuid7(),
        PublicId::new_uuid7(),
        PublicId::new_uuid7(),
        PublicId::new_uuid7(),
    );
    let cross_p = register_cross_with(
        &mut cell,
        &request,
        project,
        "pg-exps-cp-01",
        "PG-EXPS-P",
        &g.to_string(),
        &f.to_string(),
    )
    .await;
    let cross_x = register_cross_with(
        &mut cell,
        &request,
        project,
        "pg-exps-cx-01",
        "PG-EXPS-X",
        &p.to_string(),
        &f.to_string(),
    )
    .await;
    register_progeny_for(
        &mut cell,
        &request,
        "pg-exps-pp-01",
        "PG-EXPS-PP",
        cross_p,
        p,
    )
    .await;
    register_progeny_for(
        &mut cell,
        &request,
        "pg-exps-px-01",
        "PG-EXPS-XX",
        cross_x,
        x,
    )
    .await;
    // Smuggle at depth: grandparent G claims a progeny row backed by a
    // foreign cross. Expansion reaches it and must fail closed, never
    // convert the authoritative-looking grandparent to a founder.
    let foreign_cross = PublicId::new_uuid7();
    let smuggled = PublicId::new_uuid7();
    sqlx::raw_sql(&format!(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into breeding_progeny (
            public_id, tenant_id, code, name, cross_ref,
            individual_ref, idempotency_key, actor_id, schema_version
         ) values ('{smuggled}', 'tenant.pg', 'PG-EXPS-SMUG', 'smuggled',
                   '{foreign_cross}', '{g}',
                   'exps-smuggle-01', 'actor.1', 'breeding-record-1');"
    ))
    .execute(&pool)
    .await
    .expect("smuggle depth progeny");
    assert_eq!(
        cell.resolve_pedigree_lineage(&request, vec![x])
            .await
            .unwrap_err(),
        Denial::InvalidInput
    );
}

/// The disposable database this suite destroys.
///
/// `TestDatabase` refuses a name that is not a `bijmantra_test_` database
/// identifying this cell, and refuses a superuser role, so the isolation is
/// explicit rather than assumed.
fn test_database() -> TestDatabase {
    TestDatabase::from_env(TEST_DSN_ENV, MARKER)
}
