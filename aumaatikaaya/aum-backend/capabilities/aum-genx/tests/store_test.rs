use aum_contracts::{JobStore, RegisterJob};
use aum_genx::InMemoryJobStore;

#[tokio::test]
async fn register_and_list() {
    let store = InMemoryJobStore::new();
    let x = store
        .register(RegisterJob { name: "J1".into() })
        .await
        .unwrap();
    assert_eq!(x.name, "J1");
    assert_eq!(x.status, "queued");
    assert_eq!(store.list().await.unwrap().len(), 1);
}

#[tokio::test]
async fn register_requires_name() {
    let store = InMemoryJobStore::new();
    let res = store.register(RegisterJob { name: "".into() }).await;
    assert!(res.is_err());
}

#[tokio::test]
async fn update_status() {
    let store = InMemoryJobStore::new();
    let x = store
        .register(RegisterJob { name: "J1".into() })
        .await
        .unwrap();
    let y = store.update_status(x.id, "running".into()).await.unwrap();
    assert_eq!(y.status, "running");
}

#[tokio::test]
async fn update_status_missing_returns_not_found() {
    let store = InMemoryJobStore::new();
    let res = store
        .update_status(uuid::Uuid::now_v7(), "running".into())
        .await;
    assert!(matches!(res, Err(aum_contracts::ContractError::NotFound)));
}
