use aum_field::{FieldStore, InMemoryFieldStore, RegisterField};
use uuid::Uuid;

#[tokio::test]
async fn register_and_list() {
    let store = InMemoryFieldStore::new();
    let x = store
        .register(RegisterField {
            name: "F1".into(),
            location_id: None,
        })
        .await
        .unwrap();
    assert_eq!(x.name, "F1");
    assert_eq!(store.list().await.unwrap().len(), 1);
}

#[tokio::test]
async fn register_requires_name() {
    let store = InMemoryFieldStore::new();
    let res = store
        .register(RegisterField {
            name: "".into(),
            location_id: None,
        })
        .await;
    assert!(res.is_err());
}

#[tokio::test]
async fn update_existing() {
    let store = InMemoryFieldStore::new();
    let x = store
        .register(RegisterField {
            name: "F1".into(),
            location_id: None,
        })
        .await
        .unwrap();
    let y = store
        .update(
            x.id,
            RegisterField {
                name: "F2".into(),
                location_id: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(y.name, "F2");
}

#[tokio::test]
async fn update_missing_returns_not_found() {
    let store = InMemoryFieldStore::new();
    let res = store
        .update(
            Uuid::now_v7(),
            RegisterField {
                name: "F2".into(),
                location_id: None,
            },
        )
        .await;
    assert!(matches!(res, Err(aum_contracts::ContractError::NotFound)));
}

#[tokio::test]
async fn delete_existing() {
    let store = InMemoryFieldStore::new();
    let x = store
        .register(RegisterField {
            name: "F1".into(),
            location_id: None,
        })
        .await
        .unwrap();
    store.delete(x.id).await.unwrap();
    assert_eq!(store.list().await.unwrap().len(), 0);
}

#[tokio::test]
async fn delete_missing_returns_not_found() {
    let store = InMemoryFieldStore::new();
    let res = store.delete(Uuid::now_v7()).await;
    assert!(matches!(res, Err(aum_contracts::ContractError::NotFound)));
}
