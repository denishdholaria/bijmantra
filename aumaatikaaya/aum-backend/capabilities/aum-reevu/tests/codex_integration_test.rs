use aum_contracts::{GermplasmStore, ObservationStore, RegisterAccession, RegisterObservation};
use aum_germplasm::PgGermplasmStore;
use aum_phenotyping::{PgObservationStore, PgTraitStore, PgVariableStore};
use aum_reevu::tools::{
    AccessionGetTool, GermplasmSearchTool, Tool, TraitObservationSearchTool, with_tenant,
};
use std::sync::Arc;
use uuid::Uuid;

#[tokio::test]
#[ignore = "migrates a disposable AUM_TEST_DATABASE_URL"]
async fn codex_poc_seeded_postgres() {
    let url = std::env::var("AUM_TEST_DATABASE_URL").expect("disposable test database");
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(5)
        .connect(&url)
        .await
        .expect("connect");

    aum_core::PgProgramStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig core");
    let germ_store = Arc::new(PgGermplasmStore::new(pool.clone()));
    germ_store.migrate().await.expect("mig germ");
    let trait_store = Arc::new(PgTraitStore::new(pool.clone()));
    trait_store.migrate().await.expect("mig pheno");
    let obs_store = Arc::new(PgObservationStore::new(pool.clone()));
    let var_store = Arc::new(PgVariableStore::new(pool.clone()));

    let tenant = Uuid::now_v7();
    let a1 = germ_store
        .register(
            tenant,
            RegisterAccession {
                number: "COT-001".into(),
                name: Some("cotton".into()),
            },
        )
        .await
        .unwrap();
    let a2 = germ_store
        .register(
            tenant,
            RegisterAccession {
                number: "COT-002".into(),
                name: Some("cotton".into()),
            },
        )
        .await
        .unwrap();
    obs_store
        .register(
            tenant,
            RegisterObservation {
                request_id: None,
                observation_unit_id: None,
                accession_id: Some(a1.id),
                variable_id: None,
                value: Some("32.5".into()),
                unit: Some("mm".into()),
                trait_name: None,
                field_trait_id: None,
            },
        )
        .await
        .unwrap();
    obs_store
        .register(
            tenant,
            RegisterObservation {
                request_id: None,
                observation_unit_id: None,
                accession_id: Some(a2.id),
                variable_id: None,
                value: Some("28.0".into()),
                unit: Some("mm".into()),
                trait_name: None,
                field_trait_id: None,
            },
        )
        .await
        .unwrap();

    let search_tool = GermplasmSearchTool {
        store: germ_store.clone(),
        observations: obs_store.clone(),
    };
    let get_tool = AccessionGetTool {
        store: germ_store.clone(),
        observations: obs_store.clone(),
    };
    let obs_tool = TraitObservationSearchTool {
        observations: obs_store.clone(),
        germplasm: germ_store.clone(),
        variables: var_store.clone(),
    };

    let out = with_tenant(Some(tenant), search_tool.call(r#"{"name":"cotton"}"#))
        .await
        .unwrap();
    assert!(
        out.contains("COT-001") && out.contains("COT-002"),
        "got: {}",
        out
    );

    let got = with_tenant(
        Some(tenant),
        get_tool.call(&format!(r#"{{"id":"{}"}}"#, a1.id)),
    )
    .await
    .unwrap();
    assert!(
        got.contains("COT-001") && got.contains("32.5"),
        "got: {}",
        got
    );

    let obs_out = with_tenant(Some(tenant), obs_tool.call(r#"{"min_value":30}"#))
        .await
        .unwrap();
    assert!(
        obs_out.contains("32.5") && !obs_out.contains("28.0"),
        "got: {}",
        obs_out
    );

    let none = with_tenant(Some(tenant), search_tool.call(r#"{"number":"NOPE"}"#))
        .await
        .unwrap();
    assert_eq!(none, "[]", "got: {}", none);

    let missing = with_tenant(
        Some(tenant),
        get_tool.call(&format!(r#"{{"id":"{}"}}"#, Uuid::now_v7())),
    )
    .await
    .unwrap();
    assert_eq!(missing, "null", "got: {}", missing);

    // cleanup
    let _ = sqlx::query("DELETE FROM observations WHERE tenant_id = $1")
        .bind(tenant)
        .execute(&pool)
        .await;
    let _ = sqlx::query("DELETE FROM accessions WHERE tenant_id = $1")
        .bind(tenant)
        .execute(&pool)
        .await;
}
