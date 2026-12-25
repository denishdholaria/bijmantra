use aum_contracts::{
    MethodStore, ObservationEditor, RegisterAccession, RegisterFieldTrait, RegisterMethod,
    RegisterObservation, RegisterObservationUnit, RegisterScale, RegisterStudy, RegisterTrait,
    RegisterTrial, ScaleStore, TraitStore,
};
use aum_phenotyping::standard_variables::{
    RegisterStandardVariable, StandardVariableStore, VariableReference,
};
use aum_reevu::tools::{
    AccessionQueryTool, GermplasmSearchTool, LocationQueryTool, ReadStores, Tool, ToolRegistry,
    TraitObservationSearchTool, postgres_registry, with_tenant,
};
use serde_json::{Value, json};
use std::sync::Arc;
use uuid::Uuid;

async fn exercise(stores: ReadStores, tenant: Uuid, other: Uuid, reader: Option<ToolRegistry>) {
    let mut registry = ToolRegistry::new();
    registry.register(Arc::new(GermplasmSearchTool {
        store: stores.germplasm.clone(),
        observations: stores.observations.clone(),
    }));
    registry.register(Arc::new(AccessionQueryTool {
        store: stores.germplasm.clone(),
    }));
    registry.register(Arc::new(TraitObservationSearchTool {
        observations: stores.observations.clone(),
        germplasm: stores.germplasm.clone(),
        variables: Arc::new(aum_phenotyping::InMemoryVariableStore::new()),
    }));
    let mut trials = Vec::new();
    for (owner, label, value) in [
        (tenant, "North", "19"),
        (tenant, "West", "22"),
        (other, "Private", "99"),
    ] {
        let trial = stores
            .trials
            .register(
                owner,
                RegisterTrial {
                    name: format!("Trial {label}"),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        trials.push(trial.id);
        let study = stores
            .studies
            .register(
                owner,
                RegisterStudy {
                    name: label.into(),
                    trial_id: Some(trial.id),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        let acc = stores
            .germplasm
            .register(
                owner,
                RegisterAccession {
                    name: Some("Cotton".into()),
                    number: label.into(),
                },
            )
            .await
            .unwrap();
        let plot = stores
            .plots
            .register(
                owner,
                RegisterObservationUnit {
                    name: label.into(),
                    study_id: Some(study.id),
                    accession_id: Some(acc.id),
                },
            )
            .await
            .unwrap();
        for (trait_name, measurement) in [("Yield", value), ("Height", "120")] {
            stores
                .observations
                .register(
                    owner,
                    RegisterObservation {
                        request_id: None,
                        observation_unit_id: Some(plot.id),
                        accession_id: Some(acc.id),
                        trait_name: Some(trait_name.into()),
                        value: Some(measurement.into()),
                        unit: Some("g".into()),
                        variable_id: None,
                        field_trait_id: None,
                    },
                )
                .await
                .unwrap();
        }
    }
    for (owner, name) in [(tenant, "Yield"), (other, "Private")] {
        stores
            .observations
            .register_field_trait(
                owner,
                RegisterFieldTrait {
                    name: name.into(),
                    unit: "g".into(),
                },
            )
            .await
            .unwrap();
    }
    stores.register(&mut registry);
    let registry = reader.unwrap_or(registry);
    assert!(registry.names().iter().any(|name| name == "list_trials"));

    let call = async |name: &str, args: Value| {
        let output = with_tenant(Some(tenant), registry.call(name, &args.to_string()))
            .await
            .unwrap();
        assert!(!output.contains("Private"));
        serde_json::from_str::<Value>(&output).unwrap()
    };
    assert_eq!(
        call("list_trials", json!({}))
            .await
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        call("search_records", json!({"kind":"study","query":"west"})).await[0]["name"],
        "West"
    );
    assert_eq!(
        call("get_record", json!({"kind":"trial","id":trials[0]})).await["name"],
        "Trial North"
    );
    assert_eq!(
        call(
            "search_records",
            json!({"kind":"accession","query":"Cotton"})
        )
        .await
        .as_array()
        .unwrap()
        .len(),
        2
    );
    assert_eq!(call("search_traits", json!({})).await[0]["name"], "Yield");
    let rows = call("get_trial_observations", json!({"trial_id":trials[0]})).await;
    assert_eq!(rows.as_array().unwrap().len(), 2);
    assert!(
        rows.as_array()
            .unwrap()
            .iter()
            .all(|row| row["trial_id"] == json!(trials[0]))
    );
    assert_eq!(
        call(
            "search_trait_observations",
            json!({"accession_number":"Private"})
        )
        .await,
        json!([])
    );
    let hits = call(
        "search_germplasm",
        json!({"trait":"yield","trait_threshold":20}),
    )
    .await;
    assert_eq!(hits.as_array().unwrap().len(), 1);
    assert_eq!(hits[0]["number"], "West");
    assert_eq!(
        call(
            "search_trait_observations",
            json!({"accession_id":hits[0]["id"],"accession_number":"North"})
        )
        .await,
        json!([])
    );
    assert_eq!(
        with_tenant(Some(tenant), registry.call("accession_query", "{}"))
            .await
            .unwrap(),
        "2 accessions"
    );
    assert!(registry.call("list_trials", "{}").await.is_err());
    assert!(
        with_tenant(Some(Uuid::nil()), registry.call("list_trials", "{}"))
            .await
            .is_err()
    );
    for (name, args) in [
        ("get_trial_observations", json!({"trial_id":trials[2]})),
        ("get_record", json!({"kind":"trial","id":trials[2]})),
        ("search_records", json!({"kind":"unknown"})),
        ("search_records", json!({"kind":{"accession":null}})),
        ("search_germplasm", json!({"trait_threshold":10})),
        ("search_germplasm", json!({"limit":101})),
        ("search_trait_observations", json!({"variable_id":"bad-id"})),
        (
            "search_trait_observations",
            json!({"accession_number":null}),
        ),
        ("list_trials", json!({"limit":0})),
        ("accession_query", json!({"tenant_id":other})),
        ("search_traits", json!({"tenant_id":other})),
    ] {
        assert!(
            with_tenant(Some(tenant), registry.call(name, &args.to_string()))
                .await
                .is_err(),
            "{name} allowed invalid arguments"
        );
    }

    if registry.names().contains(&"search_ontology".to_string()) {
        let args = r#"{"query":"CO_TEST"}"#;
        let entries = call("search_ontology", json!({"query":"CO_TEST"})).await;
        assert_eq!(entries[0]["external_reference"]["id"], "CO_TEST:1");
        assert_eq!(
            with_tenant(Some(other), registry.call("search_ontology", args))
                .await
                .unwrap(),
            "[]"
        );
    }
    if registry.names().iter().any(|name| name == "get_accession") {
        let detail = call("get_accession", json!({"id":hits[0]["id"]})).await;
        assert_eq!(detail["observation_count"], 2);
        assert_eq!(detail["lifecycle_status"], "active");
    }
    let west = hits[0]["id"].clone();
    assert_http_scope(registry, tenant, other, west).await;
}

async fn assert_http_scope(registry: ToolRegistry, tenant: Uuid, other: Uuid, id: Value) {
    use aum_gateway::AuthenticatedUser;
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    let app = aum_reevu::routes(aum_reevu::AppState::new(Arc::new(registry), None));
    let send = async |org: Uuid, authorized: bool, call: Option<Value>| {
        let user = AuthenticatedUser {
            issuer: "test".into(),
            subject: "person".into(),
            email: "person@example.invalid".into(),
            tenant_claim: String::new(),
            tenant_id: Some(org),
            permissions: if authorized {
                vec!["germplasm:accession:read".into()]
            } else {
                vec![]
            },
            is_admin: false,
        };
        let request = match call {
            None => Request::get("/reevu/tools/specs")
                .extension(user)
                .body(Body::empty()),
            Some(tool) => Request::post("/chat/")
                .extension(user)
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"message":"Read the accession","tool_calls":[tool]}).to_string(),
                )),
        }
        .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice::<Value>(&body).unwrap())
    };

    let (status, specs) = send(tenant, false, None).await;
    assert_eq!(status, StatusCode::OK);
    let specs = specs.as_array().unwrap();
    assert!(!specs.iter().any(|tool| tool["name"] == "search_germplasm"));
    for (name, args) in [
        ("get_record", json!({"kind":"accession","id":id})),
        ("search_records", json!({"kind":"accession"})),
    ] {
        let spec = specs.iter().find(|spec| spec["name"] == name).unwrap();
        let choices = spec["input_schema"]["properties"]["kind"]["enum"]
            .as_array()
            .unwrap();
        assert!(!choices.contains(&json!("accession")));
        let denied = send(tenant, false, Some(json!({"name":name,"arguments":args}))).await;
        assert_eq!(denied.0, StatusCode::FORBIDDEN);
    }
    let get = json!({"name":"get_record","arguments":{"kind":"accession","id":id}});
    let (ok, same) = send(tenant, true, Some(get.clone())).await;
    assert_eq!(ok, StatusCode::OK);
    assert_eq!(same["tool_results"][0]["output"]["number"], "West");
    let (ok, foreign) = send(other, true, Some(get)).await;
    assert_eq!(ok, StatusCode::OK);
    assert!(foreign["tool_results"][0]["output"].is_null());
}

#[tokio::test]
async fn read_tools_preserve_scope_filter_and_trial_membership() {
    let tenant = Uuid::now_v7();
    let stores = ReadStores {
        trials: Arc::new(aum_core::InMemoryTrialStore::new()),
        studies: Arc::new(aum_core::InMemoryStudyStore::new()),
        programs: Arc::new(aum_core::InMemoryProgramStore::new()),
        plots: Arc::new(aum_phenotyping::InMemoryObservationUnitStore::new()),
        observations: Arc::new(aum_phenotyping::InMemoryObservationStore::new()),
        germplasm: Arc::new(aum_germplasm::InMemoryGermplasmStore::new()),
        standards: None,
    };
    exercise(stores, tenant, Uuid::now_v7(), None).await;
    let locations = LocationQueryTool {
        store: Arc::new(aum_core::InMemoryLocationStore::new()),
    };
    assert!(
        with_tenant(Some(tenant), locations.call("{}"))
            .await
            .is_err()
    );
}

#[tokio::test]
#[ignore = "requires an empty, isolated PostgreSQL test database with a non-bypass owner"]
async fn pg_read_tools_respect_tenant_and_ontology_links() {
    postgres(false).await
}

#[tokio::test]
#[ignore = "requires an empty, isolated PostgreSQL cluster with bootstrap admin and a non-bypass owner"]
async fn pg_research_views_and_reader_permissions() {
    postgres(true).await
}

async fn postgres(test_reader: bool) {
    let url = std::env::var("AUM_TEST_DATABASE_URL").unwrap();
    let pool = sqlx::PgPool::connect(&url).await.unwrap();
    let restricted: bool = sqlx::query_scalar(
        "SELECT NOT (rolsuper OR rolbypassrls) FROM pg_roles WHERE rolname=current_user",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(restricted);
    let tenant = Uuid::now_v7();
    let programs = Arc::new(aum_core::PgProgramStore::new(pool.clone()));
    let germplasm = Arc::new(aum_germplasm::PgGermplasmStore::new(pool.clone()));
    let traits = aum_phenotyping::PgTraitStore::new(pool.clone());
    programs.migrate().await.unwrap();
    germplasm.migrate().await.unwrap();
    traits.migrate().await.unwrap();
    let observations = Arc::new(aum_phenotyping::PgObservationStore::new(pool.clone()));
    let trait_id = traits
        .register(RegisterTrait {
            name: "Yield".into(),
            description: None,
        })
        .await
        .unwrap()
        .id;
    let method_id = aum_phenotyping::PgMethodStore::new(pool.clone())
        .register(RegisterMethod {
            name: "Weigh".into(),
            description: None,
        })
        .await
        .unwrap()
        .id;
    let scale_id = aum_phenotyping::PgScaleStore::new(pool.clone())
        .register(RegisterScale {
            name: "Grams".into(),
            data_type: Some("Numerical".into()),
            unit: Some("g".into()),
        })
        .await
        .unwrap()
        .id;
    observations
        .register_definition(
            tenant,
            RegisterStandardVariable {
                trait_id,
                method_id,
                scale_id,
                name: "Yield in grams".into(),
                external_reference: Some(VariableReference {
                    id: "CO_TEST:1".into(),
                    source: "Fixture".into(),
                }),
            },
            ObservationEditor {
                subject: "test".into(),
                issuer: "fixture".into(),
                email: "test@invalid.test".into(),
            },
        )
        .await
        .unwrap();
    let research = if test_reader {
        let admin_url = std::env::var("REEVU_TEST_RESEARCH_ADMIN_URL").unwrap();
        let reader_url = std::env::var("REEVU_TEST_RESEARCH_READER_URL").unwrap();
        let admin = sqlx::PgPool::connect(&admin_url).await.unwrap();
        aum_genotyping::PgSampleStore::new(pool.clone())
            .migrate()
            .await
            .unwrap();
        for _ in 0..2 {
            sqlx::raw_sql(include_str!(
                "../../../scripts/provision_reevu_research.sql"
            ))
            .execute(&admin)
            .await
            .unwrap();
        }
        let reader = sqlx::PgPool::connect(&reader_url).await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, String>("SHOW transaction_read_only")
                .fetch_one(&reader)
                .await
                .unwrap(),
            "on"
        );
        assert!(
            sqlx::query("SELECT * FROM public.accessions")
                .execute(&reader)
                .await
                .is_err()
        );
        assert!(
            sqlx::query("SELECT * FROM public.observations")
                .execute(&reader)
                .await
                .is_err()
        );
        assert!(
            sqlx::query("SELECT * FROM reevu_research.traits")
                .fetch_all(&reader)
                .await
                .unwrap()
                .is_empty()
        );
        // DML is forbidden by effective grants even if session defaults change.
        let mut tx = reader.begin().await.unwrap();
        sqlx::query("SET TRANSACTION READ WRITE")
            .execute(&mut *tx)
            .await
            .unwrap();
        let denied = sqlx::query("DELETE FROM reevu_research.programs")
            .execute(&mut *tx)
            .await
            .unwrap_err();
        assert_eq!(
            denied.as_database_error().unwrap().code().as_deref(),
            Some("42501")
        );
        tx.rollback().await.unwrap();

        for candidate in [None, Some(url.as_str()), Some(admin_url.as_str())] {
            let tools = postgres_registry(&pool, "aum_worker", candidate).await;
            assert!(!tools.names().iter().any(|name| name == "list_trials"));
        }

        let tools = postgres_registry(&pool, "aum_worker", Some(&reader_url)).await;
        for (name, expected) in [
            ("sample_query", "0 samples"),
            ("trial_query", "0 trials"),
            ("study_query", "0 studies"),
            ("program_query", "0 programs"),
        ] {
            assert_eq!(
                with_tenant(Some(tenant), tools.call(name, "{}"))
                    .await
                    .unwrap(),
                expected
            );
        }
        assert!(tools.names().iter().any(|name| name == "search_ontology"));
        Some(tools)
    } else {
        None
    };
    exercise(
        ReadStores {
            trials: Arc::new(aum_core::PgTrialStore::new(pool.clone())),
            studies: Arc::new(aum_core::PgStudyStore::new(pool.clone())),
            programs,
            germplasm,
            observations: observations.clone(),
            plots: Arc::new(aum_phenotyping::PgObservationUnitStore::new(pool.clone())),
            standards: Some(observations),
        },
        tenant,
        Uuid::now_v7(),
        research,
    )
    .await;
    if test_reader {
        let admin = sqlx::PgPool::connect(&std::env::var("REEVU_TEST_RESEARCH_ADMIN_URL").unwrap())
            .await
            .unwrap();
        let reader_url = std::env::var("REEVU_TEST_RESEARCH_READER_URL").unwrap();
        let reader = sqlx::PgPool::connect(&reader_url).await.unwrap();
        let missing: i64 = sqlx::query_scalar("SELECT count(*) FROM reevu_research.observations")
            .fetch_one(&reader)
            .await
            .unwrap();
        assert_eq!(missing, 0);
        sqlx::query("GRANT SELECT (name) ON public.programs TO aum_reevu_reader")
            .execute(&admin)
            .await
            .unwrap();
        let tools = postgres_registry(&pool, "aum_worker", Some(&reader_url)).await;
        sqlx::query("REVOKE SELECT (name) ON public.programs FROM aum_reevu_reader")
            .execute(&admin)
            .await
            .unwrap();
        assert!(!tools.names().iter().any(|name| name == "list_trials"));
    }
}
