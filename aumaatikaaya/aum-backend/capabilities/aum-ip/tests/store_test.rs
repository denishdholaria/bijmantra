use aum_ip::{InMemoryLicenseStore, LicenseStore, RegisterLicense};

#[tokio::test]
async fn register_and_list() {
    let store = InMemoryLicenseStore::new();
    let x = store
        .register(RegisterLicense {
            variety_name: "V".into(),
            licensee_name: "L".into(),
            license_type: "exclusive".into(),
            territory: vec!["US".into()],
            start_date: "2026-01-01".into(),
            end_date: "2027-01-01".into(),
            royalty_rate_percent: 5.0,
        })
        .await
        .unwrap();
    assert_eq!(x.variety_name, "V");
    assert_eq!(x.status, "draft");
    assert_eq!(store.list().await.unwrap().len(), 1);
}

#[tokio::test]
async fn register_requires_variety_name() {
    let store = InMemoryLicenseStore::new();
    let res = store
        .register(RegisterLicense {
            variety_name: "".into(),
            licensee_name: "L".into(),
            license_type: "exclusive".into(),
            territory: vec![],
            start_date: "2026-01-01".into(),
            end_date: "2027-01-01".into(),
            royalty_rate_percent: 5.0,
        })
        .await;
    assert!(res.is_err());
}

#[tokio::test]
async fn activate_and_terminate() {
    let store = InMemoryLicenseStore::new();
    let x = store
        .register(RegisterLicense {
            variety_name: "V".into(),
            licensee_name: "L".into(),
            license_type: "exclusive".into(),
            territory: vec![],
            start_date: "2026-01-01".into(),
            end_date: "2027-01-01".into(),
            royalty_rate_percent: 5.0,
        })
        .await
        .unwrap();
    let a = store.activate(x.id).await.unwrap();
    assert_eq!(a.status, "active");
    let t = store.terminate(x.id, "expired".into()).await.unwrap();
    assert_eq!(t.status, "terminated");
}

#[tokio::test]
async fn revoke() {
    let store = InMemoryLicenseStore::new();
    let x = store
        .register(RegisterLicense {
            variety_name: "V".into(),
            licensee_name: "L".into(),
            license_type: "exclusive".into(),
            territory: vec![],
            start_date: "2026-01-01".into(),
            end_date: "2027-01-01".into(),
            royalty_rate_percent: 5.0,
        })
        .await
        .unwrap();
    let r = store.revoke(x.id, "breach".into()).await.unwrap();
    assert_eq!(r.status, "revoked");
}

#[tokio::test]
async fn delete() {
    let store = InMemoryLicenseStore::new();
    let x = store
        .register(RegisterLicense {
            variety_name: "V".into(),
            licensee_name: "L".into(),
            license_type: "exclusive".into(),
            territory: vec![],
            start_date: "2026-01-01".into(),
            end_date: "2027-01-01".into(),
            royalty_rate_percent: 5.0,
        })
        .await
        .unwrap();
    store.delete(x.id).await.unwrap();
    assert_eq!(store.list().await.unwrap().len(), 0);
}
