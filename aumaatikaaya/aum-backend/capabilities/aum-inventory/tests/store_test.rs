use aum_inventory::{InMemoryItemStore, ItemStore, RegisterItem};

#[tokio::test]
async fn register_and_list() {
    let store = InMemoryItemStore::new();
    let x = store
        .register(RegisterItem {
            name: "x".into(),
            quantity: 10,
            unit: "kg".into(),
            location: Some("vault-1".into()),
            status: "available".into(),
        })
        .await
        .unwrap();
    assert_eq!(x.name, "x");
    assert_eq!(x.quantity, 10);
    assert_eq!(store.list().await.unwrap().len(), 1);
}

#[tokio::test]
async fn register_requires_name() {
    let store = InMemoryItemStore::new();
    let res = store
        .register(RegisterItem {
            name: "".into(),
            quantity: 0,
            unit: "".into(),
            location: None,
            status: "available".into(),
        })
        .await;
    assert!(res.is_err());
}

#[tokio::test]
async fn update_existing() {
    let store = InMemoryItemStore::new();
    let x = store
        .register(RegisterItem {
            name: "x".into(),
            quantity: 10,
            unit: "kg".into(),
            location: None,
            status: "available".into(),
        })
        .await
        .unwrap();
    let y = store
        .update(
            x.id,
            RegisterItem {
                name: "y".into(),
                quantity: 5,
                unit: "g".into(),
                location: None,
                status: "reserved".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(y.name, "y");
    assert_eq!(y.quantity, 5);
}

#[tokio::test]
async fn update_missing_returns_not_found() {
    let store = InMemoryItemStore::new();
    let res = store
        .update(
            uuid::Uuid::now_v7(),
            RegisterItem {
                name: "y".into(),
                quantity: 0,
                unit: "".into(),
                location: None,
                status: "available".into(),
            },
        )
        .await;
    assert!(matches!(res, Err(aum_contracts::ContractError::NotFound)));
}

#[tokio::test]
async fn delete_existing() {
    let store = InMemoryItemStore::new();
    let x = store
        .register(RegisterItem {
            name: "x".into(),
            quantity: 0,
            unit: "".into(),
            location: None,
            status: "available".into(),
        })
        .await
        .unwrap();
    store.delete(x.id).await.unwrap();
    assert_eq!(store.list().await.unwrap().len(), 0);
}

#[tokio::test]
async fn delete_missing_returns_not_found() {
    let store = InMemoryItemStore::new();
    let res = store.delete(uuid::Uuid::now_v7()).await;
    assert!(matches!(res, Err(aum_contracts::ContractError::NotFound)));
}

#[tokio::test]
async fn list_paginated() {
    let store = InMemoryItemStore::new();
    for i in 0..5 {
        store
            .register(RegisterItem {
                name: format!("item{}", i),
                quantity: 0,
                unit: "".into(),
                location: None,
                status: "available".into(),
            })
            .await
            .unwrap();
    }
    let page = store.list_paginated(2, 1).await.unwrap();
    assert_eq!(page.len(), 2);
    let total = store.count().await.unwrap();
    assert_eq!(total, 5);
}
