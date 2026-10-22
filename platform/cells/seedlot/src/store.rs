//! Cell-owned store surface.
//!
//! The trait is the database boundary. `MemoryStore` exists so the cell logic
//! and denial suite can run without PostgreSQL. It is not a production adapter
//! and must not be promoted as one.
//!
//! `commit_once` is deliberately one call: idempotency resolution, sequence
//! allocation, and all three inserts must be one atomic effect. A
//! check-then-commit split would race under concurrency.
//!
//! `OutboxDrain` is the drainer's store surface. It is separate from
//! `SeedlotStore` because it runs on the cell's own produced events across
//! tenants (the dedicated drainer role) and must never see tenant data.

use std::collections::BTreeMap;
use std::sync::Mutex;

use bij_kernel::{Denial, TenantId};

use crate::types::{AdjustmentType, AuditRow, LedgerEntry, LotId, OutboxItem, PublicId};

/// Result of an idempotent commit attempt, shared. `LedgerEntry` stays this
/// cell's type: the shared enum knows the two outcomes, never what was
/// committed.
pub use bij_db::transaction::CommitOutcome;

pub trait SeedlotStore {
    /// Resolve idempotency and apply ledger + audit + outbox in one atomic
    /// commit. The store assigns `sequence` and the outbox `position`; caller
    /// values for those fields are ignored.
    fn commit_once(
        &mut self,
        entry: LedgerEntry,
        audit: AuditRow,
        outbox: OutboxItem,
    ) -> impl std::future::Future<Output = Result<CommitOutcome<LedgerEntry>, Denial>> + Send;

    /// Tenant-scoped page of one lot's ledger, oldest sequence first.
    /// `filter` restricts to one adjustment type when present; `limit`/`offset`
    /// are applied by the store so the page stays bounded at the query.
    fn list_for_lot(
        &self,
        tenant: &TenantId,
        lot: &LotId,
        filter: Option<AdjustmentType>,
        limit: u64,
        offset: u64,
    ) -> impl std::future::Future<Output = Result<Vec<LedgerEntry>, Denial>> + Send;

    /// Total matching entries for one lot under the same filter. Drives the
    /// pagination envelope without pulling the full ledger.
    fn count_for_lot(
        &self,
        tenant: &TenantId,
        lot: &LotId,
        filter: Option<AdjustmentType>,
    ) -> impl std::future::Future<Output = Result<u64, Denial>> + Send;

    /// One entry by public id within the tenant's scope.
    fn get_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<Option<LedgerEntry>, Denial>> + Send;
}

/// One undrained outbox row as seen by the drainer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxRow {
    pub id: i64,
    pub tenant_id: TenantId,
    pub public_id: PublicId,
    pub kind: String,
    pub schema_version: String,
    pub position: u64,
    pub payload: serde_json::Value,
}

/// Drainer-facing store surface. Implementations run as the dedicated
/// `seedlot_drainer` role: outbox rows are the cell's own produced events and
/// are read across tenants, but ledger and audit remain out of reach.
pub trait OutboxDrain {
    /// Up to `limit` committed, undrained, un-quarantined rows, oldest first.
    fn undrained(
        &self,
        limit: u64,
    ) -> impl std::future::Future<Output = Result<Vec<OutboxRow>, Denial>> + Send;

    /// Total undrained, un-quarantined rows. Drives the backlog bound.
    fn undrained_count(&self) -> impl std::future::Future<Output = Result<u64, Denial>> + Send;

    /// Mark rows drained (caller has the broker acknowledgment).
    fn mark_drained(
        &self,
        ids: &[i64],
    ) -> impl std::future::Future<Output = Result<(), Denial>> + Send;

    /// Reject one row without blocking healthy rows.
    fn quarantine(
        &self,
        id: i64,
        reason: &str,
    ) -> impl std::future::Future<Output = Result<(), Denial>> + Send;
}

#[derive(Debug, Default)]
pub struct MemoryStore {
    by_key: BTreeMap<(String, String), LedgerEntry>,
    by_lot: BTreeMap<(String, String), Vec<LedgerEntry>>,
    sequences: BTreeMap<String, u64>,
    audits: Vec<AuditRow>,
    outbox: Vec<OutboxItem>,
}

impl MemoryStore {
    pub fn audit_count(&self) -> usize {
        self.audits.len()
    }

    pub fn outbox_undrained(&self) -> usize {
        self.outbox.iter().filter(|item| !item.drained).count()
    }
}

impl SeedlotStore for MemoryStore {
    async fn commit_once(
        &mut self,
        mut entry: LedgerEntry,
        audit: AuditRow,
        mut outbox: OutboxItem,
    ) -> Result<CommitOutcome<LedgerEntry>, Denial> {
        let key = (
            entry.tenant_id.to_string(),
            entry.idempotency_key.to_string(),
        );
        if let Some(existing) = self.by_key.get(&key).cloned() {
            return resolve_existing(existing, &entry);
        }

        let sequence = self
            .sequences
            .get(&entry.tenant_id.to_string())
            .copied()
            .unwrap_or(0)
            + 1;
        entry.sequence = sequence;
        outbox.position = sequence.saturating_sub(1);

        let tenant = entry.tenant_id.to_string();
        let lot = entry.lot_id.as_str().to_owned();
        self.by_key.insert(key, entry.clone());
        self.by_lot
            .entry((tenant.clone(), lot))
            .or_default()
            .push(entry.clone());
        self.sequences.insert(tenant, sequence);
        self.audits.push(audit);
        self.outbox.push(outbox);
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
        Ok(self
            .by_lot
            .get(&(tenant.to_string(), lot.as_str().to_owned()))
            .map(|entries| {
                entries
                    .iter()
                    .filter(|entry| filter.is_none_or(|kind| entry.adjustment_type == kind))
                    .skip(offset as usize)
                    .take(limit as usize)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default())
    }

    async fn count_for_lot(
        &self,
        tenant: &TenantId,
        lot: &LotId,
        filter: Option<AdjustmentType>,
    ) -> Result<u64, Denial> {
        Ok(self
            .by_lot
            .get(&(tenant.to_string(), lot.as_str().to_owned()))
            .map(|entries| {
                entries
                    .iter()
                    .filter(|entry| filter.is_none_or(|kind| entry.adjustment_type == kind))
                    .count() as u64
            })
            .unwrap_or(0))
    }

    async fn get_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<LedgerEntry>, Denial> {
        Ok(self
            .by_lot
            .values()
            .flatten()
            .find(|entry| entry.public_id == public_id && entry.tenant_id == *tenant)
            .cloned())
    }
}

/// Replay returns the existing entry when the payload matches; a reused key
/// with a different payload is `IdempotencyConflict`. Both branches leave the
/// store unchanged.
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

/// In-memory `OutboxDrain` for isolated drainer tests. Mirrors the drainer
/// surface (undrained read, mark drained, quarantine, count) without a
/// database; it is not a production adapter.
#[derive(Debug, Default)]
pub struct MemoryOutboxDrain {
    rows: Mutex<Vec<MemoryOutboxRow>>,
    next_id: std::sync::atomic::AtomicI64,
}

#[derive(Debug, Clone)]
struct MemoryOutboxRow {
    row: OutboxRow,
    drained: bool,
    quarantined: bool,
}

impl MemoryOutboxDrain {
    /// Insert one committed row as undrained; returns the assigned row id.
    pub fn push(&self, row: OutboxRow) -> i64 {
        let id = self
            .next_id
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1;
        let mut row = row;
        row.id = id;
        self.rows.lock().unwrap().push(MemoryOutboxRow {
            row,
            drained: false,
            quarantined: false,
        });
        id
    }
}

impl OutboxDrain for MemoryOutboxDrain {
    async fn undrained(&self, limit: u64) -> Result<Vec<OutboxRow>, Denial> {
        Ok(self
            .rows
            .lock()
            .unwrap()
            .iter()
            .filter(|entry| !entry.drained && !entry.quarantined)
            .take(limit as usize)
            .map(|entry| entry.row.clone())
            .collect())
    }

    async fn undrained_count(&self) -> Result<u64, Denial> {
        Ok(self
            .rows
            .lock()
            .unwrap()
            .iter()
            .filter(|entry| !entry.drained && !entry.quarantined)
            .count() as u64)
    }

    async fn mark_drained(&self, ids: &[i64]) -> Result<(), Denial> {
        let mut rows = self.rows.lock().unwrap();
        for id in ids {
            if let Some(entry) = rows.iter_mut().find(|entry| entry.row.id == *id) {
                entry.drained = true;
            }
        }
        Ok(())
    }

    async fn quarantine(&self, id: i64, _reason: &str) -> Result<(), Denial> {
        let mut rows = self.rows.lock().unwrap();
        if let Some(entry) = rows.iter_mut().find(|entry| entry.row.id == id) {
            entry.quarantined = true;
        }
        Ok(())
    }
}
