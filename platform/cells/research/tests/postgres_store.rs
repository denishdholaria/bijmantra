//! Repository integration tests for the PostgreSQL research store.
//!
//! These run against a real PostgreSQL container (Podman) in the cell's own
//! `research` database — never the other cells' databases, whose harnesses
//! drop the whole public schema under their own locks. Prepare it with
//! `scripts/test-research-postgres.sh`. Without a reachable database they
//! fail rather than skip: this is the Phase 12f durability gate.

use bij_cell_research::{
    AssetRegister, CELL_TYPE_ID, PostgresResearchStore, PromotionFilter, PromotionRegister,
    PublicId, RESEARCH_CAPABILITY, RESEARCH_WRITE_PERMISSION, RecordCode, RecordFilter,
    ResearchCell,
};
use bij_db::test_support::{TestDatabase, exclusive};
use bij_kernel::test_support::CellIdentity;
use bij_kernel::{Denial, IdempotencyKey, RequestContext, TenantId};
const MARKER: &str = "research";
const MIGRATIONS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");
use sqlx::postgres::PgPool;

const DEFAULT_URL: &str =
    "postgres://seedlot_app:seedlot_app@127.0.0.1:55432/bijmantra_test_research";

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
    CellIdentity::new(CELL_TYPE_ID, RESEARCH_CAPABILITY, RESEARCH_WRITE_PERMISSION)
}
fn asset_command(key: &str, code: &str) -> AssetRegister {
    AssetRegister::parse(
        PublicId::new_uuid7(),
        code,
        "Kharif 2024 yield dataset",
        Some("Plot-level yields".into()),
        "dataset",
        Some("CC-BY-4.0".into()),
        None,
        vec!["Dr. Rao".into()],
        vec!["yield".into()],
        Some("v1".into()),
        Some("BrAPI v2.1".into()),
        vec!["01999999-0000-7000-8000-000000000001".into()],
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

fn promotion_command(key: &str, code: &str, asset_ref: PublicId) -> PromotionRegister {
    PromotionRegister::parse(
        PublicId::new_uuid7(),
        code,
        "Publish v1",
        asset_ref,
        "approve",
        Some("Reviewed by curator".into()),
        IdempotencyKey::parse(key).unwrap(),
    )
    .unwrap()
}

async fn asset_id(
    cell: &mut ResearchCell<PostgresResearchStore>,
    request: &RequestContext,
    tag: &str,
) -> PublicId {
    match cell
        .register_asset(
            request,
            asset_command(&format!("{tag}-a-01"), "FAIR-24-001"),
        )
        .await
        .unwrap()
    {
        bij_cell_research::RegisterOutcome::Applied(entry) => entry.public_id,
        bij_cell_research::RegisterOutcome::Replayed(_) => panic!("fresh asset must apply"),
    }
}

#[tokio::test]
async fn register_apply_replay_conflict() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let store = PostgresResearchStore::new(pool);
    let mut cell = ResearchCell::new(identity().activation_for_tenant(&tid), store);
    let request = identity().request_for_tenant(&tid);

    let outcome = cell
        .register_asset(&request, asset_command("pg-key-0001", "FAIR-24-001"))
        .await
        .unwrap();
    let public_id = match outcome {
        bij_cell_research::RegisterOutcome::Applied(entry) => entry.public_id,
        bij_cell_research::RegisterOutcome::Replayed(_) => panic!("first write must apply"),
    };

    let replayed = cell
        .register_asset(&request, asset_command("pg-key-0001", "FAIR-24-001"))
        .await
        .unwrap();
    match replayed {
        bij_cell_research::RegisterOutcome::Replayed(entry) => {
            assert_eq!(entry.public_id, public_id)
        }
        bij_cell_research::RegisterOutcome::Applied(_) => panic!("same key must replay"),
    }

    let mut conflicting = asset_command("pg-key-0001", "FAIR-24-001");
    conflicting.title = "Rabi 2024 yield dataset".into();
    assert_eq!(
        cell.register_asset(&request, conflicting)
            .await
            .unwrap_err(),
        Denial::IdempotencyConflict
    );
}

#[tokio::test]
async fn promotion_requires_existing_asset() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = ResearchCell::new(
        identity().activation_for_tenant(&tid),
        PostgresResearchStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);
    let asset_id = asset_id(&mut cell, &request, "pgpromo").await;

    // Unknown asset ref is denied before any write lands.
    let missing = PublicId::new_uuid7();
    assert_eq!(
        cell.register_promotion(
            &request,
            promotion_command("pgpromo-miss-01", "PUB-MISS", missing)
        )
        .await
        .unwrap_err(),
        Denial::InvalidInput
    );

    let applied = cell
        .register_promotion(
            &request,
            promotion_command("pgpromo-ok-0001", "PUB-1", asset_id),
        )
        .await
        .unwrap();
    assert!(matches!(
        applied,
        bij_cell_research::RegisterOutcome::Applied(_)
    ));

    // Cross-tenant asset refs do not satisfy the existence gate: the foreign
    // asset lives in another tenant's scope.
    let tid_b = TenantId::parse("tenant.pg.b").expect("tenant fixture");
    let mut cell_b = ResearchCell::new(
        identity().activation_for_tenant(&tid_b),
        PostgresResearchStore::new(connect().await),
    );
    let request_b = identity().request_for_tenant(&tid_b);
    assert_eq!(
        cell_b
            .register_promotion(
                &request_b,
                promotion_command("pgpromo-xeno-01", "PUB-XENO", asset_id)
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
    let mut cell = ResearchCell::new(
        identity().activation_for_tenant(&tid),
        PostgresResearchStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);

    cell.register_asset(&request, asset_command("pg-code-0001", "FAIR-24-001"))
        .await
        .unwrap();
    // Fresh key, same code, different payload: identity collision.
    let mut colliding = asset_command("pg-code-0002", "FAIR-24-001");
    colliding.title = "Rabi 2024 yield dataset".into();
    assert_eq!(
        cell.register_asset(&request, colliding).await.unwrap_err(),
        Denial::InvalidInput
    );

    // Direct SQL attempt at the same identity also fails at the database,
    // independent of the application code above.
    let duplicate: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into research_asset (
            public_id, tenant_id, code, title, asset_kind, access,
            idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'FAIR-24-001', 'Other',
                   'dataset', 'public',
                   'pg-code-00003', 'actor.1', 'research-asset-1');",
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
    let mut cell_a = ResearchCell::new(
        identity().activation_for_tenant(&tid_a),
        PostgresResearchStore::new(pool.clone()),
    );
    cell_a
        .register_asset(
            &identity().request_for_tenant(&tid_a),
            asset_command("rls-key-0001", "FAIR-24-001"),
        )
        .await
        .unwrap();

    // Tenant B sees nothing of tenant A's registry.
    let mut cell_b = ResearchCell::new(
        identity().activation_for_tenant(&tid_b),
        PostgresResearchStore::new(pool.clone()),
    );
    let request_b = identity().request_for_tenant(&tid_b);
    let page = cell_b
        .read_asset_page(&request_b, &RecordFilter::default(), 1, 50)
        .await
        .unwrap();
    assert_eq!(page.total, 0);

    // Same code in another tenant is a different identity.
    cell_b
        .register_asset(&request_b, asset_command("rls-key-0002", "FAIR-24-001"))
        .await
        .unwrap();
    let page = cell_b
        .read_asset_page(&request_b, &RecordFilter::default(), 1, 50)
        .await
        .unwrap();
    assert_eq!(page.total, 1);
}

#[tokio::test]
async fn list_search_and_promotion_asset_filter() {
    let (_guard, pool) = fresh_pool().await;
    let tid = TenantId::parse("tenant.pg").expect("tenant fixture");
    let mut cell = ResearchCell::new(
        identity().activation_for_tenant(&tid),
        PostgresResearchStore::new(pool),
    );
    let request = identity().request_for_tenant(&tid);
    let asset_id = asset_id(&mut cell, &request, "pglist").await;

    cell.register_asset(&request, asset_command("pglist-a-02", "FAIR-24-002"))
        .await
        .unwrap();
    let asset2_id = cell
        .read_asset_by_code(&request, &RecordCode::parse("FAIR-24-002").unwrap())
        .await
        .unwrap()
        .unwrap()
        .public_id;
    cell.register_promotion(
        &request,
        promotion_command("pglist-p-01", "PUB-A", asset_id),
    )
    .await
    .unwrap();
    cell.register_promotion(
        &request,
        promotion_command("pglist-p-02", "PUB-B", asset2_id),
    )
    .await
    .unwrap();

    // Asset filter narrows to FAIR-24-002's promotion only.
    let page = cell
        .read_promotion_page(
            &request,
            &PromotionFilter {
                search: None,
                asset_code: Some("FAIR-24-002".into()),
            },
            1,
            50,
        )
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.entries[0].code.as_str(), "PUB-B");

    // LIKE metacharacters in search stay literal: `PUB%` matches nothing.
    let page = cell
        .read_promotion_page(
            &request,
            &PromotionFilter {
                search: Some("PUB%".into()),
                asset_code: None,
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
    let bad_kind: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into research_asset (
            public_id, tenant_id, code, title, asset_kind, access,
            idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'A-1', 'Bad',
                   'spreadsheet', 'public',
                   'check-key-0001', 'actor.1', 'research-asset-1');",
    )
    .execute(&pool)
    .await
    .map(|_| ());
    assert!(bad_kind.is_err());

    let bad_decision: Result<(), sqlx::Error> = sqlx::raw_sql(
        "select set_config('app.tenant_id', 'tenant.pg', true);
         insert into research_promotion (
            public_id, tenant_id, code, name, asset_ref, decision,
            idempotency_key, actor_id, schema_version
         ) values (gen_random_uuid(), 'tenant.pg', 'P-1', 'Bad',
                   gen_random_uuid(), 'promote',
                   'check-key-0002', 'actor.1', 'research-asset-1');",
    )
    .execute(&pool)
    .await
    .map(|_| ());
    assert!(bad_decision.is_err());
}

/// The disposable database this suite destroys.
///
/// `TestDatabase` refuses a name that is not a `bijmantra_test_` database
/// identifying this cell, and refuses a superuser role, so the isolation is
/// explicit rather than assumed.
fn test_database() -> TestDatabase {
    {
        match std::env::var("RESEARCH_TEST_DATABASE_URL") {
            Ok(url) => TestDatabase::from_url(url, MARKER),
            Err(_) => TestDatabase::from_url(DEFAULT_URL, MARKER),
        }
    }
}
