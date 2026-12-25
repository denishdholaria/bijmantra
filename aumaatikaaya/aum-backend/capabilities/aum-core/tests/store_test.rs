use aum_contracts::{ProgramStore, RegisterProgram};
use aum_core::InMemoryProgramStore;
use uuid::Uuid;

#[tokio::test]
async fn register_and_list() {
    let store = InMemoryProgramStore::new();
    let tenant = Uuid::now_v7();
    let p = store
        .register(
            tenant,
            RegisterProgram {
                name: "P1".into(),
                crop: Some("rice".into()),
                ..RegisterProgram::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(p.name, "P1");
    assert_eq!(store.list(tenant).await.unwrap().len(), 1);
    assert!(store.list(Uuid::now_v7()).await.unwrap().is_empty());
}

#[tokio::test]
async fn study_register_list() {
    use aum_contracts::{RegisterStudy, StudyStore};
    use aum_core::InMemoryStudyStore;
    let store = InMemoryStudyStore::new();
    let tenant = Uuid::now_v7();
    let s = store
        .register(
            tenant,
            RegisterStudy {
                name: "S1".into(),
                program_id: None,
                ..RegisterStudy::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(s.name, "S1");
    assert_eq!(store.list(tenant).await.unwrap().len(), 1);
}

#[tokio::test]
async fn location_register_list() {
    use aum_contracts::{LocationStore, RegisterLocation};
    use aum_core::InMemoryLocationStore;
    let store = InMemoryLocationStore::new();
    let l = store
        .register(RegisterLocation {
            name: "L1".into(),
            country: Some("IN".into()),
        })
        .await
        .unwrap();
    assert_eq!(l.name, "L1");
    assert_eq!(store.list().await.unwrap().len(), 1);
}
