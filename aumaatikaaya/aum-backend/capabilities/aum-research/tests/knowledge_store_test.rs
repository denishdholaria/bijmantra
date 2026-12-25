use aum_research::{InMemoryKnowledgeStore, KnowledgeStore, RegisterKnowledge};

#[tokio::test]
async fn register_and_list_knowledge() {
    let store = InMemoryKnowledgeStore::new();
    let x = store
        .register(RegisterKnowledge {
            name: "K1".into(),
            description: Some("d".into()),
            category: "cat".into(),
            tags: vec!["t".into()],
        })
        .await
        .unwrap();
    assert_eq!(x.name, "K1");
    assert_eq!(store.list().await.unwrap().len(), 1);
}

#[tokio::test]
async fn register_requires_name() {
    let store = InMemoryKnowledgeStore::new();
    let res = store
        .register(RegisterKnowledge {
            name: "".into(),
            description: None,
            category: "".into(),
            tags: vec![],
        })
        .await;
    assert!(res.is_err());
}
