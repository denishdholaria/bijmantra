//! PostgreSQL adapter behind `GermplasmStore`.
//!
//! One database transaction carries idempotency resolution, the accession
//! insert, and the audit insert. The transaction also sets the session
//! setting `app.tenant_id`, which the RLS policies use as defense in depth.
//! Runtime admission in the cell remains mandatory.
//!
//! Two uniqueness fences mirror the memory adapter exactly: a reused key
//! replays or conflicts on the passport; a reused accession number under a
//! fresh key is an identity collision (`InvalidInput`), never a replay.

use bij_kernel::{Denial, IdempotencyKey, TenantId};
use sqlx::Transaction;
use sqlx::postgres::{PgPool, Postgres};
use uuid::Uuid;

use crate::store::{CommitOutcome, GermplasmStore};
use crate::types::{
    AccessionEntry, AccessionFilter, AccessionNumber, AuditRow, FilterValues, PublicId,
};

/// This cell's owned migrations, applied through the shared mechanism.
pub async fn run_migrations(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    bij_db::migrations::run_migrations_in(MIGRATIONS_DIR, pool).await
}

/// Where this cell's migration files live. The contents and their order are the
/// cell's own; only the application mechanism is shared.
const MIGRATIONS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");

#[derive(Debug, Clone)]
pub struct PostgresGermplasmStore {
    pool: PgPool,
}

impl PostgresGermplasmStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Bounded reachability probe for readiness checks. Never panics; a
    /// slow or unavailable store reads as `false`.
    pub async fn ping(&self) -> bool {
        bij_db::pool::ping(&self.pool).await
    }
}

impl GermplasmStore for PostgresGermplasmStore {
    async fn register_once(
        &mut self,
        entry: AccessionEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<AccessionEntry>, Denial> {
        let tenant = entry.tenant_id.as_str();
        let key = entry.idempotency_key.as_str();

        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant).await?;

        if let Some(existing) = fetch_by_key(&mut tx, tenant, key).await? {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and_then(|_| resolve_existing(existing, &entry));
        }
        if fetch_by_number(&mut tx, tenant, entry.accession_number.as_str())
            .await?
            .is_some()
        {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }

        match insert_accession(&mut tx, &entry).await {
            Ok(()) => {}
            Err(err) if bij_db::errors::is_unique_violation(&err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                // A concurrent request won the same idempotency key or
                // accession number. Re-read and resolve; never fabricate a
                // result and never overwrite an identity.
                if let Some(existing) = fetch_by_key_pool(&self.pool, tenant, key).await? {
                    return resolve_existing(existing, &entry);
                }
                if fetch_by_number_pool(&self.pool, tenant, entry.accession_number.as_str())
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

    async fn list_accessions(
        &self,
        tenant: &TenantId,
        filter: &AccessionFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<AccessionEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let (genus, species, origin, search) = filter_parts(filter);
        let rows = sqlx::query_as::<_, AccessionRow>(
            "select public_id, tenant_id, accession_number, accession_name,
             genus, species, subtaxa, institute_code, origin_country,
             acquisition_date, biological_status, storage_type, pedigree_refs,
             idempotency_key, actor_id, schema_version
             from germplasm_accession
             where tenant_id = $1
               and ($2::text is null or genus = $2)
               and ($3::text is null or species = $3)
               and ($4::text is null or origin_country = $4)
               and ($5::text is null
                    or lower(accession_number) like '%' || lower($5) || '%' escape '\\'
                    or lower(accession_name) like '%' || lower($5) || '%' escape '\\')
             order by accession_number
             limit $6 offset $7",
        )
        .bind(tenant.as_str())
        .bind(genus)
        .bind(species)
        .bind(origin)
        .bind(search)
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        rows.into_iter().map(AccessionRow::into_entry).collect()
    }

    async fn count_accessions(
        &self,
        tenant: &TenantId,
        filter: &AccessionFilter,
    ) -> Result<u64, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let (genus, species, origin, search) = filter_parts(filter);
        let count: i64 = sqlx::query_scalar(
            "select count(*) from germplasm_accession
             where tenant_id = $1
               and ($2::text is null or genus = $2)
               and ($3::text is null or species = $3)
               and ($4::text is null or origin_country = $4)
               and ($5::text is null
                    or lower(accession_number) like '%' || lower($5) || '%' escape '\\'
                    or lower(accession_name) like '%' || lower($5) || '%' escape '\\')",
        )
        .bind(tenant.as_str())
        .bind(genus)
        .bind(species)
        .bind(origin)
        .bind(search)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(count as u64)
    }

    async fn get_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<AccessionEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = sqlx::query_as::<_, AccessionRow>(
            "select public_id, tenant_id, accession_number, accession_name,
             genus, species, subtaxa, institute_code, origin_country,
             acquisition_date, biological_status, storage_type, pedigree_refs,
             idempotency_key, actor_id, schema_version
             from germplasm_accession
             where tenant_id = $1 and public_id = $2",
        )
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

    async fn get_by_accession_number(
        &self,
        tenant: &TenantId,
        number: &AccessionNumber,
    ) -> Result<Option<AccessionEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = fetch_by_number(&mut tx, tenant.as_str(), number.as_str()).await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(row)
    }

    async fn distinct_filter_values(&self, tenant: &TenantId) -> Result<FilterValues, Denial> {
        async fn distinct(
            tx: &mut Transaction<'_, Postgres>,
            tenant: &str,
            column: &str,
        ) -> Result<Vec<String>, Denial> {
            // Column is selected from a fixed allowlist below, never from
            // caller input, so interpolation is safe.
            let rows = sqlx::query_scalar::<_, String>(&format!(
                "select distinct {column} from germplasm_accession \
                 where tenant_id = $1 and {column} is not null order by {column}"
            ))
            .bind(tenant)
            .fetch_all(&mut **tx)
            .await
            .map_err(|_| Denial::Storage)?;
            Ok(rows)
        }
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let values = FilterValues {
            genus: distinct(&mut tx, tenant.as_str(), "genus").await?,
            species: distinct(&mut tx, tenant.as_str(), "species").await?,
            origins: distinct(&mut tx, tenant.as_str(), "origin_country").await?,
            institutes: distinct(&mut tx, tenant.as_str(), "institute_code").await?,
        };
        bij_db::transaction::finish_tx(tx).await?;
        Ok(values)
    }
}

/// Split the filter into nullable binds. `search` is a case-insensitive
/// literal substring match: LIKE metacharacters in user input are escaped so
/// PostgreSQL agrees with the memory adapter's lowercased-`contains`
/// semantics exactly. Case-folding is `lower()` on both sides (not ILIKE) so
/// the escape character keeps byte-identical meaning on every path.
fn filter_parts(
    filter: &AccessionFilter,
) -> (Option<&str>, Option<&str>, Option<&str>, Option<String>) {
    (
        filter.genus.as_deref(),
        filter.species.as_deref(),
        filter.origin_country.as_deref(),
        filter
            .search
            .as_deref()
            .map(bij_db::transaction::escape_like),
    )
}

const ACCESSION_COLUMNS: &str = "public_id, tenant_id, accession_number, accession_name,
    genus, species, subtaxa, institute_code, origin_country,
    acquisition_date, biological_status, storage_type, pedigree_refs,
    idempotency_key, actor_id, schema_version";

async fn fetch_by_key(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    key: &str,
) -> Result<Option<AccessionEntry>, Denial> {
    let row = sqlx::query_as::<_, AccessionRow>(&format!(
        "select {ACCESSION_COLUMNS} from germplasm_accession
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

async fn fetch_by_key_pool(
    pool: &PgPool,
    tenant: &str,
    key: &str,
) -> Result<Option<AccessionEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = sqlx::query_as::<_, AccessionRow>(&format!(
        "select {ACCESSION_COLUMNS} from germplasm_accession
         where tenant_id = $1 and idempotency_key = $2"
    ))
    .bind(tenant)
    .bind(key)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| bij_db::errors::map_db_error(&e))?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(match row {
        Some(row) => Some(row.into_entry()?),
        None => None,
    })
}

async fn fetch_by_number(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    number: &str,
) -> Result<Option<AccessionEntry>, Denial> {
    let row = sqlx::query_as::<_, AccessionRow>(&format!(
        "select {ACCESSION_COLUMNS} from germplasm_accession
         where tenant_id = $1 and accession_number = $2"
    ))
    .bind(tenant)
    .bind(number)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| bij_db::errors::map_db_error(&e))?;
    Ok(match row {
        Some(row) => Some(row.into_entry()?),
        None => None,
    })
}

async fn fetch_by_number_pool(
    pool: &PgPool,
    tenant: &str,
    number: &str,
) -> Result<Option<AccessionEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = sqlx::query_as::<_, AccessionRow>(&format!(
        "select {ACCESSION_COLUMNS} from germplasm_accession
         where tenant_id = $1 and accession_number = $2"
    ))
    .bind(tenant)
    .bind(number)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| bij_db::errors::map_db_error(&e))?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(match row {
        Some(row) => Some(row.into_entry()?),
        None => None,
    })
}

async fn insert_accession(
    tx: &mut Transaction<'_, Postgres>,
    entry: &AccessionEntry,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into germplasm_accession (
            public_id, tenant_id, accession_number, accession_name,
            genus, species, subtaxa, institute_code, origin_country,
            acquisition_date, biological_status, storage_type, pedigree_refs,
            idempotency_key, actor_id, schema_version
         ) values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
    )
    .bind(entry.public_id.as_uuid())
    .bind(entry.tenant_id.as_str())
    .bind(entry.accession_number.as_str())
    .bind(entry.accession_name.as_deref())
    .bind(entry.genus.as_str())
    .bind(entry.species.as_str())
    .bind(entry.subtaxa.as_deref())
    .bind(entry.institute_code.as_deref())
    .bind(entry.origin_country.as_deref())
    .bind(entry.acquisition_date.as_deref())
    .bind(entry.biological_status.as_deref())
    .bind(entry.storage_type.as_deref())
    .bind(&entry.pedigree_refs)
    .bind(entry.idempotency_key.as_str())
    .bind(entry.actor_id.as_str())
    .bind(entry.schema_version.as_str())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn insert_audit(
    tx: &mut Transaction<'_, Postgres>,
    audit: &AuditRow,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into germplasm_audit (tenant_id, actor_id, action, public_id, local_append)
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

#[derive(sqlx::FromRow)]
struct AccessionRow {
    public_id: Uuid,
    tenant_id: String,
    accession_number: String,
    accession_name: Option<String>,
    genus: String,
    species: String,
    subtaxa: Option<String>,
    institute_code: Option<String>,
    origin_country: Option<String>,
    acquisition_date: Option<String>,
    biological_status: Option<String>,
    storage_type: Option<String>,
    pedigree_refs: Vec<String>,
    idempotency_key: String,
    actor_id: String,
    schema_version: String,
}

impl AccessionRow {
    fn into_entry(self) -> Result<AccessionEntry, Denial> {
        let entry = AccessionEntry {
            public_id: PublicId::parse(&self.public_id.to_string()).map_err(|_| Denial::Storage)?,
            tenant_id: TenantId::parse(self.tenant_id).map_err(|_| Denial::Storage)?,
            accession_number: AccessionNumber::parse(self.accession_number)
                .map_err(|_| Denial::Storage)?,
            accession_name: self.accession_name,
            genus: self.genus,
            species: self.species,
            subtaxa: self.subtaxa,
            institute_code: self.institute_code,
            origin_country: self.origin_country,
            acquisition_date: self.acquisition_date,
            biological_status: self.biological_status,
            storage_type: self.storage_type,
            pedigree_refs: self.pedigree_refs,
            idempotency_key: IdempotencyKey::parse(self.idempotency_key)
                .map_err(|_| Denial::Storage)?,
            actor_id: self.actor_id,
            schema_version: self.schema_version,
        };
        Ok(entry)
    }
}

/// Replay returns the existing accession when the passport matches; a reused
/// key with a different passport is `IdempotencyConflict`. Mirrors the memory
/// store.
fn resolve_existing(
    existing: AccessionEntry,
    incoming: &AccessionEntry,
) -> Result<CommitOutcome<AccessionEntry>, Denial> {
    let same_passport = existing.accession_number == incoming.accession_number
        && existing.accession_name == incoming.accession_name
        && existing.genus == incoming.genus
        && existing.species == incoming.species
        && existing.subtaxa == incoming.subtaxa
        && existing.institute_code == incoming.institute_code
        && existing.origin_country == incoming.origin_country
        && existing.acquisition_date == incoming.acquisition_date
        && existing.biological_status == incoming.biological_status
        && existing.storage_type == incoming.storage_type
        && existing.pedigree_refs == incoming.pedigree_refs;
    if same_passport {
        Ok(CommitOutcome::Replayed(existing))
    } else {
        Err(Denial::IdempotencyConflict)
    }
}
