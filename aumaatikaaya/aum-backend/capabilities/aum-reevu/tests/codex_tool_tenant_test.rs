use aum_contracts::GermplasmStore;
use aum_contracts::ObservationStore;
use aum_contracts::SampleStore;
use aum_genotyping::InMemorySampleStore;
use aum_germplasm::InMemoryGermplasmStore;
use aum_phenotyping::InMemoryObservationStore;
use aum_reevu::tools::{GermplasmSearchTool, SampleQueryTool, Tool, with_tenant};
use std::sync::Arc;
use uuid::Uuid;

#[tokio::test]
async fn germplasm_search_is_tenant_scoped() {
    let store = Arc::new(InMemoryGermplasmStore::new());
    let tenant_a = Uuid::now_v7();
    let tenant_b = Uuid::now_v7();
    store
        .register(
            tenant_a,
            aum_contracts::RegisterAccession {
                number: "A1".into(),
                name: Some("cotton".into()),
            },
        )
        .await
        .unwrap();
    store
        .register(
            tenant_b,
            aum_contracts::RegisterAccession {
                number: "B1".into(),
                name: Some("cotton".into()),
            },
        )
        .await
        .unwrap();

    let tool = GermplasmSearchTool {
        store: store.clone(),
        observations: Arc::new(InMemoryObservationStore::new()),
    };

    let out = with_tenant(Some(tenant_a), tool.call("{}")).await.unwrap();
    assert!(out.contains("A1"), "got: {}", out);
    assert!(!out.contains("B1"), "tenant leak: {}", out);

    let out2 = with_tenant(Some(tenant_b), tool.call("{}")).await.unwrap();
    assert!(out2.contains("B1"), "got: {}", out2);
    assert!(!out2.contains("A1"), "tenant leak: {}", out2);
}

#[tokio::test]
async fn germplasm_search_requires_tenant() {
    let store = Arc::new(InMemoryGermplasmStore::new());
    let tool = GermplasmSearchTool {
        store,
        observations: Arc::new(InMemoryObservationStore::new()),
    };
    let res = tool.call("{}").await;
    assert!(res.is_err(), "expected error without tenant");
}

#[tokio::test]
async fn germplasm_search_no_match_returns_empty() {
    let store = Arc::new(InMemoryGermplasmStore::new());
    let tenant = Uuid::now_v7();
    store
        .register(
            tenant,
            aum_contracts::RegisterAccession {
                number: "A1".into(),
                name: Some("cotton".into()),
            },
        )
        .await
        .unwrap();
    let tool = GermplasmSearchTool {
        store,
        observations: Arc::new(InMemoryObservationStore::new()),
    };
    let out = with_tenant(Some(tenant), tool.call(r#"{"number":"ZZZ"}"#))
        .await
        .unwrap();
    assert_eq!(out, "[]", "got: {}", out);
}

#[tokio::test]
async fn trait_observation_search_is_tenant_scoped() {
    use aum_reevu::tools::TraitObservationSearchTool;
    let germ = Arc::new(InMemoryGermplasmStore::new());
    let obs = Arc::new(InMemoryObservationStore::new());
    let tenant_a = Uuid::now_v7();
    let tenant_b = Uuid::now_v7();
    let acc_a = germ
        .register(
            tenant_a,
            aum_contracts::RegisterAccession {
                number: "A1".into(),
                name: Some("cotton".into()),
            },
        )
        .await
        .unwrap();
    let acc_b = germ
        .register(
            tenant_b,
            aum_contracts::RegisterAccession {
                number: "B1".into(),
                name: Some("cotton".into()),
            },
        )
        .await
        .unwrap();
    obs.register(
        tenant_a,
        aum_contracts::RegisterObservation {
            request_id: None,
            observation_unit_id: None,
            accession_id: Some(acc_a.id),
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
        tenant_b,
        aum_contracts::RegisterObservation {
            request_id: None,
            observation_unit_id: None,
            accession_id: Some(acc_b.id),
            variable_id: None,
            value: Some("28.0".into()),
            unit: Some("mm".into()),
            trait_name: None,
            field_trait_id: None,
        },
    )
    .await
    .unwrap();

    let tool = TraitObservationSearchTool {
        observations: obs.clone(),
        germplasm: germ.clone(),
        variables: Arc::new(aum_phenotyping::InMemoryVariableStore::new()),
    };
    let out = with_tenant(Some(tenant_a), tool.call("{}")).await.unwrap();
    assert!(out.contains("32.5"), "got: {}", out);
    assert!(!out.contains("28.0"), "tenant leak: {}", out);
}

#[tokio::test]
async fn trait_observation_search_no_match_returns_empty() {
    use aum_reevu::tools::TraitObservationSearchTool;
    let germ = Arc::new(InMemoryGermplasmStore::new());
    let obs = Arc::new(InMemoryObservationStore::new());
    let tenant = Uuid::now_v7();
    let tool = TraitObservationSearchTool {
        observations: obs,
        germplasm: germ,
        variables: Arc::new(aum_phenotyping::InMemoryVariableStore::new()),
    };
    let out = with_tenant(Some(tenant), tool.call(r#"{"min_value":999}"#))
        .await
        .unwrap();
    assert_eq!(out, "[]", "got: {}", out);
}

#[tokio::test]
async fn concurrent_tenant_requests_do_not_cross_read() {
    use aum_reevu::tools::GermplasmSearchTool;
    let store = Arc::new(aum_germplasm::InMemoryGermplasmStore::new());
    let tenant_a = Uuid::now_v7();
    let tenant_b = Uuid::now_v7();
    store
        .register(
            tenant_a,
            aum_contracts::RegisterAccession {
                number: "A1".into(),
                name: Some("cotton".into()),
            },
        )
        .await
        .unwrap();
    store
        .register(
            tenant_b,
            aum_contracts::RegisterAccession {
                number: "B1".into(),
                name: Some("cotton".into()),
            },
        )
        .await
        .unwrap();

    let obs = Arc::new(aum_phenotyping::InMemoryObservationStore::new());
    let tool = Arc::new(GermplasmSearchTool {
        store: store.clone(),
        observations: obs.clone(),
    });

    let tool_a = tool.clone();
    let tool_b = tool.clone();
    let (ra, rb) = tokio::join!(
        aum_reevu::tools::with_tenant(Some(tenant_a), tool_a.call("{}")),
        aum_reevu::tools::with_tenant(Some(tenant_b), tool_b.call("{}")),
    );
    let out_a = ra.unwrap();
    let out_b = rb.unwrap();
    assert!(
        out_a.contains("A1") && !out_a.contains("B1"),
        "got: {}",
        out_a
    );
    assert!(
        out_b.contains("B1") && !out_b.contains("A1"),
        "got: {}",
        out_b
    );
}

#[tokio::test]
async fn sample_query_counts_only_the_current_tenant() {
    let store = Arc::new(InMemorySampleStore::new());
    let tenant_a = Uuid::now_v7();
    let tenant_b = Uuid::now_v7();

    for (tenant, name) in [(tenant_a, "A1"), (tenant_a, "A2"), (tenant_b, "B1")] {
        store
            .register(
                tenant,
                aum_contracts::RegisterSample {
                    name: name.into(),
                    germplasm_id: None,
                },
            )
            .await
            .unwrap();
    }

    let tool = SampleQueryTool { store };
    let count_a = with_tenant(Some(tenant_a), tool.call("{}")).await.unwrap();
    let count_b = with_tenant(Some(tenant_b), tool.call("{}")).await.unwrap();

    assert_eq!(count_a, "2 samples");
    assert_eq!(count_b, "1 samples");
}

#[tokio::test]
async fn sample_query_requires_tenant_context() {
    let tool = SampleQueryTool {
        store: Arc::new(InMemorySampleStore::new()),
    };

    let result = tool.call("{}").await;
    assert!(
        result.is_err(),
        "sample query must fail without tenant context"
    );
}

#[tokio::test]
async fn concurrent_sample_queries_do_not_cross_read() {
    let store = Arc::new(InMemorySampleStore::new());
    let tenant_a = Uuid::now_v7();
    let tenant_b = Uuid::now_v7();

    for (tenant, name) in [(tenant_a, "A1"), (tenant_a, "A2"), (tenant_b, "B1")] {
        store
            .register(
                tenant,
                aum_contracts::RegisterSample {
                    name: name.into(),
                    germplasm_id: None,
                },
            )
            .await
            .unwrap();
    }

    let tool = Arc::new(SampleQueryTool { store });
    let tool_a = tool.clone();
    let tool_b = tool.clone();
    let (result_a, result_b) = tokio::join!(
        with_tenant(Some(tenant_a), tool_a.call("{}")),
        with_tenant(Some(tenant_b), tool_b.call("{}")),
    );

    assert_eq!(result_a.unwrap(), "2 samples");
    assert_eq!(result_b.unwrap(), "1 samples");
}

#[tokio::test]
async fn remaining_genotyping_count_tools_fail_closed() {
    use aum_reevu::tools::{
        CallSetQueryTool, PlateQueryTool, ReferenceQueryTool, VariantSetQueryTool,
    };

    let reference = ReferenceQueryTool {
        store: Arc::new(aum_genotyping::InMemoryReferenceStore::new()),
    };
    let plate = PlateQueryTool {
        store: Arc::new(aum_genotyping::InMemoryPlateStore::new()),
    };
    let variant_set = VariantSetQueryTool {
        store: Arc::new(aum_genotyping::InMemoryVariantSetStore::new()),
    };
    let call_set = CallSetQueryTool {
        store: Arc::new(aum_genotyping::InMemoryCallSetStore::new()),
    };

    for result in [
        with_tenant(Some(Uuid::now_v7()), reference.call("{}")).await,
        with_tenant(Some(Uuid::now_v7()), plate.call("{}")).await,
        with_tenant(Some(Uuid::now_v7()), variant_set.call("{}")).await,
        with_tenant(Some(Uuid::now_v7()), call_set.call("{}")).await,
    ] {
        assert!(
            result.is_err(),
            "unscoped Genotyping count must fail closed"
        );
    }
}
