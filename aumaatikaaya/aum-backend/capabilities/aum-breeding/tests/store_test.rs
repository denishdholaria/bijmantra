use aum_breeding::{CrossStore, InMemoryCrossStore, RegisterCross};
use uuid::Uuid;

#[tokio::test]
async fn register_and_list() {
    let store = InMemoryCrossStore::new();
    let x = store
        .register(RegisterCross {
            female: "F1".into(),
            male: "M1".into(),
            cross_date: None,
            notes: None,
            status: "planned".into(),
        })
        .await
        .unwrap();
    assert_eq!(x.female, "F1");
    assert_eq!(x.male, "M1");
    assert_eq!(store.list().await.unwrap().len(), 1);
}

#[tokio::test]
async fn register_requires_parents() {
    let store = InMemoryCrossStore::new();
    let res = store
        .register(RegisterCross {
            female: "".into(),
            male: "M1".into(),
            cross_date: None,
            notes: None,
            status: "planned".into(),
        })
        .await;
    assert!(res.is_err());
}

#[tokio::test]
async fn get_missing_returns_not_found() {
    let store = InMemoryCrossStore::new();
    let res = store.get(Uuid::now_v7()).await;
    assert!(matches!(res, Err(aum_contracts::ContractError::NotFound)));
}

#[tokio::test]
async fn update_existing() {
    let store = InMemoryCrossStore::new();
    let x = store
        .register(RegisterCross {
            female: "F1".into(),
            male: "M1".into(),
            cross_date: None,
            notes: None,
            status: "planned".into(),
        })
        .await
        .unwrap();
    let y = store
        .update(
            x.id,
            RegisterCross {
                female: "F2".into(),
                male: "M2".into(),
                cross_date: Some("2026-01-01".into()),
                notes: Some("n".into()),
                status: "done".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(y.female, "F2");
    assert_eq!(y.status, "done");
}

#[tokio::test]
async fn update_missing_returns_not_found() {
    let store = InMemoryCrossStore::new();
    let res = store
        .update(
            Uuid::now_v7(),
            RegisterCross {
                female: "F2".into(),
                male: "M2".into(),
                cross_date: None,
                notes: None,
                status: "planned".into(),
            },
        )
        .await;
    assert!(matches!(res, Err(aum_contracts::ContractError::NotFound)));
}

#[tokio::test]
async fn delete_existing() {
    let store = InMemoryCrossStore::new();
    let x = store
        .register(RegisterCross {
            female: "F1".into(),
            male: "M1".into(),
            cross_date: None,
            notes: None,
            status: "planned".into(),
        })
        .await
        .unwrap();
    store.delete(x.id).await.unwrap();
    assert_eq!(store.list().await.unwrap().len(), 0);
}

#[tokio::test]
async fn delete_missing_returns_not_found() {
    let store = InMemoryCrossStore::new();
    let res = store.delete(Uuid::now_v7()).await;
    assert!(matches!(res, Err(aum_contracts::ContractError::NotFound)));
}
