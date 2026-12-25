use crate::field_measurements;
use async_trait::async_trait;
use aum_contracts::{
    ContractError, CorrectObservation, FieldBatchReading, FieldBatchSource, FieldBatchSummary,
    FieldMeasurementRow, FieldTrait, FieldVariable, Method, MethodStore, Observation,
    ObservationCorrection, ObservationEditor, ObservationStore, ObservationUnit,
    ObservationUnitFilter, ObservationUnitStore, PlotGridPosition, RegisterFieldMeasurementBatch,
    RegisterFieldTrait, RegisterMethod, RegisterObservation, RegisterObservationUnit,
    RegisterScale, RegisterTrait, RegisterVariable, Result, Scale, ScaleStore, Trait, TraitStore,
    Variable, VariableStore,
};
use sqlx::{PgPool, types::Json};
use uuid::Uuid;

mod fieldbook_access;
mod fieldbook_export;
mod plot_events;
mod plot_images;
mod standard_variables;

fn phenotyping_db_error(error: sqlx::Error) -> ContractError {
    match error.as_database_error().and_then(|e| e.constraint()) {
        Some("observation_units_assigned_plot_key") => {
            ContractError::Conflict("A plot with this name already exists in the study".into())
        }
        Some("observation_unit_grid_key") => ContractError::Conflict(
            "A plot already occupies this grid position in the study".into(),
        ),
        Some("observation_units_tenant_accession_fk" | "observations_tenant_accession_fk") => {
            ContractError::Invalid("Accession not found in your organization".into())
        }
        Some("observation_units_assigned_study" | "observation_units_tenant_assigned_study_fk") => {
            ContractError::Invalid("An assigned plot requires a study".into())
        }
        Some("observations_tenant_unit_fk") => {
            ContractError::Invalid("Plot not found in your organization".into())
        }
        _ => ContractError::Internal(error.to_string()),
    }
}

async fn phenotyping_tx(
    pool: &PgPool,
    tenant_id: Uuid,
) -> Result<sqlx::Transaction<'_, sqlx::Postgres>> {
    let mut tx = pool.begin().await.map_err(phenotyping_db_error)?;
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tenant_id.to_string())
        .execute(&mut *tx)
        .await
        .map_err(phenotyping_db_error)?;
    Ok(tx)
}

/// PostgreSQL-backed store.
pub struct PgTraitStore {
    pool: PgPool,
}
impl PgTraitStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        let sql = r#"CREATE TABLE IF NOT EXISTS traits (id UUID PRIMARY KEY, name TEXT NOT NULL, description TEXT);
CREATE TABLE IF NOT EXISTS methods (id UUID PRIMARY KEY, name TEXT NOT NULL, description TEXT);
CREATE TABLE IF NOT EXISTS variables (id UUID PRIMARY KEY, name TEXT NOT NULL, trait_id UUID);
CREATE TABLE IF NOT EXISTS scales (id UUID PRIMARY KEY, name TEXT NOT NULL, data_type TEXT);
CREATE TABLE IF NOT EXISTS observation_units (id UUID PRIMARY KEY, name TEXT NOT NULL, study_id UUID, tenant_id UUID);
ALTER TABLE observation_units ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM observation_units WHERE tenant_id IS NULL) THEN RAISE EXCEPTION 'observation_units contains records without tenant ownership; explicit remediation required'; END IF;
END $$;
ALTER TABLE observation_units ALTER COLUMN tenant_id SET NOT NULL;
CREATE INDEX IF NOT EXISTS observation_units_tenant_id_idx ON observation_units (tenant_id);
ALTER TABLE observation_units ENABLE ROW LEVEL SECURITY;
ALTER TABLE observation_units FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='observation_units' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON observation_units USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid) WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
CREATE TABLE IF NOT EXISTS observations (id UUID PRIMARY KEY, observation_unit_id UUID, accession_id UUID, tenant_id UUID, variable_id UUID, value TEXT, unit TEXT);
ALTER TABLE observations ADD COLUMN IF NOT EXISTS accession_id UUID;
ALTER TABLE observations ADD COLUMN IF NOT EXISTS tenant_id UUID;
ALTER TABLE observations ADD COLUMN IF NOT EXISTS unit TEXT;
-- Fail-closed legacy tenant ownership check.
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM observations WHERE tenant_id IS NULL) THEN
    RAISE EXCEPTION 'observations contains records without tenant ownership; explicit remediation required before migration can continue';
  END IF;
END $$;
ALTER TABLE observations ALTER COLUMN tenant_id SET NOT NULL;
CREATE INDEX IF NOT EXISTS observations_tenant_id_idx ON observations (tenant_id);
ALTER TABLE observations ENABLE ROW LEVEL SECURITY;
ALTER TABLE observations FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='observations' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON observations
      USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid)
      WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
-- Optional accession reference integrity (cross-capability, conditional on accessions table).
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM information_schema.tables WHERE table_schema = current_schema() AND table_name = 'accessions') THEN
    IF EXISTS (SELECT 1 FROM observations o WHERE o.accession_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM accessions a WHERE a.tenant_id = o.tenant_id AND a.id = o.accession_id)) THEN
      RAISE EXCEPTION 'observations.accession_id references missing or cross-tenant accessions; explicit remediation required before migration can continue';
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname = current_schema() AND c.conname = 'observations_tenant_accession_fk') THEN
      ALTER TABLE observations ADD CONSTRAINT observations_tenant_accession_fk FOREIGN KEY (tenant_id, accession_id) REFERENCES accessions (tenant_id, id) ON DELETE RESTRICT;
    END IF;
  END IF;
END $$;
CREATE TABLE IF NOT EXISTS images (id UUID PRIMARY KEY, name TEXT NOT NULL, content_url TEXT);
CREATE TABLE IF NOT EXISTS ontologies (id UUID PRIMARY KEY, name TEXT NOT NULL, version TEXT);
CREATE TABLE IF NOT EXISTS events (id UUID PRIMARY KEY, name TEXT NOT NULL, event_type TEXT, observation_unit_id UUID, tenant_id UUID);
ALTER TABLE events ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM events WHERE tenant_id IS NULL) THEN RAISE EXCEPTION 'events contains records without tenant ownership; explicit remediation required'; END IF;
END $$;
ALTER TABLE events ALTER COLUMN tenant_id SET NOT NULL;
CREATE INDEX IF NOT EXISTS events_tenant_id_idx ON events (tenant_id);
ALTER TABLE events ENABLE ROW LEVEL SECURITY;
ALTER TABLE events FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='events' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON events USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid) WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;"#;
        sqlx::raw_sql(sql)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::raw_sql(include_str!("../migrations/002_field_measurements.sql"))
            .execute(&self.pool)
            .await
            .map_err(phenotyping_db_error)?;
        sqlx::raw_sql(include_str!(
            "../migrations/003_field_traits_and_corrections.sql"
        ))
        .execute(&self.pool)
        .await
        .map_err(phenotyping_db_error)?;
        sqlx::raw_sql(include_str!(
            "../migrations/004_field_measurement_batches.sql"
        ))
        .execute(&self.pool)
        .await
        .map_err(phenotyping_db_error)?;
        sqlx::raw_sql(include_str!("../migrations/005_plot_layouts.sql"))
            .execute(&self.pool)
            .await
            .map_err(phenotyping_db_error)?;
        sqlx::raw_sql(include_str!("../migrations/006_standard_variables.sql"))
            .execute(&self.pool)
            .await
            .map_err(phenotyping_db_error)?;
        sqlx::raw_sql(include_str!("../migrations/007_field_batch_source.sql"))
            .execute(&self.pool)
            .await
            .map_err(phenotyping_db_error)?;
        sqlx::raw_sql(include_str!("../migrations/008_plot_events.sql"))
            .execute(&self.pool)
            .await
            .map_err(phenotyping_db_error)?;
        sqlx::raw_sql(include_str!(
            "../migrations/009_field_measurement_exports.sql"
        ))
        .execute(&self.pool)
        .await
        .map_err(phenotyping_db_error)?;
        sqlx::raw_sql(include_str!(
            "../migrations/010_quarantine_legacy_images.sql"
        ))
        .execute(&self.pool)
        .await
        .map_err(phenotyping_db_error)?;
        sqlx::raw_sql(include_str!(
            "../migrations/011_field_measurement_reads.sql"
        ))
        .execute(&self.pool)
        .await
        .map_err(phenotyping_db_error)?;
        sqlx::raw_sql(include_str!(
            "../migrations/012_brapi_measurement_reads.sql"
        ))
        .execute(&self.pool)
        .await
        .map_err(phenotyping_db_error)?;
        sqlx::raw_sql(include_str!(
            "../migrations/013_field_measurement_creations.sql"
        ))
        .execute(&self.pool)
        .await
        .map_err(phenotyping_db_error)?;
        sqlx::raw_sql(include_str!(
            "../migrations/014_field_batch_observation_lookup.sql"
        ))
        .execute(&self.pool)
        .await
        .map_err(phenotyping_db_error)?;
        sqlx::raw_sql(include_str!("../migrations/015_plot_image_uploads.sql"))
            .execute(&self.pool)
            .await
            .map_err(phenotyping_db_error)?;
        sqlx::raw_sql(include_str!(
            "../migrations/016_plot_image_metadata_reads.sql"
        ))
        .execute(&self.pool)
        .await
        .map_err(phenotyping_db_error)?;
        sqlx::raw_sql(include_str!("../migrations/017_plot_event_reads.sql"))
            .execute(&self.pool)
            .await
            .map_err(phenotyping_db_error)?;
        Ok(())
    }
}
#[async_trait]
impl TraitStore for PgTraitStore {
    async fn register(&self, input: RegisterTrait) -> Result<Trait> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO traits (id, name, description) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(&input.name)
            .bind(&input.description)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Trait {
            id,
            name: input.name,
            description: input.description,
        })
    }
    async fn get(&self, id: Uuid) -> Result<Trait> {
        let row: Option<(Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, description FROM traits WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, description)) => Ok(Trait {
                id,
                name,
                description,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Trait>> {
        let rows: Vec<(Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, description FROM traits")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, description)| Trait {
                id,
                name,
                description,
            })
            .collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Trait>> {
        let rows: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT id, name, description FROM traits ORDER BY id LIMIT $1 OFFSET $2",
        )
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, description)| Trait {
                id,
                name,
                description,
            })
            .collect())
    }
    async fn count(&self) -> Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM traits")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
}

/// PostgreSQL-backed store.
pub struct PgMethodStore {
    pool: PgPool,
}
impl PgMethodStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        Ok(())
    }
}
#[async_trait]
impl MethodStore for PgMethodStore {
    async fn register(&self, input: RegisterMethod) -> Result<Method> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO methods (id, name, description) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(&input.name)
            .bind(&input.description)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Method {
            id,
            name: input.name,
            description: input.description,
        })
    }
    async fn get(&self, id: Uuid) -> Result<Method> {
        let row: Option<(Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, description FROM methods WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, description)) => Ok(Method {
                id,
                name,
                description,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Method>> {
        let rows: Vec<(Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, description FROM methods")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, description)| Method {
                id,
                name,
                description,
            })
            .collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Method>> {
        let rows: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT id, name, description FROM methods ORDER BY id LIMIT $1 OFFSET $2",
        )
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, description)| Method {
                id,
                name,
                description,
            })
            .collect())
    }
    async fn count(&self) -> Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM methods")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
}

/// PostgreSQL-backed store.
pub struct PgVariableStore {
    pool: PgPool,
}
impl PgVariableStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        Ok(())
    }
}
#[async_trait]
impl VariableStore for PgVariableStore {
    async fn register(&self, input: RegisterVariable) -> Result<Variable> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO variables (id, name, trait_id) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(&input.name)
            .bind(input.trait_id)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Variable {
            id,
            name: input.name,
            trait_id: input.trait_id,
        })
    }
    async fn get(&self, id: Uuid) -> Result<Variable> {
        let row: Option<(Uuid, String, Option<Uuid>)> =
            sqlx::query_as("SELECT id, name, trait_id FROM variables WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, trait_id)) => Ok(Variable { id, name, trait_id }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Variable>> {
        let rows: Vec<(Uuid, String, Option<Uuid>)> =
            sqlx::query_as("SELECT id, name, trait_id FROM variables")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, trait_id)| Variable { id, name, trait_id })
            .collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Variable>> {
        let rows: Vec<(Uuid, String, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, name, trait_id FROM variables ORDER BY id LIMIT $1 OFFSET $2",
        )
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, trait_id)| Variable { id, name, trait_id })
            .collect())
    }
    async fn count(&self) -> Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM variables")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
}

/// PostgreSQL-backed store.
pub struct PgScaleStore {
    pool: PgPool,
}
impl PgScaleStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        Ok(())
    }
}
#[async_trait]
impl ScaleStore for PgScaleStore {
    async fn register(&self, input: RegisterScale) -> Result<Scale> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        let unit = input
            .unit
            .as_deref()
            .map(|unit| crate::standard_variables::validate_text(unit, 32, "a scale unit"))
            .transpose()?;
        sqlx::query("INSERT INTO scales (id, name, data_type, unit) VALUES ($1, $2, $3, $4)")
            .bind(id)
            .bind(&input.name)
            .bind(&input.data_type)
            .bind(&unit)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Scale {
            id,
            name: input.name,
            data_type: input.data_type,
            unit,
        })
    }
    async fn get(&self, id: Uuid) -> Result<Scale> {
        let row: Option<(Uuid, String, Option<String>, Option<String>)> =
            sqlx::query_as("SELECT id, name, data_type, unit FROM scales WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, data_type, unit)) => Ok(Scale {
                id,
                name,
                data_type,
                unit,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Scale>> {
        let rows: Vec<(Uuid, String, Option<String>, Option<String>)> =
            sqlx::query_as("SELECT id, name, data_type, unit FROM scales")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, data_type, unit)| Scale {
                id,
                name,
                data_type,
                unit,
            })
            .collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Scale>> {
        let rows: Vec<(Uuid, String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT id, name, data_type, unit FROM scales ORDER BY id LIMIT $1 OFFSET $2",
        )
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, data_type, unit)| Scale {
                id,
                name,
                data_type,
                unit,
            })
            .collect())
    }
    async fn count(&self) -> Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM scales")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
}

/// PostgreSQL-backed store.
pub struct PgObservationUnitStore {
    pool: PgPool,
}
impl PgObservationUnitStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        Ok(())
    }
}
macro_rules! observation_unit_fields {
    () => { "id, tenant_id, name, study_id, accession_id,
        CASE WHEN layout_id IS NOT NULL THEN jsonb_build_object(
            'replicate', layout_replicate, 'grid_row', layout_grid_row, 'grid_column', layout_grid_column
        ) END AS grid_position" };
}

mod plot_layouts;

type ObservationUnitRow = (
    Uuid,
    Uuid,
    String,
    Option<Uuid>,
    Option<Uuid>,
    Option<Json<PlotGridPosition>>,
);

fn to_observation_units(
    (id, tenant_id, name, study_id, accession_id, grid_position): ObservationUnitRow,
) -> ObservationUnit {
    ObservationUnit {
        id,
        tenant_id,
        name,
        study_id,
        accession_id,
        grid_position: grid_position.map(|position| position.0),
    }
}

#[async_trait]
impl ObservationUnitStore for PgObservationUnitStore {
    async fn register(
        &self,
        tenant_id: Uuid,
        input: RegisterObservationUnit,
    ) -> Result<ObservationUnit> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("Plot name is required".into()));
        }
        if input.accession_id.is_some() && input.study_id.is_none() {
            return Err(ContractError::Invalid(
                "An assigned plot requires a study".into(),
            ));
        }

        let mut tx = phenotyping_tx(&self.pool, tenant_id).await?;

        let row: ObservationUnitRow = sqlx::query_as(
            concat!("INSERT INTO observation_units (id, tenant_id, name, study_id, accession_id) VALUES ($1, $2, $3, $4, $5) RETURNING ", observation_unit_fields!())
        ).bind(Uuid::now_v7()).bind(tenant_id).bind(input.name).bind(input.study_id).bind(input.accession_id)
        .fetch_one(&mut *tx).await.map_err(phenotyping_db_error)?;
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(to_observation_units(row))
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<ObservationUnit> {
        let mut tx = phenotyping_tx(&self.pool, tenant_id).await?;
        let row: ObservationUnitRow = sqlx::query_as(concat!(
            "SELECT ",
            observation_unit_fields!(),
            " FROM observation_units WHERE tenant_id=$1 AND id=$2"
        ))
        .bind(tenant_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(phenotyping_db_error)?
        .ok_or(ContractError::NotFound)?;
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(to_observation_units(row))
    }
    async fn list(&self) -> Result<Vec<ObservationUnit>> {
        let rows: Vec<ObservationUnitRow> = sqlx::query_as(concat!(
            "SELECT ",
            observation_unit_fields!(),
            " FROM observation_units"
        ))
        .fetch_all(&self.pool)
        .await
        .map_err(phenotyping_db_error)?;
        Ok(rows.into_iter().map(to_observation_units).collect())
    }
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<ObservationUnit>> {
        self.list_paginated(tenant_id, usize::MAX, 0).await
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<ObservationUnit>> {
        let mut tx = phenotyping_tx(&self.pool, tenant_id).await?;
        let rows: Vec<ObservationUnitRow> = sqlx::query_as(concat!(
            "SELECT ",
            observation_unit_fields!(),
            " FROM observation_units WHERE tenant_id=$1 ORDER BY id LIMIT $2 OFFSET $3"
        ))
        .bind(tenant_id)
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .bind(i64::try_from(offset).unwrap_or(i64::MAX))
        .fetch_all(&mut *tx)
        .await
        .map_err(phenotyping_db_error)?;
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(rows.into_iter().map(to_observation_units).collect())
    }
    async fn list_for_study(
        &self,
        tenant_id: Uuid,
        id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<ObservationUnit>> {
        let mut tx = phenotyping_tx(&self.pool, tenant_id).await?;
        let rows: Vec<ObservationUnitRow> = sqlx::query_as(
            concat!("SELECT ", observation_unit_fields!(), " FROM observation_units WHERE tenant_id=$1 AND study_id=$2 ORDER BY id LIMIT $3 OFFSET $4")
        ).bind(tenant_id).bind(id).bind(i64::try_from(limit).unwrap_or(i64::MAX)).bind(i64::try_from(offset).unwrap_or(i64::MAX))
        .fetch_all(&mut *tx).await.map_err(phenotyping_db_error)?;
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(rows.into_iter().map(to_observation_units).collect())
    }
    async fn read_page(
        &self,
        tenant_id: Uuid,
        filter: ObservationUnitFilter,
        limit: usize,
        offset: usize,
    ) -> Result<(usize, Vec<ObservationUnit>)> {
        let mut tx = phenotyping_tx(&self.pool, tenant_id).await?;
        let (total, rows): (i64, Json<Vec<ObservationUnit>>) = sqlx::query_as(concat!(
            "WITH matches AS (
                SELECT ",
            observation_unit_fields!(),
            " FROM observation_units
                WHERE tenant_id = $1 AND ($2::uuid IS NULL OR study_id = $2)
                AND ($3::uuid IS NULL OR accession_id = $3) AND ($4::uuid IS NULL OR id = $4)
            ), page AS (SELECT * FROM matches ORDER BY id LIMIT $5 OFFSET $6)
            SELECT (SELECT count(*) FROM matches),
                   (SELECT coalesce(jsonb_agg(to_jsonb(page) ORDER BY id), '[]'::jsonb) FROM page)"
        ))
        .bind(tenant_id)
        .bind(filter.study_id)
        .bind(filter.accession_id)
        .bind(filter.id)
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .bind(i64::try_from(offset).unwrap_or(i64::MAX))
        .fetch_one(&mut *tx)
        .await
        .map_err(phenotyping_db_error)?;
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok((total as usize, rows.0))
    }
    async fn count(&self, tenant_id: Uuid) -> Result<usize> {
        let mut tx = phenotyping_tx(&self.pool, tenant_id).await?;
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM observation_units WHERE tenant_id=$1")
                .bind(tenant_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(phenotyping_db_error)?;
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(count as usize)
    }
}

/// PostgreSQL storage for observations and their attributed history.
pub struct PgObservationStore {
    pool: PgPool,
}
impl PgObservationStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        Ok(())
    }

    pub(crate) async fn brapi_observations(
        &self,
        tenant: Uuid,
        query: crate::brapi::fieldbook::ReadQuery,
        limit: usize,
        offset: i64,
        audit: Option<(
            &aum_gateway::AuthenticatedUser,
            crate::brapi::fieldbook::ReadSource,
        )>,
    ) -> Result<(
        usize,
        Vec<crate::brapi::fieldbook::StudyObservation>,
        Option<Uuid>,
    )> {
        let mut tx = phenotyping_tx(&self.pool, tenant).await?;
        let (total, Json(rows)): (i64, Json<Vec<_>>) = sqlx::query_as(
            "WITH matching AS NOT MATERIALIZED (
                SELECT o.*, p.study_id
                FROM observations o LEFT JOIN observation_units p
                  ON (p.tenant_id, p.id) = (o.tenant_id, o.observation_unit_id)
                WHERE o.tenant_id = $1
                  AND ($2::uuid IS NULL OR p.study_id = $2)
                  AND ($3::uuid IS NULL OR o.observation_unit_id = $3)
                  AND ($4::uuid IS NULL OR o.variable_id = $4)
                  AND ($5::uuid IS NULL OR o.id = $5)
                  AND ($6::uuid IS NULL OR o.accession_id = $6)
             ), requested_page AS (
                SELECT * FROM matching ORDER BY id LIMIT $7 OFFSET $8
             )
             SELECT (SELECT count(*) FROM matching),
                    COALESCE(jsonb_agg(to_jsonb(requested_page) ORDER BY id), '[]'::jsonb)
             FROM requested_page",
        )
        .bind(tenant)
        .bind(query.study_db_id)
        .bind(query.observation_unit_db_id)
        .bind(query.observation_variable_db_id)
        .bind(query.observation_db_id)
        .bind(query.germplasm_db_id)
        .bind(limit as i64)
        .bind(offset)
        .fetch_one(&mut *tx)
        .await
        .map_err(phenotyping_db_error)?;
        let receipt = match (audit, rows.as_slice()) {
            (Some((actor, source)), [_, ..]) => Some(
                fieldbook_access::record_brapi_read(&mut tx, tenant, actor, source, &rows).await?,
            ),
            _ => None,
        };
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok((total as usize, rows, receipt))
    }
}
macro_rules! observation_fields {
    () => { "id, tenant_id, observation_unit_id, accession_id, variable_id, value, unit, trait_name, field_trait_id, revision" };
}

type ObservationRow = (
    Uuid,
    Uuid,
    Option<Uuid>,
    Option<Uuid>,
    Option<Uuid>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<Uuid>,
    i32,
);

fn to_observations(
    (
        id,
        tenant_id,
        observation_unit_id,
        accession_id,
        variable_id,
        value,
        unit,
        trait_name,
        field_trait_id,
        revision,
    ): ObservationRow,
) -> Observation {
    Observation {
        id,
        tenant_id,
        observation_unit_id,
        accession_id,
        variable_id,
        value,
        unit,
        trait_name,
        field_trait_id,
        revision,
    }
}

async fn observation_page_for_unit(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tenant_id: Uuid,
    plot_id: Uuid,
    limit: usize,
    offset: usize,
) -> Result<Vec<Observation>> {
    let rows: Vec<ObservationRow> = sqlx::query_as(concat!(
        "SELECT ", observation_fields!(),
        " FROM observations WHERE tenant_id=$1 AND observation_unit_id=$2 ORDER BY id LIMIT $3 OFFSET $4"
    ))
    .bind(tenant_id)
    .bind(plot_id)
    .bind(i64::try_from(limit).unwrap_or(i64::MAX))
    .bind(i64::try_from(offset).unwrap_or(i64::MAX))
    .fetch_all(&mut **tx)
    .await
    .map_err(phenotyping_db_error)?;
    Ok(rows.into_iter().map(to_observations).collect())
}

type CorrectionRow = (
    Json<Observation>,
    Json<Observation>,
    Json<ObservationEditor>,
    String,
    i64,
);

fn correction_entry(
    (Json(before), Json(after), Json(actor), reason, changed_at_ms): CorrectionRow,
) -> ObservationCorrection {
    ObservationCorrection {
        before,
        after,
        actor,
        reason,
        changed_at_ms,
    }
}

macro_rules! field_trait_query {
    () => {
        "SELECT f.id, f.name, f.unit, CASE WHEN v.id IS NOT NULL THEN
          jsonb_build_object('id',v.id,'name',v.name,'method_name',m.name,'scale_name',s.name,'unit',s.unit)
          END AS variable FROM field_traits f
          LEFT JOIN field_trait_variables link ON (link.tenant_id,link.field_trait_id)=(f.tenant_id,f.id)
          LEFT JOIN variables v ON (v.tenant_id,v.id)=(link.tenant_id,link.variable_id)
          LEFT JOIN methods m ON m.id=v.method_id LEFT JOIN scales s ON s.id=v.scale_id"
    };
}

type FieldTraitRow = (Uuid, String, String, Option<Json<FieldVariable>>);

fn to_field_trait((id, name, unit, variable): FieldTraitRow) -> FieldTrait {
    FieldTrait {
        id,
        name,
        unit,
        variable: variable.map(|item| item.0),
    }
}

async fn field_trait(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tenant_id: Uuid,
    id: Uuid,
) -> Result<FieldTrait> {
    sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM field_traits WHERE tenant_id=$1 AND id=$2 FOR SHARE",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(phenotyping_db_error)?
    .ok_or(ContractError::NotFound)?;
    let row: FieldTraitRow = sqlx::query_as(concat!(
        field_trait_query!(),
        " WHERE f.tenant_id=$1 AND f.id=$2"
    ))
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(phenotyping_db_error)?
    .ok_or(ContractError::NotFound)?;
    Ok(to_field_trait(row))
}

#[derive(serde::Serialize)]
pub(crate) struct ObservationCreation {
    actor: ObservationEditor,
    recorded_at_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    batch: Option<ObservationCreationBatch>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct ObservationCreationBatch {
    id: Uuid,
    source: FieldBatchSource,
}

impl PgObservationStore {
    pub(crate) async fn measurement_creation(
        &self,
        tenant_id: Uuid,
        observation_id: Uuid,
    ) -> Result<Option<ObservationCreation>> {
        let mut tx = phenotyping_tx(&self.pool, tenant_id).await?;
        let rows: Vec<(Json<ObservationEditor>, i64, Option<Json<ObservationCreationBatch>>)> = sqlx::query_as(
            "WITH individual AS (
                SELECT actor, floor(extract(epoch FROM recorded_at) * 1000)::bigint AS recorded_at_ms,
                       NULL::jsonb AS batch
                FROM field_measurement_creations WHERE tenant_id=$1 AND observation_id=$2
             )
             SELECT actor, recorded_at_ms, batch FROM individual
             UNION ALL
             SELECT actor, (extract(epoch FROM recorded_at) * 1000)::bigint,
                    jsonb_build_object('id',id,'source',source)
             FROM field_measurement_batches
             WHERE tenant_id=$1 AND observation_ids @> ARRAY[$2]::uuid[]
               AND NOT EXISTS (SELECT 1 FROM individual)
             LIMIT 2",
        )
        .bind(tenant_id)
        .bind(observation_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(phenotyping_db_error)?;
        if rows.len() > 1 {
            return Err(ContractError::Internal(
                "Ambiguous field batch creation receipt".into(),
            ));
        }
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(rows
            .into_iter()
            .next()
            .map(|(Json(actor), recorded_at_ms, batch)| ObservationCreation {
                actor,
                recorded_at_ms,
                batch: batch.map(|Json(batch)| batch),
            }))
    }

    pub(crate) async fn register_measurement(
        &self,
        tenant_id: Uuid,
        mut input: RegisterObservation,
        actor: Option<ObservationEditor>,
    ) -> Result<Observation> {
        let mut tx = phenotyping_tx(&self.pool, tenant_id).await?;
        let requested_variable = input.variable_id;
        if let Some(id) = input.field_trait_id {
            let field = field_trait(&mut tx, tenant_id, id).await?;
            let variable = field.variable.map(|link| link.id);
            if requested_variable.is_some() && requested_variable != variable {
                return Err(ContractError::Invalid(
                    "The observation variable must match the approved field trait".into(),
                ));
            }
            if variable.is_some() && input.unit.as_ref().is_some_and(|unit| unit != &field.unit) {
                return Err(ContractError::Invalid(
                    "The measurement unit must match the approved scale".into(),
                ));
            }
            input.variable_id = variable;
            input.trait_name = Some(field.name);
            input.unit = Some(field.unit);
        } else if let Some(id) = input.variable_id {
            let scoped: bool =
                sqlx::query_scalar("SELECT tenant_id IS NOT NULL FROM variables WHERE id=$1")
                    .bind(id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(phenotyping_db_error)?
                    .ok_or(ContractError::NotFound)?;
            if scoped {
                return Err(ContractError::Invalid(
                    "Select a field trait mapped to the approved observation variable".into(),
                ));
            }
        }
        crate::validate_measurement(&input)?;

        if let Some(unit_id) = input.observation_unit_id {
            let assigned: Option<Option<Uuid>> = sqlx::query_scalar(
                "SELECT accession_id FROM observation_units WHERE tenant_id=$1 AND id=$2",
            )
            .bind(tenant_id)
            .bind(unit_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(phenotyping_db_error)?;
            let assigned = assigned.ok_or(ContractError::NotFound)?;
            if let Some(accession) = assigned {
                if input
                    .accession_id
                    .is_some_and(|requested| requested != accession)
                {
                    return Err(ContractError::Invalid(
                        "The accession must match the plot assignment".into(),
                    ));
                }
                input.accession_id = Some(accession);
            } else if input.trait_name.is_some() {
                return Err(ContractError::Invalid(
                    "Assign an accession to the plot before recording a measurement".into(),
                ));
            }
        }

        let id = input.request_id.unwrap_or_else(Uuid::now_v7);
        let inserted: Option<ObservationRow> = sqlx::query_as(concat!(
            "INSERT INTO observations (id, tenant_id, observation_unit_id, accession_id, variable_id,
                value, unit, trait_name, field_trait_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) ON CONFLICT (id) DO NOTHING RETURNING ",
            observation_fields!(),
        ))
        .bind(id).bind(tenant_id).bind(input.observation_unit_id).bind(input.accession_id)
        .bind(input.variable_id).bind(&input.value).bind(&input.unit).bind(&input.trait_name).bind(input.field_trait_id)
        .fetch_optional(&mut *tx).await.map_err(phenotyping_db_error)?;
        let row = if let Some(inserted) = inserted {
            if let Some(actor) = &actor {
                sqlx::query(
                    "INSERT INTO field_measurement_creations (tenant_id,observation_id,actor)
                     VALUES ($1,$2,$3)",
                )
                .bind(tenant_id)
                .bind(id)
                .bind(Json(actor))
                .execute(&mut *tx)
                .await
                .map_err(phenotyping_db_error)?;
            }
            to_observations(inserted)
        } else {
            let stored: ObservationRow = sqlx::query_as(concat!(
                "SELECT ",
                observation_fields!(),
                " FROM observations WHERE tenant_id=$1 AND id=$2",
            ))
            .bind(tenant_id)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(phenotyping_db_error)?
            .ok_or_else(field_measurements::request_conflict)?;
            if let Some(actor) = &actor {
                let matches_actor: Option<bool> = sqlx::query_scalar(
                    "SELECT actor->>'issuer'=$3 AND actor->>'subject'=$4
                     FROM field_measurement_creations WHERE tenant_id=$1 AND observation_id=$2",
                )
                .bind(tenant_id)
                .bind(id)
                .bind(&actor.issuer)
                .bind(&actor.subject)
                .fetch_optional(&mut *tx)
                .await
                .map_err(phenotyping_db_error)?;
                if matches_actor == Some(false) {
                    return Err(field_measurements::request_conflict());
                }
            }
            let current = to_observations(stored);
            let original: Option<Json<Observation>> = if current.revision > 0 {
                sqlx::query_scalar(
                    "SELECT before_snapshot FROM field_measurement_corrections
                      WHERE tenant_id=$1 AND observation_id=$2 AND revision=1",
                )
                .bind(tenant_id)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(phenotyping_db_error)?
            } else {
                None
            };
            let original = original.as_deref().unwrap_or(&current);
            if requested_variable.is_none() && input.field_trait_id.is_some() {
                input.variable_id = original.variable_id;
            }
            if !crate::same_measurement(original, &input) {
                return Err(field_measurements::request_conflict());
            }
            current
        };
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(row)
    }
}

#[async_trait]
impl ObservationStore for PgObservationStore {
    async fn register(&self, tenant_id: Uuid, input: RegisterObservation) -> Result<Observation> {
        self.register_measurement(tenant_id, input, None).await
    }

    async fn register_field_batch(
        &self,
        tenant_id: Uuid,
        input: RegisterFieldMeasurementBatch,
        _plots: Vec<ObservationUnit>,
        actor: ObservationEditor,
        source: FieldBatchSource,
    ) -> Result<usize> {
        let mut tx = phenotyping_tx(&self.pool, tenant_id).await?;
        let count = input.rows.len();
        let observation_ids: Vec<_> = (0..count).map(|_| Uuid::now_v7()).collect();
        let inserted = sqlx::query(
            "INSERT INTO field_measurement_batches (tenant_id, id, study_id, actor, readings, observation_ids, source)
             VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT (tenant_id, id) DO NOTHING",
        ).bind(tenant_id).bind(input.request_id).bind(input.study_id).bind(Json(&actor))
          .bind(Json(&input.rows)).bind(&observation_ids).bind(source.as_str())
          .execute(&mut *tx).await.map_err(phenotyping_db_error)?;
        if inserted.rows_affected() == 0 {
            let (study, Json(rows), Json(original_actor), Json(original_source)): (Uuid, Json<Vec<FieldMeasurementRow>>, Json<ObservationEditor>, Json<FieldBatchSource>) =
                sqlx::query_as("SELECT study_id, readings, actor, to_jsonb(source) FROM field_measurement_batches WHERE tenant_id=$1 AND id=$2")
                    .bind(tenant_id).bind(input.request_id).fetch_one(&mut *tx).await.map_err(phenotyping_db_error)?;
            if original_source != source
                || !field_measurements::same_batch(study, &rows, &original_actor, &input, &actor)
            {
                return Err(ContractError::Conflict(
                    "This batch ID was used for a different submission".into(),
                ));
            }
        } else {
            // Hold the field traits so an approved mapping cannot arrive mid-batch.
            let trait_ids: Vec<_> = input.rows.iter().map(|row| row.field_trait_id).collect();
            sqlx::query_scalar::<_, Uuid>(
                "SELECT id FROM field_traits WHERE tenant_id=$1 AND id=ANY($2) ORDER BY id FOR SHARE",
            ).bind(tenant_id).bind(trait_ids)
             .fetch_all(&mut *tx).await.map_err(phenotyping_db_error)?;
            for (index, (row, id)) in input.rows.iter().zip(observation_ids).enumerate() {
                let saved = sqlx::query(
                    "INSERT INTO observations (id, tenant_id, observation_unit_id, accession_id, value, unit, trait_name, field_trait_id, variable_id)
                     SELECT $1, p.tenant_id, p.id, p.accession_id, $6, f.unit, f.name, f.id, link.variable_id
                     FROM observation_units p JOIN field_traits f ON f.tenant_id=p.tenant_id AND f.id=$5
                     LEFT JOIN field_trait_variables link ON (link.tenant_id,link.field_trait_id)=(f.tenant_id,f.id)
                     WHERE p.tenant_id=$2 AND p.study_id=$3 AND p.id=$4 AND p.accession_id IS NOT NULL",
                ).bind(id).bind(tenant_id).bind(input.study_id).bind(row.observation_unit_id)
                  .bind(row.field_trait_id).bind(&row.value)
                  .execute(&mut *tx).await.map_err(phenotyping_db_error)?;
                if saved.rows_affected() != 1 {
                    return Err(field_measurements::batch_row_error(
                        index,
                        "Choose an assigned plot and an available trait",
                    ));
                }
            }
        }
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(count)
    }
    async fn field_batches(
        &self,
        tenant_id: Uuid,
        study_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<FieldBatchSummary>> {
        let mut tx = phenotyping_tx(&self.pool, tenant_id).await?;
        let rows: Vec<(Uuid, Json<ObservationEditor>, Json<FieldBatchSource>, i64, i32)> = sqlx::query_as(
            "SELECT id, actor, to_jsonb(source), (extract(epoch FROM recorded_at) * 1000)::bigint, cardinality(observation_ids)
             FROM field_measurement_batches WHERE tenant_id=$1 AND study_id=$2
             ORDER BY recorded_at DESC, id DESC LIMIT $3 OFFSET $4",
        ).bind(tenant_id).bind(study_id).bind(limit as i64).bind(offset as i64)
         .fetch_all(&mut *tx).await.map_err(phenotyping_db_error)?;
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(rows
            .into_iter()
            .map(
                |(id, Json(actor), Json(source), recorded_at_ms, count)| FieldBatchSummary {
                    id,
                    actor,
                    source,
                    recorded_at_ms,
                    reading_count: count as usize,
                },
            )
            .collect())
    }
    async fn field_batch_readings(
        &self,
        tenant_id: Uuid,
        study_id: Uuid,
        id: Uuid,
    ) -> Result<Vec<FieldBatchReading>> {
        let mut tx = phenotyping_tx(&self.pool, tenant_id).await?;
        let (Json(submitted), ids): (Json<Vec<FieldMeasurementRow>>, Vec<Uuid>) = sqlx::query_as(
            "SELECT readings, observation_ids FROM field_measurement_batches
             WHERE tenant_id=$1 AND study_id=$2 AND id=$3",
        )
        .bind(tenant_id)
        .bind(study_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(phenotyping_db_error)?
        .ok_or(ContractError::NotFound)?;
        if submitted.len() != ids.len() {
            return Err(ContractError::Internal(
                "Field batch receipt is inconsistent".into(),
            ));
        }
        let observations: Vec<(Uuid, Json<Observation>, Option<Json<Observation>>)> =
            sqlx::query_as(
                "SELECT o.id, to_jsonb(o), c.before_snapshot
             FROM observations o LEFT JOIN field_measurement_corrections c
                ON c.tenant_id=o.tenant_id AND c.observation_id=o.id AND c.revision=1
             WHERE o.tenant_id=$1 AND o.id=ANY($2)",
            )
            .bind(tenant_id)
            .bind(&ids)
            .fetch_all(&mut *tx)
            .await
            .map_err(phenotyping_db_error)?;
        tx.commit().await.map_err(phenotyping_db_error)?;
        let mut observations: std::collections::HashMap<_, _> = observations
            .into_iter()
            .map(|(id, Json(current), before)| (id, (current, before.map(|row| row.0))))
            .collect();
        Ok(ids
            .into_iter()
            .zip(submitted)
            .map(|(observation_id, submitted)| {
                let (current, original) = match observations.remove(&observation_id) {
                    Some((current, original)) => {
                        let original =
                            original.or_else(|| (current.revision == 0).then(|| current.clone()));
                        (Some(current), original)
                    }
                    None => (None, None),
                };
                FieldBatchReading {
                    observation_id,
                    submitted,
                    original,
                    current,
                }
            })
            .collect())
    }
    async fn field_traits(&self, tenant_id: Uuid) -> Result<Vec<FieldTrait>> {
        let mut tx = phenotyping_tx(&self.pool, tenant_id).await?;
        let rows: Vec<FieldTraitRow> = sqlx::query_as(concat!(
            field_trait_query!(),
            " WHERE f.tenant_id=$1 ORDER BY lower(f.name), f.id"
        ))
        .bind(tenant_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(phenotyping_db_error)?;
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(rows.into_iter().map(to_field_trait).collect())
    }

    async fn register_field_trait(
        &self,
        tenant_id: Uuid,
        input: RegisterFieldTrait,
    ) -> Result<FieldTrait> {
        let input = field_measurements::validate_trait(input)?;
        let mut tx = phenotyping_tx(&self.pool, tenant_id).await?;
        sqlx::query("INSERT INTO field_traits (tenant_id, id, name, unit) VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING")
            .bind(tenant_id).bind(Uuid::now_v7()).bind(&input.name).bind(&input.unit)
            .execute(&mut *tx).await.map_err(phenotyping_db_error)?;
        let id: Uuid = sqlx::query_scalar(
            "SELECT id FROM field_traits WHERE tenant_id=$1 AND lower(name)=lower($2)",
        )
        .bind(tenant_id)
        .bind(&input.name)
        .fetch_one(&mut *tx)
        .await
        .map_err(phenotyping_db_error)?;
        let field = field_trait(&mut tx, tenant_id, id).await?;
        if field.unit != input.unit {
            return Err(field_measurements::trait_conflict(&field.unit));
        }
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(field)
    }

    async fn correct(
        &self,
        tenant_id: Uuid,
        id: Uuid,
        mut input: CorrectObservation,
        target: ObservationUnit,
        actor: ObservationEditor,
    ) -> Result<Observation> {
        field_measurements::validate_correction(&mut input)?;
        let mut tx = phenotyping_tx(&self.pool, tenant_id).await?;
        let previous: ObservationRow = sqlx::query_as(concat!(
            "SELECT ",
            observation_fields!(),
            " FROM observations WHERE tenant_id=$1 AND id=$2 FOR UPDATE",
        ))
        .bind(tenant_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(phenotyping_db_error)?
        .ok_or(ContractError::NotFound)?;
        let before = to_observations(previous);
        let existing: Option<CorrectionRow> = sqlx::query_as(
            "SELECT before_snapshot, after_snapshot, actor, reason, (extract(epoch FROM changed_at) * 1000)::bigint
             FROM field_measurement_corrections WHERE tenant_id=$1 AND observation_id=$2 AND request_id=$3",
        ).bind(tenant_id).bind(id).bind(input.request_id).fetch_optional(&mut *tx).await.map_err(phenotyping_db_error)?;
        if let Some(existing) = existing {
            if !field_measurements::is_retry(&correction_entry(existing), &input, &actor) {
                return Err(field_measurements::request_conflict());
            }
            tx.commit().await.map_err(phenotyping_db_error)?;
            return Ok(before);
        }

        let field = field_trait(&mut tx, tenant_id, input.field_trait_id).await?;
        let after = field_measurements::corrected(&before, &input, &target, field)?;
        sqlx::query(
            "UPDATE observations SET observation_unit_id=$3, accession_id=$4, field_trait_id=$5,
                trait_name=$6, value=$7, unit=$8, revision=$9, variable_id=$10
             WHERE tenant_id=$1 AND id=$2",
        )
        .bind(tenant_id)
        .bind(id)
        .bind(after.observation_unit_id)
        .bind(after.accession_id)
        .bind(after.field_trait_id)
        .bind(&after.trait_name)
        .bind(&after.value)
        .bind(&after.unit)
        .bind(after.revision)
        .bind(after.variable_id)
        .execute(&mut *tx)
        .await
        .map_err(phenotyping_db_error)?;
        sqlx::query(
            "INSERT INTO field_measurement_corrections
                (tenant_id, observation_id, revision, request_id, actor, reason, before_snapshot, after_snapshot)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        ).bind(tenant_id).bind(id).bind(after.revision).bind(input.request_id).bind(Json(actor))
          .bind(input.reason).bind(Json(&before)).bind(Json(&after))
          .execute(&mut *tx).await.map_err(phenotyping_db_error)?;
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(after)
    }

    async fn corrections(&self, tenant_id: Uuid, id: Uuid) -> Result<Vec<ObservationCorrection>> {
        let mut tx = phenotyping_tx(&self.pool, tenant_id).await?;
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM observations WHERE tenant_id=$1 AND id=$2)",
        )
        .bind(tenant_id)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(phenotyping_db_error)?;
        if !exists {
            return Err(ContractError::NotFound);
        }
        let rows: Vec<CorrectionRow> = sqlx::query_as(
            "SELECT before_snapshot, after_snapshot, actor, reason, (extract(epoch FROM changed_at) * 1000)::bigint
             FROM field_measurement_corrections WHERE tenant_id=$1 AND observation_id=$2 ORDER BY revision",
        ).bind(tenant_id).bind(id).fetch_all(&mut *tx).await.map_err(phenotyping_db_error)?;
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(rows.into_iter().map(correction_entry).collect())
    }

    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<Observation> {
        let mut tx = phenotyping_tx(&self.pool, tenant_id).await?;
        let row: ObservationRow = sqlx::query_as(concat!(
            "SELECT ",
            observation_fields!(),
            " FROM observations WHERE tenant_id=$1 AND id=$2"
        ))
        .bind(tenant_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(phenotyping_db_error)?
        .ok_or(ContractError::NotFound)?;
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(to_observations(row))
    }
    async fn list(&self) -> Result<Vec<Observation>> {
        let rows: Vec<ObservationRow> = sqlx::query_as(concat!(
            "SELECT ",
            observation_fields!(),
            " FROM observations"
        ))
        .fetch_all(&self.pool)
        .await
        .map_err(phenotyping_db_error)?;
        Ok(rows.into_iter().map(to_observations).collect())
    }
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<Observation>> {
        self.list_paginated(tenant_id, usize::MAX, 0).await
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Observation>> {
        let mut tx = phenotyping_tx(&self.pool, tenant_id).await?;
        let rows: Vec<ObservationRow> = sqlx::query_as(concat!(
            "SELECT ",
            observation_fields!(),
            " FROM observations WHERE tenant_id=$1 ORDER BY id LIMIT $2 OFFSET $3"
        ))
        .bind(tenant_id)
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .bind(i64::try_from(offset).unwrap_or(i64::MAX))
        .fetch_all(&mut *tx)
        .await
        .map_err(phenotyping_db_error)?;
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(rows.into_iter().map(to_observations).collect())
    }
    async fn list_for_unit(
        &self,
        tenant_id: Uuid,
        id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Observation>> {
        let mut tx = phenotyping_tx(&self.pool, tenant_id).await?;
        let rows = observation_page_for_unit(&mut tx, tenant_id, id, limit, offset).await?;
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(rows)
    }
    async fn count(&self, tenant_id: Uuid) -> Result<usize> {
        let mut tx = phenotyping_tx(&self.pool, tenant_id).await?;
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM observations WHERE tenant_id=$1")
            .bind(tenant_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(phenotyping_db_error)?;
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(count as usize)
    }
}

/// PostgreSQL storage for observation image metadata.
pub struct PgPImageStore {
    pool: sqlx::PgPool,
}
impl PgPImageStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> crate::Result<()> {
        Ok(())
    }
}
#[async_trait::async_trait]
impl crate::PImageStore for PgPImageStore {
    async fn register(&self, input: crate::RegisterPImage) -> crate::Result<crate::PImage> {
        if input.name.trim().is_empty() {
            return Err(crate::ContractError::Invalid("name required".into()));
        }
        let id = uuid::Uuid::now_v7();
        sqlx::query("INSERT INTO images (id, name, content_url) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(&input.name)
            .bind(&input.content_url)
            .execute(&self.pool)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(crate::PImage {
            id,
            name: input.name,
            content_url: input.content_url,
        })
    }
    async fn get(&self, id: uuid::Uuid) -> crate::Result<crate::PImage> {
        let row: Option<(uuid::Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, content_url FROM images WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, content_url)) => Ok(crate::PImage {
                id,
                name,
                content_url,
            }),
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::PImage>> {
        let rows: Vec<(uuid::Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, content_url FROM images")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, content_url)| crate::PImage {
                id,
                name,
                content_url,
            })
            .collect())
    }
    async fn list_paginated(
        &self,
        limit: usize,
        offset: usize,
    ) -> crate::Result<Vec<crate::PImage>> {
        let rows: Vec<(uuid::Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT id, name, content_url FROM images ORDER BY id LIMIT $1 OFFSET $2",
        )
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, content_url)| crate::PImage {
                id,
                name,
                content_url,
            })
            .collect())
    }
    async fn count(&self) -> crate::Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM images")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
}

/// PostgreSQL-backed store.
pub struct PgOntologyStore {
    pool: sqlx::PgPool,
}
impl PgOntologyStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> crate::Result<()> {
        Ok(())
    }
}
#[async_trait::async_trait]
impl crate::OntologyStore for PgOntologyStore {
    async fn register(&self, input: crate::RegisterOntology) -> crate::Result<crate::Ontology> {
        if input.name.trim().is_empty() {
            return Err(crate::ContractError::Invalid("name required".into()));
        }
        let id = uuid::Uuid::now_v7();
        sqlx::query("INSERT INTO ontologies (id, name, version) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(&input.name)
            .bind(&input.version)
            .execute(&self.pool)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(crate::Ontology {
            id,
            name: input.name,
            version: input.version,
        })
    }
    async fn get(&self, id: uuid::Uuid) -> crate::Result<crate::Ontology> {
        let row: Option<(uuid::Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, version FROM ontologies WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, version)) => Ok(crate::Ontology { id, name, version }),
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::Ontology>> {
        let rows: Vec<(uuid::Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, version FROM ontologies")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, version)| crate::Ontology { id, name, version })
            .collect())
    }
    async fn list_paginated(
        &self,
        limit: usize,
        offset: usize,
    ) -> crate::Result<Vec<crate::Ontology>> {
        let rows: Vec<(uuid::Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT id, name, version FROM ontologies ORDER BY id LIMIT $1 OFFSET $2",
        )
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, version)| crate::Ontology { id, name, version })
            .collect())
    }
    async fn count(&self) -> crate::Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM ontologies")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
}

/// PostgreSQL-backed store.
pub struct PgPEventStore {
    pool: sqlx::PgPool,
}
impl PgPEventStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> crate::Result<()> {
        Ok(())
    }
}
#[async_trait::async_trait]
impl crate::PEventStore for PgPEventStore {
    async fn register(
        &self,
        tenant_id: Uuid,
        input: crate::RegisterPEvent,
    ) -> crate::Result<crate::PEvent> {
        if input.name.trim().is_empty() {
            return Err(crate::ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("INSERT INTO events (id, tenant_id, name, event_type, observation_unit_id) VALUES ($1, $2, $3, $4, $5)")
            .bind(id).bind(tenant_id).bind(&input.name).bind(&input.event_type).bind(input.observation_unit_id)
            .execute(&mut *tx).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(crate::PEvent {
            id,
            tenant_id,
            name: input.name,
            event_type: input.event_type,
            observation_unit_id: input.observation_unit_id,
        })
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> crate::Result<crate::PEvent> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let row: Option<(Uuid, Uuid, String, Option<String>, Option<Uuid>)> = sqlx::query_as("SELECT id, tenant_id, name, event_type, observation_unit_id FROM events WHERE id = $1 AND tenant_id = $2").bind(id).bind(tenant_id).fetch_optional(&mut *tx).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, tenant_id, name, event_type, observation_unit_id)) => Ok(crate::PEvent {
                id,
                tenant_id,
                name,
                event_type,
                observation_unit_id,
            }),
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::PEvent>> {
        let rows: Vec<(Uuid, Uuid, String, Option<String>, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, tenant_id, name, event_type, observation_unit_id FROM events",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, name, event_type, observation_unit_id)| crate::PEvent {
                    id,
                    tenant_id,
                    name,
                    event_type,
                    observation_unit_id,
                },
            )
            .collect())
    }
    async fn list_by_tenant(&self, tenant_id: Uuid) -> crate::Result<Vec<crate::PEvent>> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let rows: Vec<(Uuid, Uuid, String, Option<String>, Option<Uuid>)> = sqlx::query_as("SELECT id, tenant_id, name, event_type, observation_unit_id FROM events WHERE tenant_id = $1").bind(tenant_id).fetch_all(&mut *tx).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, name, event_type, observation_unit_id)| crate::PEvent {
                    id,
                    tenant_id,
                    name,
                    event_type,
                    observation_unit_id,
                },
            )
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> crate::Result<Vec<crate::PEvent>> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let rows: Vec<(Uuid, Uuid, String, Option<String>, Option<Uuid>)> = sqlx::query_as("SELECT id, tenant_id, name, event_type, observation_unit_id FROM events WHERE tenant_id = $1 ORDER BY id LIMIT $2 OFFSET $3").bind(tenant_id).bind(limit as i64).bind(offset as i64).fetch_all(&mut *tx).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, name, event_type, observation_unit_id)| crate::PEvent {
                    id,
                    tenant_id,
                    name,
                    event_type,
                    observation_unit_id,
                },
            )
            .collect())
    }
    async fn count(&self, tenant_id: Uuid) -> crate::Result<usize> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM events WHERE tenant_id = $1")
            .bind(tenant_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
}
