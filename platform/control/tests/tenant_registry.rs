//! Tenant registry integration tests over the in-memory store.
//!
//! No infrastructure: these prove domain rules (binding, lifecycle, history,
//! succession, organization relationship, authorization, concurrency).
//! Durability, constraints, and trigger enforcement are proven against real
//! PostgreSQL in `tenant_registry_postgres.rs`.

use std::sync::Arc;

use bij_control::registry::{
    AuthorityMeta, BindingStatus, MemoryRegistryStore, OrganizationId, OrganizationSource,
    RegistryActor, RegistryStore, StaticOrgSource, TenantRegistry, Transition,
};
use bij_kernel::{ActorId, Denial, TenantId};

const ISSUER: &str = "http://localhost:8084/realms/bijmantra";

fn admin() -> RegistryActor {
    RegistryActor::binding_admin(ActorId::parse("actor.admin").unwrap())
}

fn reader() -> RegistryActor {
    RegistryActor::reader(ActorId::parse("actor.reader").unwrap())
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

fn registry() -> TenantRegistry<MemoryRegistryStore> {
    TenantRegistry::new(MemoryRegistryStore::default(), orgs(), ISSUER.into())
}

fn org(id: i64) -> OrganizationId {
    OrganizationId::new(id).unwrap()
}

fn tenant(id: &str) -> TenantId {
    TenantId::parse(id).unwrap()
}

async fn provisioned_active(
    reg: &TenantRegistry<MemoryRegistryStore>,
    org_id: i64,
    tenant_id: &str,
) {
    reg.provision(
        &admin(),
        org(org_id),
        tenant(tenant_id),
        authority(),
        "test",
        100,
    )
    .await
    .unwrap();
    reg.activate(&admin(), &tenant(tenant_id), "test", 101)
        .await
        .unwrap();
}

// ---- Binding (1-6) ----

#[tokio::test]
async fn t01_create_binding() {
    let reg = registry();
    let b = reg
        .provision(
            &admin(),
            org(1),
            tenant("tenant.00"),
            authority(),
            "org1 hq",
            100,
        )
        .await
        .unwrap();
    assert_eq!(b.status, BindingStatus::Provisioned);
    assert_eq!(b.organization_id, org(1));
    assert!(b.successor.is_none());
    let history = reg
        .history_of(&admin(), &tenant("tenant.00"))
        .await
        .unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].transition, Transition::Provision);
}

#[tokio::test]
async fn t02_reject_unknown_organization() {
    let reg = registry();
    let err = reg
        .provision(
            &admin(),
            org(9),
            tenant("tenant.09"),
            authority(),
            "test",
            100,
        )
        .await
        .unwrap_err();
    assert_eq!(err, Denial::InvalidInput);
}

#[tokio::test]
async fn t03_reject_inactive_organization() {
    let reg = registry();
    let err = reg
        .provision(
            &admin(),
            org(2),
            tenant("tenant.02"),
            authority(),
            "test",
            100,
        )
        .await
        .unwrap_err();
    assert_eq!(err, Denial::InvalidInput);
}

#[tokio::test]
async fn t04_reject_empty_and_derived_tenant() {
    assert_eq!(TenantId::parse("").unwrap_err(), Denial::InvalidInput);
    assert_eq!(TenantId::parse("   ").unwrap_err(), Denial::InvalidInput);
    let reg = registry();
    let err = reg
        .provision(&admin(), org(1), tenant("org:1"), authority(), "test", 100)
        .await
        .unwrap_err();
    assert_eq!(err, Denial::InvalidInput);
    let err = reg
        .provision(
            &admin(),
            org(1),
            tenant("tenant.00"),
            AuthorityMeta {
                issuer: "".into(),
                ..authority()
            },
            "test",
            100,
        )
        .await
        .unwrap_err();
    assert_eq!(err, Denial::InvalidInput);
    let err = reg
        .provision(
            &admin(),
            org(1),
            tenant("tenant.00"),
            AuthorityMeta {
                issuer: "http://evil.example/realms/x".into(),
                ..authority()
            },
            "test",
            100,
        )
        .await
        .unwrap_err();
    assert_eq!(err, Denial::InvalidInput);
}

#[tokio::test]
async fn t05_reject_duplicate_active_organization_binding() {
    let reg = registry();
    provisioned_active(&reg, 1, "tenant.00").await;
    let err = reg
        .provision(
            &admin(),
            org(1),
            tenant("tenant.01"),
            authority(),
            "test",
            102,
        )
        .await
        .unwrap_err();
    assert_eq!(err, Denial::InvalidInput);
}

#[tokio::test]
async fn t06_reject_duplicate_active_tenant_binding() {
    let reg = registry();
    provisioned_active(&reg, 1, "tenant.00").await;
    let err = reg
        .provision(
            &admin(),
            org(3),
            tenant("tenant.00"),
            authority(),
            "test",
            102,
        )
        .await
        .unwrap_err();
    assert_eq!(err, Denial::InvalidInput);
}

// ---- Lifecycle (7-12) ----

#[tokio::test]
async fn t07_provisioned_to_active() {
    let reg = registry();
    reg.provision(&admin(), org(1), tenant("tenant.00"), authority(), "t", 100)
        .await
        .unwrap();
    let b = reg
        .activate(&admin(), &tenant("tenant.00"), "t", 101)
        .await
        .unwrap();
    assert_eq!(b.status, BindingStatus::Active);
}

#[tokio::test]
async fn t08_active_to_suspended() {
    let reg = registry();
    provisioned_active(&reg, 1, "tenant.00").await;
    let b = reg
        .suspend(&admin(), &tenant("tenant.00"), "t", 102)
        .await
        .unwrap();
    assert_eq!(b.status, BindingStatus::Suspended);
}

#[tokio::test]
async fn t09_suspended_to_active() {
    let reg = registry();
    provisioned_active(&reg, 1, "tenant.00").await;
    reg.suspend(&admin(), &tenant("tenant.00"), "t", 102)
        .await
        .unwrap();
    let b = reg
        .reactivate(&admin(), &tenant("tenant.00"), "t", 103)
        .await
        .unwrap();
    assert_eq!(b.status, BindingStatus::Active);
}

#[tokio::test]
async fn t10_active_to_retired() {
    let reg = registry();
    provisioned_active(&reg, 1, "tenant.00").await;
    let b = reg
        .retire(&admin(), &tenant("tenant.00"), "t", 102)
        .await
        .unwrap();
    assert_eq!(b.status, BindingStatus::Retired);
}

#[tokio::test]
async fn t11_reject_retired_to_active() {
    let reg = registry();
    provisioned_active(&reg, 1, "tenant.00").await;
    reg.retire(&admin(), &tenant("tenant.00"), "t", 102)
        .await
        .unwrap();
    for op in [
        reg.activate(&admin(), &tenant("tenant.00"), "t", 103).await,
        reg.suspend(&admin(), &tenant("tenant.00"), "t", 103).await,
        reg.reactivate(&admin(), &tenant("tenant.00"), "t", 103)
            .await,
        reg.retire(&admin(), &tenant("tenant.00"), "t", 103).await,
    ] {
        assert_eq!(op.unwrap_err(), Denial::InvalidInput);
    }
}

#[tokio::test]
async fn t12_reject_invalid_transitions() {
    let reg = registry();
    reg.provision(&admin(), org(1), tenant("tenant.00"), authority(), "t", 100)
        .await
        .unwrap();
    // Provisioned can only activate.
    assert_eq!(
        reg.suspend(&admin(), &tenant("tenant.00"), "t", 101)
            .await
            .unwrap_err(),
        Denial::InvalidInput
    );
    assert_eq!(
        reg.retire(&admin(), &tenant("tenant.00"), "t", 101)
            .await
            .unwrap_err(),
        Denial::InvalidInput
    );
    assert_eq!(
        reg.reactivate(&admin(), &tenant("tenant.00"), "t", 101)
            .await
            .unwrap_err(),
        Denial::InvalidInput
    );
    // Unknown tenant.
    assert_eq!(
        reg.activate(&admin(), &tenant("tenant.99"), "t", 101)
            .await
            .unwrap_err(),
        Denial::InvalidInput
    );
    // Empty reason.
    assert_eq!(
        reg.activate(&admin(), &tenant("tenant.00"), "   ", 101)
            .await
            .unwrap_err(),
        Denial::InvalidInput
    );
}

// ---- History (13-15) ----

#[tokio::test]
async fn t13_every_transition_creates_history() {
    let reg = registry();
    reg.provision(&admin(), org(1), tenant("tenant.00"), authority(), "t", 100)
        .await
        .unwrap();
    reg.activate(&admin(), &tenant("tenant.00"), "t", 101)
        .await
        .unwrap();
    reg.suspend(&admin(), &tenant("tenant.00"), "t", 102)
        .await
        .unwrap();
    let history = reg
        .history_of(&admin(), &tenant("tenant.00"))
        .await
        .unwrap();
    assert_eq!(history.len(), 3);
    assert!(history.windows(2).all(|w| w[0].id < w[1].id));
    assert_eq!(history[2].prev_status, Some(BindingStatus::Active));
    assert_eq!(history[2].new_status, BindingStatus::Suspended);
}

#[tokio::test]
async fn t14_history_reads_do_not_mutate_store() {
    let reg = registry();
    provisioned_active(&reg, 1, "tenant.00").await;
    let mut history = reg
        .history_of(&admin(), &tenant("tenant.00"))
        .await
        .unwrap();
    let stolen = history.pop().unwrap();
    history.clear();
    history.push(stolen.clone());
    history.push(stolen);
    let again = reg
        .history_of(&admin(), &tenant("tenant.00"))
        .await
        .unwrap();
    assert_eq!(
        again.len(),
        2,
        "returned vecs are clones, not store handles"
    );
}

#[tokio::test]
async fn t15_history_reconstructs_prior_ownership() {
    let reg = registry();
    provisioned_active(&reg, 1, "tenant.00").await;
    reg.suspend(&admin(), &tenant("tenant.00"), "t", 102)
        .await
        .unwrap();
    reg.reactivate(&admin(), &tenant("tenant.00"), "t", 103)
        .await
        .unwrap();
    reg.retire(&admin(), &tenant("tenant.00"), "t", 104)
        .await
        .unwrap();
    let history = reg
        .history_of(&admin(), &tenant("tenant.00"))
        .await
        .unwrap();
    let seq: Vec<(Transition, Option<BindingStatus>, BindingStatus)> = history
        .iter()
        .map(|e| (e.transition, e.prev_status, e.new_status))
        .collect();
    use BindingStatus::*;
    use Transition::*;
    assert_eq!(
        seq,
        vec![
            (Provision, None, Provisioned),
            (Activate, Some(Provisioned), Active),
            (Suspend, Some(Active), Suspended),
            (Reactivate, Some(Suspended), Active),
            (Retire, Some(Active), Retired),
        ]
    );
}

// ---- Succession (16-20) ----

#[tokio::test]
async fn t16_replace_with_new_idp_tenant() {
    let reg = registry();
    provisioned_active(&reg, 1, "tenant.00").await;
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
    assert_eq!(next.status, BindingStatus::Provisioned);
    assert_eq!(next.organization_id, org(1));
}

#[tokio::test]
async fn t17_old_tenant_retired_and_visible() {
    let reg = registry();
    provisioned_active(&reg, 1, "tenant.00").await;
    reg.replace(
        &admin(),
        &tenant("tenant.00"),
        tenant("tenant.01"),
        authority(),
        "t",
        102,
    )
    .await
    .unwrap();
    let old = reg
        .binding_of(&admin(), &tenant("tenant.00"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(old.status, BindingStatus::Retired);
    assert_eq!(
        old.organization_id,
        org(1),
        "history keeps the original org"
    );
}

#[tokio::test]
async fn t18_successor_relationship_recorded() {
    let reg = registry();
    provisioned_active(&reg, 1, "tenant.00").await;
    reg.replace(
        &admin(),
        &tenant("tenant.00"),
        tenant("tenant.01"),
        authority(),
        "t",
        102,
    )
    .await
    .unwrap();
    let old = reg
        .binding_of(&admin(), &tenant("tenant.00"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(old.successor, Some(tenant("tenant.01")));
    let history = reg
        .history_of(&admin(), &tenant("tenant.00"))
        .await
        .unwrap();
    let replace = history
        .iter()
        .find(|e| e.transition == Transition::Replace)
        .unwrap();
    assert_eq!(replace.successor, Some(tenant("tenant.01")));
    assert_eq!(replace.prev_status, Some(BindingStatus::Active));
}

#[tokio::test]
async fn t19_reusing_retired_tenant_rejected() {
    let reg = registry();
    provisioned_active(&reg, 1, "tenant.00").await;
    reg.retire(&admin(), &tenant("tenant.00"), "t", 102)
        .await
        .unwrap();
    let err = reg
        .provision(&admin(), org(1), tenant("tenant.00"), authority(), "t", 103)
        .await
        .unwrap_err();
    assert_eq!(err, Denial::InvalidInput);
    // Retired strings are dead even as succession targets.
    provisioned_active(&reg, 3, "tenant.03").await;
    let err = reg
        .replace(
            &admin(),
            &tenant("tenant.03"),
            tenant("tenant.00"),
            authority(),
            "t",
            104,
        )
        .await
        .unwrap_err();
    assert_eq!(err, Denial::InvalidInput);
}

#[tokio::test]
async fn t20_succession_conflict_rejected() {
    let reg = registry();
    provisioned_active(&reg, 1, "tenant.00").await;
    provisioned_active(&reg, 3, "tenant.03").await;
    // Successor already bound elsewhere.
    let err = reg
        .replace(
            &admin(),
            &tenant("tenant.00"),
            tenant("tenant.03"),
            authority(),
            "t",
            102,
        )
        .await
        .unwrap_err();
    assert_eq!(err, Denial::InvalidInput);
    // Self-replacement.
    let err = reg
        .replace(
            &admin(),
            &tenant("tenant.00"),
            tenant("tenant.00"),
            authority(),
            "t",
            102,
        )
        .await
        .unwrap_err();
    assert_eq!(err, Denial::InvalidInput);
    // Replace from a non-active binding.
    reg.suspend(&admin(), &tenant("tenant.03"), "t", 103)
        .await
        .unwrap();
    reg.retire(&admin(), &tenant("tenant.03"), "t", 104)
        .await
        .unwrap();
    let err = reg
        .replace(
            &admin(),
            &tenant("tenant.03"),
            tenant("tenant.04"),
            authority(),
            "t",
            105,
        )
        .await
        .unwrap_err();
    assert_eq!(err, Denial::InvalidInput);
}

// ---- Organization relationship (21-23) ----

#[tokio::test]
async fn t21_rename_note_leaves_identity_untouched() {
    let reg = registry();
    provisioned_active(&reg, 1, "tenant.00").await;
    let before = reg
        .binding_of(&admin(), &tenant("tenant.00"))
        .await
        .unwrap()
        .unwrap();
    reg.correct(
        &admin(),
        &tenant("tenant.00"),
        "org renamed HQ to HQ-Prime",
        102,
    )
    .await
    .unwrap();
    let after = reg
        .binding_of(&admin(), &tenant("tenant.00"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(before, after, "a rename note changes history only");
    let history = reg
        .history_of(&admin(), &tenant("tenant.00"))
        .await
        .unwrap();
    assert_eq!(history.len(), 3);
    assert_eq!(history[2].transition, Transition::Correct);
}

#[tokio::test]
async fn t22_org_deactivation_proposes_but_never_performs() {
    let reg = registry();
    provisioned_active(&reg, 1, "tenant.00").await;
    let proposed = reg
        .propose_suspension_on_org_deactivated(
            &admin(),
            org(1),
            "org deactivated; suspension proposed",
            102,
        )
        .await
        .unwrap()
        .expect("active binding exists");
    assert_eq!(
        proposed.status,
        BindingStatus::Active,
        "proposal changes nothing"
    );
    let live = reg
        .binding_of(&admin(), &tenant("tenant.00"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(live.status, BindingStatus::Active);
    // Operator confirms explicitly.
    let suspended = reg
        .suspend(&admin(), &tenant("tenant.00"), "confirmed", 103)
        .await
        .unwrap();
    assert_eq!(suspended.status, BindingStatus::Suspended);
    // No active binding: proposal is a no-op returning None.
    let none = reg
        .propose_suspension_on_org_deactivated(&admin(), org(3), "nothing bound", 104)
        .await
        .unwrap();
    assert!(none.is_none());
}

#[tokio::test]
async fn t23_history_preserves_original_organization() {
    let reg = registry();
    provisioned_active(&reg, 1, "tenant.00").await;
    reg.replace(
        &admin(),
        &tenant("tenant.00"),
        tenant("tenant.01"),
        authority(),
        "t",
        102,
    )
    .await
    .unwrap();
    let old = reg
        .binding_of(&admin(), &tenant("tenant.00"))
        .await
        .unwrap()
        .unwrap();
    let next = reg
        .binding_of(&admin(), &tenant("tenant.01"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(old.organization_id, org(1));
    assert_eq!(next.organization_id, org(1));
    assert!(
        !reg.history_of(&admin(), &tenant("tenant.00"))
            .await
            .unwrap()
            .is_empty()
    );
}

// ---- Security (24-25) ----

#[tokio::test]
async fn t24_unauthorized_administration_rejected() {
    let reg = registry();
    let r = reader();
    assert_eq!(
        reg.provision(&r, org(1), tenant("tenant.00"), authority(), "t", 100)
            .await
            .unwrap_err(),
        Denial::Unauthorized
    );
    assert_eq!(
        reg.activate(&r, &tenant("tenant.00"), "t", 101)
            .await
            .unwrap_err(),
        Denial::Unauthorized
    );
    assert_eq!(
        reg.binding_of(&r, &tenant("tenant.00")).await.unwrap_err(),
        Denial::Unauthorized
    );
    assert_eq!(
        reg.history_of(&r, &tenant("tenant.00")).await.unwrap_err(),
        Denial::Unauthorized
    );
    assert_eq!(
        reg.active_tenants(&r).await.unwrap_err(),
        Denial::Unauthorized
    );
    assert_eq!(
        reg.population_ready(&r, org(1), &tenant("tenant.00"), true)
            .await
            .unwrap_err(),
        Denial::Unauthorized
    );
}

#[tokio::test]
async fn t25_cross_organization_conflict_rejected() {
    let reg = registry();
    provisioned_active(&reg, 1, "tenant.00").await;
    // Same tenant, second org.
    assert_eq!(
        reg.provision(&admin(), org(3), tenant("tenant.00"), authority(), "t", 102)
            .await
            .unwrap_err(),
        Denial::InvalidInput
    );
    // Same org, second tenant.
    assert_eq!(
        reg.provision(&admin(), org(1), tenant("tenant.01"), authority(), "t", 102)
            .await
            .unwrap_err(),
        Denial::InvalidInput
    );
}

// ---- Population readiness + feed ----

#[tokio::test]
async fn population_ready_requires_org_binding_and_placement() {
    let reg = registry();
    provisioned_active(&reg, 1, "tenant.00").await;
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
    assert!(
        !reg.population_ready(&admin(), org(3), &tenant("tenant.00"), true)
            .await
            .unwrap()
    );
    assert!(
        !reg.population_ready(&admin(), org(1), &tenant("tenant.99"), true)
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
    let feed = reg.active_tenants(&admin()).await.unwrap();
    assert!(
        feed.is_empty(),
        "suspended tenant leaves the placement feed"
    );
}

// ---- Concurrency (27) ----

#[tokio::test]
async fn t27_concurrent_activations_yield_exactly_one_active() {
    use tokio::sync::Barrier;
    let reg = Arc::new(registry());
    for i in 0..8u32 {
        reg.provision(
            &admin(),
            org(1),
            tenant(&format!("tenant.c{i}")),
            authority(),
            "race",
            100,
        )
        .await
        .unwrap();
    }
    let barrier = Arc::new(Barrier::new(8));
    let mut handles = Vec::new();
    for i in 0..8u32 {
        let (reg, barrier) = (Arc::clone(&reg), Arc::clone(&barrier));
        handles.push(tokio::spawn(async move {
            barrier.wait().await;
            reg.activate(&admin(), &tenant(&format!("tenant.c{i}")), "race", 101)
                .await
                .is_ok()
        }));
    }
    let mut wins = 0;
    for h in handles {
        if h.await.unwrap() {
            wins += 1;
        }
    }
    assert_eq!(wins, 1, "exactly one activation survives the race");
    let active = reg.store().active_binding_for_org(&org(1)).await.unwrap();
    assert!(active.is_some());
    assert_eq!(reg.store().active_tenants().await.unwrap().len(), 1);
}
