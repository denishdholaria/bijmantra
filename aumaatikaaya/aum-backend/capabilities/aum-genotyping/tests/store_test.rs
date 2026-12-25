use aum_genotyping::{InMemorySampleStore, RegisterSample, SampleStore};

#[tokio::test]
async fn register_and_list() {
    let store = InMemorySampleStore::new();
    let tenant = uuid::Uuid::now_v7();
    let x = store
        .register(
            tenant,
            RegisterSample {
                name: "S1".into(),
                germplasm_id: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(x.name, "S1");
    assert_eq!(x.tenant_id, tenant);
    assert_eq!(store.list_by_tenant(tenant).await.unwrap().len(), 1);
}

#[tokio::test]
async fn register_requires_name() {
    let store = InMemorySampleStore::new();
    let tenant = uuid::Uuid::now_v7();
    let res = store
        .register(
            tenant,
            RegisterSample {
                name: "".into(),
                germplasm_id: None,
            },
        )
        .await;
    assert!(res.is_err());
}

#[tokio::test]
async fn tenant_isolation() {
    let store = InMemorySampleStore::new();
    let t1 = uuid::Uuid::now_v7();
    let t2 = uuid::Uuid::now_v7();
    store
        .register(
            t1,
            RegisterSample {
                name: "S1".into(),
                germplasm_id: None,
            },
        )
        .await
        .unwrap();
    store
        .register(
            t2,
            RegisterSample {
                name: "S2".into(),
                germplasm_id: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(store.list_by_tenant(t1).await.unwrap().len(), 1);
    assert_eq!(store.list_by_tenant(t2).await.unwrap().len(), 1);
}
