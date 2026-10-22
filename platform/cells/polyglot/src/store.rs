//! Cell-owned store surface.
//!
//! The trait is the database boundary. `MemoryStore` exists so the cell logic
//! and denial suite can run without PostgreSQL. It is not a production adapter
//! and must not be promoted as one.
//!
//! `submit_once` is deliberately one call: idempotency resolution, the job
//! insert (with its Rust-recomputed result), the audit insert, and the outbox
//! staging must be one atomic effect. A check-then-commit split would race
//! under concurrency. A replay stages no second outbox row: the effect
//! already exists, so there is nothing new to publish.
//! The job-code uniqueness is a second, independent database guarantee.
//!
//! `OutboxDrain` is the drainer's store surface. It is separate from
//! `PolyglotStore` so the drainer role sees only produced events, never the
//! job registry or audit.

use std::collections::BTreeMap;
use std::sync::Mutex;

use bij_kernel::{Denial, TenantId};

use crate::types::{AuditRow, JobCode, JobEntry, JobFilter, OutboxItem, PublicId};

/// Result of an idempotent submission attempt.
pub use bij_db::transaction::CommitOutcome;

pub trait PolyglotStore {
    /// Resolve idempotency and apply job + audit + outbox in one atomic
    /// commit. The store assigns the outbox `position`; caller values for
    /// that field are ignored. A replay writes nothing, including no outbox
    /// row.
    fn submit_once(
        &mut self,
        entry: JobEntry,
        audit: AuditRow,
        outbox: OutboxItem,
    ) -> impl std::future::Future<Output = Result<CommitOutcome<JobEntry>, Denial>> + Send;

    /// Tenant-scoped pages ordered by code in byte/codepoint order. Both
    /// adapters define the same order so pages are stable regardless of
    /// adapter; locale collation is never used. `limit`/`offset` are applied
    /// by the store so the page stays bounded at the query.
    fn list_jobs(
        &self,
        tenant: &TenantId,
        filter: &JobFilter,
        limit: u64,
        offset: u64,
    ) -> impl std::future::Future<Output = Result<Vec<JobEntry>, Denial>> + Send;
    fn count_jobs(
        &self,
        tenant: &TenantId,
        filter: &JobFilter,
    ) -> impl std::future::Future<Output = Result<u64, Denial>> + Send;
    fn get_job_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<Option<JobEntry>, Denial>> + Send;
    fn get_job_by_code(
        &self,
        tenant: &TenantId,
        code: &JobCode,
    ) -> impl std::future::Future<Output = Result<Option<JobEntry>, Denial>> + Send;
}

#[derive(Debug, Default)]
pub struct MemoryStore {
    by_key: BTreeMap<(String, String), JobEntry>,
    by_tenant: BTreeMap<String, Vec<JobEntry>>,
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

    /// Staged but undrained items, oldest first. Test visibility into the
    /// atomic commit: production reads staged rows through the drainer.
    pub fn staged_outbox(&self) -> Vec<OutboxItem> {
        self.outbox
            .iter()
            .filter(|item| !item.drained)
            .cloned()
            .collect()
    }
}

fn matches(entry: &JobEntry, filter: &JobFilter) -> bool {
    if let Some(prefix) = filter.search.as_deref()
        && !entry.code.as_str().starts_with(prefix)
    {
        return false;
    }
    if let Some(method) = filter.method.as_deref()
        && entry.method != method
    {
        return false;
    }
    true
}

fn page_of(entries: &[JobEntry], limit: u64, offset: u64) -> Vec<JobEntry> {
    entries
        .iter()
        .skip(offset as usize)
        .take(limit as usize)
        .cloned()
        .collect()
}

impl PolyglotStore for MemoryStore {
    async fn submit_once(
        &mut self,
        entry: JobEntry,
        audit: AuditRow,
        mut outbox: OutboxItem,
    ) -> Result<CommitOutcome<JobEntry>, Denial> {
        let key = (
            entry.tenant_id.to_string(),
            entry.idempotency_key.to_string(),
        );
        if let Some(existing) = self.by_key.get(&key).cloned() {
            return resolve_existing(existing, &entry);
        }
        // Identity collision independent of the idempotency key: the same
        // code under a fresh key is a duplicate submission, never a silent
        // overwrite and never an implicit replay. Replaying requires the
        // original key.
        if self
            .by_tenant
            .get(&entry.tenant_id.to_string())
            .is_some_and(|entries| entries.iter().any(|other| other.code == entry.code))
        {
            return Err(Denial::InvalidInput);
        }
        let tenant = entry.tenant_id.to_string();
        self.by_key.insert(key, entry.clone());
        let rows = self.by_tenant.entry(tenant).or_default();
        rows.push(entry.clone());
        rows.sort_by(|a, b| a.code.cmp(&b.code));
        self.audits.push(audit);
        // Position mirrors the seedlot convention: the ordinal of this
        // tenant's committed effect, zero-based. The drainer derives the
        // stable event id from (instance, tenant, position + 1).
        outbox.position = rows.len().saturating_sub(1) as u64;
        self.outbox.push(outbox);
        Ok(CommitOutcome::Applied(entry))
    }

    async fn list_jobs(
        &self,
        tenant: &TenantId,
        filter: &JobFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<JobEntry>, Denial> {
        Ok(self
            .by_tenant
            .get(&tenant.to_string())
            .map(|entries| {
                let filtered: Vec<_> = entries
                    .iter()
                    .filter(|entry| matches(entry, filter))
                    .cloned()
                    .collect();
                page_of(&filtered, limit, offset)
            })
            .unwrap_or_default())
    }

    async fn count_jobs(&self, tenant: &TenantId, filter: &JobFilter) -> Result<u64, Denial> {
        Ok(self
            .by_tenant
            .get(&tenant.to_string())
            .map(|entries| {
                entries
                    .iter()
                    .filter(|entry| matches(entry, filter))
                    .count() as u64
            })
            .unwrap_or(0))
    }

    async fn get_job_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<JobEntry>, Denial> {
        Ok(self.by_tenant.get(&tenant.to_string()).and_then(|entries| {
            entries
                .iter()
                .find(|entry| entry.public_id == public_id)
                .cloned()
        }))
    }

    async fn get_job_by_code(
        &self,
        tenant: &TenantId,
        code: &JobCode,
    ) -> Result<Option<JobEntry>, Denial> {
        Ok(self
            .by_tenant
            .get(&tenant.to_string())
            .and_then(|entries| entries.iter().find(|entry| &entry.code == code).cloned()))
    }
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
/// `polyglot_drainer` role: outbox rows are the cell's own produced events and
/// are read across tenants, but the job registry and audit remain out of
/// reach.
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
/// Replay returns the existing job when the full payload — including the
/// Rust-recomputed result and both digests — matches; a reused key with a
/// different payload is `IdempotencyConflict`. Both branches leave the store
/// unchanged, including no outbox row.
fn resolve_existing(
    existing: JobEntry,
    incoming: &JobEntry,
) -> Result<CommitOutcome<JobEntry>, Denial> {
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
        && existing.inputs_digest == incoming.inputs_digest
        && existing.worker_digest == incoming.worker_digest;
    if same {
        Ok(CommitOutcome::Replayed(existing))
    } else {
        Err(Denial::IdempotencyConflict)
    }
}
