use aum_contracts::{MethodStore, RegisterMethod, RegisterVariable, VariableStore};
use aum_phenotyping::{InMemoryMethodStore, InMemoryVariableStore};

#[tokio::test]
async fn method_register_list() {
    let store = InMemoryMethodStore::new();
    let m = store
        .register(RegisterMethod {
            name: "visual".into(),
            description: None,
        })
        .await
        .unwrap();
    assert_eq!(m.name, "visual");
    assert_eq!(store.list().await.unwrap().len(), 1);
}

#[tokio::test]
async fn variable_register_list() {
    let store = InMemoryVariableStore::new();
    let v = store
        .register(RegisterVariable {
            name: "height".into(),
            trait_id: None,
        })
        .await
        .unwrap();
    assert_eq!(v.name, "height");
    assert_eq!(store.list().await.unwrap().len(), 1);
}
