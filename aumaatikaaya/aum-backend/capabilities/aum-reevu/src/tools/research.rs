//! Optional, read-only PostgreSQL connection for typed application reads.
//! The application pool is used only to compare connection targets. It is
//! never handed to tools or used as a fallback for research queries.
use super::{
    AccessionGetTool, AccessionQueryTool, GermplasmSearchTool, ProgramQueryTool, ReadStores,
    SampleQueryTool, StudyQueryTool, ToolRegistry, TraitObservationSearchTool, TrialQueryTool,
};
use sqlx::{
    PgConnection, PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use std::{sync::Arc, time::Duration};

const READER: &str = "aum_reevu_reader";

async fn verified(connection: &mut PgConnection) -> sqlx::Result<bool> {
    sqlx::query_scalar(include_str!("research_checks.sql"))
        .fetch_one(connection)
        .await
}

async fn connect(app: &PgPool, worker: &str, url: &str) -> Option<PgPool> {
    let target = app.connect_options();
    let options = url.parse::<PgConnectOptions>().ok()?;
    if options.get_username() != READER
        || target.get_username() == READER
        || worker == READER
        || target.get_database().is_none()
        || options.get_database() != target.get_database()
        || options.get_host() != target.get_host()
        || options.get_socket() != target.get_socket()
        || options.get_port() != target.get_port()
    {
        return None;
    }
    let options = options.application_name("reevu-research").options([
        ("default_transaction_read_only", "on"),
        ("row_security", "on"),
        ("search_path", "pg_catalog,reevu_research,pg_temp"),
        ("statement_timeout", "10000"),
    ]);
    PgPoolOptions::new()
        .max_connections(4)
        .acquire_timeout(Duration::from_secs(3))
        .after_connect(|connection, _| {
            Box::pin(async move {
                if verified(connection).await? {
                    Ok(())
                } else {
                    Err(sqlx::Error::Protocol(
                        "REEVU research permissions rejected".into(),
                    ))
                }
            })
        })
        .before_acquire(|connection, _| Box::pin(verified(connection)))
        .connect_with(options)
        .await
        .ok()
}

/// Register database tools only when the dedicated reader passes verification.
/// The operator-published metadata index does not depend on database access.
pub async fn postgres_registry(
    app: &PgPool,
    worker: &str,
    research_url: Option<&str>,
) -> ToolRegistry {
    let mut registry = ToolRegistry::new();
    let pool = match research_url.filter(|url| !url.trim().is_empty()) {
        Some(url) => {
            let pool = connect(app, worker, url.trim()).await;
            if pool.is_none() {
                tracing::warn!(
                    "REEVU database tools disabled: verify research endpoint, roles and grants"
                );
            }
            pool
        }
        None => None,
    };
    let Some(pool) = pool else {
        super::reads::register_library(&mut registry);
        return registry;
    };

    let observations = Arc::new(aum_phenotyping::PgObservationStore::new(pool.clone()));
    let stores = ReadStores {
        programs: Arc::new(aum_core::PgProgramStore::new(pool.clone())),
        studies: Arc::new(aum_core::PgStudyStore::new(pool.clone())),
        trials: Arc::new(aum_core::PgTrialStore::new(pool.clone())),
        germplasm: Arc::new(aum_germplasm::PgGermplasmStore::new(pool.clone())),
        plots: Arc::new(aum_phenotyping::PgObservationUnitStore::new(pool.clone())),
        observations: observations.clone(),
        standards: Some(observations),
    };
    registry.register(Arc::new(ProgramQueryTool {
        store: stores.programs.clone(),
    }));
    registry.register(Arc::new(StudyQueryTool {
        store: stores.studies.clone(),
    }));
    registry.register(Arc::new(TrialQueryTool {
        store: stores.trials.clone(),
    }));
    registry.register(Arc::new(AccessionQueryTool {
        store: stores.germplasm.clone(),
    }));
    registry.register(Arc::new(SampleQueryTool {
        store: Arc::new(aum_genotyping::PgSampleStore::new(pool.clone())),
    }));
    registry.register(Arc::new(GermplasmSearchTool {
        store: stores.germplasm.clone(),
        observations: stores.observations.clone(),
    }));
    registry.register(Arc::new(AccessionGetTool {
        store: stores.germplasm.clone(),
        observations: stores.observations.clone(),
    }));
    registry.register(Arc::new(TraitObservationSearchTool {
        observations: stores.observations.clone(),
        germplasm: stores.germplasm.clone(),
        variables: Arc::new(aum_phenotyping::PgVariableStore::new(pool)),
    }));
    stores.register(&mut registry);
    registry
}
