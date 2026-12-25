use aum_regulatory::{
    DusTestStore, InMemoryDusTestStore, RegisterDusCharacteristic, RegisterDusTrial,
};

#[tokio::test]
async fn register_and_list() {
    let store = InMemoryDusTestStore::new();
    let t = store
        .register(RegisterDusTrial {
            variety_name: "V".into(),
            crop: "wheat".into(),
            test_year: 2026,
        })
        .await
        .unwrap();
    assert_eq!(t.variety_name, "V");
    assert_eq!(t.status, "draft");
    assert_eq!(store.list().await.unwrap().len(), 1);
}

#[tokio::test]
async fn register_requires_variety_name() {
    let store = InMemoryDusTestStore::new();
    let res = store
        .register(RegisterDusTrial {
            variety_name: "".into(),
            crop: "wheat".into(),
            test_year: 2026,
        })
        .await;
    assert!(res.is_err());
}

#[tokio::test]
async fn characteristic_roundtrip() {
    let store = InMemoryDusTestStore::new();
    let t = store
        .register(RegisterDusTrial {
            variety_name: "V".into(),
            crop: "wheat".into(),
            test_year: 2026,
        })
        .await
        .unwrap();
    let c = store
        .add_characteristic(
            t.id,
            RegisterDusCharacteristic {
                name: "height".into(),
                value: "tall".into(),
                score: Some(7),
            },
        )
        .await
        .unwrap();
    assert_eq!(c.trial_id, t.id);
    assert_eq!(store.list_characteristics(t.id).await.unwrap().len(), 1);
}

#[tokio::test]
async fn update_status() {
    let store = InMemoryDusTestStore::new();
    let t = store
        .register(RegisterDusTrial {
            variety_name: "V".into(),
            crop: "wheat".into(),
            test_year: 2026,
        })
        .await
        .unwrap();
    let t2 = store.update_status(t.id, "completed".into()).await.unwrap();
    assert_eq!(t2.status, "completed");
}

#[tokio::test]
async fn delete_trial() {
    let store = InMemoryDusTestStore::new();
    let t = store
        .register(RegisterDusTrial {
            variety_name: "V".into(),
            crop: "wheat".into(),
            test_year: 2026,
        })
        .await
        .unwrap();
    store.delete(t.id).await.unwrap();
    assert_eq!(store.list().await.unwrap().len(), 0);
}

#[tokio::test]
async fn delete_characteristic() {
    let store = InMemoryDusTestStore::new();
    let t = store
        .register(RegisterDusTrial {
            variety_name: "V".into(),
            crop: "wheat".into(),
            test_year: 2026,
        })
        .await
        .unwrap();
    let c = store
        .add_characteristic(
            t.id,
            RegisterDusCharacteristic {
                name: "height".into(),
                value: "tall".into(),
                score: None,
            },
        )
        .await
        .unwrap();
    store.delete_characteristic(c.id).await.unwrap();
    assert_eq!(store.list_characteristics(t.id).await.unwrap().len(), 0);
}
