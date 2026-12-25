use aum_admin::{InMemoryUserStore, RegisterUser, UserStore};

#[tokio::test]
async fn register_and_list() {
    let store = InMemoryUserStore::new();
    let x = store
        .register(RegisterUser {
            email: "x@example.com".into(),
            password: "secret".into(),
            name: "x".into(),
        })
        .await
        .unwrap();
    assert_eq!(x.name, "x");
    assert_eq!(store.list().await.unwrap().len(), 1);
}
