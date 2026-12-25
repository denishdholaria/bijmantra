use aum_contracts::{CrossingProjectStore, GermplasmStore, RegisterAccession};
use aum_germplasm::InMemoryGermplasmStore;

#[tokio::test]
async fn register_and_list() {
    let store = InMemoryGermplasmStore::new();
    let tenant = uuid::Uuid::now_v7();
    let acc = store
        .register(
            tenant,
            RegisterAccession {
                number: "A1".into(),
                name: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(acc.number, "A1");
    assert_eq!(acc.tenant_id, tenant);
    let list = store.list().await.unwrap();
    assert_eq!(list.len(), 1);
}

#[tokio::test]
async fn tenant_isolation_at_store_level() {
    let store = InMemoryGermplasmStore::new();
    let t1 = uuid::Uuid::now_v7();
    let t2 = uuid::Uuid::now_v7();
    store
        .register(
            t1,
            RegisterAccession {
                number: "A1".into(),
                name: None,
            },
        )
        .await
        .unwrap();
    store
        .register(
            t2,
            RegisterAccession {
                number: "A2".into(),
                name: None,
            },
        )
        .await
        .unwrap();
    let l1 = store.list_paginated(t1, 50, 0).await.unwrap();
    let l2 = store.list_paginated(t2, 50, 0).await.unwrap();
    assert_eq!(l1.len(), 1);
    assert_eq!(l2.len(), 1);
    assert_eq!(l1[0].number, "A1");
    assert_eq!(l2[0].number, "A2");
    let other_id = l2[0].id;
    assert!(store.get(t1, other_id).await.is_err());
}

// --- In-memory referential validation tests ---

#[tokio::test]
async fn inmem_seedlot_invalid_accession_rejected() {
    use aum_contracts::SeedLotStore;
    use aum_germplasm::{InMemorySeedLotStore, RegisterSeedLot};
    use std::sync::Arc;
    let germ = Arc::new(InMemoryGermplasmStore::new());
    let tenant = uuid::Uuid::now_v7();
    let acc = germ
        .register(
            tenant,
            RegisterAccession {
                number: "A1".into(),
                name: None,
            },
        )
        .await
        .unwrap();
    let store = InMemorySeedLotStore::new_with_store(germ.clone());
    // valid
    let ok = store
        .register(
            tenant,
            RegisterSeedLot {
                lot_number: "L1".into(),
                accession_id: Some(acc.id),
                quantity: 1,
            },
        )
        .await;
    assert!(ok.is_ok());
    // invalid (nonexistent accession)
    let bad = store
        .register(
            tenant,
            RegisterSeedLot {
                lot_number: "L2".into(),
                accession_id: Some(uuid::Uuid::now_v7()),
                quantity: 1,
            },
        )
        .await;
    assert!(bad.is_err());
    // cross-tenant: accession from another tenant
    let other_tenant = uuid::Uuid::now_v7();
    let other_acc = germ
        .register(
            other_tenant,
            RegisterAccession {
                number: "A2".into(),
                name: None,
            },
        )
        .await
        .unwrap();
    let cross = store
        .register(
            tenant,
            RegisterSeedLot {
                lot_number: "L3".into(),
                accession_id: Some(other_acc.id),
                quantity: 1,
            },
        )
        .await;
    assert!(cross.is_err());
    // null accepted
    let null_ok = store
        .register(
            tenant,
            RegisterSeedLot {
                lot_number: "L4".into(),
                accession_id: None,
                quantity: 1,
            },
        )
        .await;
    assert!(null_ok.is_ok());
}

#[tokio::test]
async fn inmem_gpcross_invalid_parent_rejected() {
    use aum_contracts::GPCrossStore;
    use aum_germplasm::{InMemoryGPCrossStore, RegisterGPCross};
    use std::sync::Arc;
    let germ = Arc::new(InMemoryGermplasmStore::new());
    let tenant = uuid::Uuid::now_v7();
    let acc = germ
        .register(
            tenant,
            RegisterAccession {
                number: "A1".into(),
                name: None,
            },
        )
        .await
        .unwrap();
    let store = InMemoryGPCrossStore::new_with_store(germ.clone());
    let ok = store
        .register(
            tenant,
            RegisterGPCross {
                name: "C1".into(),
                parent1_id: Some(acc.id),
                parent2_id: None,
            },
        )
        .await;
    assert!(ok.is_ok());
    let bad = store
        .register(
            tenant,
            RegisterGPCross {
                name: "C2".into(),
                parent1_id: Some(uuid::Uuid::now_v7()),
                parent2_id: None,
            },
        )
        .await;
    assert!(bad.is_err());
}

#[tokio::test]
async fn inmem_pedigree_invalid_refs_rejected() {
    use aum_contracts::PedigreeStore;
    use aum_germplasm::{InMemoryPedigreeStore, RegisterPedigree};
    use std::sync::Arc;
    let germ = Arc::new(InMemoryGermplasmStore::new());
    let tenant = uuid::Uuid::now_v7();
    let acc = germ
        .register(
            tenant,
            RegisterAccession {
                number: "A1".into(),
                name: None,
            },
        )
        .await
        .unwrap();
    let store = InMemoryPedigreeStore::new_with_store(germ.clone());
    // invalid focal
    let bad = store
        .register(
            tenant,
            RegisterPedigree {
                germplasm_id: uuid::Uuid::now_v7(),
                parent1_id: None,
                parent2_id: None,
            },
        )
        .await;
    assert!(bad.is_err());
    // valid focal, invalid parent
    let badp = store
        .register(
            tenant,
            RegisterPedigree {
                germplasm_id: acc.id,
                parent1_id: Some(uuid::Uuid::now_v7()),
                parent2_id: None,
            },
        )
        .await;
    assert!(badp.is_err());
    // valid
    let ok = store
        .register(
            tenant,
            RegisterPedigree {
                germplasm_id: acc.id,
                parent1_id: Some(acc.id),
                parent2_id: None,
            },
        )
        .await;
    assert!(ok.is_ok());
}

#[tokio::test]
async fn inmem_plannedcross_invalid_parent_rejected() {
    use aum_contracts::PlannedCrossStore;
    use aum_germplasm::{InMemoryPlannedCrossStore, RegisterPlannedCross};
    use std::sync::Arc;
    let germ = Arc::new(InMemoryGermplasmStore::new());
    let crossing = Arc::new(aum_germplasm::InMemoryCrossingProjectStore::new());
    // wire crossing project store to a program store? not needed for parent test
    let tenant = uuid::Uuid::now_v7();
    let acc = germ
        .register(
            tenant,
            RegisterAccession {
                number: "A1".into(),
                name: None,
            },
        )
        .await
        .unwrap();
    let cp = crossing
        .register(
            tenant,
            aum_contracts::RegisterCrossingProject {
                name: "CP1".into(),
                program_id: None,
            },
        )
        .await
        .unwrap();
    let store = InMemoryPlannedCrossStore::new_with_stores(crossing.clone(), germ.clone());
    let bad = store
        .register(
            tenant,
            RegisterPlannedCross {
                crossing_project_id: Some(cp.id),
                parent1_id: Some(uuid::Uuid::now_v7()),
                parent2_id: None,
            },
        )
        .await;
    assert!(bad.is_err());
    let ok = store
        .register(
            tenant,
            RegisterPlannedCross {
                crossing_project_id: Some(cp.id),
                parent1_id: Some(acc.id),
                parent2_id: None,
            },
        )
        .await;
    assert!(ok.is_ok());
}
