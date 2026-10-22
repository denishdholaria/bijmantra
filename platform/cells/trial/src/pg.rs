//! PostgreSQL adapter behind `TrialStore`.
//!
//! One database transaction carries idempotency resolution, the record
//! insert, and the audit insert. The transaction also sets the session
//! setting `app.tenant_id`, which the RLS policies use as defense in depth.
//! Runtime admission in the cell remains mandatory.
//!
//! The uniqueness fences mirror the memory adapter exactly: a reused key
//! replays or conflicts on the payload; a reused code under a fresh key is
//! an identity collision (`InvalidInput`), never a replay. Trial, location,
//! and season refs are checked for in-tenant existence inside the inserting
//! transaction.

use bij_kernel::{Denial, IdempotencyKey, TenantId};
use sqlx::Transaction;
use sqlx::postgres::{PgPool, Postgres};
use uuid::Uuid;

use crate::store::{CommitOutcome, TrialStore};
use crate::types::{
    AuditRow, LocationEntry, ProgramEntry, PublicId, RecordFilter, SeasonEntry, StudyEntry,
    StudyFilter, TrialCode, TrialEntry,
};

/// This cell's owned migrations, applied through the shared mechanism.
pub async fn run_migrations(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    bij_db::migrations::run_migrations_in(MIGRATIONS_DIR, pool).await
}

/// Where this cell's migration files live. The contents and their order are the
/// cell's own; only the application mechanism is shared.
const MIGRATIONS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");

#[derive(Debug, Clone)]
pub struct PostgresTrialStore {
    pool: PgPool,
}

impl PostgresTrialStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Bounded reachability probe for readiness checks. Never panics; a
    /// slow or unavailable store reads as `false`.
    pub async fn ping(&self) -> bool {
        bij_db::pool::ping(&self.pool).await
    }
}

/// Split the record filter into a nullable escaped literal prefix. LIKE
/// metacharacters in user input are escaped so PostgreSQL agrees with the
/// memory adapter's `starts_with` semantics exactly.
fn record_filter_search(filter: &RecordFilter) -> Option<String> {
    filter
        .search
        .as_deref()
        .map(bij_db::transaction::escape_like)
}

/// Split the study filter into a nullable search prefix plus an optional
/// exact trial code.
fn study_filter_parts(filter: &StudyFilter) -> (Option<String>, Option<&str>) {
    (
        filter
            .search
            .as_deref()
            .map(bij_db::transaction::escape_like),
        filter.trial_code.as_deref(),
    )
}

#[derive(sqlx::FromRow)]
struct ProgramRow {
    public_id: Uuid,
    tenant_id: String,
    code: String,
    name: String,
    objective: Option<String>,
    lead_person: Option<String>,
    idempotency_key: String,
    actor_id: String,
    schema_version: String,
}

#[derive(sqlx::FromRow)]
struct LocationRow {
    public_id: Uuid,
    tenant_id: String,
    code: String,
    name: String,
    location_type: Option<String>,
    country_code: Option<String>,
    idempotency_key: String,
    actor_id: String,
    schema_version: String,
}

#[derive(sqlx::FromRow)]
struct SeasonRow {
    public_id: Uuid,
    tenant_id: String,
    code: String,
    name: String,
    year: Option<i32>,
    idempotency_key: String,
    actor_id: String,
    schema_version: String,
}

#[derive(sqlx::FromRow)]
struct TrialRow {
    public_id: Uuid,
    tenant_id: String,
    code: String,
    name: String,
    program_id: Uuid,
    description: Option<String>,
    idempotency_key: String,
    actor_id: String,
    schema_version: String,
}

#[derive(sqlx::FromRow)]
struct StudyRow {
    public_id: Uuid,
    tenant_id: String,
    code: String,
    name: String,
    trial_id: Uuid,
    location_id: Uuid,
    season_id: Uuid,
    study_type: Option<String>,
    description: Option<String>,
    layout_refs: Vec<String>,
    idempotency_key: String,
    actor_id: String,
    schema_version: String,
}

impl ProgramRow {
    fn into_entry(self) -> Result<ProgramEntry, Denial> {
        Ok(ProgramEntry {
            public_id: PublicId::parse(&self.public_id.to_string()).map_err(|_| Denial::Storage)?,
            tenant_id: TenantId::parse(self.tenant_id).map_err(|_| Denial::Storage)?,
            code: TrialCode::parse(self.code).map_err(|_| Denial::Storage)?,
            name: self.name,
            objective: self.objective,
            lead_person: self.lead_person,
            idempotency_key: IdempotencyKey::parse(self.idempotency_key)
                .map_err(|_| Denial::Storage)?,
            actor_id: self.actor_id,
            schema_version: self.schema_version,
        })
    }
}

impl LocationRow {
    fn into_entry(self) -> Result<LocationEntry, Denial> {
        Ok(LocationEntry {
            public_id: PublicId::parse(&self.public_id.to_string()).map_err(|_| Denial::Storage)?,
            tenant_id: TenantId::parse(self.tenant_id).map_err(|_| Denial::Storage)?,
            code: TrialCode::parse(self.code).map_err(|_| Denial::Storage)?,
            name: self.name,
            location_type: self.location_type,
            country_code: self.country_code,
            idempotency_key: IdempotencyKey::parse(self.idempotency_key)
                .map_err(|_| Denial::Storage)?,
            actor_id: self.actor_id,
            schema_version: self.schema_version,
        })
    }
}

impl SeasonRow {
    fn into_entry(self) -> Result<SeasonEntry, Denial> {
        Ok(SeasonEntry {
            public_id: PublicId::parse(&self.public_id.to_string()).map_err(|_| Denial::Storage)?,
            tenant_id: TenantId::parse(self.tenant_id).map_err(|_| Denial::Storage)?,
            code: TrialCode::parse(self.code).map_err(|_| Denial::Storage)?,
            name: self.name,
            year: self.year.map(i64::from),
            idempotency_key: IdempotencyKey::parse(self.idempotency_key)
                .map_err(|_| Denial::Storage)?,
            actor_id: self.actor_id,
            schema_version: self.schema_version,
        })
    }
}

impl TrialRow {
    fn into_entry(self) -> Result<TrialEntry, Denial> {
        Ok(TrialEntry {
            public_id: PublicId::parse(&self.public_id.to_string()).map_err(|_| Denial::Storage)?,
            tenant_id: TenantId::parse(self.tenant_id).map_err(|_| Denial::Storage)?,
            code: TrialCode::parse(self.code).map_err(|_| Denial::Storage)?,
            name: self.name,
            program_id: PublicId::parse(&self.program_id.to_string())
                .map_err(|_| Denial::Storage)?,
            description: self.description,
            idempotency_key: IdempotencyKey::parse(self.idempotency_key)
                .map_err(|_| Denial::Storage)?,
            actor_id: self.actor_id,
            schema_version: self.schema_version,
        })
    }
}

impl StudyRow {
    fn into_entry(self) -> Result<StudyEntry, Denial> {
        Ok(StudyEntry {
            public_id: PublicId::parse(&self.public_id.to_string()).map_err(|_| Denial::Storage)?,
            tenant_id: TenantId::parse(self.tenant_id).map_err(|_| Denial::Storage)?,
            code: TrialCode::parse(self.code).map_err(|_| Denial::Storage)?,
            name: self.name,
            trial_id: PublicId::parse(&self.trial_id.to_string()).map_err(|_| Denial::Storage)?,
            location_id: PublicId::parse(&self.location_id.to_string())
                .map_err(|_| Denial::Storage)?,
            season_id: PublicId::parse(&self.season_id.to_string()).map_err(|_| Denial::Storage)?,
            study_type: self.study_type,
            description: self.description,
            layout_refs: self.layout_refs,
            idempotency_key: IdempotencyKey::parse(self.idempotency_key)
                .map_err(|_| Denial::Storage)?,
            actor_id: self.actor_id,
            schema_version: self.schema_version,
        })
    }
}

const PROGRAM_COLUMNS: &str = "public_id, tenant_id, code, name, objective,
    lead_person, idempotency_key, actor_id, schema_version";
const LOCATION_COLUMNS: &str = "public_id, tenant_id, code, name, location_type,
    country_code, idempotency_key, actor_id, schema_version";
const SEASON_COLUMNS: &str = "public_id, tenant_id, code, name, year,
    idempotency_key, actor_id, schema_version";
const TRIAL_COLUMNS: &str = "public_id, tenant_id, code, name, program_id,
    description, idempotency_key, actor_id, schema_version";
const STUDY_COLUMNS: &str = "public_id, tenant_id, code, name, trial_id,
    location_id, season_id, study_type, description, layout_refs,
    idempotency_key, actor_id, schema_version";

async fn insert_audit(
    tx: &mut Transaction<'_, Postgres>,
    audit: &AuditRow,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into trial_audit (tenant_id, actor_id, action, public_id, local_append)
         values ($1, $2, $3, $4, $5)",
    )
    .bind(audit.tenant_id.as_str())
    .bind(audit.actor_id.as_str())
    .bind(audit.action.as_str())
    .bind(audit.public_id.as_uuid())
    .bind(audit.local_append)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// True when a record row exists for the tenant. Used for trial and study
/// component refs inside the registering transaction.
async fn record_exists(
    tx: &mut Transaction<'_, Postgres>,
    table: &str,
    tenant: &str,
    public_id: uuid::Uuid,
) -> Result<bool, Denial> {
    let query = format!("select 1 from {table} where tenant_id = $1 and public_id = $2");
    let found: Option<i32> = sqlx::query_scalar(&query)
        .bind(tenant)
        .bind(public_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
    Ok(found.is_some())
}

async fn fetch_program_by_key(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    key: &str,
) -> Result<Option<ProgramEntry>, Denial> {
    let row = sqlx::query_as::<_, ProgramRow>(&format!(
        "select {PROGRAM_COLUMNS} from trial_program
         where tenant_id = $1 and idempotency_key = $2"
    ))
    .bind(tenant)
    .bind(key)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| bij_db::errors::map_db_error(&e))?;
    Ok(match row {
        Some(row) => Some(row.into_entry()?),
        None => None,
    })
}

async fn fetch_program_by_key_pool(
    pool: &PgPool,
    tenant: &str,
    key: &str,
) -> Result<Option<ProgramEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_program_by_key(&mut tx, tenant, key).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

async fn fetch_program_by_code(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    code: &str,
) -> Result<Option<ProgramEntry>, Denial> {
    let row = sqlx::query_as::<_, ProgramRow>(&format!(
        "select {PROGRAM_COLUMNS} from trial_program
         where tenant_id = $1 and code = $2"
    ))
    .bind(tenant)
    .bind(code)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| bij_db::errors::map_db_error(&e))?;
    Ok(match row {
        Some(row) => Some(row.into_entry()?),
        None => None,
    })
}

async fn fetch_program_by_code_pool(
    pool: &PgPool,
    tenant: &str,
    code: &str,
) -> Result<Option<ProgramEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_program_by_code(&mut tx, tenant, code).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

fn resolve_program(
    existing: ProgramEntry,
    incoming: &ProgramEntry,
) -> Result<CommitOutcome<ProgramEntry>, Denial> {
    let same = existing.code == incoming.code
        && existing.name == incoming.name
        && existing.objective == incoming.objective
        && existing.lead_person == incoming.lead_person;
    if same {
        Ok(CommitOutcome::Replayed(existing))
    } else {
        Err(Denial::IdempotencyConflict)
    }
}

async fn insert_program(
    tx: &mut Transaction<'_, Postgres>,
    entry: &ProgramEntry,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into trial_program (
            public_id, tenant_id, code, name, objective,
            lead_person, idempotency_key, actor_id, schema_version
         ) values ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(entry.public_id.as_uuid())
    .bind(entry.tenant_id.as_str())
    .bind(entry.code.as_str())
    .bind(entry.name.as_str())
    .bind(entry.objective.as_deref())
    .bind(entry.lead_person.as_deref())
    .bind(entry.idempotency_key.as_str())
    .bind(entry.actor_id.as_str())
    .bind(entry.schema_version.as_str())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn fetch_location_by_key(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    key: &str,
) -> Result<Option<LocationEntry>, Denial> {
    let row = sqlx::query_as::<_, LocationRow>(&format!(
        "select {LOCATION_COLUMNS} from trial_location
         where tenant_id = $1 and idempotency_key = $2"
    ))
    .bind(tenant)
    .bind(key)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| bij_db::errors::map_db_error(&e))?;
    Ok(match row {
        Some(row) => Some(row.into_entry()?),
        None => None,
    })
}

async fn fetch_location_by_key_pool(
    pool: &PgPool,
    tenant: &str,
    key: &str,
) -> Result<Option<LocationEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_location_by_key(&mut tx, tenant, key).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

async fn fetch_location_by_code(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    code: &str,
) -> Result<Option<LocationEntry>, Denial> {
    let row = sqlx::query_as::<_, LocationRow>(&format!(
        "select {LOCATION_COLUMNS} from trial_location
         where tenant_id = $1 and code = $2"
    ))
    .bind(tenant)
    .bind(code)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| bij_db::errors::map_db_error(&e))?;
    Ok(match row {
        Some(row) => Some(row.into_entry()?),
        None => None,
    })
}

async fn fetch_location_by_code_pool(
    pool: &PgPool,
    tenant: &str,
    code: &str,
) -> Result<Option<LocationEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_location_by_code(&mut tx, tenant, code).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

fn resolve_location(
    existing: LocationEntry,
    incoming: &LocationEntry,
) -> Result<CommitOutcome<LocationEntry>, Denial> {
    let same = existing.code == incoming.code
        && existing.name == incoming.name
        && existing.location_type == incoming.location_type
        && existing.country_code == incoming.country_code;
    if same {
        Ok(CommitOutcome::Replayed(existing))
    } else {
        Err(Denial::IdempotencyConflict)
    }
}

async fn insert_location(
    tx: &mut Transaction<'_, Postgres>,
    entry: &LocationEntry,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into trial_location (
            public_id, tenant_id, code, name, location_type,
            country_code, idempotency_key, actor_id, schema_version
         ) values ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(entry.public_id.as_uuid())
    .bind(entry.tenant_id.as_str())
    .bind(entry.code.as_str())
    .bind(entry.name.as_str())
    .bind(entry.location_type.as_deref())
    .bind(entry.country_code.as_deref())
    .bind(entry.idempotency_key.as_str())
    .bind(entry.actor_id.as_str())
    .bind(entry.schema_version.as_str())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn fetch_season_by_key(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    key: &str,
) -> Result<Option<SeasonEntry>, Denial> {
    let row = sqlx::query_as::<_, SeasonRow>(&format!(
        "select {SEASON_COLUMNS} from trial_season
         where tenant_id = $1 and idempotency_key = $2"
    ))
    .bind(tenant)
    .bind(key)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| bij_db::errors::map_db_error(&e))?;
    Ok(match row {
        Some(row) => Some(row.into_entry()?),
        None => None,
    })
}

async fn fetch_season_by_key_pool(
    pool: &PgPool,
    tenant: &str,
    key: &str,
) -> Result<Option<SeasonEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_season_by_key(&mut tx, tenant, key).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

async fn fetch_season_by_code(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    code: &str,
) -> Result<Option<SeasonEntry>, Denial> {
    let row = sqlx::query_as::<_, SeasonRow>(&format!(
        "select {SEASON_COLUMNS} from trial_season
         where tenant_id = $1 and code = $2"
    ))
    .bind(tenant)
    .bind(code)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| bij_db::errors::map_db_error(&e))?;
    Ok(match row {
        Some(row) => Some(row.into_entry()?),
        None => None,
    })
}

async fn fetch_season_by_code_pool(
    pool: &PgPool,
    tenant: &str,
    code: &str,
) -> Result<Option<SeasonEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_season_by_code(&mut tx, tenant, code).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

fn resolve_season(
    existing: SeasonEntry,
    incoming: &SeasonEntry,
) -> Result<CommitOutcome<SeasonEntry>, Denial> {
    let same = existing.code == incoming.code
        && existing.name == incoming.name
        && existing.year == incoming.year;
    if same {
        Ok(CommitOutcome::Replayed(existing))
    } else {
        Err(Denial::IdempotencyConflict)
    }
}

async fn insert_season(
    tx: &mut Transaction<'_, Postgres>,
    entry: &SeasonEntry,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into trial_season (
            public_id, tenant_id, code, name, year,
            idempotency_key, actor_id, schema_version
         ) values ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(entry.public_id.as_uuid())
    .bind(entry.tenant_id.as_str())
    .bind(entry.code.as_str())
    .bind(entry.name.as_str())
    .bind(entry.year.map(|year| year as i32))
    .bind(entry.idempotency_key.as_str())
    .bind(entry.actor_id.as_str())
    .bind(entry.schema_version.as_str())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn fetch_trial_by_key(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    key: &str,
) -> Result<Option<TrialEntry>, Denial> {
    let row = sqlx::query_as::<_, TrialRow>(&format!(
        "select {TRIAL_COLUMNS} from trial_trial
         where tenant_id = $1 and idempotency_key = $2"
    ))
    .bind(tenant)
    .bind(key)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| bij_db::errors::map_db_error(&e))?;
    Ok(match row {
        Some(row) => Some(row.into_entry()?),
        None => None,
    })
}

async fn fetch_trial_by_key_pool(
    pool: &PgPool,
    tenant: &str,
    key: &str,
) -> Result<Option<TrialEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_trial_by_key(&mut tx, tenant, key).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

async fn fetch_trial_by_code(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    code: &str,
) -> Result<Option<TrialEntry>, Denial> {
    let row = sqlx::query_as::<_, TrialRow>(&format!(
        "select {TRIAL_COLUMNS} from trial_trial
         where tenant_id = $1 and code = $2"
    ))
    .bind(tenant)
    .bind(code)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| bij_db::errors::map_db_error(&e))?;
    Ok(match row {
        Some(row) => Some(row.into_entry()?),
        None => None,
    })
}

async fn fetch_trial_by_code_pool(
    pool: &PgPool,
    tenant: &str,
    code: &str,
) -> Result<Option<TrialEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_trial_by_code(&mut tx, tenant, code).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

fn resolve_trial(
    existing: TrialEntry,
    incoming: &TrialEntry,
) -> Result<CommitOutcome<TrialEntry>, Denial> {
    let same = existing.code == incoming.code
        && existing.name == incoming.name
        && existing.program_id == incoming.program_id
        && existing.description == incoming.description;
    if same {
        Ok(CommitOutcome::Replayed(existing))
    } else {
        Err(Denial::IdempotencyConflict)
    }
}

async fn insert_trial(
    tx: &mut Transaction<'_, Postgres>,
    entry: &TrialEntry,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into trial_trial (
            public_id, tenant_id, code, name, program_id,
            description, idempotency_key, actor_id, schema_version
         ) values ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(entry.public_id.as_uuid())
    .bind(entry.tenant_id.as_str())
    .bind(entry.code.as_str())
    .bind(entry.name.as_str())
    .bind(entry.program_id.as_uuid())
    .bind(entry.description.as_deref())
    .bind(entry.idempotency_key.as_str())
    .bind(entry.actor_id.as_str())
    .bind(entry.schema_version.as_str())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn fetch_study_by_key(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    key: &str,
) -> Result<Option<StudyEntry>, Denial> {
    let row = sqlx::query_as::<_, StudyRow>(&format!(
        "select {STUDY_COLUMNS} from trial_study
         where tenant_id = $1 and idempotency_key = $2"
    ))
    .bind(tenant)
    .bind(key)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| bij_db::errors::map_db_error(&e))?;
    Ok(match row {
        Some(row) => Some(row.into_entry()?),
        None => None,
    })
}

async fn fetch_study_by_key_pool(
    pool: &PgPool,
    tenant: &str,
    key: &str,
) -> Result<Option<StudyEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_study_by_key(&mut tx, tenant, key).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

async fn fetch_study_by_code(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    code: &str,
) -> Result<Option<StudyEntry>, Denial> {
    let row = sqlx::query_as::<_, StudyRow>(&format!(
        "select {STUDY_COLUMNS} from trial_study
         where tenant_id = $1 and code = $2"
    ))
    .bind(tenant)
    .bind(code)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| bij_db::errors::map_db_error(&e))?;
    Ok(match row {
        Some(row) => Some(row.into_entry()?),
        None => None,
    })
}

async fn fetch_study_by_code_pool(
    pool: &PgPool,
    tenant: &str,
    code: &str,
) -> Result<Option<StudyEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_study_by_code(&mut tx, tenant, code).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

fn resolve_study(
    existing: StudyEntry,
    incoming: &StudyEntry,
) -> Result<CommitOutcome<StudyEntry>, Denial> {
    let same = existing.code == incoming.code
        && existing.name == incoming.name
        && existing.trial_id == incoming.trial_id
        && existing.location_id == incoming.location_id
        && existing.season_id == incoming.season_id
        && existing.study_type == incoming.study_type
        && existing.description == incoming.description
        && existing.layout_refs == incoming.layout_refs;
    if same {
        Ok(CommitOutcome::Replayed(existing))
    } else {
        Err(Denial::IdempotencyConflict)
    }
}

async fn insert_study(
    tx: &mut Transaction<'_, Postgres>,
    entry: &StudyEntry,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into trial_study (
            public_id, tenant_id, code, name, trial_id,
            location_id, season_id, study_type, description, layout_refs,
            idempotency_key, actor_id, schema_version
         ) values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
    )
    .bind(entry.public_id.as_uuid())
    .bind(entry.tenant_id.as_str())
    .bind(entry.code.as_str())
    .bind(entry.name.as_str())
    .bind(entry.trial_id.as_uuid())
    .bind(entry.location_id.as_uuid())
    .bind(entry.season_id.as_uuid())
    .bind(entry.study_type.as_deref())
    .bind(entry.description.as_deref())
    .bind(&entry.layout_refs)
    .bind(entry.idempotency_key.as_str())
    .bind(entry.actor_id.as_str())
    .bind(entry.schema_version.as_str())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

impl TrialStore for PostgresTrialStore {
    async fn register_program_once(
        &mut self,
        entry: crate::types::ProgramEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<crate::types::ProgramEntry>, Denial> {
        let tenant = entry.tenant_id.as_str();
        let key = entry.idempotency_key.as_str();
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant).await?;
        if let Some(existing) = fetch_program_by_key(&mut tx, tenant, key).await? {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and_then(|_| resolve_program(existing, &entry));
        }
        if fetch_program_by_code(&mut tx, tenant, entry.code.as_str())
            .await?
            .is_some()
        {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        match insert_program(&mut tx, &entry).await {
            Ok(()) => {}
            Err(err) if bij_db::errors::is_unique_violation(&err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                if let Some(existing) = fetch_program_by_key_pool(&self.pool, tenant, key).await? {
                    return resolve_program(existing, &entry);
                }
                if fetch_program_by_code_pool(&self.pool, tenant, entry.code.as_str())
                    .await?
                    .is_some()
                {
                    return Err(Denial::InvalidInput);
                }
                return Err(Denial::Storage);
            }
            Err(err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                return Err(bij_db::errors::map_db_error(&err));
            }
        }
        insert_audit(&mut tx, &audit)
            .await
            .map_err(|e| bij_db::errors::map_db_error(&e))?;
        tx.commit().await.map_err(|_| Denial::Storage)?;
        Ok(CommitOutcome::Applied(entry))
    }

    async fn register_location_once(
        &mut self,
        entry: crate::types::LocationEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<crate::types::LocationEntry>, Denial> {
        let tenant = entry.tenant_id.as_str();
        let key = entry.idempotency_key.as_str();
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant).await?;
        if let Some(existing) = fetch_location_by_key(&mut tx, tenant, key).await? {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and_then(|_| resolve_location(existing, &entry));
        }
        if fetch_location_by_code(&mut tx, tenant, entry.code.as_str())
            .await?
            .is_some()
        {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        match insert_location(&mut tx, &entry).await {
            Ok(()) => {}
            Err(err) if bij_db::errors::is_unique_violation(&err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                if let Some(existing) = fetch_location_by_key_pool(&self.pool, tenant, key).await? {
                    return resolve_location(existing, &entry);
                }
                if fetch_location_by_code_pool(&self.pool, tenant, entry.code.as_str())
                    .await?
                    .is_some()
                {
                    return Err(Denial::InvalidInput);
                }
                return Err(Denial::Storage);
            }
            Err(err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                return Err(bij_db::errors::map_db_error(&err));
            }
        }
        insert_audit(&mut tx, &audit)
            .await
            .map_err(|e| bij_db::errors::map_db_error(&e))?;
        tx.commit().await.map_err(|_| Denial::Storage)?;
        Ok(CommitOutcome::Applied(entry))
    }

    async fn register_season_once(
        &mut self,
        entry: crate::types::SeasonEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<crate::types::SeasonEntry>, Denial> {
        let tenant = entry.tenant_id.as_str();
        let key = entry.idempotency_key.as_str();
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant).await?;
        if let Some(existing) = fetch_season_by_key(&mut tx, tenant, key).await? {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and_then(|_| resolve_season(existing, &entry));
        }
        if fetch_season_by_code(&mut tx, tenant, entry.code.as_str())
            .await?
            .is_some()
        {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        match insert_season(&mut tx, &entry).await {
            Ok(()) => {}
            Err(err) if bij_db::errors::is_unique_violation(&err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                if let Some(existing) = fetch_season_by_key_pool(&self.pool, tenant, key).await? {
                    return resolve_season(existing, &entry);
                }
                if fetch_season_by_code_pool(&self.pool, tenant, entry.code.as_str())
                    .await?
                    .is_some()
                {
                    return Err(Denial::InvalidInput);
                }
                return Err(Denial::Storage);
            }
            Err(err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                return Err(bij_db::errors::map_db_error(&err));
            }
        }
        insert_audit(&mut tx, &audit)
            .await
            .map_err(|e| bij_db::errors::map_db_error(&e))?;
        tx.commit().await.map_err(|_| Denial::Storage)?;
        Ok(CommitOutcome::Applied(entry))
    }

    async fn register_trial_once(
        &mut self,
        entry: crate::types::TrialEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<crate::types::TrialEntry>, Denial> {
        let tenant = entry.tenant_id.as_str();
        let key = entry.idempotency_key.as_str();
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant).await?;
        if let Some(existing) = fetch_trial_by_key(&mut tx, tenant, key).await? {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and_then(|_| resolve_trial(existing, &entry));
        }
        if fetch_trial_by_code(&mut tx, tenant, entry.code.as_str())
            .await?
            .is_some()
        {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        if !record_exists(&mut tx, "trial_program", tenant, entry.program_id.as_uuid()).await? {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        match insert_trial(&mut tx, &entry).await {
            Ok(()) => {}
            Err(err) if bij_db::errors::is_unique_violation(&err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                if let Some(existing) = fetch_trial_by_key_pool(&self.pool, tenant, key).await? {
                    return resolve_trial(existing, &entry);
                }
                if fetch_trial_by_code_pool(&self.pool, tenant, entry.code.as_str())
                    .await?
                    .is_some()
                {
                    return Err(Denial::InvalidInput);
                }
                return Err(Denial::Storage);
            }
            Err(err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                return Err(bij_db::errors::map_db_error(&err));
            }
        }
        insert_audit(&mut tx, &audit)
            .await
            .map_err(|e| bij_db::errors::map_db_error(&e))?;
        tx.commit().await.map_err(|_| Denial::Storage)?;
        Ok(CommitOutcome::Applied(entry))
    }

    async fn register_study_once(
        &mut self,
        entry: crate::types::StudyEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<crate::types::StudyEntry>, Denial> {
        let tenant = entry.tenant_id.as_str();
        let key = entry.idempotency_key.as_str();
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant).await?;
        if let Some(existing) = fetch_study_by_key(&mut tx, tenant, key).await? {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and_then(|_| resolve_study(existing, &entry));
        }
        if fetch_study_by_code(&mut tx, tenant, entry.code.as_str())
            .await?
            .is_some()
        {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        // Component refs must exist in-tenant. Stored opaque; this is an
        // existence gate inside the inserting transaction, not a join.
        for (table, id) in [
            ("trial_trial", entry.trial_id.as_uuid()),
            ("trial_location", entry.location_id.as_uuid()),
            ("trial_season", entry.season_id.as_uuid()),
        ] {
            if !record_exists(&mut tx, table, tenant, id).await? {
                return bij_db::transaction::finish_tx(tx)
                    .await
                    .and(Err(Denial::InvalidInput));
            }
        }
        match insert_study(&mut tx, &entry).await {
            Ok(()) => {}
            Err(err) if bij_db::errors::is_unique_violation(&err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                if let Some(existing) = fetch_study_by_key_pool(&self.pool, tenant, key).await? {
                    return resolve_study(existing, &entry);
                }
                if fetch_study_by_code_pool(&self.pool, tenant, entry.code.as_str())
                    .await?
                    .is_some()
                {
                    return Err(Denial::InvalidInput);
                }
                return Err(Denial::Storage);
            }
            Err(err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                return Err(bij_db::errors::map_db_error(&err));
            }
        }
        insert_audit(&mut tx, &audit)
            .await
            .map_err(|e| bij_db::errors::map_db_error(&e))?;
        tx.commit().await.map_err(|_| Denial::Storage)?;
        Ok(CommitOutcome::Applied(entry))
    }

    async fn program_exists(&self, tenant: &TenantId, public_id: PublicId) -> Result<bool, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let found = record_exists(
            &mut tx,
            "trial_program",
            tenant.as_str(),
            public_id.as_uuid(),
        )
        .await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(found)
    }

    async fn trial_exists(&self, tenant: &TenantId, public_id: PublicId) -> Result<bool, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let found =
            record_exists(&mut tx, "trial_trial", tenant.as_str(), public_id.as_uuid()).await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(found)
    }

    async fn location_exists(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<bool, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let found = record_exists(
            &mut tx,
            "trial_location",
            tenant.as_str(),
            public_id.as_uuid(),
        )
        .await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(found)
    }

    async fn season_exists(&self, tenant: &TenantId, public_id: PublicId) -> Result<bool, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let found = record_exists(
            &mut tx,
            "trial_season",
            tenant.as_str(),
            public_id.as_uuid(),
        )
        .await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(found)
    }

    async fn list_programs(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<crate::types::ProgramEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let search = record_filter_search(filter);
        let rows = sqlx::query_as::<_, ProgramRow>(&format!(
            "select {PROGRAM_COLUMNS} from trial_program
             where tenant_id = $1
               and ($2::text is null
                    or code like $2 || '%' escape '\\'
                    or name like $2 || '%' escape '\\')
             order by code
             limit $3 offset $4"
        ))
        .bind(tenant.as_str())
        .bind(search)
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        rows.into_iter().map(ProgramRow::into_entry).collect()
    }

    async fn count_programs(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
    ) -> Result<u64, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let search = record_filter_search(filter);
        let count: i64 = sqlx::query_scalar(
            "select count(*) from trial_program
             where tenant_id = $1
               and ($2::text is null
                    or code like $2 || '%' escape '\\'
                    or name like $2 || '%' escape '\\')",
        )
        .bind(tenant.as_str())
        .bind(search)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(count as u64)
    }

    async fn get_program_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<crate::types::ProgramEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = sqlx::query_as::<_, ProgramRow>(&format!(
            "select {PROGRAM_COLUMNS} from trial_program
             where tenant_id = $1 and public_id = $2"
        ))
        .bind(tenant.as_str())
        .bind(public_id.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(match row {
            Some(row) => Some(row.into_entry()?),
            None => None,
        })
    }

    async fn get_program_by_code(
        &self,
        tenant: &TenantId,
        code: &TrialCode,
    ) -> Result<Option<crate::types::ProgramEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = fetch_program_by_code(&mut tx, tenant.as_str(), code.as_str()).await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(row)
    }

    async fn list_locations(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<crate::types::LocationEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let search = record_filter_search(filter);
        let rows = sqlx::query_as::<_, LocationRow>(&format!(
            "select {LOCATION_COLUMNS} from trial_location
             where tenant_id = $1
               and ($2::text is null
                    or code like $2 || '%' escape '\\'
                    or name like $2 || '%' escape '\\')
             order by code
             limit $3 offset $4"
        ))
        .bind(tenant.as_str())
        .bind(search)
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        rows.into_iter().map(LocationRow::into_entry).collect()
    }

    async fn count_locations(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
    ) -> Result<u64, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let search = record_filter_search(filter);
        let count: i64 = sqlx::query_scalar(
            "select count(*) from trial_location
             where tenant_id = $1
               and ($2::text is null
                    or code like $2 || '%' escape '\\'
                    or name like $2 || '%' escape '\\')",
        )
        .bind(tenant.as_str())
        .bind(search)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(count as u64)
    }

    async fn get_location_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<crate::types::LocationEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = sqlx::query_as::<_, LocationRow>(&format!(
            "select {LOCATION_COLUMNS} from trial_location
             where tenant_id = $1 and public_id = $2"
        ))
        .bind(tenant.as_str())
        .bind(public_id.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(match row {
            Some(row) => Some(row.into_entry()?),
            None => None,
        })
    }

    async fn get_location_by_code(
        &self,
        tenant: &TenantId,
        code: &TrialCode,
    ) -> Result<Option<crate::types::LocationEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = fetch_location_by_code(&mut tx, tenant.as_str(), code.as_str()).await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(row)
    }

    async fn list_seasons(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<crate::types::SeasonEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let search = record_filter_search(filter);
        let rows = sqlx::query_as::<_, SeasonRow>(&format!(
            "select {SEASON_COLUMNS} from trial_season
             where tenant_id = $1
               and ($2::text is null
                    or code like $2 || '%' escape '\\'
                    or name like $2 || '%' escape '\\')
             order by code
             limit $3 offset $4"
        ))
        .bind(tenant.as_str())
        .bind(search)
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        rows.into_iter().map(SeasonRow::into_entry).collect()
    }

    async fn count_seasons(&self, tenant: &TenantId, filter: &RecordFilter) -> Result<u64, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let search = record_filter_search(filter);
        let count: i64 = sqlx::query_scalar(
            "select count(*) from trial_season
             where tenant_id = $1
               and ($2::text is null
                    or code like $2 || '%' escape '\\'
                    or name like $2 || '%' escape '\\')",
        )
        .bind(tenant.as_str())
        .bind(search)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(count as u64)
    }

    async fn get_season_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<crate::types::SeasonEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = sqlx::query_as::<_, SeasonRow>(&format!(
            "select {SEASON_COLUMNS} from trial_season
             where tenant_id = $1 and public_id = $2"
        ))
        .bind(tenant.as_str())
        .bind(public_id.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(match row {
            Some(row) => Some(row.into_entry()?),
            None => None,
        })
    }

    async fn get_season_by_code(
        &self,
        tenant: &TenantId,
        code: &TrialCode,
    ) -> Result<Option<crate::types::SeasonEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = fetch_season_by_code(&mut tx, tenant.as_str(), code.as_str()).await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(row)
    }

    async fn list_trials(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<crate::types::TrialEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let search = record_filter_search(filter);
        let rows = sqlx::query_as::<_, TrialRow>(&format!(
            "select {TRIAL_COLUMNS} from trial_trial
             where tenant_id = $1
               and ($2::text is null
                    or code like $2 || '%' escape '\\'
                    or name like $2 || '%' escape '\\')
             order by code
             limit $3 offset $4"
        ))
        .bind(tenant.as_str())
        .bind(search)
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        rows.into_iter().map(TrialRow::into_entry).collect()
    }

    async fn count_trials(&self, tenant: &TenantId, filter: &RecordFilter) -> Result<u64, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let search = record_filter_search(filter);
        let count: i64 = sqlx::query_scalar(
            "select count(*) from trial_trial
             where tenant_id = $1
               and ($2::text is null
                    or code like $2 || '%' escape '\\'
                    or name like $2 || '%' escape '\\')",
        )
        .bind(tenant.as_str())
        .bind(search)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(count as u64)
    }

    async fn get_trial_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<crate::types::TrialEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = sqlx::query_as::<_, TrialRow>(&format!(
            "select {TRIAL_COLUMNS} from trial_trial
             where tenant_id = $1 and public_id = $2"
        ))
        .bind(tenant.as_str())
        .bind(public_id.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(match row {
            Some(row) => Some(row.into_entry()?),
            None => None,
        })
    }

    async fn get_trial_by_code(
        &self,
        tenant: &TenantId,
        code: &TrialCode,
    ) -> Result<Option<crate::types::TrialEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = fetch_trial_by_code(&mut tx, tenant.as_str(), code.as_str()).await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(row)
    }

    async fn list_studies(
        &self,
        tenant: &TenantId,
        filter: &StudyFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<crate::types::StudyEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let (search, trial_code) = study_filter_parts(filter);
        let rows = sqlx::query_as::<_, StudyRow>(&format!(
            "select {STUDY_COLUMNS} from trial_study s
             where s.tenant_id = $1
               and ($2::text is null
                    or s.code like $2 || '%' escape '\\'
                    or s.name like $2 || '%' escape '\\')
               and ($3::text is null
                    or exists (select 1 from trial_trial t
                               where t.tenant_id = s.tenant_id
                                 and t.public_id = s.trial_id
                                 and t.code = $3))
             order by s.code
             limit $4 offset $5"
        ))
        .bind(tenant.as_str())
        .bind(search)
        .bind(trial_code)
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        rows.into_iter().map(StudyRow::into_entry).collect()
    }

    async fn count_studies(&self, tenant: &TenantId, filter: &StudyFilter) -> Result<u64, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let (search, trial_code) = study_filter_parts(filter);
        let count: i64 = sqlx::query_scalar(
            "select count(*) from trial_study s
             where s.tenant_id = $1
               and ($2::text is null
                    or s.code like $2 || '%' escape '\\'
                    or s.name like $2 || '%' escape '\\')
               and ($3::text is null
                    or exists (select 1 from trial_trial t
                               where t.tenant_id = s.tenant_id
                                 and t.public_id = s.trial_id
                                 and t.code = $3))",
        )
        .bind(tenant.as_str())
        .bind(search)
        .bind(trial_code)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(count as u64)
    }

    async fn get_study_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<crate::types::StudyEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = sqlx::query_as::<_, StudyRow>(&format!(
            "select {STUDY_COLUMNS} from trial_study
             where tenant_id = $1 and public_id = $2"
        ))
        .bind(tenant.as_str())
        .bind(public_id.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(match row {
            Some(row) => Some(row.into_entry()?),
            None => None,
        })
    }

    async fn get_study_by_code(
        &self,
        tenant: &TenantId,
        code: &TrialCode,
    ) -> Result<Option<crate::types::StudyEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = fetch_study_by_code(&mut tx, tenant.as_str(), code.as_str()).await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(row)
    }
}
