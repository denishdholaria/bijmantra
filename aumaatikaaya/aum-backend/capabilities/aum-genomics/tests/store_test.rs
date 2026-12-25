use aum_genomics::{
    GenomicsStore, InMemoryGenomicsStore, RegisterGwasResult, RegisterQtl, RegisterVariant,
};

#[tokio::test]
async fn register_variant_and_list() {
    let store = InMemoryGenomicsStore::new();
    let v = store
        .register_variant(RegisterVariant {
            name: "V1".into(),
            chromosome: None,
        })
        .await
        .unwrap();
    assert_eq!(v.name, "V1");
    assert_eq!(store.list_variants().await.unwrap().len(), 1);
}

#[tokio::test]
async fn delete_variant() {
    let store = InMemoryGenomicsStore::new();
    let v = store
        .register_variant(RegisterVariant {
            name: "V1".into(),
            chromosome: None,
        })
        .await
        .unwrap();
    store.delete_variant(v.id).await.unwrap();
    assert_eq!(store.list_variants().await.unwrap().len(), 0);
}

#[tokio::test]
async fn get_gwas_missing_returns_not_found() {
    let store = InMemoryGenomicsStore::new();
    let res = store.get_gwas(uuid::Uuid::now_v7()).await;
    assert!(matches!(res, Err(aum_contracts::ContractError::NotFound)));
}

#[tokio::test]
async fn delete_gwas() {
    let store = InMemoryGenomicsStore::new();
    let g = store
        .register_gwas(RegisterGwasResult {
            trait_name: "t".into(),
            marker_name: "m".into(),
            chromosome: "1".into(),
            position: 1,
            p_value: 0.01,
            effect_size: 0.5,
        })
        .await
        .unwrap();
    store.delete_gwas(g.id).await.unwrap();
    assert_eq!(store.list_gwas().await.unwrap().len(), 0);
}

#[tokio::test]
async fn delete_qtl() {
    let store = InMemoryGenomicsStore::new();
    let q = store
        .register_qtl(RegisterQtl {
            trait_name: "t".into(),
            chromosome: "1".into(),
            start_pos: 1,
            end_pos: 2,
            lod_score: 3.0,
            r_squared: 0.5,
        })
        .await
        .unwrap();
    store.delete_qtl(q.id).await.unwrap();
    assert_eq!(store.list_qtls().await.unwrap().len(), 0);
}
