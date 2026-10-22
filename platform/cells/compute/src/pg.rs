//! PostgreSQL adapter behind `ComputeStore`.
//!
//! One database transaction carries idempotency resolution, the job insert
//! (with its kernel-computed result), and the audit insert. The transaction
//! also sets the session setting `app.tenant_id`, which the RLS policies use
//! as defense in depth. Runtime admission in the cell remains mandatory.
//!
//! The uniqueness fences mirror the memory adapter exactly: a reused key
//! replays or conflicts on the full payload (result included); a reused code
//! under a fresh key is an identity collision (`InvalidInput`), never a
//! replay.

use bij_kernel::{Denial, IdempotencyKey, TenantId};
use sqlx::Transaction;
use sqlx::postgres::{PgPool, Postgres};
use uuid::Uuid;

use crate::methods::ScientificEntry;
use crate::store::{CommitOutcome, ComputeStore};
use crate::types::{AuditRow, DailyInput, JobCode, JobEntry, JobFilter, PublicId};

/// This cell's owned migrations, applied through the shared mechanism.
pub async fn run_migrations(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    bij_db::migrations::run_migrations_in(MIGRATIONS_DIR, pool).await
}

/// Where this cell's migration files live. The contents and their order are the
/// cell's own; only the application mechanism is shared.
const MIGRATIONS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");

#[derive(Debug, Clone)]
pub struct PostgresComputeStore {
    pool: PgPool,
}

impl PostgresComputeStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Bounded reachability probe for readiness checks. Never panics; a
    /// slow or unavailable store reads as `false`.
    pub async fn ping(&self) -> bool {
        bij_db::pool::ping(&self.pool).await
    }
}

/// Split the job filter into a nullable escaped literal prefix plus an
/// optional exact method. LIKE metacharacters in user input are escaped so
/// PostgreSQL agrees with the memory adapter's `starts_with` semantics
/// exactly.
fn job_filter_parts(filter: &JobFilter) -> (Option<String>, Option<&str>) {
    (
        filter
            .search
            .as_deref()
            .map(bij_db::transaction::escape_like),
        filter.method.as_deref(),
    )
}

#[derive(sqlx::FromRow)]
struct JobRow {
    public_id: Uuid,
    tenant_id: String,
    code: String,
    method: String,
    kernel_version: String,
    base_temp_milli: i64,
    upper_cap_milli: Option<i64>,
    daily: serde_json::Value,
    source_refs: Vec<String>,
    assumptions: String,
    total_gdd_milli: i64,
    days_total: i64,
    days_positive: i64,
    uncertainty_milli: Option<i64>,
    inputs_digest: String,
    idempotency_key: String,
    actor_id: String,
    schema_version: String,
}

#[derive(serde::Deserialize)]
struct StoredDay {
    tmax_milli: i64,
    tmin_milli: i64,
}

impl JobRow {
    fn into_entry(self) -> Result<JobEntry, Denial> {
        let stored: Vec<StoredDay> =
            serde_json::from_value(self.daily).map_err(|_| Denial::Storage)?;
        let daily: Vec<DailyInput> = stored
            .into_iter()
            .map(|day| DailyInput::parse(day.tmax_milli, day.tmin_milli))
            .collect::<Result<_, Denial>>()
            .map_err(|_| Denial::Storage)?;
        Ok(JobEntry {
            public_id: PublicId::parse(&self.public_id.to_string()).map_err(|_| Denial::Storage)?,
            tenant_id: TenantId::parse(self.tenant_id).map_err(|_| Denial::Storage)?,
            code: JobCode::parse(self.code).map_err(|_| Denial::Storage)?,
            method: self.method,
            kernel_version: self.kernel_version,
            base_temp_milli: self.base_temp_milli,
            upper_cap_milli: self.upper_cap_milli,
            daily,
            source_refs: self.source_refs,
            assumptions: self.assumptions,
            total_gdd_milli: self.total_gdd_milli,
            days_total: self.days_total as u64,
            days_positive: self.days_positive as u64,
            uncertainty_milli: self.uncertainty_milli,
            inputs_digest: self.inputs_digest,
            idempotency_key: IdempotencyKey::parse(self.idempotency_key)
                .map_err(|_| Denial::Storage)?,
            actor_id: self.actor_id,
            schema_version: self.schema_version,
        })
    }
}

const JOB_COLUMNS: &str = "public_id, tenant_id, code, method, kernel_version,
    base_temp_milli, upper_cap_milli, daily, source_refs, assumptions,
    total_gdd_milli, days_total, days_positive, uncertainty_milli,
    inputs_digest, idempotency_key, actor_id, schema_version";

async fn insert_audit(
    tx: &mut Transaction<'_, Postgres>,
    audit: &AuditRow,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into compute_audit (tenant_id, actor_id, action, public_id, local_append)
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

fn daily_json(daily: &[DailyInput]) -> serde_json::Value {
    serde_json::json!(
        daily
            .iter()
            .map(|day| serde_json::json!({
                "tmax_milli": day.tmax_milli,
                "tmin_milli": day.tmin_milli,
            }))
            .collect::<Vec<_>>()
    )
}

async fn fetch_job_by_key(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    key: &str,
) -> Result<Option<JobEntry>, Denial> {
    let row = sqlx::query_as::<_, JobRow>(&format!(
        "select {JOB_COLUMNS} from compute_job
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

async fn fetch_job_by_key_pool(
    pool: &PgPool,
    tenant: &str,
    key: &str,
) -> Result<Option<JobEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_job_by_key(&mut tx, tenant, key).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

async fn fetch_job_by_code(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    code: &str,
) -> Result<Option<JobEntry>, Denial> {
    let row = sqlx::query_as::<_, JobRow>(&format!(
        "select {JOB_COLUMNS} from compute_job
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

async fn fetch_job_by_code_pool(
    pool: &PgPool,
    tenant: &str,
    code: &str,
) -> Result<Option<JobEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_job_by_code(&mut tx, tenant, code).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

fn resolve_job(existing: JobEntry, incoming: &JobEntry) -> Result<CommitOutcome<JobEntry>, Denial> {
    let same = existing.code == incoming.code
        && existing.method == incoming.method
        && existing.base_temp_milli == incoming.base_temp_milli
        && existing.upper_cap_milli == incoming.upper_cap_milli
        && existing.daily == incoming.daily
        && existing.source_refs == incoming.source_refs
        && existing.assumptions == incoming.assumptions
        && existing.total_gdd_milli == incoming.total_gdd_milli
        && existing.days_total == incoming.days_total
        && existing.days_positive == incoming.days_positive
        && existing.uncertainty_milli == incoming.uncertainty_milli
        && existing.inputs_digest == incoming.inputs_digest;
    if same {
        Ok(CommitOutcome::Replayed(existing))
    } else {
        Err(Denial::IdempotencyConflict)
    }
}

async fn insert_job(
    tx: &mut Transaction<'_, Postgres>,
    entry: &JobEntry,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into compute_job (
            public_id, tenant_id, code, method, kernel_version,
            base_temp_milli, upper_cap_milli, daily, source_refs, assumptions,
            total_gdd_milli, days_total, days_positive, uncertainty_milli,
            inputs_digest, idempotency_key, actor_id, schema_version
         ) values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10,
                   $11, $12, $13, $14, $15, $16, $17, $18)",
    )
    .bind(entry.public_id.as_uuid())
    .bind(entry.tenant_id.as_str())
    .bind(entry.code.as_str())
    .bind(entry.method.as_str())
    .bind(entry.kernel_version.as_str())
    .bind(entry.base_temp_milli)
    .bind(entry.upper_cap_milli)
    .bind(daily_json(&entry.daily))
    .bind(&entry.source_refs)
    .bind(entry.assumptions.as_str())
    .bind(entry.total_gdd_milli)
    .bind(entry.days_total as i64)
    .bind(entry.days_positive as i64)
    .bind(entry.uncertainty_milli)
    .bind(entry.inputs_digest.as_str())
    .bind(entry.idempotency_key.as_str())
    .bind(entry.actor_id.as_str())
    .bind(entry.schema_version.as_str())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

impl ComputeStore for PostgresComputeStore {
    async fn submit_once(
        &mut self,
        entry: crate::types::JobEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<crate::types::JobEntry>, Denial> {
        let tenant = entry.tenant_id.as_str();
        let key = entry.idempotency_key.as_str();
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant).await?;
        if let Some(existing) = fetch_job_by_key(&mut tx, tenant, key).await? {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and_then(|_| resolve_job(existing, &entry));
        }
        if fetch_job_by_code(&mut tx, tenant, entry.code.as_str())
            .await?
            .is_some()
        {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        match insert_job(&mut tx, &entry).await {
            Ok(()) => {}
            Err(err) if bij_db::errors::is_unique_violation(&err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                if let Some(existing) = fetch_job_by_key_pool(&self.pool, tenant, key).await? {
                    return resolve_job(existing, &entry);
                }
                if fetch_job_by_code_pool(&self.pool, tenant, entry.code.as_str())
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

    async fn list_jobs(
        &self,
        tenant: &TenantId,
        filter: &JobFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<crate::types::JobEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let (search, method) = job_filter_parts(filter);
        let rows = sqlx::query_as::<_, JobRow>(&format!(
            "select {JOB_COLUMNS} from compute_job
             where tenant_id = $1
               and ($2::text is null
                    or code like $2 || '%' escape '\\')
               and ($3::text is null or method = $3)
             order by code
             limit $4 offset $5"
        ))
        .bind(tenant.as_str())
        .bind(search)
        .bind(method)
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        rows.into_iter().map(JobRow::into_entry).collect()
    }

    async fn count_jobs(&self, tenant: &TenantId, filter: &JobFilter) -> Result<u64, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let (search, method) = job_filter_parts(filter);
        let count: i64 = sqlx::query_scalar(
            "select count(*) from compute_job
             where tenant_id = $1
               and ($2::text is null
                    or code like $2 || '%' escape '\\')
               and ($3::text is null or method = $3)",
        )
        .bind(tenant.as_str())
        .bind(search)
        .bind(method)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(count as u64)
    }

    async fn get_job_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<crate::types::JobEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = sqlx::query_as::<_, JobRow>(&format!(
            "select {JOB_COLUMNS} from compute_job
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

    async fn get_job_by_code(
        &self,
        tenant: &TenantId,
        code: &JobCode,
    ) -> Result<Option<crate::types::JobEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = fetch_job_by_code(&mut tx, tenant.as_str(), code.as_str()).await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(row)
    }

    async fn submit_scientific_once(
        &mut self,
        entry: ScientificEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<ScientificEntry>, Denial> {
        let tenant = entry.tenant_id.as_str();
        let key = entry.idempotency_key.as_str();
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant).await?;
        if let Some(existing) = fetch_scientific_job_by_key(&mut tx, tenant, key).await? {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and_then(|_| resolve_scientific_job(existing, &entry));
        }
        if fetch_scientific_job_by_code(&mut tx, tenant, entry.code.as_str())
            .await?
            .is_some()
        {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        match insert_scientific_job(&mut tx, &entry).await {
            Ok(()) => {}
            Err(err) if bij_db::errors::is_unique_violation(&err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                if let Some(existing) =
                    fetch_scientific_job_by_key_pool(&self.pool, tenant, key).await?
                {
                    return resolve_scientific_job(existing, &entry);
                }
                if fetch_scientific_job_by_code_pool(&self.pool, tenant, entry.code.as_str())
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

    async fn list_scientific_jobs(
        &self,
        tenant: &TenantId,
        filter: &JobFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<ScientificEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let (search, method) = job_filter_parts(filter);
        let rows = sqlx::query_as::<_, ScientificJobRow>(&format!(
            "select {SCIENTIFIC_JOB_COLUMNS} from scientific_job
             where tenant_id = $1
               and ($2::text is null
                    or code like $2 || '%' escape '\\')
               and ($3::text is null or method = $3)
             order by code
             limit $4 offset $5"
        ))
        .bind(tenant.as_str())
        .bind(search)
        .bind(method)
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        rows.into_iter().map(ScientificJobRow::into_entry).collect()
    }

    async fn count_scientific_jobs(
        &self,
        tenant: &TenantId,
        filter: &JobFilter,
    ) -> Result<u64, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let (search, method) = job_filter_parts(filter);
        let count: i64 = sqlx::query_scalar(
            "select count(*) from scientific_job
             where tenant_id = $1
               and ($2::text is null
                    or code like $2 || '%' escape '\\')
               and ($3::text is null or method = $3)",
        )
        .bind(tenant.as_str())
        .bind(search)
        .bind(method)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(count as u64)
    }

    async fn get_scientific_job_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<ScientificEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = sqlx::query_as::<_, ScientificJobRow>(&format!(
            "select {SCIENTIFIC_JOB_COLUMNS} from scientific_job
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

    async fn get_scientific_job_by_code(
        &self,
        tenant: &TenantId,
        code: &JobCode,
    ) -> Result<Option<ScientificEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = fetch_scientific_job_by_code(&mut tx, tenant.as_str(), code.as_str()).await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(row)
    }
}

#[derive(sqlx::FromRow)]
struct ScientificJobRow {
    public_id: Uuid,
    tenant_id: String,
    code: String,
    method: String,
    kernel_version: String,
    inputs_digest: String,
    inputs: serde_json::Value,
    result: serde_json::Value,
    source_refs: Vec<String>,
    assumptions: String,
    tolerance: String,
    idempotency_key: String,
    actor_id: String,
    schema_version: String,
}

impl ScientificJobRow {
    fn into_entry(self) -> Result<ScientificEntry, Denial> {
        Ok(ScientificEntry {
            public_id: PublicId::parse(&self.public_id.to_string()).map_err(|_| Denial::Storage)?,
            tenant_id: TenantId::parse(self.tenant_id).map_err(|_| Denial::Storage)?,
            code: JobCode::parse(self.code).map_err(|_| Denial::Storage)?,
            method: self.method,
            kernel_version: self.kernel_version,
            inputs_digest: self.inputs_digest,
            inputs: self.inputs,
            result: self.result,
            source_refs: self.source_refs,
            assumptions: self.assumptions,
            tolerance: self.tolerance,
            idempotency_key: IdempotencyKey::parse(self.idempotency_key)
                .map_err(|_| Denial::Storage)?,
            actor_id: self.actor_id,
            schema_version: self.schema_version,
        })
    }
}

const SCIENTIFIC_JOB_COLUMNS: &str = "public_id, tenant_id, code, method, kernel_version,
    inputs_digest, inputs, result, source_refs, assumptions,
    tolerance, idempotency_key, actor_id, schema_version";

async fn fetch_scientific_job_by_key(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    key: &str,
) -> Result<Option<ScientificEntry>, Denial> {
    let row = sqlx::query_as::<_, ScientificJobRow>(&format!(
        "select {SCIENTIFIC_JOB_COLUMNS} from scientific_job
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

async fn fetch_scientific_job_by_key_pool(
    pool: &PgPool,
    tenant: &str,
    key: &str,
) -> Result<Option<ScientificEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_scientific_job_by_key(&mut tx, tenant, key).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

async fn fetch_scientific_job_by_code(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    code: &str,
) -> Result<Option<ScientificEntry>, Denial> {
    let row = sqlx::query_as::<_, ScientificJobRow>(&format!(
        "select {SCIENTIFIC_JOB_COLUMNS} from scientific_job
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

async fn fetch_scientific_job_by_code_pool(
    pool: &PgPool,
    tenant: &str,
    code: &str,
) -> Result<Option<ScientificEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_scientific_job_by_code(&mut tx, tenant, code).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

fn resolve_scientific_job(
    existing: ScientificEntry,
    incoming: &ScientificEntry,
) -> Result<CommitOutcome<ScientificEntry>, Denial> {
    // Digest-based replay (see store.rs): JSONB normalizes integral floats,
    // so stored payloads are never compared for equality here.
    let same = existing.code == incoming.code
        && existing.method == incoming.method
        && existing.kernel_version == incoming.kernel_version
        && existing.inputs_digest == incoming.inputs_digest
        && existing.source_refs == incoming.source_refs
        && existing.assumptions == incoming.assumptions;
    if same {
        Ok(CommitOutcome::Replayed(existing))
    } else {
        Err(Denial::IdempotencyConflict)
    }
}

async fn insert_scientific_job(
    tx: &mut Transaction<'_, Postgres>,
    entry: &ScientificEntry,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into scientific_job (
            public_id, tenant_id, code, method, kernel_version,
            inputs_digest, inputs, result, source_refs, assumptions,
            tolerance, idempotency_key, actor_id, schema_version
         ) values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10,
                   $11, $12, $13, $14)",
    )
    .bind(entry.public_id.as_uuid())
    .bind(entry.tenant_id.as_str())
    .bind(entry.code.as_str())
    .bind(entry.method.as_str())
    .bind(entry.kernel_version.as_str())
    .bind(entry.inputs_digest.as_str())
    .bind(entry.inputs.clone())
    .bind(entry.result.clone())
    .bind(&entry.source_refs)
    .bind(entry.assumptions.as_str())
    .bind(entry.tolerance.as_str())
    .bind(entry.idempotency_key.as_str())
    .bind(entry.actor_id.as_str())
    .bind(entry.schema_version.as_str())
    .execute(&mut **tx)
    .await?;
    Ok(())
}
