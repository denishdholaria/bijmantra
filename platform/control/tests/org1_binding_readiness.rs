//! Org 1 tenant binding + population-readiness exercise (development proof).
//!
//! Uses the REAL registry service (`TenantRegistry` + `PostgresRegistryStore`)
//! against the `control_registry_test` database. No direct SQL writes to
//! registry tables anywhere in this file: every state change goes through the
//! chartered service API with a `binding_admin` actor.
//!
//! Scope rules for this slice, enforced by what is absent here:
//! - NO germplasm reads, imports, or creates (legacy IDs 1-5 are never
//!   referenced as importable data; see evidence doc for the read-only
//!   corpus check performed outside this binary).
//! - NO new tenant strings (uses the provisioned dev tenant `tenant.00`).
//! - NO Keycloak, cell, frontend, Python, placement, or RLS changes.
//! - Org 2 (Solar Agrotech) is asserted deferred, never provisioned.

use std::sync::Arc;

use bij_control::registry::{
    AuthorityMeta, BindingStatus, OrganizationId, OrganizationSource, RegistryActor,
    StaticOrgSource, TenantRegistry, Transition,
};
use bij_control::registry_pg::PostgresRegistryStore;
use bij_db::test_support::{TestDatabase, exclusive};
use bij_kernel::{ActorId, Denial, TenantId};
use sqlx::postgres::PgPool;

const MARKER: &str = "control_registry";
const MIGRATIONS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");
const ISSUER: &str = "http://localhost:8084/realms/bijmantra";
// Development tenant provisioned in the local Keycloak realm
// (`bijmantra_tenant` user attribute on admin@bijmantra.org).
// Development-only: production issuance remains an external IdP action.
const DEV_TENANT: &str = "tenant.00";

/// The disposable registry database, provisioned by the platform test harness.
///
/// This function used to create the database itself, behind a per-binary
/// `OnceLock`. Two test binaries starting together both observed "absent" and
/// raced, and concurrent `CREATE DATABASE` surfaces as a unique violation
/// rather than the duplicate-database code the check handled, so the suite
/// failed intermittently. Creation now happens once, in the harness, and this
/// function only consumes what the harness prepared.
async fn pool() -> (tokio::sync::MutexGuard<'static, ()>, PgPool) {
    let guard = exclusive().await;
    let database = test_database();
    let pool = database.connect().await;
    database.reset_and_migrate(&pool, MIGRATIONS_DIR).await;
    (guard, pool)
}

fn admin() -> RegistryActor {
    RegistryActor::binding_admin(ActorId::parse("actor.admin").unwrap())
}

/// Mirrors the observed legacy dev database: org 1 HQ active, org 2 Solar
/// active. Static roster is the explicit placeholder convention; production
/// wiring replaces it without touching registry logic.
fn orgs() -> Arc<dyn OrganizationSource> {
    Arc::new(StaticOrgSource::new(vec![1], vec![2]))
}

fn dev_authority() -> AuthorityMeta {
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

#[tokio::test]
async fn org1_binds_to_dev_tenant_through_registry() {
    let (_guard, pool) = pool().await;
    let reg = registry(&pool);

    // 1. Binding creation through the service (never direct SQL).
    let binding = reg
        .provision(
            &admin(),
            OrganizationId::new(1).unwrap(),
            TenantId::parse(DEV_TENANT).unwrap(),
            dev_authority(),
            "dev binding: BijMantra HQ org 1 to IdP-issued dev tenant.00",
            1_700_000_100,
        )
        .await
        .unwrap();
    assert_eq!(binding.organization_id.get(), 1);
    assert_eq!(binding.tenant_id.as_str(), DEV_TENANT);
    assert_eq!(binding.status, BindingStatus::Provisioned);
    assert!(binding.successor.is_none());

    // 2. Chartered sequence: provision then activate (no shortcut).
    let binding = reg
        .activate(
            &admin(),
            &TenantId::parse(DEV_TENANT).unwrap(),
            "dev activation verified",
            1_700_000_101,
        )
        .await
        .unwrap();
    assert_eq!(binding.status, BindingStatus::Active);

    // 3. History: provision + activate, actor/reason/clock recorded.
    let history = reg
        .history_of(&admin(), &TenantId::parse(DEV_TENANT).unwrap())
        .await
        .unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].transition, Transition::Provision);
    assert_eq!(history[0].prev_status, None);
    assert_eq!(history[1].transition, Transition::Activate);
    assert_eq!(history[1].prev_status, Some(BindingStatus::Provisioned));
    assert!(history.iter().all(|e| e.actor == "actor.admin"));
    assert!(history.iter().all(|e| !e.reason.trim().is_empty()));

    // 4. Bidirectional uniqueness holds after binding.
    assert_eq!(
        reg.provision(
            &admin(),
            OrganizationId::new(1).unwrap(),
            TenantId::parse("tenant.01").unwrap(),
            dev_authority(),
            "t",
            102
        )
        .await
        .unwrap_err(),
        Denial::InvalidInput,
        "org 1 already actively bound"
    );

    // 5. tenant.00 is opaque and external: no org:<id> derivation involved.
    assert!(
        !TenantId::parse(DEV_TENANT)
            .unwrap()
            .as_str()
            .starts_with("org:")
    );

    // 6. Placement feed exposes the bound tenant for provisioning.
    let feed = reg.active_tenants(&admin()).await.unwrap();
    assert_eq!(feed, vec![TenantId::parse(DEV_TENANT).unwrap()]);

    // 7. Readiness: org active + binding active + tenant placed.
    // Placement fact (verified outside this binary): dev tenant_home in every
    // gateway activation maps tenant.00 -> shard.00, and the live seedlot
    // gateway serves tenant.00 reads (HTTP 200 through gate + RLS).
    assert!(
        reg.population_ready(
            &admin(),
            OrganizationId::new(1).unwrap(),
            &TenantId::parse(DEV_TENANT).unwrap(),
            true
        )
        .await
        .unwrap(),
        "org active + binding active + placed => READY"
    );
    assert!(
        !reg.population_ready(
            &admin(),
            OrganizationId::new(1).unwrap(),
            &TenantId::parse(DEV_TENANT).unwrap(),
            false
        )
        .await
        .unwrap(),
        "unplaced => not ready"
    );
}

#[tokio::test]
async fn org2_stays_deferred_with_no_binding() {
    let (_guard, pool) = pool().await;
    let reg = registry(&pool);
    // Org 2 has no binding and needs none: the registry requires nothing
    // per organization up front.
    let none = reg
        .propose_suspension_on_org_deactivated(
            &admin(),
            OrganizationId::new(2).unwrap(),
            "no binding exists",
            100,
        )
        .await
        .unwrap();
    assert!(
        none.is_none(),
        "org 2 deferred: nothing to suspend, nothing to bind"
    );
    assert!(
        !reg.population_ready(
            &admin(),
            OrganizationId::new(2).unwrap(),
            &TenantId::parse(DEV_TENANT).unwrap(),
            true
        )
        .await
        .unwrap(),
        "org 2 is not bound to tenant.00 and must never read as ready"
    );
}

fn test_database() -> TestDatabase {
    match std::env::var("TEST_REGISTRY_DATABASE_URL") {
        Ok(url) => TestDatabase::from_url(url, MARKER),
        Err(_) => panic!("TEST_REGISTRY_DATABASE_URL is required for the registry tests"),
    }
}
