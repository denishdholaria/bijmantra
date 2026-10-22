//! PostgreSQL adapter behind `OntologyStore`.
//!
//! One database transaction carries idempotency resolution, the definition
//! insert, and the audit insert. The transaction also sets the session
//! setting `app.tenant_id`, which the RLS policies use as defense in depth.
//! Runtime admission in the cell remains mandatory.
//!
//! The uniqueness fences mirror the memory adapter exactly: a reused key
//! replays or conflicts on the payload; a reused code under a fresh key is
//! an identity collision (`InvalidInput`), never a replay. Variable
//! component refs are checked for in-tenant existence inside the same
//! transaction that inserts the variable.

use bij_kernel::{Denial, IdempotencyKey, TenantId};
use sqlx::Transaction;
use sqlx::postgres::{PgPool, Postgres};
use uuid::Uuid;

use crate::store::{CommitOutcome, OntologyStore};
use crate::types::{
    AuditRow, MethodEntry, PublicId, ScaleEntry, TermCode, TermFilter, TraitEntry, VariableEntry,
    VariableFilter,
};

/// This cell's owned migrations, applied through the shared mechanism.
pub async fn run_migrations(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    bij_db::migrations::run_migrations_in(MIGRATIONS_DIR, pool).await
}

/// Where this cell's migration files live. The contents and their order are the
/// cell's own; only the application mechanism is shared.
const MIGRATIONS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");

#[derive(Debug, Clone)]
pub struct PostgresOntologyStore {
    pool: PgPool,
}

impl PostgresOntologyStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Bounded reachability probe for readiness checks. Never panics; a
    /// slow or unavailable store reads as `false`.
    pub async fn ping(&self) -> bool {
        bij_db::pool::ping(&self.pool).await
    }
}

/// Split the term filter into nullable binds plus an escaped literal prefix.
/// LIKE metacharacters in user input are escaped so PostgreSQL agrees with
/// the memory adapter's `starts_with` semantics exactly.
fn term_filter_parts(filter: &TermFilter) -> Option<String> {
    filter
        .search
        .as_deref()
        .map(bij_db::transaction::escape_like)
}

/// Split the variable filter into a nullable search prefix plus an optional
/// exact trait code.
fn variable_filter_parts(filter: &VariableFilter) -> (Option<String>, Option<&str>) {
    (
        filter
            .search
            .as_deref()
            .map(bij_db::transaction::escape_like),
        filter.trait_code.as_deref(),
    )
}

#[derive(sqlx::FromRow)]
struct TraitRow {
    public_id: Uuid,
    tenant_id: String,
    code: String,
    name: String,
    trait_class: String,
    description: Option<String>,
    ontology_refs: Vec<String>,
    idempotency_key: String,
    actor_id: String,
    schema_version: String,
}

#[derive(sqlx::FromRow)]
struct ScaleRow {
    public_id: Uuid,
    tenant_id: String,
    code: String,
    name: String,
    datatype: String,
    decimal_places: Option<i16>,
    valid_values: Vec<String>,
    unit: Option<String>,
    idempotency_key: String,
    actor_id: String,
    schema_version: String,
}

#[derive(sqlx::FromRow)]
struct MethodRow {
    public_id: Uuid,
    tenant_id: String,
    code: String,
    name: String,
    method_class: String,
    description: Option<String>,
    formula: Option<String>,
    idempotency_key: String,
    actor_id: String,
    schema_version: String,
}

#[derive(sqlx::FromRow)]
struct VariableRow {
    public_id: Uuid,
    tenant_id: String,
    code: String,
    name: String,
    trait_id: Uuid,
    method_id: Uuid,
    scale_id: Uuid,
    growth_stage: Option<String>,
    status: String,
    idempotency_key: String,
    actor_id: String,
    schema_version: String,
}

impl TraitRow {
    fn into_entry(self) -> Result<TraitEntry, Denial> {
        Ok(TraitEntry {
            public_id: PublicId::parse(&self.public_id.to_string()).map_err(|_| Denial::Storage)?,
            tenant_id: TenantId::parse(self.tenant_id).map_err(|_| Denial::Storage)?,
            code: TermCode::parse(self.code).map_err(|_| Denial::Storage)?,
            name: self.name,
            trait_class: self.trait_class,
            description: self.description,
            ontology_refs: self.ontology_refs,
            idempotency_key: IdempotencyKey::parse(self.idempotency_key)
                .map_err(|_| Denial::Storage)?,
            actor_id: self.actor_id,
            schema_version: self.schema_version,
        })
    }
}

impl ScaleRow {
    fn into_entry(self) -> Result<ScaleEntry, Denial> {
        Ok(ScaleEntry {
            public_id: PublicId::parse(&self.public_id.to_string()).map_err(|_| Denial::Storage)?,
            tenant_id: TenantId::parse(self.tenant_id).map_err(|_| Denial::Storage)?,
            code: TermCode::parse(self.code).map_err(|_| Denial::Storage)?,
            name: self.name,
            datatype: self.datatype,
            decimal_places: self.decimal_places.map(i64::from),
            valid_values: self.valid_values,
            unit: self.unit,
            idempotency_key: IdempotencyKey::parse(self.idempotency_key)
                .map_err(|_| Denial::Storage)?,
            actor_id: self.actor_id,
            schema_version: self.schema_version,
        })
    }
}

impl MethodRow {
    fn into_entry(self) -> Result<MethodEntry, Denial> {
        Ok(MethodEntry {
            public_id: PublicId::parse(&self.public_id.to_string()).map_err(|_| Denial::Storage)?,
            tenant_id: TenantId::parse(self.tenant_id).map_err(|_| Denial::Storage)?,
            code: TermCode::parse(self.code).map_err(|_| Denial::Storage)?,
            name: self.name,
            method_class: self.method_class,
            description: self.description,
            formula: self.formula,
            idempotency_key: IdempotencyKey::parse(self.idempotency_key)
                .map_err(|_| Denial::Storage)?,
            actor_id: self.actor_id,
            schema_version: self.schema_version,
        })
    }
}

impl VariableRow {
    fn into_entry(self) -> Result<VariableEntry, Denial> {
        Ok(VariableEntry {
            public_id: PublicId::parse(&self.public_id.to_string()).map_err(|_| Denial::Storage)?,
            tenant_id: TenantId::parse(self.tenant_id).map_err(|_| Denial::Storage)?,
            code: TermCode::parse(self.code).map_err(|_| Denial::Storage)?,
            name: self.name,
            trait_id: PublicId::parse(&self.trait_id.to_string()).map_err(|_| Denial::Storage)?,
            method_id: PublicId::parse(&self.method_id.to_string()).map_err(|_| Denial::Storage)?,
            scale_id: PublicId::parse(&self.scale_id.to_string()).map_err(|_| Denial::Storage)?,
            growth_stage: self.growth_stage,
            status: self.status,
            idempotency_key: IdempotencyKey::parse(self.idempotency_key)
                .map_err(|_| Denial::Storage)?,
            actor_id: self.actor_id,
            schema_version: self.schema_version,
        })
    }
}

const TRAIT_COLUMNS: &str = "public_id, tenant_id, code, name, trait_class,
    description, ontology_refs, idempotency_key, actor_id, schema_version";
const SCALE_COLUMNS: &str = "public_id, tenant_id, code, name, datatype,
    decimal_places, valid_values, unit, idempotency_key, actor_id, schema_version";
const METHOD_COLUMNS: &str = "public_id, tenant_id, code, name, method_class,
    description, formula, idempotency_key, actor_id, schema_version";
const VARIABLE_COLUMNS: &str = "public_id, tenant_id, code, name, trait_id,
    method_id, scale_id, growth_stage, status, idempotency_key, actor_id, schema_version";

async fn insert_audit(
    tx: &mut Transaction<'_, Postgres>,
    audit: &AuditRow,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into ontology_audit (tenant_id, actor_id, action, public_id, local_append)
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

async fn fetch_trait_by_key(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    key: &str,
) -> Result<Option<TraitEntry>, Denial> {
    let row = sqlx::query_as::<_, TraitRow>(&format!(
        "select {TRAIT_COLUMNS} from ontology_trait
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

async fn fetch_trait_by_key_pool(
    pool: &PgPool,
    tenant: &str,
    key: &str,
) -> Result<Option<TraitEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_trait_by_key(&mut tx, tenant, key).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

async fn fetch_trait_by_code(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    code: &str,
) -> Result<Option<TraitEntry>, Denial> {
    let row = sqlx::query_as::<_, TraitRow>(&format!(
        "select {TRAIT_COLUMNS} from ontology_trait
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

async fn fetch_trait_by_code_pool(
    pool: &PgPool,
    tenant: &str,
    code: &str,
) -> Result<Option<TraitEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_trait_by_code(&mut tx, tenant, code).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

fn resolve_trait(
    existing: TraitEntry,
    incoming: &TraitEntry,
) -> Result<CommitOutcome<TraitEntry>, Denial> {
    let same = existing.code == incoming.code
        && existing.name == incoming.name
        && existing.trait_class == incoming.trait_class
        && existing.description == incoming.description
        && existing.ontology_refs == incoming.ontology_refs;
    if same {
        Ok(CommitOutcome::Replayed(existing))
    } else {
        Err(Denial::IdempotencyConflict)
    }
}

async fn insert_trait(
    tx: &mut Transaction<'_, Postgres>,
    entry: &TraitEntry,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into ontology_trait (
            public_id, tenant_id, code, name, trait_class,
            description, ontology_refs, idempotency_key, actor_id, schema_version
         ) values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(entry.public_id.as_uuid())
    .bind(entry.tenant_id.as_str())
    .bind(entry.code.as_str())
    .bind(entry.name.as_str())
    .bind(entry.trait_class.as_str())
    .bind(entry.description.as_deref())
    .bind(&entry.ontology_refs)
    .bind(entry.idempotency_key.as_str())
    .bind(entry.actor_id.as_str())
    .bind(entry.schema_version.as_str())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn fetch_scale_by_key(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    key: &str,
) -> Result<Option<ScaleEntry>, Denial> {
    let row = sqlx::query_as::<_, ScaleRow>(&format!(
        "select {SCALE_COLUMNS} from ontology_scale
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

async fn fetch_scale_by_key_pool(
    pool: &PgPool,
    tenant: &str,
    key: &str,
) -> Result<Option<ScaleEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_scale_by_key(&mut tx, tenant, key).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

async fn fetch_scale_by_code(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    code: &str,
) -> Result<Option<ScaleEntry>, Denial> {
    let row = sqlx::query_as::<_, ScaleRow>(&format!(
        "select {SCALE_COLUMNS} from ontology_scale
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

async fn fetch_scale_by_code_pool(
    pool: &PgPool,
    tenant: &str,
    code: &str,
) -> Result<Option<ScaleEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_scale_by_code(&mut tx, tenant, code).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

fn resolve_scale(
    existing: ScaleEntry,
    incoming: &ScaleEntry,
) -> Result<CommitOutcome<ScaleEntry>, Denial> {
    let same = existing.code == incoming.code
        && existing.name == incoming.name
        && existing.datatype == incoming.datatype
        && existing.decimal_places == incoming.decimal_places
        && existing.valid_values == incoming.valid_values
        && existing.unit == incoming.unit;
    if same {
        Ok(CommitOutcome::Replayed(existing))
    } else {
        Err(Denial::IdempotencyConflict)
    }
}

async fn insert_scale(
    tx: &mut Transaction<'_, Postgres>,
    entry: &ScaleEntry,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into ontology_scale (
            public_id, tenant_id, code, name, datatype,
            decimal_places, valid_values, unit, idempotency_key, actor_id, schema_version
         ) values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(entry.public_id.as_uuid())
    .bind(entry.tenant_id.as_str())
    .bind(entry.code.as_str())
    .bind(entry.name.as_str())
    .bind(entry.datatype.as_str())
    .bind(entry.decimal_places.map(|places| places as i16))
    .bind(&entry.valid_values)
    .bind(entry.unit.as_deref())
    .bind(entry.idempotency_key.as_str())
    .bind(entry.actor_id.as_str())
    .bind(entry.schema_version.as_str())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn fetch_method_by_key(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    key: &str,
) -> Result<Option<MethodEntry>, Denial> {
    let row = sqlx::query_as::<_, MethodRow>(&format!(
        "select {METHOD_COLUMNS} from ontology_method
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

async fn fetch_method_by_key_pool(
    pool: &PgPool,
    tenant: &str,
    key: &str,
) -> Result<Option<MethodEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_method_by_key(&mut tx, tenant, key).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

async fn fetch_method_by_code(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    code: &str,
) -> Result<Option<MethodEntry>, Denial> {
    let row = sqlx::query_as::<_, MethodRow>(&format!(
        "select {METHOD_COLUMNS} from ontology_method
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

async fn fetch_method_by_code_pool(
    pool: &PgPool,
    tenant: &str,
    code: &str,
) -> Result<Option<MethodEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_method_by_code(&mut tx, tenant, code).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

fn resolve_method(
    existing: MethodEntry,
    incoming: &MethodEntry,
) -> Result<CommitOutcome<MethodEntry>, Denial> {
    let same = existing.code == incoming.code
        && existing.name == incoming.name
        && existing.method_class == incoming.method_class
        && existing.description == incoming.description
        && existing.formula == incoming.formula;
    if same {
        Ok(CommitOutcome::Replayed(existing))
    } else {
        Err(Denial::IdempotencyConflict)
    }
}

async fn insert_method(
    tx: &mut Transaction<'_, Postgres>,
    entry: &MethodEntry,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into ontology_method (
            public_id, tenant_id, code, name, method_class,
            description, formula, idempotency_key, actor_id, schema_version
         ) values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(entry.public_id.as_uuid())
    .bind(entry.tenant_id.as_str())
    .bind(entry.code.as_str())
    .bind(entry.name.as_str())
    .bind(entry.method_class.as_str())
    .bind(entry.description.as_deref())
    .bind(entry.formula.as_deref())
    .bind(entry.idempotency_key.as_str())
    .bind(entry.actor_id.as_str())
    .bind(entry.schema_version.as_str())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn fetch_variable_by_key(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    key: &str,
) -> Result<Option<VariableEntry>, Denial> {
    let row = sqlx::query_as::<_, VariableRow>(&format!(
        "select {VARIABLE_COLUMNS} from ontology_variable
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

async fn fetch_variable_by_key_pool(
    pool: &PgPool,
    tenant: &str,
    key: &str,
) -> Result<Option<VariableEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_variable_by_key(&mut tx, tenant, key).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

async fn fetch_variable_by_code(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    code: &str,
) -> Result<Option<VariableEntry>, Denial> {
    let row = sqlx::query_as::<_, VariableRow>(&format!(
        "select {VARIABLE_COLUMNS} from ontology_variable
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

async fn fetch_variable_by_code_pool(
    pool: &PgPool,
    tenant: &str,
    code: &str,
) -> Result<Option<VariableEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_variable_by_code(&mut tx, tenant, code).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

fn resolve_variable(
    existing: VariableEntry,
    incoming: &VariableEntry,
) -> Result<CommitOutcome<VariableEntry>, Denial> {
    let same = existing.code == incoming.code
        && existing.name == incoming.name
        && existing.trait_id == incoming.trait_id
        && existing.method_id == incoming.method_id
        && existing.scale_id == incoming.scale_id
        && existing.growth_stage == incoming.growth_stage
        && existing.status == incoming.status;
    if same {
        Ok(CommitOutcome::Replayed(existing))
    } else {
        Err(Denial::IdempotencyConflict)
    }
}

async fn insert_variable(
    tx: &mut Transaction<'_, Postgres>,
    entry: &VariableEntry,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into ontology_variable (
            public_id, tenant_id, code, name, trait_id,
            method_id, scale_id, growth_stage, status,
            idempotency_key, actor_id, schema_version
         ) values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(entry.public_id.as_uuid())
    .bind(entry.tenant_id.as_str())
    .bind(entry.code.as_str())
    .bind(entry.name.as_str())
    .bind(entry.trait_id.as_uuid())
    .bind(entry.method_id.as_uuid())
    .bind(entry.scale_id.as_uuid())
    .bind(entry.growth_stage.as_deref())
    .bind(entry.status.as_str())
    .bind(entry.idempotency_key.as_str())
    .bind(entry.actor_id.as_str())
    .bind(entry.schema_version.as_str())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// True when a definition row exists for the tenant. Used for variable
/// component refs inside the registering transaction.
async fn definition_exists(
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

impl OntologyStore for PostgresOntologyStore {
    async fn register_trait_once(
        &mut self,
        entry: crate::types::TraitEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<crate::types::TraitEntry>, Denial> {
        let tenant = entry.tenant_id.as_str();
        let key = entry.idempotency_key.as_str();
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant).await?;
        if let Some(existing) = fetch_trait_by_key(&mut tx, tenant, key).await? {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and_then(|_| resolve_trait(existing, &entry));
        }
        if fetch_trait_by_code(&mut tx, tenant, entry.code.as_str())
            .await?
            .is_some()
        {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        match insert_trait(&mut tx, &entry).await {
            Ok(()) => {}
            Err(err) if bij_db::errors::is_unique_violation(&err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                if let Some(existing) = fetch_trait_by_key_pool(&self.pool, tenant, key).await? {
                    return resolve_trait(existing, &entry);
                }
                if fetch_trait_by_code_pool(&self.pool, tenant, entry.code.as_str())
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

    async fn register_scale_once(
        &mut self,
        entry: crate::types::ScaleEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<crate::types::ScaleEntry>, Denial> {
        let tenant = entry.tenant_id.as_str();
        let key = entry.idempotency_key.as_str();
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant).await?;
        if let Some(existing) = fetch_scale_by_key(&mut tx, tenant, key).await? {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and_then(|_| resolve_scale(existing, &entry));
        }
        if fetch_scale_by_code(&mut tx, tenant, entry.code.as_str())
            .await?
            .is_some()
        {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        match insert_scale(&mut tx, &entry).await {
            Ok(()) => {}
            Err(err) if bij_db::errors::is_unique_violation(&err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                if let Some(existing) = fetch_scale_by_key_pool(&self.pool, tenant, key).await? {
                    return resolve_scale(existing, &entry);
                }
                if fetch_scale_by_code_pool(&self.pool, tenant, entry.code.as_str())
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

    async fn register_method_once(
        &mut self,
        entry: crate::types::MethodEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<crate::types::MethodEntry>, Denial> {
        let tenant = entry.tenant_id.as_str();
        let key = entry.idempotency_key.as_str();
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant).await?;
        if let Some(existing) = fetch_method_by_key(&mut tx, tenant, key).await? {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and_then(|_| resolve_method(existing, &entry));
        }
        if fetch_method_by_code(&mut tx, tenant, entry.code.as_str())
            .await?
            .is_some()
        {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        match insert_method(&mut tx, &entry).await {
            Ok(()) => {}
            Err(err) if bij_db::errors::is_unique_violation(&err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                if let Some(existing) = fetch_method_by_key_pool(&self.pool, tenant, key).await? {
                    return resolve_method(existing, &entry);
                }
                if fetch_method_by_code_pool(&self.pool, tenant, entry.code.as_str())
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

    async fn register_variable_once(
        &mut self,
        entry: crate::types::VariableEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<crate::types::VariableEntry>, Denial> {
        let tenant = entry.tenant_id.as_str();
        let key = entry.idempotency_key.as_str();
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant).await?;
        if let Some(existing) = fetch_variable_by_key(&mut tx, tenant, key).await? {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and_then(|_| resolve_variable(existing, &entry));
        }
        if fetch_variable_by_code(&mut tx, tenant, entry.code.as_str())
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
            ("ontology_trait", entry.trait_id.as_uuid()),
            ("ontology_method", entry.method_id.as_uuid()),
            ("ontology_scale", entry.scale_id.as_uuid()),
        ] {
            if !definition_exists(&mut tx, table, tenant, id).await? {
                return bij_db::transaction::finish_tx(tx)
                    .await
                    .and(Err(Denial::InvalidInput));
            }
        }
        match insert_variable(&mut tx, &entry).await {
            Ok(()) => {}
            Err(err) if bij_db::errors::is_unique_violation(&err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                if let Some(existing) = fetch_variable_by_key_pool(&self.pool, tenant, key).await? {
                    return resolve_variable(existing, &entry);
                }
                if fetch_variable_by_code_pool(&self.pool, tenant, entry.code.as_str())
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

    async fn trait_exists(&self, tenant: &TenantId, public_id: PublicId) -> Result<bool, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let found = definition_exists(
            &mut tx,
            "ontology_trait",
            tenant.as_str(),
            public_id.as_uuid(),
        )
        .await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(found)
    }

    async fn method_exists(&self, tenant: &TenantId, public_id: PublicId) -> Result<bool, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let found = definition_exists(
            &mut tx,
            "ontology_method",
            tenant.as_str(),
            public_id.as_uuid(),
        )
        .await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(found)
    }

    async fn scale_exists(&self, tenant: &TenantId, public_id: PublicId) -> Result<bool, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let found = definition_exists(
            &mut tx,
            "ontology_scale",
            tenant.as_str(),
            public_id.as_uuid(),
        )
        .await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(found)
    }

    async fn list_traits(
        &self,
        tenant: &TenantId,
        filter: &TermFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<crate::types::TraitEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let search = term_filter_parts(filter);
        let rows = sqlx::query_as::<_, TraitRow>(&format!(
            "select {TRAIT_COLUMNS} from ontology_trait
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
        rows.into_iter().map(TraitRow::into_entry).collect()
    }

    async fn count_traits(&self, tenant: &TenantId, filter: &TermFilter) -> Result<u64, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let search = term_filter_parts(filter);
        let count: i64 = sqlx::query_scalar(
            "select count(*) from ontology_trait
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

    async fn get_trait_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<crate::types::TraitEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = sqlx::query_as::<_, TraitRow>(&format!(
            "select {TRAIT_COLUMNS} from ontology_trait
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

    async fn get_trait_by_code(
        &self,
        tenant: &TenantId,
        code: &TermCode,
    ) -> Result<Option<crate::types::TraitEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = fetch_trait_by_code(&mut tx, tenant.as_str(), code.as_str()).await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(row)
    }

    async fn list_scales(
        &self,
        tenant: &TenantId,
        filter: &TermFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<crate::types::ScaleEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let search = term_filter_parts(filter);
        let rows = sqlx::query_as::<_, ScaleRow>(&format!(
            "select {SCALE_COLUMNS} from ontology_scale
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
        rows.into_iter().map(ScaleRow::into_entry).collect()
    }

    async fn count_scales(&self, tenant: &TenantId, filter: &TermFilter) -> Result<u64, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let search = term_filter_parts(filter);
        let count: i64 = sqlx::query_scalar(
            "select count(*) from ontology_scale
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

    async fn get_scale_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<crate::types::ScaleEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = sqlx::query_as::<_, ScaleRow>(&format!(
            "select {SCALE_COLUMNS} from ontology_scale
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

    async fn get_scale_by_code(
        &self,
        tenant: &TenantId,
        code: &TermCode,
    ) -> Result<Option<crate::types::ScaleEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = fetch_scale_by_code(&mut tx, tenant.as_str(), code.as_str()).await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(row)
    }

    async fn list_methods(
        &self,
        tenant: &TenantId,
        filter: &TermFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<crate::types::MethodEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let search = term_filter_parts(filter);
        let rows = sqlx::query_as::<_, MethodRow>(&format!(
            "select {METHOD_COLUMNS} from ontology_method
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
        rows.into_iter().map(MethodRow::into_entry).collect()
    }

    async fn count_methods(&self, tenant: &TenantId, filter: &TermFilter) -> Result<u64, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let search = term_filter_parts(filter);
        let count: i64 = sqlx::query_scalar(
            "select count(*) from ontology_method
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

    async fn get_method_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<crate::types::MethodEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = sqlx::query_as::<_, MethodRow>(&format!(
            "select {METHOD_COLUMNS} from ontology_method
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

    async fn get_method_by_code(
        &self,
        tenant: &TenantId,
        code: &TermCode,
    ) -> Result<Option<crate::types::MethodEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = fetch_method_by_code(&mut tx, tenant.as_str(), code.as_str()).await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(row)
    }

    async fn list_variables(
        &self,
        tenant: &TenantId,
        filter: &VariableFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<crate::types::VariableEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let (search, trait_code) = variable_filter_parts(filter);
        let rows = sqlx::query_as::<_, VariableRow>(&format!(
            "select {VARIABLE_COLUMNS} from ontology_variable v
             where v.tenant_id = $1
               and ($2::text is null
                    or v.code like $2 || '%' escape '\\'
                    or v.name like $2 || '%' escape '\\')
               and ($3::text is null
                    or exists (select 1 from ontology_trait t
                               where t.tenant_id = v.tenant_id
                                 and t.public_id = v.trait_id
                                 and t.code = $3))
             order by v.code
             limit $4 offset $5"
        ))
        .bind(tenant.as_str())
        .bind(search)
        .bind(trait_code)
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        rows.into_iter().map(VariableRow::into_entry).collect()
    }

    async fn count_variables(
        &self,
        tenant: &TenantId,
        filter: &VariableFilter,
    ) -> Result<u64, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let (search, trait_code) = variable_filter_parts(filter);
        let count: i64 = sqlx::query_scalar(
            "select count(*) from ontology_variable v
             where v.tenant_id = $1
               and ($2::text is null
                    or v.code like $2 || '%' escape '\\'
                    or v.name like $2 || '%' escape '\\')
               and ($3::text is null
                    or exists (select 1 from ontology_trait t
                               where t.tenant_id = v.tenant_id
                                 and t.public_id = v.trait_id
                                 and t.code = $3))",
        )
        .bind(tenant.as_str())
        .bind(search)
        .bind(trait_code)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(count as u64)
    }

    async fn get_variable_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<crate::types::VariableEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = sqlx::query_as::<_, VariableRow>(&format!(
            "select {VARIABLE_COLUMNS} from ontology_variable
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

    async fn get_variable_by_code(
        &self,
        tenant: &TenantId,
        code: &TermCode,
    ) -> Result<Option<crate::types::VariableEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = fetch_variable_by_code(&mut tx, tenant.as_str(), code.as_str()).await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(row)
    }
}
