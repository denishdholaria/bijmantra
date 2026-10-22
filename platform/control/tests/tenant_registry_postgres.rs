//! Tenant registry repository tests against real PostgreSQL (Podman).
//!
//! Same contract as the seedlot repository tests: a reachable container
//! database is required and missing infrastructure fails rather than skips.
//! The registry uses its own `control_registry_test` database (created once
//! via the `seedlot_app` CREATEDB grant) so these tests never touch the
//! seedlot schema. No production bindings are seeded: every test builds its
//! own rows, and `tenant.00` appears only as an ordinary test value.
//!
//! Proven here (not provable in memory): migration applies cleanly,
//! roundtrip durability, partial-unique-index conflict under concurrency,
//! history trigger rejects UPDATE/DELETE for every role including the owner,
//! update pins identity fields, and the successor foreign key holds.

use bij_control::registry::{
    AuthorityMeta, BindingStatus, OrganizationId, OrganizationSource, RegistryActor, RegistryStore,
    StaticOrgSource, TenantRegistry, Transition,
};
use bij_control::registry_pg::PostgresRegistryStore;
use bij_db::test_support::{TestDatabase, exclusive};
use bij_kernel::{ActorId, Denial, TenantId};
use sqlx::postgres::PgPool;
use std::sync::Arc;

const MARKER: &str = "control_registry";
const MIGRATIONS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");
const ISSUER: &str = "http://localhost:8084/realms/bijmantra";

fn test_url() -> String {
    // No fallback to a local default: this database is created by the platform
    // test harness, and guessing a URL here is what let two binaries race to
    // create it.
    std::env::var("TEST_REGISTRY_DATABASE_URL").unwrap_or_else(|_| {
        "TEST_REGISTRY_DATABASE_URL is required for the registry tests".to_owned()
    })
}

/// The disposable registry database, provisioned by the platform test harness.
fn test_database() -> TestDatabase {
    TestDatabase::from_url(test_url(), MARKER)
}

async fn fresh_pool() -> (tokio::sync::MutexGuard<'static, ()>, PgPool) {
    let guard = exclusive().await;
    let database = test_database();
    let pool = database.connect().await;
    // Reset and migrate together: resetting the schema also drops the migration
    // bookkeeping, so stopping between the two would leave tables with their
    // migrations unrecorded.
    database.reset_and_migrate(&pool, MIGRATIONS_DIR).await;
    (guard, pool)
}

fn admin() -> RegistryActor {
    RegistryActor::binding_admin(ActorId::parse("actor.admin").unwrap())
}

fn orgs() -> Arc<dyn OrganizationSource> {
    Arc::new(StaticOrgSource::new(vec![1, 3], vec![2]))
}

fn authority() -> AuthorityMeta {
    AuthorityMeta {
        issuer: ISSUER.into(),
        realm: "bijmantra".into(),
        source_attribute: "bijmantra_tenant".into(),
        provisioning_version: "dev-1".into(),
        first_seen_secs: 1_700_000_000,
    }
}

fn registry(pool: &PgPool) -> TenantRegistry<PostgresRegistryStore> {
    TenantRegistry::new(
        PostgresRegistryStore::new(pool.clone()),
        orgs(),
        ISSUER.into(),
    )
}

fn org(id: i64) -> OrganizationId {
    OrganizationId::new(id).unwrap()
}

fn tenant(id: &str) -> TenantId {
    TenantId::parse(id).unwrap()
}

#[tokio::test]
async fn pg_roundtrip_provision_activate() {
    let (_guard, pool) = fresh_pool().await;
    assert!(PostgresRegistryStore::new(pool.clone()).ping().await);
    let reg = registry(&pool);
    reg.provision(&admin(), org(1), tenant("tenant.00"), authority(), "t", 100)
        .await
        .unwrap();
    let b = reg
        .activate(&admin(), &tenant("tenant.00"), "t", 101)
        .await
        .unwrap();
    assert_eq!(b.status, BindingStatus::Active);
    assert_eq!(b.updated_at_secs, 101);
    let reloaded = reg
        .binding_of(&admin(), &tenant("tenant.00"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(reloaded, b);
    let history = reg
        .history_of(&admin(), &tenant("tenant.00"))
        .await
        .unwrap();
    assert_eq!(history.len(), 2);
    assert!(history[0].id < history[1].id);
}

#[tokio::test]
async fn pg_history_trigger_rejects_rewrite_for_owner() {
    let (_guard, pool) = fresh_pool().await;
    let reg = registry(&pool);
    reg.provision(&admin(), org(1), tenant("tenant.00"), authority(), "t", 100)
        .await
        .unwrap();
    let updated: Result<_, sqlx::Error> = sqlx::query(
        "update tenant_binding_history set reason = 'rewritten' where tenant_id = 'tenant.00'",
    )
    .execute(&pool)
    .await;
    assert!(updated.is_err(), "UPDATE on history must raise via trigger");
    let deleted: Result<_, sqlx::Error> =
        sqlx::query("delete from tenant_binding_history where tenant_id = 'tenant.00'")
            .execute(&pool)
            .await;
    assert!(deleted.is_err(), "DELETE on history must raise via trigger");
    let history = reg
        .history_of(&admin(), &tenant("tenant.00"))
        .await
        .unwrap();
    assert_eq!(history.len(), 1, "failed rewrites leave history intact");
}

#[tokio::test]
async fn pg_partial_unique_index_wins_race_at_database_level() {
    let (_guard, pool) = fresh_pool().await;
    // Bypass service checks to prove the constraint itself: two ACTIVE rows
    // for one organization inserted concurrently; exactly one survives.
    let barrier = Arc::new(tokio::sync::Barrier::new(2));
    let mk = |tenant_id: &'static str| {
        let (pool, barrier) = (pool.clone(), Arc::clone(&barrier));
        tokio::spawn(async move {
            barrier.wait().await;
            let store = PostgresRegistryStore::new(pool);
            let binding = bij_control::registry::TenantBinding {
                tenant_id: tenant(tenant_id),
                organization_id: org(1),
                status: BindingStatus::Active,
                authority: authority(),
                created_at_secs: 100,
                updated_at_secs: 100,
                successor: None,
            };
            store.insert_binding(&binding).await.is_ok()
        })
    };
    let (a, b) = tokio::join!(mk("tenant.r1"), mk("tenant.r2"));
    let wins = [a.unwrap(), b.unwrap()].into_iter().filter(|w| *w).count();
    assert_eq!(
        wins, 1,
        "partial unique index admits exactly one active row"
    );
    let reg = registry(&pool);
    assert_eq!(reg.active_tenants(&admin()).await.unwrap().len(), 1);
}

#[tokio::test]
async fn pg_update_pins_identity_fields() {
    let (_guard, pool) = fresh_pool().await;
    let reg = registry(&pool);
    reg.provision(&admin(), org(1), tenant("tenant.00"), authority(), "t", 100)
        .await
        .unwrap();
    // A caller that swaps the organization on an update must affect zero rows.
    let store = PostgresRegistryStore::new(pool.clone());
    let mut tampered = reg
        .binding_of(&admin(), &tenant("tenant.00"))
        .await
        .unwrap()
        .unwrap();
    tampered.organization_id = org(3);
    tampered.status = BindingStatus::Active;
    assert_eq!(
        store.update_binding(&tampered).await.unwrap_err(),
        Denial::InvalidInput
    );
    let live = reg
        .binding_of(&admin(), &tenant("tenant.00"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(live.organization_id, org(1));
    assert_eq!(live.status, BindingStatus::Provisioned);
}

#[tokio::test]
async fn pg_successor_foreign_key_and_replace_flow() {
    let (_guard, pool) = fresh_pool().await;
    let reg = registry(&pool);
    reg.provision(&admin(), org(1), tenant("tenant.00"), authority(), "t", 100)
        .await
        .unwrap();
    reg.activate(&admin(), &tenant("tenant.00"), "t", 101)
        .await
        .unwrap();
    let (old, next) = reg
        .replace(
            &admin(),
            &tenant("tenant.00"),
            tenant("tenant.01"),
            authority(),
            "t",
            102,
        )
        .await
        .unwrap();
    assert_eq!(old.status, BindingStatus::Retired);
    assert_eq!(old.successor, Some(tenant("tenant.01")));
    assert_eq!(next.status, BindingStatus::Provisioned);
    // History on both sides.
    let old_h = reg
        .history_of(&admin(), &tenant("tenant.00"))
        .await
        .unwrap();
    assert!(
        old_h.iter().any(
            |e| e.transition == Transition::Replace && e.successor == Some(tenant("tenant.01"))
        )
    );
    let new_h = reg
        .history_of(&admin(), &tenant("tenant.01"))
        .await
        .unwrap();
    assert_eq!(new_h.len(), 1);
    // Successor activates cleanly; retired string stays dead.
    reg.activate(&admin(), &tenant("tenant.01"), "t", 103)
        .await
        .unwrap();
    assert!(
        reg.population_ready(&admin(), org(1), &tenant("tenant.01"), true)
            .await
            .unwrap()
    );
    assert!(
        !reg.population_ready(&admin(), org(1), &tenant("tenant.00"), true)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn pg_population_ready_matrix() {
    let (_guard, pool) = fresh_pool().await;
    let reg = registry(&pool);
    reg.provision(&admin(), org(1), tenant("tenant.00"), authority(), "t", 100)
        .await
        .unwrap();
    // Provisioned (not active): not ready.
    assert!(
        !reg.population_ready(&admin(), org(1), &tenant("tenant.00"), true)
            .await
            .unwrap()
    );
    reg.activate(&admin(), &tenant("tenant.00"), "t", 101)
        .await
        .unwrap();
    assert!(
        reg.population_ready(&admin(), org(1), &tenant("tenant.00"), true)
            .await
            .unwrap()
    );
    assert!(
        !reg.population_ready(&admin(), org(1), &tenant("tenant.00"), false)
            .await
            .unwrap()
    );
    reg.suspend(&admin(), &tenant("tenant.00"), "t", 102)
        .await
        .unwrap();
    assert!(
        !reg.population_ready(&admin(), org(1), &tenant("tenant.00"), true)
            .await
            .unwrap()
    );
}
