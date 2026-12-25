use aum_contracts::{GermplasmStore, ObservationStore, RegisterAccession, RegisterObservation};
use aum_germplasm::InMemoryGermplasmStore;
use aum_phenotyping::InMemoryObservationStore;
mod live_fixture;
use aum_reevu::tools::{
    AccessionGetTool, GermplasmSearchTool, ToolRegistry, TraitObservationSearchTool,
};
use std::sync::Arc;
use uuid::Uuid;

#[tokio::test]
#[ignore = "requires configured service and live inference opt-in"]
async fn codex_live_poc() {
    let store = Arc::new(InMemoryGermplasmStore::new());
    let obs = Arc::new(InMemoryObservationStore::new());
    let tenant = Uuid::now_v7();
    let a1 = store
        .register(
            tenant,
            RegisterAccession {
                number: "COT-001".into(),
                name: Some("cotton".into()),
            },
        )
        .await
        .unwrap();
    let a2 = store
        .register(
            tenant,
            RegisterAccession {
                number: "COT-002".into(),
                name: Some("cotton".into()),
            },
        )
        .await
        .unwrap();
    obs.register(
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
    obs.register(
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

    let mut reg = ToolRegistry::new();
    reg.register(Arc::new(GermplasmSearchTool {
        store: store.clone(),
        observations: obs.clone(),
    }));
    reg.register(Arc::new(AccessionGetTool {
        store: store.clone(),
        observations: obs.clone(),
    }));
    reg.register(Arc::new(TraitObservationSearchTool {
        observations: obs.clone(),
        germplasm: store.clone(),
        variables: Arc::new(aum_phenotyping::InMemoryVariableStore::new()),
    }));
    let reply = live_fixture::chat(reg, tenant, "Find cotton accessions, list their accession identifiers and available trait records, and explain the source of each result.").await;
    assert_eq!(reply["database_tools_used"], true);
    let answer = reply["answer"].as_str().unwrap();
    assert!(answer.contains("COT-001") || answer.contains("COT-002"));
}
