use async_trait::async_trait;
use aum_contracts::{
    BList, BListStore, CommonCropName, CommonCropNameStore, ContractError, Location, LocationStore,
    Person, PersonStore, Program, ProgramStore, RegisterBList, RegisterCommonCropName,
    RegisterLocation, RegisterPerson, RegisterProgram, RegisterSeason, RegisterStudy,
    RegisterStudyTenantAccess, RegisterTrial, Result, Season, SeasonStore, Study, StudyAccessStore,
    StudyStore, StudyTenantAccess, Trial, TrialDetails, TrialStore, UpdateTrial,
};
use chrono::NaiveDate;
use sqlx::PgPool;

use crate::{trial_dates, validate_program};
use uuid::Uuid;

// PgProgramStore
/// PostgreSQL-backed store for program entities.
pub struct PgProgramStore {
    pool: PgPool,
}
impl PgProgramStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        let sql = r#"CREATE TABLE IF NOT EXISTS programs (id UUID PRIMARY KEY, name TEXT NOT NULL, crop TEXT);
CREATE TABLE IF NOT EXISTS studies (id UUID PRIMARY KEY, name TEXT NOT NULL, program_id UUID);
CREATE TABLE IF NOT EXISTS study_tenant_access (id UUID PRIMARY KEY, tenant_id UUID NOT NULL, study_id UUID NOT NULL, access_role TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'active', granted_by UUID, granted_at TIMESTAMPTZ NOT NULL DEFAULT now(), revoked_at TIMESTAMPTZ);
ALTER TABLE study_tenant_access ADD COLUMN IF NOT EXISTS tenant_id UUID;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM study_tenant_access WHERE tenant_id IS NULL) THEN RAISE EXCEPTION 'study_tenant_access contains records without tenant ownership; explicit remediation required'; END IF;
END $$;
ALTER TABLE study_tenant_access ALTER COLUMN tenant_id SET NOT NULL;
CREATE INDEX IF NOT EXISTS study_tenant_access_tenant_id_idx ON study_tenant_access (tenant_id);
ALTER TABLE study_tenant_access ENABLE ROW LEVEL SECURITY;
ALTER TABLE study_tenant_access FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_policies WHERE schemaname = current_schema() AND tablename='study_tenant_access' AND policyname='tenant_isolation') THEN
    CREATE POLICY tenant_isolation ON study_tenant_access USING (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid) WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant', true), '')::uuid);
  END IF;
END $$;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid=c.connamespace WHERE n.nspname=current_schema() AND c.conname='study_tenant_access_study_fk') THEN
    ALTER TABLE study_tenant_access ADD CONSTRAINT study_tenant_access_study_fk FOREIGN KEY (study_id) REFERENCES studies (id) ON DELETE RESTRICT;
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_constraint c JOIN pg_namespace n ON n.oid=c.connamespace WHERE n.nspname=current_schema() AND c.conname='study_tenant_access_unique') THEN
    ALTER TABLE study_tenant_access ADD CONSTRAINT study_tenant_access_unique UNIQUE (tenant_id, study_id);
  END IF;
END $$;
CREATE TABLE IF NOT EXISTS trials (id UUID PRIMARY KEY, name TEXT NOT NULL, study_id UUID);
CREATE TABLE IF NOT EXISTS locations (id UUID PRIMARY KEY, name TEXT NOT NULL, country TEXT);
CREATE TABLE IF NOT EXISTS people (id UUID PRIMARY KEY, name TEXT NOT NULL, email TEXT);
CREATE TABLE IF NOT EXISTS seasons (id UUID PRIMARY KEY, name TEXT NOT NULL, year INTEGER);
CREATE TABLE IF NOT EXISTS lists (id UUID PRIMARY KEY, name TEXT NOT NULL, list_type TEXT);
"#;
        let mut tx = self.pool.begin().await.map_err(breeding_db_error)?;
        sqlx::raw_sql(sql)
            .execute(&mut *tx)
            .await
            .map_err(breeding_db_error)?;
        sqlx::raw_sql(include_str!("../migrations/002_scope_breeding_records.sql"))
            .execute(&mut *tx)
            .await
            .map_err(breeding_db_error)?;
        sqlx::raw_sql(include_str!("../migrations/003_breeding_form_fields.sql"))
            .execute(&mut *tx)
            .await
            .map_err(breeding_db_error)?;
        sqlx::raw_sql(include_str!("../migrations/004_trial_studies.sql"))
            .execute(&mut *tx)
            .await
            .map_err(breeding_db_error)?;
        tx.commit().await.map_err(breeding_db_error)
    }
}

fn breeding_db_error(error: sqlx::Error) -> ContractError {
    if let sqlx::Error::Database(db) = &error {
        match db.constraint() {
            Some("studies_tenant_trial_fk") => {
                return ContractError::Invalid("Trial not found in your organization".into());
            }
            Some("studies_location_fk") => {
                return ContractError::Invalid("Location not found".into());
            }
            Some("studies_season_fk") => return ContractError::Invalid("Season not found".into()),
            Some("studies_tenant_code_key") => {
                return ContractError::Conflict("Study code already exists".into());
            }
            Some("studies_tenant_program_fk") => {
                return ContractError::Invalid("program not found".into());
            }
            Some("trials_tenant_study_fk") => {
                return ContractError::Invalid("Study not found in your organization".into());
            }
            Some("trials_tenant_program_fk") => {
                return ContractError::Invalid("Program not found in your organization".into());
            }
            Some("trials_study_program_fk") => {
                return ContractError::Invalid(
                    "The study must belong to the selected program".into(),
                );
            }
            Some("trials_date_order") => {
                return ContractError::Invalid(
                    "Trial end date cannot precede its start date".into(),
                );
            }
            _ => {}
        }
    }
    ContractError::Internal(error.to_string())
}

async fn breeding_tx(
    pool: &PgPool,
    tenant_id: Uuid,
) -> Result<sqlx::Transaction<'_, sqlx::Postgres>> {
    let mut tx = pool.begin().await.map_err(breeding_db_error)?;
    sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
        .bind(tenant_id.to_string())
        .execute(&mut *tx)
        .await
        .map_err(breeding_db_error)?;
    Ok(tx)
}

type ProgramRow = (Uuid, String, Option<String>, Option<String>, Option<String>);

#[async_trait]
impl ProgramStore for PgProgramStore {
    async fn register(&self, tenant_id: Uuid, input: RegisterProgram) -> Result<Program> {
        validate_program(&input)?;
        let mut tx = breeding_tx(&self.pool, tenant_id).await?;
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO programs (id, name, crop, tenant_id, abbreviation, objective) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id)
            .bind(&input.name)
            .bind(&input.crop)
            .bind(tenant_id)
            .bind(&input.abbreviation)
            .bind(&input.objective)
            .execute(&mut *tx)
            .await
            .map_err(breeding_db_error)?;
        tx.commit().await.map_err(breeding_db_error)?;
        Ok(Program {
            id,
            name: input.name,
            crop: input.crop,
            abbreviation: input.abbreviation,
            objective: input.objective,
        })
    }
    async fn update(&self, tenant_id: Uuid, id: Uuid, input: RegisterProgram) -> Result<Program> {
        validate_program(&input)?;
        let mut tx = breeding_tx(&self.pool, tenant_id).await?;
        let (id, name, crop, abbreviation, objective): ProgramRow = sqlx::query_as(
            "UPDATE programs SET name = $3, abbreviation = $4, objective = $5
             WHERE tenant_id = $1 AND id = $2 RETURNING id, name, crop, abbreviation, objective",
        )
        .bind(tenant_id)
        .bind(id)
        .bind(input.name)
        .bind(input.abbreviation)
        .bind(input.objective)
        .fetch_optional(&mut *tx)
        .await
        .map_err(breeding_db_error)?
        .ok_or(ContractError::NotFound)?;
        tx.commit().await.map_err(breeding_db_error)?;
        Ok(Program {
            id,
            name,
            crop,
            abbreviation,
            objective,
        })
    }

    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<Program> {
        let mut tx = breeding_tx(&self.pool, tenant_id).await?;
        let row: Option<ProgramRow> =
            sqlx::query_as("SELECT id, name, crop, abbreviation, objective FROM programs WHERE id = $1 AND tenant_id = $2")
                .bind(id)
                .bind(tenant_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(breeding_db_error)?;
        tx.commit().await.map_err(breeding_db_error)?;
        match row {
            Some((id, name, crop, abbreviation, objective)) => Ok(Program {
                id,
                name,
                crop,
                abbreviation,
                objective,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self, tenant_id: Uuid) -> Result<Vec<Program>> {
        self.list_paginated(tenant_id, usize::MAX, 0).await
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Program>> {
        let mut tx = breeding_tx(&self.pool, tenant_id).await?;
        let rows: Vec<ProgramRow> = sqlx::query_as(
            "SELECT id, name, crop, abbreviation, objective FROM programs WHERE tenant_id = $1 ORDER BY id LIMIT $2 OFFSET $3",
        )
        .bind(tenant_id)
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .bind(i64::try_from(offset).unwrap_or(i64::MAX))
        .fetch_all(&mut *tx)
        .await
        .map_err(breeding_db_error)?;
        tx.commit().await.map_err(breeding_db_error)?;
        Ok(rows
            .into_iter()
            .map(|(id, name, crop, abbreviation, objective)| Program {
                id,
                name,
                crop,
                abbreviation,
                objective,
            })
            .collect())
    }
    async fn count(&self, tenant_id: Uuid) -> Result<usize> {
        let mut tx = breeding_tx(&self.pool, tenant_id).await?;
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM programs WHERE tenant_id = $1")
            .bind(tenant_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(breeding_db_error)?;
        tx.commit().await.map_err(breeding_db_error)?;
        Ok(row.0 as usize)
    }
}

// PgStudyStore
/// PostgreSQL-backed store for study entities.
pub struct PgStudyStore {
    pool: PgPool,
}
impl PgStudyStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        Ok(())
    }
}
type StudyRow = (
    Uuid,
    String,
    Option<Uuid>,
    Option<Uuid>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<Uuid>,
    Option<Uuid>,
    Vec<String>,
);

fn to_study(
    (
        id,
        name,
        program_id,
        trial_id,
        code,
        description,
        study_type,
        location_id,
        season_id,
        layout_refs,
    ): StudyRow,
) -> Study {
    Study {
        id,
        name,
        program_id,
        trial_id,
        code,
        description,
        study_type,
        location_id,
        season_id,
        layout_refs,
    }
}

#[async_trait]
impl StudyStore for PgStudyStore {
    async fn register(&self, tenant_id: Uuid, input: RegisterStudy) -> Result<Study> {
        crate::validate_study(&input)?;
        let mut tx = breeding_tx(&self.pool, tenant_id).await?;
        let row: StudyRow = sqlx::query_as(
            "INSERT INTO studies (tenant_id, id, name, program_id, trial_id, code, description, study_type, location_id, season_id, layout_refs)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11) RETURNING id, name, program_id, trial_id, code, description, study_type, location_id, season_id, layout_refs",
        )
        .bind(tenant_id).bind(Uuid::now_v7()).bind(input.name).bind(input.program_id)
        .bind(input.trial_id).bind(input.code).bind(input.description).bind(input.study_type)
        .bind(input.location_id).bind(input.season_id).bind(input.layout_refs)
        .fetch_one(&mut *tx).await.map_err(breeding_db_error)?;
        tx.commit().await.map_err(breeding_db_error)?;
        Ok(to_study(row))
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<Study> {
        let mut tx = breeding_tx(&self.pool, tenant_id).await?;
        let row: StudyRow = sqlx::query_as(
            "SELECT id, name, program_id, trial_id, code, description, study_type, location_id, season_id, layout_refs FROM studies WHERE tenant_id = $1 AND id = $2",
        ).bind(tenant_id).bind(id).fetch_optional(&mut *tx).await
            .map_err(breeding_db_error)?.ok_or(ContractError::NotFound)?;
        tx.commit().await.map_err(breeding_db_error)?;
        Ok(to_study(row))
    }
    async fn list(&self, tenant_id: Uuid) -> Result<Vec<Study>> {
        self.list_paginated(tenant_id, usize::MAX, 0).await
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Study>> {
        let mut tx = breeding_tx(&self.pool, tenant_id).await?;
        let rows: Vec<StudyRow> = sqlx::query_as(
           "SELECT id, name, program_id, trial_id, code, description, study_type, location_id, season_id, layout_refs FROM studies WHERE tenant_id = $1 ORDER BY id LIMIT $2 OFFSET $3",
        ).bind(tenant_id).bind(i64::try_from(limit).unwrap_or(i64::MAX))
         .bind(i64::try_from(offset).unwrap_or(i64::MAX))
         .fetch_all(&mut *tx).await.map_err(breeding_db_error)?;
        tx.commit().await.map_err(breeding_db_error)?;
        Ok(rows.into_iter().map(to_study).collect())
    }
    async fn count(&self, tenant_id: Uuid) -> Result<usize> {
        let mut tx = breeding_tx(&self.pool, tenant_id).await?;
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM studies WHERE tenant_id = $1")
            .bind(tenant_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(breeding_db_error)?;
        tx.commit().await.map_err(breeding_db_error)?;
        Ok(count as usize)
    }
}

/// PostgreSQL-backed store for study access.
pub struct PgStudyAccessStore {
    pool: PgPool,
}
impl PgStudyAccessStore {
    /// Use the supplied pool to read and write study access grants.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Return success without DDL. Core owns the study access schema.
    pub async fn migrate(&self) -> Result<()> {
        Ok(())
    }
}
#[async_trait]
impl StudyAccessStore for PgStudyAccessStore {
    async fn grant(
        &self,
        tenant_id: Uuid,
        granted_by: Option<Uuid>,
        input: RegisterStudyTenantAccess,
    ) -> Result<StudyTenantAccess> {
        let id = Uuid::now_v7();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("INSERT INTO study_tenant_access (id, tenant_id, study_id, access_role, status, granted_by) VALUES ($1,$2,$3,$4,'active',$5)")
            .bind(id).bind(tenant_id).bind(input.study_id).bind(&input.access_role).bind(granted_by)
            .execute(&mut *tx).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(StudyTenantAccess {
            id,
            tenant_id,
            study_id: input.study_id,
            access_role: input.access_role,
            status: "active".into(),
            granted_by,
        })
    }
    async fn revoke(&self, tenant_id: Uuid, study_id: Uuid) -> Result<()> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("UPDATE study_tenant_access SET status='revoked', revoked_at=now() WHERE tenant_id=$1 AND study_id=$2")
            .bind(tenant_id).bind(study_id).execute(&mut *tx).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<StudyTenantAccess>> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let rows: Vec<(Uuid, Uuid, Uuid, String, String, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, tenant_id, study_id, access_role, status, granted_by FROM study_tenant_access WHERE tenant_id=$1"
        ).bind(tenant_id).fetch_all(&mut *tx).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, tenant_id, study_id, access_role, status, granted_by)| StudyTenantAccess {
                    id,
                    tenant_id,
                    study_id,
                    access_role,
                    status,
                    granted_by,
                },
            )
            .collect())
    }
    async fn has_access(&self, tenant_id: Uuid, study_id: Uuid) -> Result<bool> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM study_tenant_access WHERE tenant_id=$1 AND study_id=$2 AND status='active'")
            .bind(tenant_id).bind(study_id).fetch_one(&mut *tx).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit()
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 > 0)
    }
}

// PgTrialStore
/// PostgreSQL-backed store for trial entities.
pub struct PgTrialStore {
    pool: PgPool,
}
impl PgTrialStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run the core schema migrations that own the trials table.
    pub async fn migrate(&self) -> Result<()> {
        PgProgramStore::new(self.pool.clone()).migrate().await
    }
}
// Resolve the current program name with the same tenant context as the trial.
macro_rules! trial_fields {
    () => {
        "id, name, study_id, program_id, description, trial_type, common_crop_name,
         start_date, end_date, active,
         (SELECT p.name FROM programs AS p
          WHERE p.tenant_id = trials.tenant_id AND p.id = trials.program_id) AS program_name"
    };
}

#[derive(sqlx::FromRow)]
struct TrialRow {
    id: Uuid,
    name: String,
    study_id: Option<Uuid>,
    program_id: Option<Uuid>,
    description: Option<String>,
    trial_type: Option<String>,
    common_crop_name: Option<String>,
    start_date: Option<NaiveDate>,
    end_date: Option<NaiveDate>,
    active: Option<bool>,
    program_name: Option<String>,
}

impl From<TrialRow> for Trial {
    fn from(row: TrialRow) -> Self {
        Self {
            id: row.id,
            name: row.name,
            study_id: row.study_id,
            details: TrialDetails {
                program_id: row.program_id,
                description: row.description,
                trial_type: row.trial_type,
                common_crop_name: row.common_crop_name,
                start_date: row.start_date.map(|date| date.to_string()),
                end_date: row.end_date.map(|date| date.to_string()),
                active: row.active,
            },
            program_name: row.program_name,
        }
    }
}

#[async_trait]
impl TrialStore for PgTrialStore {
    async fn register(&self, tenant_id: Uuid, input: RegisterTrial) -> Result<Trial> {
        let (start_date, end_date) = trial_dates(&input)?;
        let mut tx = breeding_tx(&self.pool, tenant_id).await?;
        let sql = concat!(
            "INSERT INTO trials
             (id, tenant_id, name, study_id, program_id, description, trial_type, common_crop_name,
              start_date, end_date, active)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) RETURNING ",
            trial_fields!()
        );
        let row: TrialRow = sqlx::query_as(sql)
            .bind(Uuid::now_v7())
            .bind(tenant_id)
            .bind(input.name)
            .bind(input.study_id)
            .bind(input.details.program_id)
            .bind(input.details.description)
            .bind(input.details.trial_type)
            .bind(input.details.common_crop_name)
            .bind(start_date)
            .bind(end_date)
            .bind(input.details.active)
            .fetch_one(&mut *tx)
            .await
            .map_err(breeding_db_error)?;
        tx.commit().await.map_err(breeding_db_error)?;
        Ok(row.into())
    }

    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<Trial> {
        let mut tx = breeding_tx(&self.pool, tenant_id).await?;
        let sql = concat!(
            "SELECT ",
            trial_fields!(),
            " FROM trials WHERE id = $1 AND tenant_id = $2"
        );
        let row: TrialRow = sqlx::query_as(sql)
            .bind(id)
            .bind(tenant_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(breeding_db_error)?
            .ok_or(ContractError::NotFound)?;
        tx.commit().await.map_err(breeding_db_error)?;
        Ok(row.into())
    }

    async fn list(&self, tenant_id: Uuid) -> Result<Vec<Trial>> {
        self.list_paginated(tenant_id, usize::MAX, 0).await
    }

    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Trial>> {
        let mut tx = breeding_tx(&self.pool, tenant_id).await?;
        let sql = concat!(
            "SELECT ",
            trial_fields!(),
            " FROM trials WHERE tenant_id = $1 ORDER BY id LIMIT $2 OFFSET $3"
        );
        let rows: Vec<TrialRow> = sqlx::query_as(sql)
            .bind(tenant_id)
            .bind(i64::try_from(limit).unwrap_or(i64::MAX))
            .bind(i64::try_from(offset).unwrap_or(i64::MAX))
            .fetch_all(&mut *tx)
            .await
            .map_err(breeding_db_error)?;
        tx.commit().await.map_err(breeding_db_error)?;
        Ok(rows.into_iter().map(Trial::from).collect())
    }

    async fn count(&self, tenant_id: Uuid) -> Result<usize> {
        let mut tx = breeding_tx(&self.pool, tenant_id).await?;
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM trials WHERE tenant_id = $1")
            .bind(tenant_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(breeding_db_error)?;
        tx.commit().await.map_err(breeding_db_error)?;
        Ok(count as usize)
    }

    async fn update(&self, tenant_id: Uuid, id: Uuid, input: UpdateTrial) -> Result<Trial> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let mut tx = breeding_tx(&self.pool, tenant_id).await?;
        let sql = concat!(
            "UPDATE trials SET name = $2, study_id = $3
             WHERE id = $1 AND tenant_id = $4 RETURNING ",
            trial_fields!()
        );
        let row: TrialRow = sqlx::query_as(sql)
            .bind(id)
            .bind(input.name)
            .bind(input.study_id)
            .bind(tenant_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(breeding_db_error)?
            .ok_or(ContractError::NotFound)?;
        tx.commit().await.map_err(breeding_db_error)?;
        Ok(row.into())
    }

    async fn edit_details(&self, tenant_id: Uuid, id: Uuid, input: RegisterTrial) -> Result<Trial> {
        let (start, end) = trial_dates(&input)?;
        let mut tx = breeding_tx(&self.pool, tenant_id).await?;
        let sql = concat!(
            "UPDATE trials SET name=$3, program_id=$4, description=$5, trial_type=$6,
                common_crop_name=$7, start_date=$8, end_date=$9, active=$10
             WHERE tenant_id=$1 AND id=$2 RETURNING ",
            trial_fields!()
        );
        let details = input.details;
        let row: TrialRow = sqlx::query_as(sql)
            .bind(tenant_id)
            .bind(id)
            .bind(input.name)
            .bind(details.program_id)
            .bind(details.description)
            .bind(details.trial_type)
            .bind(details.common_crop_name)
            .bind(start)
            .bind(end)
            .bind(details.active)
            .fetch_optional(&mut *tx)
            .await
            .map_err(breeding_db_error)?
            .ok_or(ContractError::NotFound)?;
        tx.commit().await.map_err(breeding_db_error)?;
        Ok(row.into())
    }

    async fn delete(&self, tenant_id: Uuid, id: Uuid) -> Result<()> {
        let mut tx = breeding_tx(&self.pool, tenant_id).await?;
        let res = sqlx::query("DELETE FROM trials WHERE id=$1 AND tenant_id=$2")
            .bind(id)
            .bind(tenant_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| {
                if error.as_database_error().and_then(|e| e.constraint())
                    == Some("studies_tenant_trial_fk")
                {
                    ContractError::Conflict("Trial has studies".into())
                } else {
                    breeding_db_error(error)
                }
            })?;
        if res.rows_affected() == 0 {
            return Err(ContractError::NotFound);
        }
        tx.commit().await.map_err(breeding_db_error)?;
        Ok(())
    }
}

// PgLocationStore
/// PostgreSQL-backed store for location entities.
pub struct PgLocationStore {
    pool: PgPool,
}
impl PgLocationStore {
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
impl LocationStore for PgLocationStore {
    async fn register(&self, input: RegisterLocation) -> Result<Location> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO locations (id, name, country) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(&input.name)
            .bind(&input.country)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Location {
            id,
            name: input.name,
            country: input.country,
        })
    }
    async fn get(&self, id: Uuid) -> Result<Location> {
        let row: Option<(Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, country FROM locations WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, country)) => Ok(Location { id, name, country }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Location>> {
        let rows: Vec<(Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, country FROM locations")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, country)| Location { id, name, country })
            .collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Location>> {
        let rows: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT id, name, country FROM locations ORDER BY id LIMIT $1 OFFSET $2",
        )
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, country)| Location { id, name, country })
            .collect())
    }
    async fn count(&self) -> Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM locations")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
}

// PgPersonStore
/// PostgreSQL-backed store for person entities.
pub struct PgPersonStore {
    pool: PgPool,
}
impl PgPersonStore {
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
impl PersonStore for PgPersonStore {
    async fn register(&self, input: RegisterPerson) -> Result<Person> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO people (id, name, email) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(&input.name)
            .bind(&input.email)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Person {
            id,
            name: input.name,
            email: input.email,
        })
    }
    async fn get(&self, id: Uuid) -> Result<Person> {
        let row: Option<(Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, email FROM people WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, email)) => Ok(Person { id, name, email }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Person>> {
        let rows: Vec<(Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, email FROM people")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, email)| Person { id, name, email })
            .collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Person>> {
        let rows: Vec<(Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, email FROM people ORDER BY id LIMIT $1 OFFSET $2")
                .bind(limit as i64)
                .bind(offset as i64)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, email)| Person { id, name, email })
            .collect())
    }
    async fn count(&self) -> Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM people")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
}

// PgSeasonStore
/// PostgreSQL-backed store for season entities.
pub struct PgSeasonStore {
    pool: PgPool,
}
impl PgSeasonStore {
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
impl SeasonStore for PgSeasonStore {
    async fn register(&self, input: RegisterSeason) -> Result<Season> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO seasons (id, name, year) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(&input.name)
            .bind(input.year)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Season {
            id,
            name: input.name,
            year: input.year,
        })
    }
    async fn get(&self, id: Uuid) -> Result<Season> {
        let row: Option<(Uuid, String, Option<i32>)> =
            sqlx::query_as("SELECT id, name, year FROM seasons WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, year)) => Ok(Season { id, name, year }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Season>> {
        let rows: Vec<(Uuid, String, Option<i32>)> =
            sqlx::query_as("SELECT id, name, year FROM seasons")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, year)| Season { id, name, year })
            .collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Season>> {
        let rows: Vec<(Uuid, String, Option<i32>)> =
            sqlx::query_as("SELECT id, name, year FROM seasons ORDER BY id LIMIT $1 OFFSET $2")
                .bind(limit as i64)
                .bind(offset as i64)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, year)| Season { id, name, year })
            .collect())
    }
    async fn count(&self) -> Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM seasons")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
}

// PgBListStore
/// PostgreSQL-backed store for BList entities.
pub struct PgBListStore {
    pool: PgPool,
}
impl PgBListStore {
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
impl BListStore for PgBListStore {
    async fn register(&self, input: RegisterBList) -> Result<BList> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO lists (id, name, list_type) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(&input.name)
            .bind(&input.list_type)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(BList {
            id,
            name: input.name,
            list_type: input.list_type,
        })
    }
    async fn get(&self, id: Uuid) -> Result<BList> {
        let row: Option<(Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, list_type FROM lists WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, list_type)) => Ok(BList {
                id,
                name,
                list_type,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<BList>> {
        let rows: Vec<(Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, list_type FROM lists")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, list_type)| BList {
                id,
                name,
                list_type,
            })
            .collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<BList>> {
        let rows: Vec<(Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, list_type FROM lists ORDER BY id LIMIT $1 OFFSET $2")
                .bind(limit as i64)
                .bind(offset as i64)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, list_type)| BList {
                id,
                name,
                list_type,
            })
            .collect())
    }
    async fn count(&self) -> Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM lists")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
}

// re-export all
// (re-exports handled in lib.rs)

/// PostgreSQL-backed store for common crop name entities.
pub struct PgCommonCropNameStore {
    pool: PgPool,
}
impl PgCommonCropNameStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql("CREATE TABLE IF NOT EXISTS common_crop_names (id UUID PRIMARY KEY, name TEXT NOT NULL);").execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl CommonCropNameStore for PgCommonCropNameStore {
    async fn register(&self, input: RegisterCommonCropName) -> Result<CommonCropName> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO common_crop_names (id, name) VALUES ($1, $2)")
            .bind(id)
            .bind(&input.name)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(CommonCropName {
            id,
            name: input.name,
        })
    }
    async fn get(&self, id: Uuid) -> Result<CommonCropName> {
        let row: Option<(Uuid, String)> =
            sqlx::query_as("SELECT id, name FROM common_crop_names WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name)) => Ok(CommonCropName { id, name }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<CommonCropName>> {
        let rows: Vec<(Uuid, String)> = sqlx::query_as("SELECT id, name FROM common_crop_names")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name)| CommonCropName { id, name })
            .collect())
    }
}
