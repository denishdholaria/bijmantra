use aum_data::{
    ConsentStore, InMemoryConsentStore, InMemoryRecordStore, RecordStore, RegisterConsent,
    RegisterRecord,
};
use uuid::Uuid;

#[tokio::test]
async fn register_and_list() {
    let store = InMemoryRecordStore::new();
    let x = store
        .register(RegisterRecord { name: "x".into() })
        .await
        .unwrap();
    assert_eq!(x.name, "x");
    assert_eq!(store.list().await.unwrap().len(), 1);
}

#[tokio::test]
async fn consent_store_scopes_records_to_tenant() {
    let store = InMemoryConsentStore::new();
    let tenant_a = Uuid::now_v7();
    let tenant_b = Uuid::now_v7();
    store
        .grant(
            tenant_a,
            RegisterConsent {
                scope: "records".into(),
                granted: true,
            },
        )
        .await
        .unwrap();
    store
        .grant(
            tenant_b,
            RegisterConsent {
                scope: "records".into(),
                granted: false,
            },
        )
        .await
        .unwrap();

    let consents = store.list(tenant_a).await.unwrap();
    assert_eq!(consents.len(), 1);
    assert_eq!(consents[0].tenant_id, tenant_a);
    assert!(store.list(Uuid::now_v7()).await.unwrap().is_empty());
}
