use aum_collaboration::{ForumStore, InMemoryForumStore, RegisterForum};
use uuid::Uuid;

#[tokio::test]
async fn register_and_list() {
    let store = InMemoryForumStore::new();
    let x = store
        .register(RegisterForum {
            name: "F1".into(),
            description: Some("d".into()),
            topic: "t".into(),
        })
        .await
        .unwrap();
    assert_eq!(x.name, "F1");
    assert_eq!(store.list().await.unwrap().len(), 1);
}

#[tokio::test]
async fn register_requires_name() {
    let store = InMemoryForumStore::new();
    let res = store
        .register(RegisterForum {
            name: "".into(),
            description: None,
            topic: "".into(),
        })
        .await;
    assert!(res.is_err());
}

#[tokio::test]
async fn update_existing() {
    let store = InMemoryForumStore::new();
    let x = store
        .register(RegisterForum {
            name: "F1".into(),
            description: None,
            topic: "".into(),
        })
        .await
        .unwrap();
    let y = store
        .update(
            x.id,
            RegisterForum {
                name: "F2".into(),
                description: Some("d".into()),
                topic: "t".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(y.name, "F2");
}

#[tokio::test]
async fn update_missing_returns_not_found() {
    let store = InMemoryForumStore::new();
    let res = store
        .update(
            Uuid::now_v7(),
            RegisterForum {
                name: "F2".into(),
                description: None,
                topic: "".into(),
            },
        )
        .await;
    assert!(matches!(res, Err(aum_contracts::ContractError::NotFound)));
}

#[tokio::test]
async fn delete_existing() {
    let store = InMemoryForumStore::new();
    let x = store
        .register(RegisterForum {
            name: "F1".into(),
            description: None,
            topic: "".into(),
        })
        .await
        .unwrap();
    store.delete(x.id).await.unwrap();
    assert_eq!(store.list().await.unwrap().len(), 0);
}

#[tokio::test]
async fn delete_missing_returns_not_found() {
    let store = InMemoryForumStore::new();
    let res = store.delete(Uuid::now_v7()).await;
    assert!(matches!(res, Err(aum_contracts::ContractError::NotFound)));
}
