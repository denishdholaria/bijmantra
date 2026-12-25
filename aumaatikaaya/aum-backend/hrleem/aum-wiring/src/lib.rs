//! aum-wiring capability crate.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
use crate::config::INSECURE_FALLBACK_SECRET;
use aum_admin::{InMemoryUserStore, permission_routes, routes as admin_routes};
use aum_ai::routes as ai_routes;
use aum_audit::{AppState as AuditState, InMemoryAuditStore, routes as audit_routes};
use aum_collaboration::{InMemoryForumStore, routes as collab_routes};
use aum_compute::{AppState as ComputeState, routes as compute_routes};
use aum_core::{AppState as CoreState, brapi::routes as core_brapi_routes, routes as core_routes};
use aum_data::{InMemoryRecordStore, routes as data_routes};
use aum_developer::{InMemoryToolStore, routes as dev_routes};
use aum_environment::{InMemoryStationStore, routes as env_routes};
use aum_field::{InMemoryFieldStore, routes as field_routes};
use aum_forecasting::{InMemoryForecastStore, routes as forecast_routes};
use aum_genomics::{InMemoryGenomicsStore, routes as genomics_routes};
use aum_genotyping::{
    AppState as GenoState, brapi::routes as geno_brapi_routes, routes as geno_routes,
};
use aum_germplasm::brapi::{AccessionReadProfile, PassportOptionalFields};
use aum_germplasm::{AppState as GermState, brapi::routes as brapi_routes, routes as germ_routes};
use aum_inventory::{InMemoryItemStore, routes as inv_routes};
use aum_ip::{InMemoryLicenseStore, routes as ip_routes};
use aum_marketplace::{InMemoryOrderStore, routes as market_routes};
use aum_monitoring::{InMemoryMetricStore, routes as mon_routes};
use aum_phenotyping::{
    AppState as PhenoState, InMemoryTraitStore, brapi::routes as pheno_brapi_routes,
    routes as pheno_routes,
};
use aum_reevu::{AppState as ReevuState, routes as reevu_routes};
use aum_regulatory::routes as reg_routes;
use aum_research::{InMemoryReportStore, routes as research_routes};
use aum_seedbank::{AppState as SeedBankState, InMemorySeedBankStore, routes as seedbank_routes};
use axum::Router;
use axum::http::{Request, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use std::sync::OnceLock;

static BREEDING_RATE_LIMIT: OnceLock<Mutex<HashMap<String, (u32, Instant)>>> = OnceLock::new();

fn breeding_rate_limit_state() -> &'static Mutex<HashMap<String, (u32, Instant)>> {
    BREEDING_RATE_LIMIT.get_or_init(|| Mutex::new(HashMap::new()))
}

async fn breeding_rate_limit(req: Request<axum::body::Body>, next: Next) -> Response {
    let key = req
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("anonymous")
        .to_string();
    let now = Instant::now();
    {
        let mut map = breeding_rate_limit_state().lock().unwrap();
        let entry = map.entry(key).or_insert((0, now));
        if now.duration_since(entry.1) > Duration::from_secs(60) {
            *entry = (0, now);
        }
        entry.0 += 1;
        if entry.0 > 100 {
            return axum::http::StatusCode::TOO_MANY_REQUESTS.into_response();
        }
    }
    next.run(req).await
}

/// Configuration module for application wiring.
pub mod config;
mod migrations;

pub use migrations::migrate_from_env;

// Test/dev-only convenience: in-memory stores with an explicitly named, non-production secret.
// This is NOT a production entry point.
/// Test-only JWT secret (not for production).
pub const TEST_JWT_SECRET: &str = "aum-test-only-insecure-secret-not-for-production";

async fn fallback_handler() -> (axum::http::StatusCode, axum::Json<serde_json::Value>) {
    (
        axum::http::StatusCode::NOT_FOUND,
        axum::Json(serde_json::json!({
            "code": "route_not_found",
            "message": "This endpoint is unavailable on the current backend."
        })),
    )
}

/// Build the application router with default (test) configuration.
pub fn build_app() -> Router {
    build_app_with_secret(TEST_JWT_SECRET)
}

/// Build the application router with a specific JWT secret.
pub fn build_app_with_secret(jwt_secret: &str) -> Router {
    let germplasm_store: std::sync::Arc<dyn aum_germplasm::GermplasmStore> =
        std::sync::Arc::new(aum_germplasm::InMemoryGermplasmStore::new());
    let attribute_store: std::sync::Arc<dyn aum_germplasm::GermplasmAttributeStore> =
        std::sync::Arc::new(aum_germplasm::InMemoryGermplasmAttributeStore::new());
    let program_store: std::sync::Arc<dyn aum_core::ProgramStore> =
        std::sync::Arc::new(aum_core::InMemoryProgramStore::new());
    let mut crossing_project_store_inner = aum_germplasm::InMemoryCrossingProjectStore::new();
    crossing_project_store_inner.set_program_store(program_store.clone());
    let crossing_project_store: std::sync::Arc<dyn aum_germplasm::CrossingProjectStore> =
        std::sync::Arc::new(crossing_project_store_inner);
    let search_config =
        aum_search::SearchConfig::from_env().unwrap_or_else(|e| panic!("search config: {}", e));
    let search_store: std::sync::Arc<dyn aum_search::SearchJobStore> =
        std::sync::Arc::new(aum_search::InMemorySearchJobStore::new());
    let germ_state = GermState {
        germplasm: germplasm_store.clone(),
        lineage: None,
        seedlot: std::sync::Arc::new(aum_germplasm::InMemorySeedLotStore::new_with_store(
            germplasm_store.clone(),
        )),
        seedlot_catalog: None,
        cross: std::sync::Arc::new(aum_germplasm::InMemoryGPCrossStore::new_with_store(
            germplasm_store.clone(),
        )),
        pedigree: std::sync::Arc::new(aum_germplasm::InMemoryPedigreeStore::new_with_store(
            germplasm_store.clone(),
        )),
        attribute: attribute_store.clone(),
        attribute_value: std::sync::Arc::new(
            aum_germplasm::InMemoryGermplasmAttributeValueStore::new_with_stores(
                germplasm_store.clone(),
                attribute_store.clone(),
            ),
        ),
        crossing_project: crossing_project_store.clone(),
        planned_cross: std::sync::Arc::new(
            aum_germplasm::InMemoryPlannedCrossStore::new_with_stores(
                crossing_project_store.clone(),
                germplasm_store.clone(),
            ),
        ),
        collection: {
            let mut s = aum_germplasm::InMemoryGermplasmCollectionStore::new();
            s.set_germplasm_store(germplasm_store.clone());
            std::sync::Arc::new(s)
        },
        search_store: search_store.clone(),
        search_config: search_config.clone(),
    };
    let core_state = CoreState {
        program_store: program_store.clone(),
        study_store: std::sync::Arc::new(aum_core::InMemoryStudyStore::new()),
        study_access_store: std::sync::Arc::new(aum_core::InMemoryStudyAccessStore::new()),
        trial_store: std::sync::Arc::new(aum_core::InMemoryTrialStore::new()),
        location_store: std::sync::Arc::new(aum_core::InMemoryLocationStore::new()),
        person_store: std::sync::Arc::new(aum_core::InMemoryPersonStore::new()),
        season_store: std::sync::Arc::new(aum_core::InMemorySeasonStore::new()),
        list_store: std::sync::Arc::new(aum_core::InMemoryBListStore::new()),
        crop_name_store: std::sync::Arc::new(aum_core::InMemoryCommonCropNameStore::new()),
        search_store: search_store.clone(),
        search_config: search_config.clone(),
    };
    {
        let ws = core_state.clone();
        tokio::spawn(async move {
            aum_core::run_core_search_worker(ws).await;
        });
    }
    let pheno_state = PhenoState {
        trait_store: std::sync::Arc::new(InMemoryTraitStore::new()),
        method_store: std::sync::Arc::new(aum_phenotyping::InMemoryMethodStore::new()),
        variable_store: std::sync::Arc::new(aum_phenotyping::InMemoryVariableStore::new()),
        scale_store: std::sync::Arc::new(aum_phenotyping::InMemoryScaleStore::new()),
        observation_unit_store: std::sync::Arc::new(
            aum_phenotyping::InMemoryObservationUnitStore::new(),
        ),
        plot_layout_store: None,
        standard_variable_store: None,
        fieldbook_read_store: None,
        observation_store: {
            let mut s = aum_phenotyping::InMemoryObservationStore::new();
            s.set_germplasm_store(germ_state.germplasm.clone());
            std::sync::Arc::new(s)
        },
        image_store: std::sync::Arc::new(aum_phenotyping::InMemoryPImageStore::new()),
        ontology_store: std::sync::Arc::new(aum_phenotyping::InMemoryOntologyStore::new()),
        event_store: std::sync::Arc::new(aum_phenotyping::InMemoryPEventStore::new()),
        plot_event_store: None,
        plot_image_store: None,
        brapi_plot_image_reads: false,
        study_access_store: core_state.study_access_store.clone(),
        study_store: core_state.study_store.clone(),
        germplasm_store: germ_state.germplasm.clone(),
        search_store: search_store.clone(),
        search_config: search_config.clone(),
    };
    {
        let ws = pheno_state.clone();
        tokio::spawn(async move {
            aum_phenotyping::run_phenotyping_search_worker(ws).await;
        });
    }
    let inmem_variant_set_store =
        std::sync::Arc::new(aum_genotyping::InMemoryVariantSetStore::new());
    let inmem_call_set_store = std::sync::Arc::new(
        aum_genotyping::InMemoryCallSetStore::new_with_store(inmem_variant_set_store.clone()),
    );
    let inmem_variant_store = std::sync::Arc::new(
        aum_genotyping::InMemoryGenVariantStore::new_with_store(inmem_variant_set_store.clone()),
    );
    let inmem_call_store = std::sync::Arc::new(aum_genotyping::InMemoryCallStore::new_with_stores(
        inmem_call_set_store.clone(),
        inmem_variant_store.clone(),
    ));
    let geno_state = GenoState {
        sample_store: {
            let mut s = aum_genotyping::InMemorySampleStore::new();
            s.set_germplasm_store(germ_state.germplasm.clone());
            std::sync::Arc::new(s)
        },
        variant_set_store: inmem_variant_set_store,
        brapi_sample_store: None,
        observation_unit_store: pheno_state.observation_unit_store.clone(),
        call_set_store: inmem_call_set_store,
        variant_store: inmem_variant_store,
        marker_position_store: std::sync::Arc::new(
            aum_genotyping::InMemoryMarkerPositionStore::new(),
        ),
        call_store: inmem_call_store,
        reference_store: std::sync::Arc::new(aum_genotyping::InMemoryReferenceStore::new()),
        plate_store: std::sync::Arc::new(aum_genotyping::InMemoryPlateStore::new()),
        plate_map_store: None,
        reference_set_store: std::sync::Arc::new(aum_genotyping::InMemoryReferenceSetStore::new()),
        reference_catalog: None,
        genotype_exchange: None,
        genome_map_store: std::sync::Arc::new(aum_genotyping::InMemoryGenomeMapStore::new()),
        vendor_sample_store: std::sync::Arc::new(aum_genotyping::InMemoryVendorSampleStore::new()),
        allele_matrix_store: std::sync::Arc::new(aum_genotyping::InMemoryAlleleMatrixStore::new()),
        search_store: search_store.clone(),
        search_config: search_config.clone(),
    };
    {
        let ws = geno_state.clone();
        tokio::spawn(async move {
            aum_genotyping::run_genotyping_search_worker(ws).await;
        });
    }

    // Spawn in-memory germplasm search worker.
    {
        let ws = germ_state.clone();
        tokio::spawn(async move {
            aum_germplasm::run_germplasm_search_worker(ws).await;
        });
    }
    let mut tool_reg = aum_reevu::tools::ToolRegistry::new();
    tool_reg.register(std::sync::Arc::new(aum_reevu::tools::ProgramQueryTool {
        store: core_state.program_store.clone(),
    }));
    tool_reg.register(std::sync::Arc::new(aum_reevu::tools::AccessionQueryTool {
        store: germ_state.germplasm.clone(),
    }));
    tool_reg.register(std::sync::Arc::new(aum_reevu::tools::StudyQueryTool {
        store: core_state.study_store.clone(),
    }));
    tool_reg.register(std::sync::Arc::new(aum_reevu::tools::TrialQueryTool {
        store: core_state.trial_store.clone(),
    }));
    tool_reg.register(std::sync::Arc::new(aum_reevu::tools::GermplasmSearchTool {
        store: germ_state.germplasm.clone(),
        observations: pheno_state.observation_store.clone(),
    }));
    tool_reg.register(std::sync::Arc::new(aum_reevu::tools::AccessionGetTool {
        store: germ_state.germplasm.clone(),
        observations: pheno_state.observation_store.clone(),
    }));
    tool_reg.register(std::sync::Arc::new(
        aum_reevu::tools::TraitObservationSearchTool {
            observations: pheno_state.observation_store.clone(),
            germplasm: germ_state.germplasm.clone(),
            variables: pheno_state.variable_store.clone(),
        },
    ));
    aum_reevu::tools::ReadStores {
        programs: core_state.program_store.clone(),
        studies: core_state.study_store.clone(),
        trials: core_state.trial_store.clone(),
        germplasm: germ_state.germplasm.clone(),
        plots: pheno_state.observation_unit_store.clone(),
        observations: pheno_state.observation_store.clone(),
        standards: pheno_state.standard_variable_store.clone(),
    }
    .register(&mut tool_reg);
    let tool_reg = std::sync::Arc::new(tool_reg);
    let oidc = aum_gateway::OidcConfig::from_env()
        .map(aum_gateway::OidcVerifier::new)
        .map(std::sync::Arc::new);
    let membership_resolver = std::sync::Arc::new(aum_admin::DevMembershipResolver::new())
        as std::sync::Arc<dyn aum_admin::MembershipResolver>;
    let auth_state = aum_gateway::AuthState {
        users: std::sync::Arc::new(aum_admin::InMemoryUserStore::new()),
        jwt_secret: jwt_secret.to_string(),
        oidc: oidc.clone(),
        membership_resolver: Some(membership_resolver.clone()),
        sessions: std::sync::Arc::new(aum_gateway::SessionManager::in_memory()),
    };
    let reg_store = std::sync::Arc::new(aum_regulatory::InMemoryDusTestStore::new());
    let analysis_run_store = std::sync::Arc::new(aum_genx::InMemoryAnalysisRunStore::new());

    Router::new()
        .nest(
            "/api/v2",
            germ_routes(
                germ_state.clone(),
                if matches!(
                    std::env::var("AUM_ENV").as_deref(),
                    Ok("development") | Ok("test")
                ) {
                    aum_germplasm::UnscopedAccess::Allowed
                } else {
                    aum_germplasm::UnscopedAccess::Denied
                },
            ),
        )
        .merge(brapi_routes(
            germ_state.clone(),
            if matches!(
                std::env::var("AUM_ENV").as_deref(),
                Ok("development") | Ok("test")
            ) {
                aum_germplasm::UnscopedAccess::Allowed
            } else {
                aum_germplasm::UnscopedAccess::Denied
            },
            AccessionReadProfile::Compatibility,
            None,
        ))
        .nest("/api/v2", core_routes(core_state.clone()))
        .merge(core_brapi_routes(
            core_state.clone(),
            &[
                aum_genotyping::brapi::READ_PROFILE,
                aum_phenotyping::brapi::READ_PROFILE,
            ],
            &[],
        ))
        .nest("/api/v2", pheno_routes(pheno_state.clone()))
        .merge(pheno_brapi_routes(pheno_state.clone()))
        .nest("/api/v2", geno_routes(geno_state.clone()))
        .merge(geno_brapi_routes(geno_state.clone()))
        .nest(
            "/api/v2",
            aum_genx::routes(aum_genx::AppState {
                job_store: std::sync::Arc::new(aum_genx::InMemoryJobStore::new()),
                model_store: std::sync::Arc::new(aum_genx::InMemoryModelStore::new()),
                provenance_store: std::sync::Arc::new(aum_genx::InMemoryProvenanceStore::new()),
                analysis_run_store,
            }),
        )
        .nest(
            "/api/v2",
            aum_breeding::in_memory_routes().layer(axum::middleware::from_fn(breeding_rate_limit)),
        )
        .nest(
            "/api/v2",
            genomics_routes(aum_genomics::AppState {
                store: std::sync::Arc::new(InMemoryGenomicsStore::new()),
            }),
        )
        .nest(
            "/api/v2",
            field_routes(aum_field::AppState {
                store: std::sync::Arc::new(InMemoryFieldStore::new()),
                event_store: std::sync::Arc::new(aum_field::InMemoryFieldEventStore::new()),
            }),
        )
        .nest(
            "/api/v2",
            inv_routes(aum_inventory::AppState {
                store: std::sync::Arc::new(InMemoryItemStore::new()),
            }),
        )
        .nest(
            "/api/v2",
            env_routes(aum_environment::AppState {
                store: std::sync::Arc::new(InMemoryStationStore::new()),
            }),
        )
        .nest(
            "/api/v2",
            forecast_routes(aum_forecasting::AppState {
                store: std::sync::Arc::new(InMemoryForecastStore::new()),
            }),
        )
        .nest(
            "/api/v2",
            research_routes(aum_research::AppState {
                store: std::sync::Arc::new(InMemoryReportStore::new()),
                knowledge_store: std::sync::Arc::new(aum_research::InMemoryKnowledgeStore::new()),
            }),
        )
        .nest(
            "/api/v2",
            collab_routes(aum_collaboration::AppState {
                store: std::sync::Arc::new(InMemoryForumStore::new()),
            }),
        )
        .nest(
            "/api/v2",
            ai_routes(aum_ai::AppState {
                store: std::sync::Arc::new(aum_ai::InMemoryModelStore::new()),
            }),
        )
        .nest(
            "/api/v2",
            reevu_routes(ReevuState::new(tool_reg.clone(), None)),
        )
        .nest(
            "/api/v2",
            ip_routes(aum_ip::AppState {
                store: std::sync::Arc::new(InMemoryLicenseStore::new()),
            }),
        )
        .nest(
            "/api/v2",
            reg_routes(aum_regulatory::AppState {
                store: reg_store.clone(),
            }),
        )
        .nest(
            "/api/v2",
            aum_regulatory::dus_adapter_routes(aum_regulatory::AppState {
                store: reg_store.clone(),
            }),
        )
        .nest(
            "/api/v2",
            market_routes(aum_marketplace::AppState {
                store: std::sync::Arc::new(InMemoryOrderStore::new()),
            }),
        )
        .nest(
            "/api/v2",
            admin_routes(aum_admin::AppState {
                store: std::sync::Arc::new(InMemoryUserStore::new()),
                system_settings: std::sync::Arc::new(aum_admin::InMemorySystemSettingStore::new()),
                notifications: std::sync::Arc::new(aum_admin::InMemoryNotificationStore::new()),
                workflows: std::sync::Arc::new(aum_admin::InMemoryWorkflowStore::new()),
                backups: std::sync::Arc::new(aum_admin::InMemoryBackupStore::new()),
                data_dictionary: std::sync::Arc::new(aum_admin::InMemoryDataDictionaryStore::new()),
            }),
        )
        .nest(
            "/api/v2",
            seedbank_routes(SeedBankState {
                store: {
                    let mut s = InMemorySeedBankStore::new();
                    s.set_germplasm_store(germ_state.germplasm.clone());
                    std::sync::Arc::new(s)
                },
            }),
        )
        .nest(
            "/api/v2",
            audit_routes(AuditState {
                store: std::sync::Arc::new(InMemoryAuditStore::new()),
            }),
        )
        .nest(
            "/api/v2",
            data_routes(aum_data::AppState {
                store: std::sync::Arc::new(InMemoryRecordStore::new()),
                consents: std::sync::Arc::new(aum_data::InMemoryConsentStore::new()),
            }),
        )
        .nest(
            "/api/v2",
            mon_routes(aum_monitoring::AppState {
                store: std::sync::Arc::new(InMemoryMetricStore::new()),
            }),
        )
        .nest(
            "/api/v2",
            aum_monitoring::audit_routes(aum_monitoring::AuditState {
                store: std::sync::Arc::new(aum_monitoring::InMemoryAuditStore::new()),
            }),
        )
        .nest(
            "/api/v2",
            aum_monitoring::governance_routes(aum_monitoring::GovernanceState {
                registry: std::sync::Arc::new(aum_monitoring::GovernanceRegistry::with_defaults()),
            }),
        )
        .nest(
            "/api/v2",
            aum_monitoring::compliance_routes(aum_monitoring::ComplianceState {
                audit: std::sync::Arc::new(aum_monitoring::InMemoryAuditStore::new()),
                policy: aum_monitoring::CompliancePolicy::default(),
            }),
        )
        .nest(
            "/api/v2",
            dev_routes(aum_developer::AppState {
                store: std::sync::Arc::new(InMemoryToolStore::new()),
            }),
        )
        .nest("/api/v2", compute_routes(ComputeState {}))
        .nest("/api/v2", aum_gateway::session_routes(auth_state.clone()))
        .nest("/api/v2", permission_routes())
        .merge(aum_gateway::auth_routes(aum_gateway::AuthState {
            users: auth_state.users.clone(),
            jwt_secret: jwt_secret.to_string(),
            oidc: oidc.clone(),
            membership_resolver: Some(membership_resolver.clone()),
            sessions: std::sync::Arc::new(aum_gateway::SessionManager::in_memory()),
        }))
        .route("/health", axum::routing::get(|| async { "ok" }))
        .route("/health/ready", axum::routing::get(|| async { "ok" }))
        .route("/health/region", axum::routing::get(region_health))
        .route("/health/graph", axum::routing::get(graph_health))
        .fallback(fallback_handler)
        .layer(axum::middleware::from_fn_with_state(
            auth_state.clone(),
            aum_gateway::auth_middleware,
        ))
}

/// Lock for serializing environment-based builds.
pub static BUILD_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[allow(clippy::await_holding_lock)] // serializes env-based builds; lock released when function returns
/// Build the application router from environment variables.
pub async fn build_app_from_env() -> Router {
    let _guard = BUILD_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    build_app_from_env_unlocked().await
}

/// Build the application router from environment variables (unlocked variant).
pub async fn build_app_from_env_unlocked() -> Router {
    let _app_config = config::AppConfig::from_layered()
        .unwrap_or_else(|error| panic!("configuration error: {}", error));
    let environment = match std::env::var("AUM_ENV").as_deref() {
        Ok("production") => "production",
        Ok("test") => "test",
        _ => "development",
    };
    let production = environment == "production";
    let auth_mode = match std::env::var("AUM_AUTH_MODE").as_deref() {
        Ok("oidc") => "oidc",
        Ok("local") => "local",
        Ok(other) => panic!("configuration error: invalid AUM_AUTH_MODE: {}", other),
        Err(_) => {
            if production {
                panic!("configuration error: missing AUM_AUTH_MODE");
            }
            "local"
        }
    };
    if production && auth_mode == "local" {
        panic!("configuration error: local authentication is not allowed in production");
    }
    let oidc = if auth_mode == "oidc" {
        match aum_gateway::OidcConfig::from_env() {
            Some(c) => Some(aum_gateway::OidcVerifier::new(c)),
            None => panic!(
                "configuration error: missing BIJMANTRA_OIDC_ISSUER or BIJMANTRA_OIDC_AUDIENCE"
            ),
        }
    } else {
        None
    };
    let _oidc = oidc.map(std::sync::Arc::new);
    let jwt_secret = if auth_mode == "local" {
        match std::env::var("JWT_SECRET") {
            Ok(s) if !s.trim().is_empty() && s != INSECURE_FALLBACK_SECRET => s,
            _ if !production => TEST_JWT_SECRET.to_string(),
            _ => panic!("configuration error: missing JWT_SECRET"),
        }
    } else {
        String::new()
    };
    let database_url = std::env::var("DATABASE_URL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if production && database_url.is_none() {
        panic!("configuration error: production startup requires DATABASE_URL");
    }
    let do_migrate =
        std::env::var("AUM_RUN_MIGRATIONS").unwrap_or_else(|_| "true".to_string()) == "true";
    if let Some(url) = database_url {
        let germplasm_profile =
            if std::env::var("AUM_BRAPI_GERMPLASM_PROFILE").as_deref() == Ok("1") {
                const FIELDS_ENV: &str = "AUM_BRAPI_GERMPLASM_OPTIONAL_FIELDS";
                let fields = match std::env::var(FIELDS_ENV) {
                    Ok(value) => value.parse().unwrap_or_else(|error| {
                        panic!("configuration error: {FIELDS_ENV}: {error}")
                    }),
                    Err(std::env::VarError::NotPresent) => PassportOptionalFields::ALL,
                    Err(std::env::VarError::NotUnicode(_)) => {
                        panic!("configuration error: {FIELDS_ENV} requires UTF-8")
                    }
                };
                AccessionReadProfile::Passport(fields)
            } else {
                AccessionReadProfile::Compatibility
            };
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(10)
            .connect(&url)
            .await
            .unwrap_or_else(|e| panic!("database connection failed: {}", e));
        // Production: refuse to run as a superuser or BYPASSRLS role.
        if production {
            let row: (bool, bool) = sqlx::query_as(
                "SELECT rolsuper, rolbypassrls FROM pg_roles WHERE rolname = current_user",
            )
            .fetch_one(&pool)
            .await
            .unwrap_or((true, true));
            if row.0 || row.1 {
                panic!(
                    "configuration error: runtime database role must not be superuser or BYPASSRLS"
                );
            }
        }

        let core_store = std::sync::Arc::new(aum_core::PgProgramStore::new(pool.clone()));
        let germ_store = std::sync::Arc::new(aum_germplasm::PgGermplasmStore::new(pool.clone()));
        let search_config =
            aum_search::SearchConfig::from_env().unwrap_or_else(|e| panic!("search config: {}", e));
        let worker_url_raw = std::env::var("WORKER_DATABASE_URL").unwrap_or_else(|_| {
            panic!("configuration error: PostgreSQL mode requires WORKER_DATABASE_URL")
        });
        let worker_url = worker_url_raw.trim().to_string();
        if worker_url.is_empty() {
            panic!("configuration error: WORKER_DATABASE_URL must not be empty");
        }
        let worker_pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(5)
            .connect(&worker_url)
            .await
            .unwrap_or_else(|e| panic!("worker database connection failed: {}", e));
        // Verify distinct database identity.
        let app_user: (String,) = sqlx::query_as("SELECT current_user")
            .fetch_one(&pool)
            .await
            .unwrap_or_else(|e| panic!("app identity check failed: {}", e));
        let worker_user: (String,) = sqlx::query_as("SELECT current_user")
            .fetch_one(&worker_pool)
            .await
            .unwrap_or_else(|e| panic!("worker identity check failed: {}", e));
        if app_user.0 == worker_user.0 {
            panic!("configuration error: application and worker database identities must differ");
        }
        let search_store = std::sync::Arc::new(aum_search::PgSearchJobStore::with_worker_pool(
            pool.clone(),
            worker_pool.clone(),
        ));
        if do_migrate {
            migrations::apply(&pool).await;
        }

        let seedlot = std::sync::Arc::new(aum_germplasm::PgSeedLotStore::new(pool.clone()));
        let germ_state = GermState {
            germplasm: germ_store.clone(),
            lineage: Some(germ_store.clone()),
            seedlot: seedlot.clone(),
            seedlot_catalog: Some(seedlot.clone()),
            cross: std::sync::Arc::new(aum_germplasm::PgGPCrossStore::new(pool.clone())),
            pedigree: std::sync::Arc::new(aum_germplasm::PgPedigreeStore::new(pool.clone())),
            attribute: std::sync::Arc::new(aum_germplasm::PgGermplasmAttributeStore::new(
                pool.clone(),
            )),
            attribute_value: std::sync::Arc::new(
                aum_germplasm::PgGermplasmAttributeValueStore::new(pool.clone()),
            ),
            crossing_project: std::sync::Arc::new(aum_germplasm::PgCrossingProjectStore::new(
                pool.clone(),
            )),
            planned_cross: std::sync::Arc::new(aum_germplasm::PgPlannedCrossStore::new(
                pool.clone(),
            )),
            collection: std::sync::Arc::new(aum_germplasm::PgGermplasmCollectionStore::new(
                pool.clone(),
            )),
            search_store: search_store.clone(),
            search_config: search_config.clone(),
        };

        {
            let ws = germ_state.clone();
            tokio::spawn(async move {
                aum_germplasm::run_germplasm_search_worker(ws).await;
            });
        }
        let core_state = CoreState {
            program_store: core_store.clone(),
            study_store: std::sync::Arc::new(aum_core::PgStudyStore::new(pool.clone())),
            study_access_store: std::sync::Arc::new(aum_core::PgStudyAccessStore::new(
                pool.clone(),
            )),
            trial_store: std::sync::Arc::new(aum_core::PgTrialStore::new(pool.clone())),
            location_store: std::sync::Arc::new(aum_core::PgLocationStore::new(pool.clone())),
            person_store: std::sync::Arc::new(aum_core::PgPersonStore::new(pool.clone())),
            season_store: std::sync::Arc::new(aum_core::PgSeasonStore::new(pool.clone())),
            list_store: std::sync::Arc::new(aum_core::PgBListStore::new(pool.clone())),
            crop_name_store: std::sync::Arc::new(aum_core::PgCommonCropNameStore::new(
                pool.clone(),
            )),
            search_store: search_store.clone(),
            search_config: search_config.clone(),
        };
        {
            let ws = core_state.clone();
            tokio::spawn(async move {
                aum_core::run_core_search_worker(ws).await;
            });
        }

        let pheno_store = std::sync::Arc::new(aum_phenotyping::PgTraitStore::new(pool.clone()));
        let plot_store =
            std::sync::Arc::new(aum_phenotyping::PgObservationUnitStore::new(pool.clone()));
        let observation_store =
            std::sync::Arc::new(aum_phenotyping::PgObservationStore::new(pool.clone()));
        let event_store = std::sync::Arc::new(aum_phenotyping::PgPEventStore::new(pool.clone()));
        let pheno_state = PhenoState {
            trait_store: pheno_store.clone(),
            method_store: std::sync::Arc::new(aum_phenotyping::PgMethodStore::new(pool.clone())),
            variable_store: std::sync::Arc::new(aum_phenotyping::PgVariableStore::new(
                pool.clone(),
            )),
            scale_store: std::sync::Arc::new(aum_phenotyping::PgScaleStore::new(pool.clone())),
            observation_unit_store: plot_store.clone(),
            plot_layout_store: Some(plot_store),
            observation_store: observation_store.clone(),
            standard_variable_store: Some(observation_store.clone()),
            fieldbook_read_store: Some(observation_store),
            image_store: std::sync::Arc::new(aum_phenotyping::PgPImageStore::new(pool.clone())),
            ontology_store: std::sync::Arc::new(aum_phenotyping::PgOntologyStore::new(
                pool.clone(),
            )),
            event_store: event_store.clone(),
            plot_event_store: Some(event_store),
            plot_image_store: aum_phenotyping::PlotImageStore::from_env(pool.clone(), production)
                .unwrap_or_else(|error| panic!("configuration error: {error}"))
                .map(std::sync::Arc::new),
            brapi_plot_image_reads: std::env::var("AUM_BRAPI_PLOT_IMAGE_READS").as_deref()
                == Ok("1"),
            study_access_store: core_state.study_access_store.clone(),
            study_store: core_state.study_store.clone(),
            germplasm_store: germ_state.germplasm.clone(),
            search_store: search_store.clone(),
            search_config: search_config.clone(),
        };
        {
            let ws = pheno_state.clone();
            tokio::spawn(async move {
                aum_phenotyping::run_phenotyping_search_worker(ws).await;
            });
        }

        let geno_store = std::sync::Arc::new(aum_genotyping::PgSampleStore::new(pool.clone()));
        let plate_store = std::sync::Arc::new(aum_genotyping::PgPlateStore::new(pool.clone()));
        let geno_state = GenoState {
            sample_store: geno_store.clone(),
            brapi_sample_store: Some(geno_store),
            observation_unit_store: pheno_state.observation_unit_store.clone(),
            variant_set_store: std::sync::Arc::new(aum_genotyping::PgVariantSetStore::new(
                pool.clone(),
            )),
            call_set_store: std::sync::Arc::new(aum_genotyping::PgCallSetStore::new(pool.clone())),
            variant_store: std::sync::Arc::new(aum_genotyping::PgGenVariantStore::new(
                pool.clone(),
            )),
            marker_position_store: std::sync::Arc::new(aum_genotyping::PgMarkerPositionStore::new(
                pool.clone(),
            )),
            call_store: std::sync::Arc::new(aum_genotyping::PgCallStore::new(pool.clone())),
            reference_store: std::sync::Arc::new(aum_genotyping::PgReferenceStore::new(
                pool.clone(),
            )),
            plate_store: plate_store.clone(),
            plate_map_store: Some(plate_store),
            reference_set_store: std::sync::Arc::new(aum_genotyping::PgReferenceSetStore::new(
                pool.clone(),
            )),
            reference_catalog: Some(std::sync::Arc::new(
                aum_genotyping::PgReferenceCatalog::new(pool.clone()),
            )),
            genotype_exchange: Some(std::sync::Arc::new(
                aum_genotyping::PgGenotypeExchange::new(pool.clone()),
            )),
            genome_map_store: std::sync::Arc::new(aum_genotyping::PgGenomeMapStore::new(
                pool.clone(),
            )),
            vendor_sample_store: std::sync::Arc::new(aum_genotyping::PgVendorSampleStore::new(
                pool.clone(),
            )),
            allele_matrix_store: std::sync::Arc::new(aum_genotyping::PgAlleleMatrixStore::new(
                pool.clone(),
            )),
            search_store: search_store.clone(),
            search_config: search_config.clone(),
        };
        {
            let ws = geno_state.clone();
            tokio::spawn(async move {
                aum_genotyping::run_genotyping_search_worker(ws).await;
            });
        }

        let genx_store = std::sync::Arc::new(aum_genx::PgJobStore::new(pool.clone()));
        let analysis_run_store =
            std::sync::Arc::new(aum_genx::PgAnalysisRunStore::new(pool.clone()));
        let genomics_store = std::sync::Arc::new(aum_genomics::PgVariantStore::new(pool.clone()));
        let field_store = std::sync::Arc::new(aum_field::PgFieldStore::new(pool.clone()));
        let field_event_store =
            std::sync::Arc::new(aum_field::PgFieldEventStore::new(pool.clone()));
        let inv_store = std::sync::Arc::new(aum_inventory::PgItemStore::new(pool.clone()));
        let env_store = std::sync::Arc::new(aum_environment::PgStationStore::new(pool.clone()));
        let forecast_store =
            std::sync::Arc::new(aum_forecasting::PgForecastStore::new(pool.clone()));
        let research_store = std::sync::Arc::new(aum_research::PgReportStore::new(pool.clone()));
        let knowledge_store =
            std::sync::Arc::new(aum_research::PgKnowledgeStore::new(pool.clone()));
        let collab_store = std::sync::Arc::new(aum_collaboration::PgForumStore::new(pool.clone()));
        let ai_store = std::sync::Arc::new(aum_ai::PgModelStore::new(pool.clone()));
        let ip_store = std::sync::Arc::new(aum_ip::PgLicenseStore::new(pool.clone()));
        let reg_store = std::sync::Arc::new(aum_regulatory::PgDusTestStore::new(pool.clone()));
        let market_store = std::sync::Arc::new(aum_marketplace::PgOrderStore::new(pool.clone()));
        let admin_store = std::sync::Arc::new(aum_admin::PgUserStore::new(pool.clone()));
        let admin_settings_store =
            std::sync::Arc::new(aum_admin::PgSystemSettingStore::new(pool.clone()));
        let admin_notifications_store =
            std::sync::Arc::new(aum_admin::PgNotificationStore::new(pool.clone()));
        let admin_workflows_store =
            std::sync::Arc::new(aum_admin::PgWorkflowStore::new(pool.clone()));
        let admin_backups_store = std::sync::Arc::new(aum_admin::PgBackupStore::new(pool.clone()));
        let admin_dd_store =
            std::sync::Arc::new(aum_admin::PgDataDictionaryStore::new(pool.clone()));
        let pg_membership_resolver = aum_admin::PgMembershipResolver::new(pool.clone());
        let membership_resolver: Option<std::sync::Arc<dyn aum_admin::MembershipResolver>> =
            Some(std::sync::Arc::new(pg_membership_resolver));
        let data_store = std::sync::Arc::new(aum_data::PgRecordStore::new(pool.clone()));
        let consent_store = std::sync::Arc::new(aum_data::PgConsentStore::new(pool.clone()));
        let mon_store = std::sync::Arc::new(aum_monitoring::PgMetricStore::new(pool.clone()));
        let dev_store = std::sync::Arc::new(aum_developer::PgToolStore::new(pool.clone()));
        #[cfg(feature = "neo4j")]
        {
            if let (Ok(uri), Ok(password)) =
                (std::env::var("NEO4J_URI"), std::env::var("NEO4J_PASSWORD"))
            {
                if !uri.trim().is_empty() && !password.trim().is_empty() {
                    let user = std::env::var("NEO4J_USER").unwrap_or_else(|_| "neo4j".to_string());
                    if let Ok(config) = neo4rs::ConfigBuilder::default()
                        .uri(&uri)
                        .user(&user)
                        .password(&password)
                        .build()
                    {
                        if let Ok(graph) = neo4rs::Graph::connect(config) {
                            let _store = aum_graph::Neo4jGraphStore::new(graph, pool.clone());
                        }
                    }
                }
            }
        }
        let oidc = aum_gateway::OidcConfig::from_env()
            .map(aum_gateway::OidcVerifier::new)
            .map(std::sync::Arc::new);
        let membership_resolver = membership_resolver.clone();
        let session_store = std::sync::Arc::new(aum_gateway::PgSessionStore::new(pool.clone()));
        let session_manager = std::sync::Arc::new(aum_gateway::SessionManager::new(session_store));
        let auth_state = aum_gateway::AuthState {
            users: admin_store.clone() as std::sync::Arc<dyn aum_admin::UserStore>,
            jwt_secret: jwt_secret.clone(),
            oidc: oidc.clone(),
            membership_resolver: membership_resolver.clone(),
            sessions: session_manager.clone(),
        };

        // Spawn the second PostgreSQL germplasm search worker.
        {
            let ws = germ_state.clone();
            tokio::spawn(async move {
                aum_germplasm::run_germplasm_search_worker(ws).await;
            });
        }
        let research_url = std::env::var("REEVU_RESEARCH_DATABASE_URL").ok();
        let tool_reg = std::sync::Arc::new(
            aum_reevu::tools::postgres_registry(&pool, &worker_user.0, research_url.as_deref())
                .await,
        );
        let seedbank_store = std::sync::Arc::new(aum_seedbank::PgSeedBankStore::new(pool.clone()));
        let transaction_reads =
            std::env::var("AUM_BRAPI_SEED_LOT_TRANSACTIONS").as_deref() == Ok("1");
        let transaction_writes = transaction_reads
            && std::env::var("AUM_BRAPI_SEED_LOT_TRANSACTION_WRITES").as_deref() == Ok("1");
        let transactions = if transaction_reads {
            aum_seedbank::transaction_routes(
                seedbank_store.clone(),
                seedlot.clone(),
                transaction_writes,
            )
        } else {
            Router::new()
        };
        Router::new()
            .merge(transactions)
            .nest(
                "/api/v2",
                aum_germplasm::routes::routes_with_profile(
                    germ_state.clone(),
                    if matches!(
                        std::env::var("AUM_ENV").as_deref(),
                        Ok("development") | Ok("test")
                    ) {
                        aum_germplasm::UnscopedAccess::Allowed
                    } else {
                        aum_germplasm::UnscopedAccess::Denied
                    },
                    germplasm_profile,
                ),
            )
            .merge(brapi_routes(
                germ_state.clone(),
                if matches!(
                    std::env::var("AUM_ENV").as_deref(),
                    Ok("development") | Ok("test")
                ) {
                    aum_germplasm::UnscopedAccess::Allowed
                } else {
                    aum_germplasm::UnscopedAccess::Denied
                },
                germplasm_profile,
                transaction_reads.then(|| {
                    seedbank_store.clone()
                        as std::sync::Arc<dyn aum_contracts::SeedLotBalanceReader>
                }),
            ))
            .nest("/api/v2", core_routes(core_state.clone()))
            .merge(core_brapi_routes(
                core_state.clone(),
                &[
                    aum_genotyping::brapi::READ_PROFILE,
                    aum_genotyping::brapi::SAMPLE_READS,
                    aum_genotyping::brapi::REFERENCE_READS,
                    aum_genotyping::brapi::MAPPED_COORDINATE_READS,
                    aum_genotyping::brapi::GENOTYPE_EXCHANGE_READS,
                    aum_phenotyping::brapi::READ_PROFILE,
                    aum_phenotyping::brapi::STANDARD_VARIABLE_READS,
                    aum_phenotyping::brapi::FIELDBOOK_READS,
                    aum_phenotyping::brapi::PLOT_EVENT_READS,
                    aum_phenotyping::brapi::plot_image_read_profile(&pheno_state),
                    aum_germplasm::brapi::LINEAGE_READS,
                    aum_germplasm::brapi::SEED_LOT_READS,
                    germplasm_profile.calls(),
                    aum_seedbank::transaction_read_profile(transaction_reads),
                ],
                &[
                    aum_phenotyping::brapi::FIELDBOOK_POSTS,
                    aum_genotyping::brapi::SAMPLE_POSTS,
                    aum_seedbank::transaction_write_profile(transaction_writes),
                ],
            ))
            .nest("/api/v2", pheno_routes(pheno_state.clone()))
            .merge(pheno_brapi_routes(pheno_state.clone()))
            .nest("/api/v2", geno_routes(geno_state.clone()))
            .merge(geno_brapi_routes(geno_state.clone()))
            .nest(
                "/api/v2",
                aum_genx::routes(aum_genx::AppState {
                    job_store: genx_store.clone(),
                    model_store: std::sync::Arc::new(aum_genx::PgModelStore::new(pool.clone())),
                    provenance_store: std::sync::Arc::new(aum_genx::PgProvenanceStore::new(
                        pool.clone(),
                    )),
                    analysis_run_store,
                }),
            )
            .nest("/api/v2", {
                let breeding_cell_store =
                    std::sync::Arc::new(aum_breeding::PgCellStore::new(pool.clone()));
                aum_breeding::cell::routes(aum_breeding::cell::AppState::new(breeding_cell_store))
                    .layer(axum::middleware::from_fn(breeding_rate_limit))
            })
            .nest(
                "/api/v2",
                genomics_routes(aum_genomics::AppState {
                    store: genomics_store.clone(),
                }),
            )
            .nest(
                "/api/v2",
                field_routes(aum_field::AppState {
                    store: field_store.clone(),
                    event_store: field_event_store.clone(),
                }),
            )
            .nest(
                "/api/v2",
                inv_routes(aum_inventory::AppState {
                    store: inv_store.clone(),
                }),
            )
            .nest(
                "/api/v2",
                env_routes(aum_environment::AppState {
                    store: env_store.clone(),
                }),
            )
            .nest(
                "/api/v2",
                forecast_routes(aum_forecasting::AppState {
                    store: forecast_store.clone(),
                }),
            )
            .nest(
                "/api/v2",
                research_routes(aum_research::AppState {
                    store: research_store.clone(),
                    knowledge_store: knowledge_store.clone(),
                }),
            )
            .nest(
                "/api/v2",
                collab_routes(aum_collaboration::AppState {
                    store: collab_store.clone(),
                }),
            )
            .nest(
                "/api/v2",
                ai_routes(aum_ai::AppState {
                    store: ai_store.clone(),
                }),
            )
            .nest(
                "/api/v2",
                reevu_routes(ReevuState::new(tool_reg.clone(), Some(pool.clone()))),
            )
            .nest(
                "/api/v2",
                ip_routes(aum_ip::AppState {
                    store: ip_store.clone(),
                }),
            )
            .nest(
                "/api/v2",
                reg_routes(aum_regulatory::AppState {
                    store: reg_store.clone(),
                }),
            )
            .nest(
                "/api/v2",
                aum_regulatory::dus_adapter_routes(aum_regulatory::AppState {
                    store: reg_store.clone(),
                }),
            )
            .nest(
                "/api/v2",
                market_routes(aum_marketplace::AppState {
                    store: market_store.clone(),
                }),
            )
            .nest(
                "/api/v2",
                admin_routes(aum_admin::AppState {
                    store: admin_store.clone(),
                    system_settings: admin_settings_store.clone(),
                    notifications: admin_notifications_store.clone(),
                    workflows: admin_workflows_store.clone(),
                    backups: admin_backups_store.clone(),
                    data_dictionary: admin_dd_store.clone(),
                }),
            )
            .nest(
                "/api/v2",
                seedbank_routes(SeedBankState {
                    store: seedbank_store.clone(),
                }),
            )
            .nest(
                "/api/v2",
                aum_seedbank::movement_routes(seedbank_store, seedlot.clone()),
            )
            .nest(
                "/api/v2",
                audit_routes(AuditState {
                    store: std::sync::Arc::new(aum_audit::PgAuditStore::new(pool.clone())),
                }),
            )
            .nest(
                "/api/v2",
                data_routes(aum_data::AppState {
                    store: data_store.clone(),
                    consents: consent_store.clone(),
                }),
            )
            .nest(
                "/api/v2",
                mon_routes(aum_monitoring::AppState {
                    store: mon_store.clone(),
                }),
            )
            .nest(
                "/api/v2",
                aum_monitoring::audit_routes(aum_monitoring::AuditState {
                    store: std::sync::Arc::new(aum_monitoring::PgAuditStore::new(pool.clone())),
                }),
            )
            .nest(
                "/api/v2",
                aum_monitoring::governance_routes(aum_monitoring::GovernanceState {
                    registry: std::sync::Arc::new(
                        aum_monitoring::GovernanceRegistry::with_defaults(),
                    ),
                }),
            )
            .nest(
                "/api/v2",
                aum_monitoring::compliance_routes(aum_monitoring::ComplianceState {
                    audit: std::sync::Arc::new(aum_monitoring::PgAuditStore::new(pool.clone())),
                    policy: aum_monitoring::CompliancePolicy::default(),
                }),
            )
            .nest(
                "/api/v2",
                dev_routes(aum_developer::AppState {
                    store: dev_store.clone(),
                }),
            )
            .nest("/api/v2", compute_routes(ComputeState {}))
            .nest("/api/v2", aum_gateway::session_routes(auth_state.clone()))
            .nest("/api/v2", permission_routes())
            .merge(aum_gateway::auth_routes(aum_gateway::AuthState {
                users: admin_store.clone() as std::sync::Arc<dyn aum_admin::UserStore>,
                jwt_secret: jwt_secret.clone(),
                oidc: oidc.clone(),
                membership_resolver: membership_resolver.clone(),
                sessions: session_manager.clone(),
            }))
            .route("/health", axum::routing::get(|| async { "ok" }))
            .route(
                "/health/ready",
                axum::routing::get(
                    move || async move { postgres_readiness(&pool, &worker_pool).await },
                ),
            )
            .route("/health/region", axum::routing::get(region_health))
            .route("/health/graph", axum::routing::get(graph_health))
            .fallback(fallback_handler)
            .layer(axum::middleware::from_fn_with_state(
                auth_state.clone(),
                aum_gateway::auth_middleware,
            ))
    } else {
        panic!(
            "DATABASE_URL is required; refusing to fall back to in-memory stores for authoritative data"
        )
    }
}

async fn postgres_readiness(
    runtime_pool: &sqlx::PgPool,
    worker_pool: &sqlx::PgPool,
) -> (StatusCode, &'static str) {
    let result = tokio::time::timeout(Duration::from_secs(2), async {
        tokio::try_join!(
            sqlx::query("SELECT 1").execute(runtime_pool),
            sqlx::query("SELECT 1").execute(worker_pool),
        )
    })
    .await;
    if matches!(result, Ok(Ok(_))) {
        (StatusCode::OK, "ok")
    } else {
        (StatusCode::SERVICE_UNAVAILABLE, "unavailable")
    }
}

async fn region_health() -> String {
    std::env::var("AUM_REGION")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "default".to_string())
}

#[cfg(feature = "neo4j")]
async fn graph_health() -> String {
    let uri = match std::env::var("NEO4J_URI") {
        Ok(v) if !v.trim().is_empty() => v,
        _ => return "not_configured".to_string(),
    };
    let user = std::env::var("NEO4J_USER").unwrap_or_else(|_| "neo4j".to_string());
    let password = match std::env::var("NEO4J_PASSWORD") {
        Ok(v) if !v.trim().is_empty() => v,
        _ => return "not_configured: missing NEO4J_PASSWORD".to_string(),
    };
    let config = match neo4rs::ConfigBuilder::default()
        .uri(&uri)
        .user(&user)
        .password(&password)
        .build()
    {
        Ok(c) => c,
        Err(_) => return "invalid_config".to_string(),
    };
    let graph = match neo4rs::Graph::connect(config) {
        Ok(g) => g,
        Err(_) => return "unavailable".to_string(),
    };
    match graph.execute(neo4rs::query("RETURN 1")).await {
        Ok(mut r) => match r.next().await {
            Ok(Some(_)) => "ok".to_string(),
            Ok(None) => "unavailable".to_string(),
            Err(_) => "unavailable".to_string(),
        },
        Err(_) => "unavailable".to_string(),
    }
}

#[cfg(not(feature = "neo4j"))]
async fn graph_health() -> String {
    "not_configured (neo4j feature disabled)".to_string()
}
