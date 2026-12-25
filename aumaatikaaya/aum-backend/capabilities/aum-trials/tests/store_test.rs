use aum_contracts::{RegisterTrial, TrialStore, UpdateTrial};
use aum_trials::InMemoryTrialStore;
use uuid::Uuid;

#[tokio::test]
async fn register_and_list() {
    let store = InMemoryTrialStore::new();
    let x = store
        .register(
            uuid::Uuid::nil(),
            RegisterTrial {
                name: "x".into(),
                study_id: None,
                ..RegisterTrial::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(x.name, "x");
    assert_eq!(store.list(uuid::Uuid::nil()).await.unwrap().len(), 1);
}

#[tokio::test]
async fn register_requires_name() {
    let store = InMemoryTrialStore::new();
    let res = store
        .register(
            uuid::Uuid::nil(),
            RegisterTrial {
                name: "".into(),
                study_id: None,
                ..RegisterTrial::default()
            },
        )
        .await;
    assert!(res.is_err());
}

#[tokio::test]
async fn update_existing() {
    let store = InMemoryTrialStore::new();
    let x = store
        .register(
            uuid::Uuid::nil(),
            RegisterTrial {
                name: "x".into(),
                study_id: None,
                ..RegisterTrial::default()
            },
        )
        .await
        .unwrap();
    let y = store
        .update(
            uuid::Uuid::nil(),
            x.id,
            UpdateTrial {
                name: "y".into(),
                study_id: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(y.name, "y");
}

#[tokio::test]
async fn update_missing_returns_not_found() {
    let store = InMemoryTrialStore::new();
    let res = store
        .update(
            uuid::Uuid::nil(),
            Uuid::now_v7(),
            UpdateTrial {
                name: "y".into(),
                study_id: None,
            },
        )
        .await;
    assert!(matches!(res, Err(aum_contracts::ContractError::NotFound)));
}

#[tokio::test]
async fn delete_existing() {
    let store = InMemoryTrialStore::new();
    let x = store
        .register(
            uuid::Uuid::nil(),
            RegisterTrial {
                name: "x".into(),
                study_id: None,
                ..RegisterTrial::default()
            },
        )
        .await
        .unwrap();
    store.delete(uuid::Uuid::nil(), x.id).await.unwrap();
    assert_eq!(store.list(uuid::Uuid::nil()).await.unwrap().len(), 0);
}

#[tokio::test]
async fn delete_missing_returns_not_found() {
    let store = InMemoryTrialStore::new();
    let res = store.delete(uuid::Uuid::nil(), Uuid::now_v7()).await;
    assert!(matches!(res, Err(aum_contracts::ContractError::NotFound)));
}
