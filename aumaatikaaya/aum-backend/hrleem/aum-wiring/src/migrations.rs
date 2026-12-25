//! Apply capability-owned migrations in dependency order.

use sqlx::PgPool;

/// Apply the database schema without constructing an API router or starting workers.
///
/// `DATABASE_URL` takes precedence when set, for compatibility with existing
/// invocations. Use `MIGRATOR_DATABASE_URL` alone for role-separated deployments.
pub async fn migrate_from_env() {
    let url = std::env::var("DATABASE_URL")
        .or_else(|_| std::env::var("MIGRATOR_DATABASE_URL"))
        .unwrap_or_else(|_| {
            panic!("configuration error: migrate requires MIGRATOR_DATABASE_URL or DATABASE_URL")
        });
    let url = url.trim();
    assert!(
        !url.is_empty(),
        "configuration error: migration database URL must not be empty"
    );
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect(url)
        .await
        .unwrap_or_else(|e| panic!("migration database connection failed: {e}"));
    apply(&pool).await;
    pool.close().await;
}

pub(crate) async fn apply(pool: &PgPool) {
    // Crossing projects reference organization-owned programs.
    aum_core::PgProgramStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig core");
    aum_germplasm::PgGermplasmStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig germ");
    aum_search::PgSearchJobStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig search");
    aum_core::PgCommonCropNameStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig crop names");
    aum_phenotyping::PgTraitStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig pheno");
    aum_genotyping::PgSampleStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig geno");
    aum_genx::PgJobStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig genx");
    aum_genx::PgAnalysisRunStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig analysis runs");
    aum_breeding::PgCrossStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig breeding");
    aum_genomics::PgVariantStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig genomics");
    aum_field::PgFieldStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig field");
    aum_field::PgFieldEventStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig field events");
    aum_inventory::PgItemStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig inv");
    aum_environment::PgStationStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig env");
    aum_forecasting::PgForecastStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig forecast");
    aum_research::PgReportStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig research");
    aum_research::PgKnowledgeStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig knowledge");
    aum_collaboration::PgForumStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig collab");
    aum_ai::PgModelStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig ai");
    aum_ip::PgLicenseStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig ip");
    aum_regulatory::PgDusTestStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig reg");
    aum_marketplace::PgOrderStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig market");
    aum_admin::PgUserStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig admin");
    aum_admin::PgSystemSettingStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig admin settings");
    aum_admin::PgNotificationStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig admin notifications");
    aum_admin::PgWorkflowStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig admin workflows");
    aum_admin::PgBackupStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig admin backups");
    aum_admin::PgDataDictionaryStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig admin dd");
    aum_admin::PgMembershipResolver::new(pool.clone())
        .migrate()
        .await
        .expect("mig membership");
    aum_data::PgRecordStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig data");
    aum_data::PgConsentStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig data consents");
    aum_monitoring::PgMetricStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig mon");
    aum_developer::PgToolStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig dev");
    aum_reevu::PgConversationStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig conv");
    aum_reevu::PgCaseFileStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig case");
    aum_reevu::PgRunEventStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig run");
    aum_reevu::PgTodoStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig todo");
    aum_reevu::PgMessageStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig read state");
    aum_gateway::PgSessionStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig sessions");
    aum_breeding::PgCellStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig breeding cell");
    aum_reevu::PgFeedbackStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig reevu feedback");
    aum_reevu::pg::migrate_private_storage(pool)
        .await
        .expect("mig scoped REEVU storage");
    aum_seedbank::PgSeedBankStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig seedbank");
    aum_audit::PgAuditStore::new(pool.clone())
        .migrate()
        .await
        .expect("mig audit");
}
