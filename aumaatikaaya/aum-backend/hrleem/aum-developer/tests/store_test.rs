use aum_developer::{InMemoryToolStore, RegisterTool, ToolStore};

#[tokio::test]
async fn register_and_list() {
    let store = InMemoryToolStore::new();
    let x = store
        .register(RegisterTool { name: "x".into() })
        .await
        .unwrap();
    assert_eq!(x.name, "x");
    assert_eq!(store.list().await.unwrap().len(), 1);
}
