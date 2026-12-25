use aum_contracts::{RegisterTrait, TraitStore};
use aum_phenotyping::InMemoryTraitStore;

#[tokio::test]
async fn register_and_list() {
    let store = InMemoryTraitStore::new();
    let t = store
        .register(RegisterTrait {
            name: "height".into(),
            description: None,
        })
        .await
        .unwrap();
    assert_eq!(t.name, "height");
    assert_eq!(store.list().await.unwrap().len(), 1);
}
