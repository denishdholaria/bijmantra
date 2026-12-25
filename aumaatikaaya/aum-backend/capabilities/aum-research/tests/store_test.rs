use aum_research::{InMemoryReportStore, RegisterReport, ReportStore};
use uuid::Uuid;

#[tokio::test]
async fn register_and_list() {
    let store = InMemoryReportStore::new();
    let x = store
        .register(RegisterReport {
            name: "R1".into(),
            description: Some("desc".into()),
            category: "cat".into(),
        })
        .await
        .unwrap();
    assert_eq!(x.name, "R1");
    assert_eq!(store.list().await.unwrap().len(), 1);
}

#[tokio::test]
async fn register_requires_name() {
    let store = InMemoryReportStore::new();
    let res = store
        .register(RegisterReport {
            name: "".into(),
            description: None,
            category: "".into(),
        })
        .await;
    assert!(res.is_err());
}

#[tokio::test]
async fn update_existing() {
    let store = InMemoryReportStore::new();
    let x = store
        .register(RegisterReport {
            name: "R1".into(),
            description: None,
            category: "".into(),
        })
        .await
        .unwrap();
    let y = store
        .update(
            x.id,
            RegisterReport {
                name: "R2".into(),
                description: Some("d".into()),
                category: "c".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(y.name, "R2");
}

#[tokio::test]
async fn update_missing_returns_not_found() {
    let store = InMemoryReportStore::new();
    let res = store
        .update(
            Uuid::now_v7(),
            RegisterReport {
                name: "R2".into(),
                description: None,
                category: "".into(),
            },
        )
        .await;
    assert!(matches!(res, Err(aum_contracts::ContractError::NotFound)));
}

#[tokio::test]
async fn delete_existing() {
    let store = InMemoryReportStore::new();
    let x = store
        .register(RegisterReport {
            name: "R1".into(),
            description: None,
            category: "".into(),
        })
        .await
        .unwrap();
    store.delete(x.id).await.unwrap();
    assert_eq!(store.list().await.unwrap().len(), 0);
}

#[tokio::test]
async fn delete_missing_returns_not_found() {
    let store = InMemoryReportStore::new();
    let res = store.delete(Uuid::now_v7()).await;
    assert!(matches!(res, Err(aum_contracts::ContractError::NotFound)));
}
