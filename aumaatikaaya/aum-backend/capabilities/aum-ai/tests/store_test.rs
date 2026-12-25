use aum_ai::{InMemoryModelStore, ModelStore, RegisterModel};
use uuid::Uuid;

#[tokio::test]
async fn register_and_list() {
    let store = InMemoryModelStore::new();
    let x = store
        .register(RegisterModel {
            name: "M1".into(),
            provider: "openai".into(),
            version: "1.0".into(),
            description: Some("d".into()),
        })
        .await
        .unwrap();
    assert_eq!(x.name, "M1");
    assert_eq!(store.list().await.unwrap().len(), 1);
}

#[tokio::test]
async fn register_requires_name() {
    let store = InMemoryModelStore::new();
    let res = store
        .register(RegisterModel {
            name: "".into(),
            provider: "".into(),
            version: "".into(),
            description: None,
        })
        .await;
    assert!(res.is_err());
}

#[tokio::test]
async fn update_existing() {
    let store = InMemoryModelStore::new();
    let x = store
        .register(RegisterModel {
            name: "M1".into(),
            provider: "openai".into(),
            version: "1.0".into(),
            description: None,
        })
        .await
        .unwrap();
    let y = store
        .update(
            x.id,
            RegisterModel {
                name: "M2".into(),
                provider: "anthropic".into(),
                version: "2.0".into(),
                description: Some("d".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(y.name, "M2");
}

#[tokio::test]
async fn update_missing_returns_not_found() {
    let store = InMemoryModelStore::new();
    let res = store
        .update(
            Uuid::now_v7(),
            RegisterModel {
                name: "M2".into(),
                provider: "".into(),
                version: "".into(),
                description: None,
            },
        )
        .await;
    assert!(matches!(res, Err(aum_contracts::ContractError::NotFound)));
}

#[tokio::test]
async fn delete_existing() {
    let store = InMemoryModelStore::new();
    let x = store
        .register(RegisterModel {
            name: "M1".into(),
            provider: "".into(),
            version: "".into(),
            description: None,
        })
        .await
        .unwrap();
    store.delete(x.id).await.unwrap();
    assert_eq!(store.list().await.unwrap().len(), 0);
}

#[tokio::test]
async fn delete_missing_returns_not_found() {
    let store = InMemoryModelStore::new();
    let res = store.delete(Uuid::now_v7()).await;
    assert!(matches!(res, Err(aum_contracts::ContractError::NotFound)));
}
