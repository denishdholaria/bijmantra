//! PostgreSQL adapter behind `ResearchStore`.
//!
//! One database transaction carries idempotency resolution, the record
//! insert, and the audit insert. The transaction also sets the session
//! setting `app.tenant_id`, which the RLS policies use as defense in depth.
//! Runtime admission in the cell remains mandatory.
//!
//! The uniqueness fences mirror the memory adapter exactly: a reused key
//! replays or conflicts on the payload; a reused code under a fresh key is
//! an identity collision (`InvalidInput`), never a replay. The promotion's
//! asset ref is checked for in-tenant existence inside the inserting
//! transaction.

use bij_kernel::{Denial, IdempotencyKey, TenantId};
use sqlx::Transaction;
use sqlx::postgres::{PgPool, Postgres};
use uuid::Uuid;

use crate::store::{CommitOutcome, ResearchStore};
use crate::types::{
    AssetEntry, AuditRow, PromotionEntry, PromotionFilter, PublicId, RecordCode, RecordFilter,
};

/// This cell's owned migrations, applied through the shared mechanism.
pub async fn run_migrations(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    bij_db::migrations::run_migrations_in(MIGRATIONS_DIR, pool).await
}

/// Where this cell's migration files live. The contents and their order are the
/// cell's own; only the application mechanism is shared.
const MIGRATIONS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");

#[derive(Debug, Clone)]
pub struct PostgresResearchStore {
    pool: PgPool,
}

impl PostgresResearchStore {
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

/// Split the promotion filter into a nullable search prefix plus an optional
/// exact asset code.
fn promotion_filter_parts(filter: &PromotionFilter) -> (Option<String>, Option<&str>) {
    (
        filter
            .search
            .as_deref()
            .map(bij_db::transaction::escape_like),
        filter.asset_code.as_deref(),
    )
}

#[derive(sqlx::FromRow)]
struct AssetRow {
    public_id: Uuid,
    tenant_id: String,
    code: String,
    title: String,
    description: Option<String>,
    asset_kind: String,
    license: Option<String>,
    access: String,
    creators: Vec<String>,
    keywords: Vec<String>,
    version: Option<String>,
    data_standard: Option<String>,
    source_refs: Vec<String>,
    idempotency_key: String,
    actor_id: String,
    schema_version: String,
}

#[derive(sqlx::FromRow)]
struct PromotionRow {
    public_id: Uuid,
    tenant_id: String,
    code: String,
    name: String,
    asset_ref: Uuid,
    decision: String,
    notes: Option<String>,
    idempotency_key: String,
    actor_id: String,
    schema_version: String,
}

impl AssetRow {
    fn into_entry(self) -> Result<AssetEntry, Denial> {
        Ok(AssetEntry {
            public_id: PublicId::parse(&self.public_id.to_string()).map_err(|_| Denial::Storage)?,
            tenant_id: TenantId::parse(self.tenant_id).map_err(|_| Denial::Storage)?,
            code: RecordCode::parse(self.code).map_err(|_| Denial::Storage)?,
            title: self.title,
            description: self.description,
            asset_kind: self.asset_kind,
            license: self.license,
            access: self.access,
            creators: self.creators,
            keywords: self.keywords,
            version: self.version,
            data_standard: self.data_standard,
            source_refs: self.source_refs,
            idempotency_key: IdempotencyKey::parse(self.idempotency_key)
                .map_err(|_| Denial::Storage)?,
            actor_id: self.actor_id,
            schema_version: self.schema_version,
        })
    }
}

impl PromotionRow {
    fn into_entry(self) -> Result<PromotionEntry, Denial> {
        Ok(PromotionEntry {
            public_id: PublicId::parse(&self.public_id.to_string()).map_err(|_| Denial::Storage)?,
            tenant_id: TenantId::parse(self.tenant_id).map_err(|_| Denial::Storage)?,
            code: RecordCode::parse(self.code).map_err(|_| Denial::Storage)?,
            name: self.name,
            asset_ref: PublicId::parse(&self.asset_ref.to_string()).map_err(|_| Denial::Storage)?,
            decision: self.decision,
            notes: self.notes,
            idempotency_key: IdempotencyKey::parse(self.idempotency_key)
                .map_err(|_| Denial::Storage)?,
            actor_id: self.actor_id,
            schema_version: self.schema_version,
        })
    }
}

const ASSET_COLUMNS: &str = "public_id, tenant_id, code, title, description,
    asset_kind, license, access, creators, keywords, version, data_standard,
    source_refs, idempotency_key, actor_id, schema_version";
const PROMOTION_COLUMNS: &str = "public_id, tenant_id, code, name, asset_ref,
    decision, notes, idempotency_key, actor_id, schema_version";

async fn insert_audit(
    tx: &mut Transaction<'_, Postgres>,
    audit: &AuditRow,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into research_audit (tenant_id, actor_id, action, public_id, local_append)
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

/// True when an asset row exists for the tenant. Used for the promotion's
/// asset ref inside the registering transaction.
async fn asset_record_exists(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    public_id: uuid::Uuid,
) -> Result<bool, Denial> {
    let found: Option<i32> =
        sqlx::query_scalar("select 1 from research_asset where tenant_id = $1 and public_id = $2")
            .bind(tenant)
            .bind(public_id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(|e| bij_db::errors::map_db_error(&e))?;
    Ok(found.is_some())
}

async fn fetch_asset_by_key(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    key: &str,
) -> Result<Option<AssetEntry>, Denial> {
    let row = sqlx::query_as::<_, AssetRow>(&format!(
        "select {ASSET_COLUMNS} from research_asset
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

async fn fetch_asset_by_key_pool(
    pool: &PgPool,
    tenant: &str,
    key: &str,
) -> Result<Option<AssetEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_asset_by_key(&mut tx, tenant, key).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

async fn fetch_asset_by_code(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    code: &str,
) -> Result<Option<AssetEntry>, Denial> {
    let row = sqlx::query_as::<_, AssetRow>(&format!(
        "select {ASSET_COLUMNS} from research_asset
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

async fn fetch_asset_by_code_pool(
    pool: &PgPool,
    tenant: &str,
    code: &str,
) -> Result<Option<AssetEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_asset_by_code(&mut tx, tenant, code).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

fn resolve_asset(
    existing: AssetEntry,
    incoming: &AssetEntry,
) -> Result<CommitOutcome<AssetEntry>, Denial> {
    let same = existing.code == incoming.code
        && existing.title == incoming.title
        && existing.description == incoming.description
        && existing.asset_kind == incoming.asset_kind
        && existing.license == incoming.license
        && existing.access == incoming.access
        && existing.creators == incoming.creators
        && existing.keywords == incoming.keywords
        && existing.version == incoming.version
        && existing.data_standard == incoming.data_standard
        && existing.source_refs == incoming.source_refs;
    if same {
        Ok(CommitOutcome::Replayed(existing))
    } else {
        Err(Denial::IdempotencyConflict)
    }
}

async fn insert_asset(
    tx: &mut Transaction<'_, Postgres>,
    entry: &AssetEntry,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into research_asset (
            public_id, tenant_id, code, title, description,
            asset_kind, license, access, creators, keywords, version, data_standard,
            source_refs, idempotency_key, actor_id, schema_version
         ) values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
    )
    .bind(entry.public_id.as_uuid())
    .bind(entry.tenant_id.as_str())
    .bind(entry.code.as_str())
    .bind(entry.title.as_str())
    .bind(entry.description.as_deref())
    .bind(entry.asset_kind.as_str())
    .bind(entry.license.as_deref())
    .bind(entry.access.as_str())
    .bind(&entry.creators)
    .bind(&entry.keywords)
    .bind(entry.version.as_deref())
    .bind(entry.data_standard.as_deref())
    .bind(&entry.source_refs)
    .bind(entry.idempotency_key.as_str())
    .bind(entry.actor_id.as_str())
    .bind(entry.schema_version.as_str())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn fetch_promotion_by_key(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    key: &str,
) -> Result<Option<PromotionEntry>, Denial> {
    let row = sqlx::query_as::<_, PromotionRow>(&format!(
        "select {PROMOTION_COLUMNS} from research_promotion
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

async fn fetch_promotion_by_key_pool(
    pool: &PgPool,
    tenant: &str,
    key: &str,
) -> Result<Option<PromotionEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_promotion_by_key(&mut tx, tenant, key).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

async fn fetch_promotion_by_code(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    code: &str,
) -> Result<Option<PromotionEntry>, Denial> {
    let row = sqlx::query_as::<_, PromotionRow>(&format!(
        "select {PROMOTION_COLUMNS} from research_promotion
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

async fn fetch_promotion_by_code_pool(
    pool: &PgPool,
    tenant: &str,
    code: &str,
) -> Result<Option<PromotionEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = fetch_promotion_by_code(&mut tx, tenant, code).await?;
    bij_db::transaction::finish_tx(tx).await?;
    Ok(row)
}

fn resolve_promotion(
    existing: PromotionEntry,
    incoming: &PromotionEntry,
) -> Result<CommitOutcome<PromotionEntry>, Denial> {
    let same = existing.code == incoming.code
        && existing.name == incoming.name
        && existing.asset_ref == incoming.asset_ref
        && existing.decision == incoming.decision
        && existing.notes == incoming.notes;
    if same {
        Ok(CommitOutcome::Replayed(existing))
    } else {
        Err(Denial::IdempotencyConflict)
    }
}

async fn insert_promotion(
    tx: &mut Transaction<'_, Postgres>,
    entry: &PromotionEntry,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into research_promotion (
            public_id, tenant_id, code, name, asset_ref,
            decision, notes,
            idempotency_key, actor_id, schema_version
         ) values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(entry.public_id.as_uuid())
    .bind(entry.tenant_id.as_str())
    .bind(entry.code.as_str())
    .bind(entry.name.as_str())
    .bind(entry.asset_ref.as_uuid())
    .bind(entry.decision.as_str())
    .bind(entry.notes.as_deref())
    .bind(entry.idempotency_key.as_str())
    .bind(entry.actor_id.as_str())
    .bind(entry.schema_version.as_str())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

impl ResearchStore for PostgresResearchStore {
    async fn register_asset_once(
        &mut self,
        entry: crate::types::AssetEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<crate::types::AssetEntry>, Denial> {
        let tenant = entry.tenant_id.as_str();
        let key = entry.idempotency_key.as_str();
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant).await?;
        if let Some(existing) = fetch_asset_by_key(&mut tx, tenant, key).await? {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and_then(|_| resolve_asset(existing, &entry));
        }
        if fetch_asset_by_code(&mut tx, tenant, entry.code.as_str())
            .await?
            .is_some()
        {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        match insert_asset(&mut tx, &entry).await {
            Ok(()) => {}
            Err(err) if bij_db::errors::is_unique_violation(&err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                if let Some(existing) = fetch_asset_by_key_pool(&self.pool, tenant, key).await? {
                    return resolve_asset(existing, &entry);
                }
                if fetch_asset_by_code_pool(&self.pool, tenant, entry.code.as_str())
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

    async fn register_promotion_once(
        &mut self,
        entry: crate::types::PromotionEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<crate::types::PromotionEntry>, Denial> {
        let tenant = entry.tenant_id.as_str();
        let key = entry.idempotency_key.as_str();
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant).await?;
        if let Some(existing) = fetch_promotion_by_key(&mut tx, tenant, key).await? {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and_then(|_| resolve_promotion(existing, &entry));
        }
        if fetch_promotion_by_code(&mut tx, tenant, entry.code.as_str())
            .await?
            .is_some()
        {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        if !asset_record_exists(&mut tx, tenant, entry.asset_ref.as_uuid()).await? {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and(Err(Denial::InvalidInput));
        }
        match insert_promotion(&mut tx, &entry).await {
            Ok(()) => {}
            Err(err) if bij_db::errors::is_unique_violation(&err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                if let Some(existing) = fetch_promotion_by_key_pool(&self.pool, tenant, key).await?
                {
                    return resolve_promotion(existing, &entry);
                }
                if fetch_promotion_by_code_pool(&self.pool, tenant, entry.code.as_str())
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

    async fn asset_exists(&self, tenant: &TenantId, public_id: PublicId) -> Result<bool, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let found = asset_record_exists(&mut tx, tenant.as_str(), public_id.as_uuid()).await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(found)
    }

    async fn list_assets(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<crate::types::AssetEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let search = record_filter_search(filter);
        let rows = sqlx::query_as::<_, AssetRow>(&format!(
            "select {ASSET_COLUMNS} from research_asset
             where tenant_id = $1
               and ($2::text is null
                    or code like $2 || '%' escape '\\'
                    or title like $2 || '%' escape '\\')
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
        rows.into_iter().map(AssetRow::into_entry).collect()
    }

    async fn count_assets(&self, tenant: &TenantId, filter: &RecordFilter) -> Result<u64, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let search = record_filter_search(filter);
        let count: i64 = sqlx::query_scalar(
            "select count(*) from research_asset
             where tenant_id = $1
               and ($2::text is null
                    or code like $2 || '%' escape '\\'
                    or title like $2 || '%' escape '\\')",
        )
        .bind(tenant.as_str())
        .bind(search)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(count as u64)
    }

    async fn get_asset_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<crate::types::AssetEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = sqlx::query_as::<_, AssetRow>(&format!(
            "select {ASSET_COLUMNS} from research_asset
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

    async fn get_asset_by_code(
        &self,
        tenant: &TenantId,
        code: &RecordCode,
    ) -> Result<Option<crate::types::AssetEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = fetch_asset_by_code(&mut tx, tenant.as_str(), code.as_str()).await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(row)
    }

    async fn list_promotions(
        &self,
        tenant: &TenantId,
        filter: &PromotionFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<crate::types::PromotionEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let (search, asset_code) = promotion_filter_parts(filter);
        let rows = sqlx::query_as::<_, PromotionRow>(&format!(
            "select {PROMOTION_COLUMNS} from research_promotion p
             where p.tenant_id = $1
               and ($2::text is null
                    or p.code like $2 || '%' escape '\\'
                    or p.name like $2 || '%' escape '\\')
               and ($3::text is null
                    or exists (select 1 from research_asset a
                               where a.tenant_id = p.tenant_id
                                 and a.public_id = p.asset_ref
                                 and a.code = $3))
             order by p.code
             limit $4 offset $5"
        ))
        .bind(tenant.as_str())
        .bind(search)
        .bind(asset_code)
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        rows.into_iter().map(PromotionRow::into_entry).collect()
    }

    async fn count_promotions(
        &self,
        tenant: &TenantId,
        filter: &PromotionFilter,
    ) -> Result<u64, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let (search, asset_code) = promotion_filter_parts(filter);
        let count: i64 = sqlx::query_scalar(
            "select count(*) from research_promotion p
             where p.tenant_id = $1
               and ($2::text is null
                    or p.code like $2 || '%' escape '\\'
                    or p.name like $2 || '%' escape '\\')
               and ($3::text is null
                    or exists (select 1 from research_asset a
                               where a.tenant_id = p.tenant_id
                                 and a.public_id = p.asset_ref
                                 and a.code = $3))",
        )
        .bind(tenant.as_str())
        .bind(search)
        .bind(asset_code)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(count as u64)
    }

    async fn get_promotion_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<crate::types::PromotionEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = sqlx::query_as::<_, PromotionRow>(&format!(
            "select {PROMOTION_COLUMNS} from research_promotion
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

    async fn get_promotion_by_code(
        &self,
        tenant: &TenantId,
        code: &RecordCode,
    ) -> Result<Option<crate::types::PromotionEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = fetch_promotion_by_code(&mut tx, tenant.as_str(), code.as_str()).await?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(row)
    }
}
