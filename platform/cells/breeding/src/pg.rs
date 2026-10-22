//! PostgreSQL adapter behind `BreedingStore`.
//!
//! One database transaction carries idempotency resolution, the record
//! insert, and the audit insert. The transaction also sets the session
//! setting `app.tenant_id`, which the RLS policies use as defense in depth.
//! Runtime admission in the cell remains mandatory.
//!
//! The uniqueness fences mirror the memory adapter exactly: a reused key
//! replays or conflicts on the payload; a reused code under a fresh key is
//! an identity collision (`InvalidInput`), never a replay. Project and
//! planned-cross refs are checked for in-tenant existence inside the
//! inserting transaction.

use bij_kernel::{Denial, IdempotencyKey, TenantId};
use sqlx::Transaction;
use sqlx::postgres::{PgPool, Postgres};
use uuid::Uuid;

use crate::store::{BreedingStore, CommitOutcome};
use crate::types::{
    AuditRow, CrossEntry, CrossFilter, PlannedCrossEntry, ProgenyEntry, ProjectEntry, PublicId,
    RecordCode, RecordFilter, SelectionEntry,
};

/// This cell's owned migrations, applied through the shared mechanism.
pub async fn run_migrations(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    bij_db::migrations::run_migrations_in(MIGRATIONS_DIR, pool).await
}

/// Where this cell's migration files live. The contents and their order are the
/// cell's own; only the application mechanism is shared.
const MIGRATIONS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");

#[derive(Debug, Clone)]
pub struct PostgresBreedingStore {
    pool: PgPool,
}

impl PostgresBreedingStore {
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

/// Split the cross filter into a nullable search prefix plus an optional
/// exact project code.
fn cross_filter_parts(filter: &CrossFilter) -> (Option<String>, Option<&str>) {
    (
        filter
            .search
            .as_deref()
            .map(bij_db::transaction::escape_like),
        filter.project_code.as_deref(),
    )
}

#[derive(sqlx::FromRow)]
struct ProjectRow {
    public_id: Uuid,
    tenant_id: String,
    code: String,
    name: String,
    description: Option<String>,
    crossing_year: Option<i32>,
    idempotency_key: String,
    actor_id: String,
    schema_version: String,
}

#[derive(sqlx::FromRow)]
struct PlannedCrossRow {
    public_id: Uuid,
    tenant_id: String,
    code: String,
    name: String,
    project_ref: Uuid,
    female_parent: Uuid,
    male_parent: Uuid,
    crossing_method: Option<String>,
    idempotency_key: String,
    actor_id: String,
    schema_version: String,
}

#[derive(sqlx::FromRow)]
struct CrossRow {
    public_id: Uuid,
    tenant_id: String,
    code: String,
    name: String,
    project_ref: Uuid,
    planned_cross_ref: Option<Uuid>,
    female_parent: Uuid,
    male_parent: Uuid,
    cross_type: Option<String>,
    generation: Option<String>,
    idempotency_key: String,
    actor_id: String,
    schema_version: String,
}

#[derive(sqlx::FromRow)]
struct SelectionRow {
    public_id: Uuid,
    tenant_id: String,
    code: String,
    name: String,
    subject_ref: Uuid,
    decision: String,
    trial_ref: Option<Uuid>,
    notes: Option<String>,
    idempotency_key: String,
    actor_id: String,
    schema_version: String,
}

#[derive(sqlx::FromRow)]
struct ProgenyRow {
    public_id: Uuid,
    tenant_id: String,
    code: String,
    name: String,
    cross_ref: Uuid,
    individual_ref: Uuid,
    idempotency_key: String,
    actor_id: String,
    schema_version: String,
}

impl ProjectRow {
    fn into_entry(self) -> Result<ProjectEntry, Denial> {
        Ok(ProjectEntry {
            public_id: PublicId::parse(&self.public_id.to_string()).map_err(|_| Denial::Storage)?,
            tenant_id: TenantId::parse(self.tenant_id).map_err(|_| Denial::Storage)?,
            code: RecordCode::parse(self.code).map_err(|_| Denial::Storage)?,
            name: self.name,
            description: self.description,
            crossing_year: self.crossing_year.map(i64::from),
            idempotency_key: IdempotencyKey::parse(self.idempotency_key)
                .map_err(|_| Denial::Storage)?,
            actor_id: self.actor_id,
            schema_version: self.schema_version,
        })
    }
}

impl PlannedCrossRow {
    fn into_entry(self) -> Result<PlannedCrossEntry, Denial> {
        Ok(PlannedCrossEntry {
            public_id: PublicId::parse(&self.public_id.to_string()).map_err(|_| Denial::Storage)?,
            tenant_id: TenantId::parse(self.tenant_id).map_err(|_| Denial::Storage)?,
            code: RecordCode::parse(self.code).map_err(|_| Denial::Storage)?,
            name: self.name,
            project_ref: PublicId::parse(&self.project_ref.to_string())
                .map_err(|_| Denial::Storage)?,
            female_parent: PublicId::parse(&self.female_parent.to_string())
                .map_err(|_| Denial::Storage)?,
            male_parent: PublicId::parse(&self.male_parent.to_string())
                .map_err(|_| Denial::Storage)?,
            crossing_method: self.crossing_method,
            idempotency_key: IdempotencyKey::parse(self.idempotency_key)
                .map_err(|_| Denial::Storage)?,
            actor_id: self.actor_id,
            schema_version: self.schema_version,
        })
    }
}

impl CrossRow {
    fn into_entry(self) -> Result<CrossEntry, Denial> {
        Ok(CrossEntry {
            public_id: PublicId::parse(&self.public_id.to_string()).map_err(|_| Denial::Storage)?,
            tenant_id: TenantId::parse(self.tenant_id).map_err(|_| Denial::Storage)?,
            code: RecordCode::parse(self.code).map_err(|_| Denial::Storage)?,
            name: self.name,
            project_ref: PublicId::parse(&self.project_ref.to_string())
                .map_err(|_| Denial::Storage)?,
            planned_cross_ref: self
                .planned_cross_ref
                .map(|id| PublicId::parse(&id.to_string()))
                .transpose()
                .map_err(|_| Denial::Storage)?,
            female_parent: PublicId::parse(&self.female_parent.to_string())
                .map_err(|_| Denial::Storage)?,
            male_parent: PublicId::parse(&self.male_parent.to_string())
                .map_err(|_| Denial::Storage)?,
            cross_type: self.cross_type,
            generation: self.generation,
            idempotency_key: IdempotencyKey::parse(self.idempotency_key)
                .map_err(|_| Denial::Storage)?,
            actor_id: self.actor_id,
            schema_version: self.schema_version,
        })
    }
}

impl SelectionRow {
    fn into_entry(self) -> Result<SelectionEntry, Denial> {
        Ok(SelectionEntry {
            public_id: PublicId::parse(&self.public_id.to_string()).map_err(|_| Denial::Storage)?,
            tenant_id: TenantId::parse(self.tenant_id).map_err(|_| Denial::Storage)?,
            code: RecordCode::parse(self.code).map_err(|_| Denial::Storage)?,
            name: self.name,
            subject_ref: PublicId::parse(&self.subject_ref.to_string())
                .map_err(|_| Denial::Storage)?,
            decision: self.decision,
            trial_ref: self
                .trial_ref
                .map(|id| PublicId::parse(&id.to_string()))
                .transpose()
                .map_err(|_| Denial::Storage)?,
            notes: self.notes,
            idempotency_key: IdempotencyKey::parse(self.idempotency_key)
                .map_err(|_| Denial::Storage)?,
            actor_id: self.actor_id,
            schema_version: self.schema_version,
        })
    }
}

impl ProgenyRow {
    fn into_entry(self) -> Result<ProgenyEntry, Denial> {
        Ok(ProgenyEntry {
            public_id: PublicId::parse(&self.public_id.to_string()).map_err(|_| Denial::Storage)?,
            tenant_id: TenantId::parse(self.tenant_id).map_err(|_| Denial::Storage)?,
            code: RecordCode::parse(self.code).map_err(|_| Denial::Storage)?,
            name: self.name,
            cross_ref: PublicId::parse(&self.cross_ref.to_string()).map_err(|_| Denial::Storage)?,
            individual_ref: PublicId::parse(&self.individual_ref.to_string())
                .map_err(|_| Denial::Storage)?,
            idempotency_key: IdempotencyKey::parse(self.idempotency_key)
                .map_err(|_| Denial::Storage)?,
            actor_id: self.actor_id,
            schema_version: self.schema_version,
        })
    }
}

const PROJECT_COLUMNS: &str = "public_id, tenant_id, code, name, description,
    crossing_year, idempotency_key, actor_id, schema_version";
const PLANNED_CROSS_COLUMNS: &str = "public_id, tenant_id, code, name, project_ref,
    female_parent, male_parent, crossing_method, idempotency_key, actor_id, schema_version";
const CROSS_COLUMNS: &str = "public_id, tenant_id, code, name, project_ref,
    planned_cross_ref, female_parent, male_parent, cross_type, generation,
    idempotency_key, actor_id, schema_version";
const SELECTION_COLUMNS: &str = "public_id, tenant_id, code, name, subject_ref,
    decision, trial_ref, notes, idempotency_key, actor_id, schema_version";
const PROGENY_COLUMNS: &str = "public_id, tenant_id, code, name, cross_ref,
    individual_ref, idempotency_key, actor_id, schema_version";

async fn insert_audit(
    tx: &mut Transaction<'_, Postgres>,
    audit: &AuditRow,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into breeding_audit (tenant_id, actor_id, action, public_id, local_append)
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

/// True when a record row exists for the tenant. Used for in-tenant refs
/// (project; planned-cross execution link) inside the registering
/// transaction.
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

async fn fetch_project_by_key(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    key: &str,
) -> Result<Option<ProjectEntry>, Denial> {
    let row = sqlx::query_as::<_, ProjectRow>(&format!(
        "select {PROJECT_COLUMNS} from breeding_project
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

async fn fetch_project_by_key_pool(
    pool: &PgPool,
    tenant: &str,
    key: &str,
) -> Result<Option<ProjectEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_project_by_key(&mut tx, tenant, key).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

async fn fetch_project_by_code(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    code: &str,
) -> Result<Option<ProjectEntry>, Denial> {
    let row = sqlx::query_as::<_, ProjectRow>(&format!(
        "select {PROJECT_COLUMNS} from breeding_project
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

async fn fetch_project_by_code_pool(
    pool: &PgPool,
    tenant: &str,
    code: &str,
) -> Result<Option<ProjectEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_project_by_code(&mut tx, tenant, code).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

fn resolve_project(
    existing: ProjectEntry,
    incoming: &ProjectEntry,
) -> Result<CommitOutcome<ProjectEntry>, Denial> {
    let same = existing.code == incoming.code
        && existing.name == incoming.name
        && existing.description == incoming.description
        && existing.crossing_year == incoming.crossing_year;
    if same {
        Ok(CommitOutcome::Replayed(existing))
    } else {
        Err(Denial::IdempotencyConflict)
    }
}

async fn insert_project(
    tx: &mut Transaction<'_, Postgres>,
    entry: &ProjectEntry,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into breeding_project (
            public_id, tenant_id, code, name, description,
            crossing_year, idempotency_key, actor_id, schema_version
         ) values ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(entry.public_id.as_uuid())
    .bind(entry.tenant_id.as_str())
    .bind(entry.code.as_str())
    .bind(entry.name.as_str())
    .bind(entry.description.as_deref())
    .bind(entry.crossing_year.map(|year| year as i32))
    .bind(entry.idempotency_key.as_str())
    .bind(entry.actor_id.as_str())
    .bind(entry.schema_version.as_str())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn fetch_planned_cross_by_key(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    key: &str,
) -> Result<Option<PlannedCrossEntry>, Denial> {
    let row = sqlx::query_as::<_, PlannedCrossRow>(&format!(
        "select {PLANNED_CROSS_COLUMNS} from breeding_planned_cross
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

async fn fetch_planned_cross_by_key_pool(
    pool: &PgPool,
    tenant: &str,
    key: &str,
) -> Result<Option<PlannedCrossEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_planned_cross_by_key(&mut tx, tenant, key).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

async fn fetch_planned_cross_by_code(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    code: &str,
) -> Result<Option<PlannedCrossEntry>, Denial> {
    let row = sqlx::query_as::<_, PlannedCrossRow>(&format!(
        "select {PLANNED_CROSS_COLUMNS} from breeding_planned_cross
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

async fn fetch_planned_cross_by_code_pool(
    pool: &PgPool,
    tenant: &str,
    code: &str,
) -> Result<Option<PlannedCrossEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_planned_cross_by_code(&mut tx, tenant, code).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

fn resolve_planned_cross(
    existing: PlannedCrossEntry,
    incoming: &PlannedCrossEntry,
) -> Result<CommitOutcome<PlannedCrossEntry>, Denial> {
    let same = existing.code == incoming.code
        && existing.name == incoming.name
        && existing.project_ref == incoming.project_ref
        && existing.female_parent == incoming.female_parent
        && existing.male_parent == incoming.male_parent
        && existing.crossing_method == incoming.crossing_method;
    if same {
        Ok(CommitOutcome::Replayed(existing))
    } else {
        Err(Denial::IdempotencyConflict)
    }
}

async fn insert_planned_cross(
    tx: &mut Transaction<'_, Postgres>,
    entry: &PlannedCrossEntry,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into breeding_planned_cross (
            public_id, tenant_id, code, name, project_ref,
            female_parent, male_parent, crossing_method,
            idempotency_key, actor_id, schema_version
         ) values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(entry.public_id.as_uuid())
    .bind(entry.tenant_id.as_str())
    .bind(entry.code.as_str())
    .bind(entry.name.as_str())
    .bind(entry.project_ref.as_uuid())
    .bind(entry.female_parent.as_uuid())
    .bind(entry.male_parent.as_uuid())
    .bind(entry.crossing_method.as_deref())
    .bind(entry.idempotency_key.as_str())
    .bind(entry.actor_id.as_str())
    .bind(entry.schema_version.as_str())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn fetch_cross_by_key(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    key: &str,
) -> Result<Option<CrossEntry>, Denial> {
    let row = sqlx::query_as::<_, CrossRow>(&format!(
        "select {CROSS_COLUMNS} from breeding_cross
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

async fn fetch_cross_by_key_pool(
    pool: &PgPool,
    tenant: &str,
    key: &str,
) -> Result<Option<CrossEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_cross_by_key(&mut tx, tenant, key).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

async fn fetch_cross_by_code(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    code: &str,
) -> Result<Option<CrossEntry>, Denial> {
    let row = sqlx::query_as::<_, CrossRow>(&format!(
        "select {CROSS_COLUMNS} from breeding_cross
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

async fn fetch_cross_by_code_pool(
    pool: &PgPool,
    tenant: &str,
    code: &str,
) -> Result<Option<CrossEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_cross_by_code(&mut tx, tenant, code).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

fn resolve_cross(
    existing: CrossEntry,
    incoming: &CrossEntry,
) -> Result<CommitOutcome<CrossEntry>, Denial> {
    let same = existing.code == incoming.code
        && existing.name == incoming.name
        && existing.project_ref == incoming.project_ref
        && existing.planned_cross_ref == incoming.planned_cross_ref
        && existing.female_parent == incoming.female_parent
        && existing.male_parent == incoming.male_parent
        && existing.cross_type == incoming.cross_type
        && existing.generation == incoming.generation;
    if same {
        Ok(CommitOutcome::Replayed(existing))
    } else {
        Err(Denial::IdempotencyConflict)
    }
}

async fn insert_cross(
    tx: &mut Transaction<'_, Postgres>,
    entry: &CrossEntry,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into breeding_cross (
            public_id, tenant_id, code, name, project_ref,
            planned_cross_ref, female_parent, male_parent, cross_type, generation,
            idempotency_key, actor_id, schema_version
         ) values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
    )
    .bind(entry.public_id.as_uuid())
    .bind(entry.tenant_id.as_str())
    .bind(entry.code.as_str())
    .bind(entry.name.as_str())
    .bind(entry.project_ref.as_uuid())
    .bind(entry.planned_cross_ref.map(|id| id.as_uuid()))
    .bind(entry.female_parent.as_uuid())
    .bind(entry.male_parent.as_uuid())
    .bind(entry.cross_type.as_deref())
    .bind(entry.generation.as_deref())
    .bind(entry.idempotency_key.as_str())
    .bind(entry.actor_id.as_str())
    .bind(entry.schema_version.as_str())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn insert_progeny(
    tx: &mut Transaction<'_, Postgres>,
    entry: &ProgenyEntry,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into breeding_progeny (
            public_id, tenant_id, code, name, cross_ref,
            individual_ref, idempotency_key, actor_id, schema_version
         ) values ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(entry.public_id.as_uuid())
    .bind(entry.tenant_id.as_str())
    .bind(entry.code.as_str())
    .bind(entry.name.as_str())
    .bind(entry.cross_ref.as_uuid())
    .bind(entry.individual_ref.as_uuid())
    .bind(entry.idempotency_key.as_str())
    .bind(entry.actor_id.as_str())
    .bind(entry.schema_version.as_str())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn fetch_progeny_by_key(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    key: &str,
) -> Result<Option<ProgenyEntry>, Denial> {
    let row = sqlx::query_as::<_, ProgenyRow>(&format!(
        "select {PROGENY_COLUMNS} from breeding_progeny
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

async fn fetch_progeny_by_key_pool(
    pool: &PgPool,
    tenant: &str,
    key: &str,
) -> Result<Option<ProgenyEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_progeny_by_key(&mut tx, tenant, key).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

async fn fetch_progeny_by_code(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    code: &str,
) -> Result<Option<ProgenyEntry>, Denial> {
    let row = sqlx::query_as::<_, ProgenyRow>(&format!(
        "select {PROGENY_COLUMNS} from breeding_progeny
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

async fn fetch_progeny_by_code_pool(
    pool: &PgPool,
    tenant: &str,
    code: &str,
) -> Result<Option<ProgenyEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_progeny_by_code(&mut tx, tenant, code).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

async fn fetch_progeny_by_individual(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    individual: uuid::Uuid,
) -> Result<Option<ProgenyEntry>, Denial> {
    let row = sqlx::query_as::<_, ProgenyRow>(&format!(
        "select {PROGENY_COLUMNS} from breeding_progeny
         where tenant_id = $1 and individual_ref = $2"
    ))
    .bind(tenant)
    .bind(individual)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| bij_db::errors::map_db_error(&e))?;
    Ok(match row {
        Some(row) => Some(row.into_entry()?),
        None => None,
    })
}

fn resolve_progeny(
    existing: ProgenyEntry,
    incoming: &ProgenyEntry,
) -> Result<CommitOutcome<ProgenyEntry>, Denial> {
    let same = existing.code == incoming.code
        && existing.name == incoming.name
        && existing.cross_ref == incoming.cross_ref
        && existing.individual_ref == incoming.individual_ref;
    if same {
        Ok(CommitOutcome::Replayed(existing))
    } else {
        Err(Denial::IdempotencyConflict)
    }
}

async fn fetch_selection_by_key(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    key: &str,
) -> Result<Option<SelectionEntry>, Denial> {
    let row = sqlx::query_as::<_, SelectionRow>(&format!(
        "select {SELECTION_COLUMNS} from breeding_selection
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

async fn fetch_selection_by_key_pool(
    pool: &PgPool,
    tenant: &str,
    key: &str,
) -> Result<Option<SelectionEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_selection_by_key(&mut tx, tenant, key).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

async fn fetch_selection_by_code(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    code: &str,
) -> Result<Option<SelectionEntry>, Denial> {
    let row = sqlx::query_as::<_, SelectionRow>(&format!(
        "select {SELECTION_COLUMNS} from breeding_selection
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

async fn fetch_selection_by_code_pool(
    pool: &PgPool,
    tenant: &str,
    code: &str,
) -> Result<Option<SelectionEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_selection_by_code(&mut tx, tenant, code).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

fn resolve_selection(
    existing: SelectionEntry,
    incoming: &SelectionEntry,
) -> Result<CommitOutcome<SelectionEntry>, Denial> {
    let same = existing.code == incoming.code
        && existing.name == incoming.name
        && existing.subject_ref == incoming.subject_ref
        && existing.decision == incoming.decision
        && existing.trial_ref == incoming.trial_ref
        && existing.notes == incoming.notes;
    if same {
        Ok(CommitOutcome::Replayed(existing))
    } else {
        Err(Denial::IdempotencyConflict)
    }
}

async fn insert_selection(
    tx: &mut Transaction<'_, Postgres>,
    entry: &SelectionEntry,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into breeding_selection (
            public_id, tenant_id, code, name, subject_ref,
            decision, trial_ref, notes,
            idempotency_key, actor_id, schema_version
         ) values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(entry.public_id.as_uuid())
    .bind(entry.tenant_id.as_str())
    .bind(entry.code.as_str())
    .bind(entry.name.as_str())
    .bind(entry.subject_ref.as_uuid())
    .bind(entry.decision.as_str())
    .bind(entry.trial_ref.map(|id| id.as_uuid()))
    .bind(entry.notes.as_deref())
    .bind(entry.idempotency_key.as_str())
    .bind(entry.actor_id.as_str())
    .bind(entry.schema_version.as_str())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

impl BreedingStore for PostgresBreedingStore {
    async fn register_project_once(
        &mut self,
        entry: crate::types::ProjectEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<crate::types::ProjectEntry>, Denial> {
        let tenant = entry.tenant_id.as_str();
        let key = entry.idempotency_key.as_str();
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant).await?;
        if let Some(existing) = fetch_project_by_key(&mut tx, tenant, key).await? {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and_then(|_| resolve_project(existing, &entry));
        }
        if fetch_project_by_code(&mut tx, tenant, entry.code.as_str())
            .await?
            .is_some()
        {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        match insert_project(&mut tx, &entry).await {
            Ok(()) => {}
            Err(err) if bij_db::errors::is_unique_violation(&err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                if let Some(existing) = fetch_project_by_key_pool(&self.pool, tenant, key).await? {
                    return resolve_project(existing, &entry);
                }
                if fetch_project_by_code_pool(&self.pool, tenant, entry.code.as_str())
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

    async fn register_planned_cross_once(
        &mut self,
        entry: crate::types::PlannedCrossEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<crate::types::PlannedCrossEntry>, Denial> {
        let tenant = entry.tenant_id.as_str();
        let key = entry.idempotency_key.as_str();
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant).await?;
        if let Some(existing) = fetch_planned_cross_by_key(&mut tx, tenant, key).await? {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and_then(|_| resolve_planned_cross(existing, &entry));
        }
        if fetch_planned_cross_by_code(&mut tx, tenant, entry.code.as_str())
            .await?
            .is_some()
        {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        if !record_exists(
            &mut tx,
            "breeding_project",
            tenant,
            entry.project_ref.as_uuid(),
        )
        .await?
        {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        match insert_planned_cross(&mut tx, &entry).await {
            Ok(()) => {}
            Err(err) if bij_db::errors::is_unique_violation(&err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                if let Some(existing) =
                    fetch_planned_cross_by_key_pool(&self.pool, tenant, key).await?
                {
                    return resolve_planned_cross(existing, &entry);
                }
                if fetch_planned_cross_by_code_pool(&self.pool, tenant, entry.code.as_str())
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

    async fn register_cross_once(
        &mut self,
        entry: crate::types::CrossEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<crate::types::CrossEntry>, Denial> {
        let tenant = entry.tenant_id.as_str();
        let key = entry.idempotency_key.as_str();
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant).await?;
        if let Some(existing) = fetch_cross_by_key(&mut tx, tenant, key).await? {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and_then(|_| resolve_cross(existing, &entry));
        }
        if fetch_cross_by_code(&mut tx, tenant, entry.code.as_str())
            .await?
            .is_some()
        {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        if !record_exists(
            &mut tx,
            "breeding_project",
            tenant,
            entry.project_ref.as_uuid(),
        )
        .await?
        {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        if let Some(planned) = entry.planned_cross_ref
            && !record_exists(&mut tx, "breeding_planned_cross", tenant, planned.as_uuid()).await?
        {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        match insert_cross(&mut tx, &entry).await {
            Ok(()) => {}
            Err(err) if bij_db::errors::is_unique_violation(&err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                if let Some(existing) = fetch_cross_by_key_pool(&self.pool, tenant, key).await? {
                    return resolve_cross(existing, &entry);
                }
                if fetch_cross_by_code_pool(&self.pool, tenant, entry.code.as_str())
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

    async fn register_selection_once(
        &mut self,
        entry: crate::types::SelectionEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<crate::types::SelectionEntry>, Denial> {
        let tenant = entry.tenant_id.as_str();
        let key = entry.idempotency_key.as_str();
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant).await?;
        if let Some(existing) = fetch_selection_by_key(&mut tx, tenant, key).await? {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and_then(|_| resolve_selection(existing, &entry));
        }
        if fetch_selection_by_code(&mut tx, tenant, entry.code.as_str())
            .await?
            .is_some()
        {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        // Subject and trial refs live in other cells: stored opaque, never
        // checked. No existence gate here by invariant.
        match insert_selection(&mut tx, &entry).await {
            Ok(()) => {}
            Err(err) if bij_db::errors::is_unique_violation(&err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                if let Some(existing) = fetch_selection_by_key_pool(&self.pool, tenant, key).await?
                {
                    return resolve_selection(existing, &entry);
                }
                if fetch_selection_by_code_pool(&self.pool, tenant, entry.code.as_str())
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

    async fn register_progeny_once(
        &mut self,
        entry: crate::types::ProgenyEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<crate::types::ProgenyEntry>, Denial> {
        let tenant = entry.tenant_id.as_str();
        let key = entry.idempotency_key.as_str();
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant).await?;
        if let Some(existing) = fetch_progeny_by_key(&mut tx, tenant, key).await? {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and_then(|_| resolve_progeny(existing, &entry));
        }
        if fetch_progeny_by_code(&mut tx, tenant, entry.code.as_str())
            .await?
            .is_some()
        {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        if !record_exists(&mut tx, "breeding_cross", tenant, entry.cross_ref.as_uuid()).await? {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        match insert_progeny(&mut tx, &entry).await {
            Ok(()) => {}
            Err(err) if bij_db::errors::is_unique_violation(&err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                if let Some(existing) = fetch_progeny_by_key_pool(&self.pool, tenant, key).await? {
                    return resolve_progeny(existing, &entry);
                }
                if fetch_progeny_by_code_pool(&self.pool, tenant, entry.code.as_str())
                    .await?
                    .is_some()
                {
                    return Err(Denial::InvalidInput);
                }
                // Remaining uniqueness fence is the per-tenant offspring
                // claim: a second cross claiming the same individual is an
                // identity collision, never a merge.
                return Err(Denial::InvalidInput);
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

    async fn project_exists(&self, tenant: &TenantId, public_id: PublicId) -> Result<bool, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let found = record_exists(
            &mut tx,
            "breeding_project",
            tenant.as_str(),
            public_id.as_uuid(),
        )
        .await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(found)
    }

    async fn planned_cross_exists(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<bool, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let found = record_exists(
            &mut tx,
            "breeding_planned_cross",
            tenant.as_str(),
            public_id.as_uuid(),
        )
        .await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(found)
    }

    async fn cross_exists(&self, tenant: &TenantId, public_id: PublicId) -> Result<bool, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let found = record_exists(
            &mut tx,
            "breeding_cross",
            tenant.as_str(),
            public_id.as_uuid(),
        )
        .await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(found)
    }

    async fn get_progeny_by_individual(
        &self,
        tenant: &TenantId,
        individual: PublicId,
    ) -> Result<Option<crate::types::ProgenyEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row =
            fetch_progeny_by_individual(&mut tx, tenant.as_str(), individual.as_uuid()).await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(row)
    }

    async fn list_projects(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<crate::types::ProjectEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let search = record_filter_search(filter);
        let rows = sqlx::query_as::<_, ProjectRow>(&format!(
            "select {PROJECT_COLUMNS} from breeding_project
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
        rows.into_iter().map(ProjectRow::into_entry).collect()
    }

    async fn count_projects(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
    ) -> Result<u64, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let search = record_filter_search(filter);
        let count: i64 = sqlx::query_scalar(
            "select count(*) from breeding_project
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

    async fn get_project_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<crate::types::ProjectEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = sqlx::query_as::<_, ProjectRow>(&format!(
            "select {PROJECT_COLUMNS} from breeding_project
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

    async fn get_project_by_code(
        &self,
        tenant: &TenantId,
        code: &RecordCode,
    ) -> Result<Option<crate::types::ProjectEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = fetch_project_by_code(&mut tx, tenant.as_str(), code.as_str()).await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(row)
    }

    async fn list_planned_crosses(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<crate::types::PlannedCrossEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let search = record_filter_search(filter);
        let rows = sqlx::query_as::<_, PlannedCrossRow>(&format!(
            "select {PLANNED_CROSS_COLUMNS} from breeding_planned_cross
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
        rows.into_iter().map(PlannedCrossRow::into_entry).collect()
    }

    async fn count_planned_crosses(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
    ) -> Result<u64, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let search = record_filter_search(filter);
        let count: i64 = sqlx::query_scalar(
            "select count(*) from breeding_planned_cross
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

    async fn get_planned_cross_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<crate::types::PlannedCrossEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = sqlx::query_as::<_, PlannedCrossRow>(&format!(
            "select {PLANNED_CROSS_COLUMNS} from breeding_planned_cross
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

    async fn get_planned_cross_by_code(
        &self,
        tenant: &TenantId,
        code: &RecordCode,
    ) -> Result<Option<crate::types::PlannedCrossEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = fetch_planned_cross_by_code(&mut tx, tenant.as_str(), code.as_str()).await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(row)
    }

    async fn list_crosses(
        &self,
        tenant: &TenantId,
        filter: &CrossFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<crate::types::CrossEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let (search, project_code) = cross_filter_parts(filter);
        let rows = sqlx::query_as::<_, CrossRow>(&format!(
            "select {CROSS_COLUMNS} from breeding_cross c
             where c.tenant_id = $1
               and ($2::text is null
                    or c.code like $2 || '%' escape '\\'
                    or c.name like $2 || '%' escape '\\')
               and ($3::text is null
                    or exists (select 1 from breeding_project p
                               where p.tenant_id = c.tenant_id
                                 and p.public_id = c.project_ref
                                 and p.code = $3))
             order by c.code
             limit $4 offset $5"
        ))
        .bind(tenant.as_str())
        .bind(search)
        .bind(project_code)
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        rows.into_iter().map(CrossRow::into_entry).collect()
    }

    async fn count_crosses(&self, tenant: &TenantId, filter: &CrossFilter) -> Result<u64, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let (search, project_code) = cross_filter_parts(filter);
        let count: i64 = sqlx::query_scalar(
            "select count(*) from breeding_cross c
             where c.tenant_id = $1
               and ($2::text is null
                    or c.code like $2 || '%' escape '\\'
                    or c.name like $2 || '%' escape '\\')
               and ($3::text is null
                    or exists (select 1 from breeding_project p
                               where p.tenant_id = c.tenant_id
                                 and p.public_id = c.project_ref
                                 and p.code = $3))",
        )
        .bind(tenant.as_str())
        .bind(search)
        .bind(project_code)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(count as u64)
    }

    async fn get_cross_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<crate::types::CrossEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = sqlx::query_as::<_, CrossRow>(&format!(
            "select {CROSS_COLUMNS} from breeding_cross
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

    async fn get_cross_by_code(
        &self,
        tenant: &TenantId,
        code: &RecordCode,
    ) -> Result<Option<crate::types::CrossEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = fetch_cross_by_code(&mut tx, tenant.as_str(), code.as_str()).await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(row)
    }

    async fn list_selections(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<crate::types::SelectionEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let search = record_filter_search(filter);
        let rows = sqlx::query_as::<_, SelectionRow>(&format!(
            "select {SELECTION_COLUMNS} from breeding_selection
             where tenant_id = $1
               and ($2::text is null
                    or code like $2 || '%' escape '\\'
                    or name like $2 || '%' escape '\\')
               and ($3::text is null or subject_ref::text = $3)
             order by code
             limit $4 offset $5"
        ))
        .bind(tenant.as_str())
        .bind(search)
        .bind(filter.subject_ref.as_deref())
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        rows.into_iter().map(SelectionRow::into_entry).collect()
    }

    async fn count_selections(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
    ) -> Result<u64, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let search = record_filter_search(filter);
        let count: i64 = sqlx::query_scalar(
            "select count(*) from breeding_selection
             where tenant_id = $1
               and ($2::text is null
                    or code like $2 || '%' escape '\\'
                    or name like $2 || '%' escape '\\')
               and ($3::text is null or subject_ref::text = $3)",
        )
        .bind(tenant.as_str())
        .bind(search)
        .bind(filter.subject_ref.as_deref())
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(count as u64)
    }

    async fn get_selection_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<crate::types::SelectionEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = sqlx::query_as::<_, SelectionRow>(&format!(
            "select {SELECTION_COLUMNS} from breeding_selection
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

    async fn get_selection_by_code(
        &self,
        tenant: &TenantId,
        code: &RecordCode,
    ) -> Result<Option<crate::types::SelectionEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = fetch_selection_by_code(&mut tx, tenant.as_str(), code.as_str()).await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(row)
    }
}
