//! PostgreSQL adapter behind `SeedlotStore`.
//!
//! One database transaction carries idempotency resolution, sequence
//! allocation, and the ledger + audit + outbox inserts. The transaction also
//! sets the session setting `app.tenant_id`, which the RLS policies use as
//! defense in depth. Runtime admission in the cell remains mandatory.

use bij_kernel::{Denial, IdempotencyKey, TenantId};
use sqlx::Transaction;
use sqlx::postgres::{PgPool, Postgres};
use uuid::Uuid;

use crate::store::{CommitOutcome, OutboxDrain, OutboxRow, SeedlotStore};
use crate::types::{
    AdjustmentType, AdjustmentUnit, AuditRow, LedgerEntry, LotId, OutboxItem, PublicId, Quantity,
};

/// This cell's owned migrations, applied through the shared mechanism.
pub async fn run_migrations(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    bij_db::migrations::run_migrations_in(MIGRATIONS_DIR, pool).await
}

/// Where this cell's migration files live. The contents and their order are the
/// cell's own; only the application mechanism is shared.
const MIGRATIONS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");

#[derive(Debug, Clone)]
pub struct PostgresSeedlotStore {
    pool: PgPool,
}

impl PostgresSeedlotStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Bounded reachability probe for readiness checks. Never panics; a
    /// slow or unavailable store reads as `false`.
    pub async fn ping(&self) -> bool {
        bij_db::pool::ping(&self.pool).await
    }
}

impl SeedlotStore for PostgresSeedlotStore {
    async fn commit_once(
        &mut self,
        mut entry: LedgerEntry,
        audit: AuditRow,
        outbox: OutboxItem,
    ) -> Result<CommitOutcome<LedgerEntry>, Denial> {
        let tenant = entry.tenant_id.as_str();
        let key = entry.idempotency_key.as_str();

        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant).await?;

        let existing = fetch_by_key(&mut tx, tenant, key).await?;
        if let Some(existing) = existing {
            return bij_db::transaction::finish_tx(tx)
                .await
                .and_then(|_| resolve_existing(existing, &entry));
        }

        let sequence: i64 = sqlx::query_scalar(
            "insert into seedlot_tenant_sequence (tenant_id, sequence)
             values ($1, 1)
             on conflict (tenant_id)
             do update set sequence = seedlot_tenant_sequence.sequence + 1
             returning sequence",
        )
        .bind(tenant)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;

        entry.sequence = sequence as u64;

        match insert_ledger(&mut tx, &entry).await {
            Ok(()) => {}
            Err(err) if bij_db::errors::is_unique_violation(&err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                // A concurrent request won the same idempotency key or
                // public id. Re-read and resolve; never fabricate a result.
                let existing = fetch_by_key_pool(&self.pool, tenant, key).await?;
                return match existing {
                    Some(existing) => resolve_existing(existing, &entry),
                    None => Err(Denial::Storage),
                };
            }
            Err(err) => {
                tx.rollback().await.map_err(|_| Denial::Storage)?;
                return Err(bij_db::errors::map_db_error(&err));
            }
        }

        insert_audit(&mut tx, &audit)
            .await
            .map_err(|e| bij_db::errors::map_db_error(&e))?;
        insert_outbox(&mut tx, &entry, &outbox)
            .await
            .map_err(|e| bij_db::errors::map_db_error(&e))?;

        tx.commit().await.map_err(|_| Denial::Storage)?;
        Ok(CommitOutcome::Applied(entry))
    }

    async fn list_for_lot(
        &self,
        tenant: &TenantId,
        lot: &LotId,
        filter: Option<AdjustmentType>,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<LedgerEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let rows = match filter {
            Some(kind) => {
                sqlx::query_as::<_, LedgerRow>(
                    "select public_id, tenant_id, lot_id, quantity_scaled, unit,
                     adjustment_type, idempotency_key, actor_id, reason, sequence, schema_version
                     from seedlot_adjustment_ledger
                     where tenant_id = $1 and lot_id = $2 and adjustment_type = $3
                     order by sequence
                     limit $4 offset $5",
                )
                .bind(tenant.as_str())
                .bind(lot.as_str())
                .bind(kind.as_str())
                .bind(limit as i64)
                .bind(offset as i64)
                .fetch_all(&mut *tx)
                .await
            }
            None => {
                sqlx::query_as::<_, LedgerRow>(
                    "select public_id, tenant_id, lot_id, quantity_scaled, unit,
                     adjustment_type, idempotency_key, actor_id, reason, sequence, schema_version
                     from seedlot_adjustment_ledger
                     where tenant_id = $1 and lot_id = $2
                     order by sequence
                     limit $3 offset $4",
                )
                .bind(tenant.as_str())
                .bind(lot.as_str())
                .bind(limit as i64)
                .bind(offset as i64)
                .fetch_all(&mut *tx)
                .await
            }
        }
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        rows.into_iter().map(LedgerRow::into_entry).collect()
    }

    async fn count_for_lot(
        &self,
        tenant: &TenantId,
        lot: &LotId,
        filter: Option<AdjustmentType>,
    ) -> Result<u64, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let count = match filter {
            Some(kind) => {
                sqlx::query_scalar::<_, i64>(
                    "select count(*) from seedlot_adjustment_ledger
                     where tenant_id = $1 and lot_id = $2 and adjustment_type = $3",
                )
                .bind(tenant.as_str())
                .bind(lot.as_str())
                .bind(kind.as_str())
                .fetch_one(&mut *tx)
                .await
            }
            None => {
                sqlx::query_scalar::<_, i64>(
                    "select count(*) from seedlot_adjustment_ledger
                     where tenant_id = $1 and lot_id = $2",
                )
                .bind(tenant.as_str())
                .bind(lot.as_str())
                .fetch_one(&mut *tx)
                .await
            }
        }
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        bij_db::transaction::finish_tx(tx).await?;
        Ok(count as u64)
    }

    async fn get_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<LedgerEntry>, Denial> {
        let mut tx = self.pool.begin().await.map_err(|_| Denial::Storage)?;
        bij_db::transaction::set_tenant(&mut tx, tenant.as_str()).await?;
        let row = sqlx::query_as::<_, LedgerRow>(
            "select public_id, tenant_id, lot_id, quantity_scaled, unit,
             adjustment_type, idempotency_key, actor_id, reason, sequence, schema_version
             from seedlot_adjustment_ledger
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
}

const LEDGER_SELECT_BY_KEY: &str = "select public_id, tenant_id, lot_id, quantity_scaled, unit,
    adjustment_type, idempotency_key, actor_id, reason, sequence, schema_version
    from seedlot_adjustment_ledger
     where tenant_id = $1 and idempotency_key = $2";

async fn fetch_by_key(
    tx: &mut Transaction<'_, Postgres>,
    tenant: &str,
    key: &str,
) -> Result<Option<LedgerEntry>, Denial> {
    let row = sqlx::query_as::<_, LedgerRow>(LEDGER_SELECT_BY_KEY)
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
) -> Result<Option<LedgerEntry>, Denial> {
    let mut tx = pool.begin().await.map_err(|_| Denial::Storage)?;
    bij_db::transaction::set_tenant(&mut tx, tenant).await?;
    let row = sqlx::query_as::<_, LedgerRow>(LEDGER_SELECT_BY_KEY)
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

async fn insert_ledger(
    tx: &mut Transaction<'_, Postgres>,
    entry: &LedgerEntry,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into seedlot_adjustment_ledger (
            public_id, tenant_id, lot_id, quantity_scaled, unit, adjustment_type,
            idempotency_key, actor_id, reason, sequence, schema_version
         ) values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(entry.public_id.as_uuid())
    .bind(entry.tenant_id.as_str())
    .bind(entry.lot_id.as_str())
    .bind(entry.quantity.scaled())
    .bind(entry.unit.as_str())
    .bind(entry.adjustment_type.as_str())
    .bind(entry.idempotency_key.as_str())
    .bind(entry.actor_id.as_str())
    .bind(entry.reason.as_str())
    .bind(entry.sequence as i64)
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
        "insert into seedlot_audit (tenant_id, actor_id, action, public_id, local_append)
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

async fn insert_outbox(
    tx: &mut Transaction<'_, Postgres>,
    entry: &LedgerEntry,
    outbox: &OutboxItem,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into seedlot_outbox (
            tenant_id, public_id, kind, schema_version, position, drained, payload
         ) values ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(outbox.tenant_id.as_str())
    .bind(outbox.public_id.as_uuid())
    .bind(outbox.kind.as_str())
    .bind(outbox.schema_version.as_str())
    .bind(entry.sequence as i64 - 1)
    .bind(outbox.drained)
    .bind(&outbox.payload)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct LedgerRow {
    public_id: Uuid,
    tenant_id: String,
    lot_id: String,
    quantity_scaled: i64,
    unit: String,
    adjustment_type: String,
    idempotency_key: String,
    actor_id: String,
    reason: String,
    sequence: i64,
    schema_version: String,
}

impl LedgerRow {
    fn into_entry(self) -> Result<LedgerEntry, Denial> {
        let entry = LedgerEntry {
            public_id: PublicId::parse(&self.public_id.to_string()).map_err(|_| Denial::Storage)?,
            tenant_id: TenantId::parse(self.tenant_id).map_err(|_| Denial::Storage)?,
            lot_id: LotId::parse(self.lot_id).map_err(|_| Denial::Storage)?,
            quantity: Quantity::from_scaled(self.quantity_scaled).map_err(|_| Denial::Storage)?,
            unit: self
                .unit
                .parse::<AdjustmentUnit>()
                .map_err(|_| Denial::Storage)?,
            adjustment_type: self
                .adjustment_type
                .parse::<AdjustmentType>()
                .map_err(|_| Denial::Storage)?,
            idempotency_key: IdempotencyKey::parse(self.idempotency_key)
                .map_err(|_| Denial::Storage)?,
            actor_id: self.actor_id,
            reason: self.reason,
            sequence: self.sequence as u64,
            schema_version: self.schema_version,
        };
        Ok(entry)
    }
}

/// Replay returns the existing entry when the payload matches; a reused key
/// with a different payload is `IdempotencyConflict`. Mirrors the memory store.
fn resolve_existing(
    existing: LedgerEntry,
    incoming: &LedgerEntry,
) -> Result<CommitOutcome<LedgerEntry>, Denial> {
    if existing.lot_id == incoming.lot_id
        && existing.quantity.scaled() == incoming.quantity.scaled()
        && existing.adjustment_type == incoming.adjustment_type
        && existing.unit == incoming.unit
    {
        Ok(CommitOutcome::Replayed(existing))
    } else {
        Err(Denial::IdempotencyConflict)
    }
}

/// Drainer-facing adapter over `seedlot_outbox`.
///
/// Connects as the dedicated `seedlot_drainer` role: BYPASSRLS lets the cell's
/// own drainer read produced events across tenants, but the role holds no
/// privileges on the ledger or audit tables. No `app.tenant_id` setting is
/// used here on purpose — the drainer is instance infrastructure, not a
/// tenant-facing path.
#[derive(Debug, Clone)]
pub struct PostgresOutboxDrain {
    pool: PgPool,
}

impl PostgresOutboxDrain {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl OutboxDrain for PostgresOutboxDrain {
    async fn undrained(&self, limit: u64) -> Result<Vec<OutboxRow>, Denial> {
        let rows = sqlx::query_as::<_, OutboxRowRaw>(
            "select id, tenant_id, public_id, kind, schema_version, position, payload
             from seedlot_outbox
             where not drained and not quarantined
             order by id
             limit $1",
        )
        .bind(limit as i64)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        rows.into_iter().map(OutboxRowRaw::into_row).collect()
    }

    async fn undrained_count(&self) -> Result<u64, Denial> {
        let count: i64 = sqlx::query_scalar(
            "select count(*) from seedlot_outbox
             where not drained and not quarantined",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        Ok(count as u64)
    }

    async fn mark_drained(&self, ids: &[i64]) -> Result<(), Denial> {
        if ids.is_empty() {
            return Ok(());
        }
        let ids: Vec<i64> = ids.to_vec();
        sqlx::query("update seedlot_outbox set drained = true where id = any($1)")
            .bind(&ids)
            .execute(&self.pool)
            .await
            .map_err(|e| bij_db::errors::map_db_error(&e))?;
        Ok(())
    }

    async fn quarantine(&self, id: i64, reason: &str) -> Result<(), Denial> {
        sqlx::query(
            "update seedlot_outbox set quarantined = true, quarantine_reason = $1 where id = $2",
        )
        .bind(reason)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|e| bij_db::errors::map_db_error(&e))?;
        Ok(())
    }
}

#[derive(sqlx::FromRow)]
struct OutboxRowRaw {
    id: i64,
    tenant_id: String,
    public_id: Uuid,
    kind: String,
    schema_version: String,
    position: i64,
    payload: serde_json::Value,
}

impl OutboxRowRaw {
    fn into_row(self) -> Result<OutboxRow, Denial> {
        Ok(OutboxRow {
            id: self.id,
            tenant_id: TenantId::parse(self.tenant_id).map_err(|_| Denial::Storage)?,
            public_id: PublicId::parse(&self.public_id.to_string()).map_err(|_| Denial::Storage)?,
            kind: self.kind,
            schema_version: self.schema_version,
            position: self.position as u64,
            payload: self.payload,
        })
    }
}
