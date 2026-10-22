//! Cell-owned store surface.
//!
//! The trait is the database boundary. `MemoryStore` exists so the cell logic
//! and denial suite can run without PostgreSQL. It is not a production adapter
//! and must not be promoted as one.
//!
//! `submit_once` is deliberately one call: idempotency resolution, the job
//! insert (with its kernel-computed result), and the audit insert must be one
//! atomic effect. A check-then-commit split would race under concurrency.
//! The job-code uniqueness is a second, independent database guarantee.

use std::collections::BTreeMap;

use bij_kernel::{Denial, TenantId};

use crate::methods::ScientificEntry;
use crate::types::{AuditRow, JobCode, JobEntry, JobFilter, PublicId};

/// Result of an idempotent submission attempt.
pub use bij_db::transaction::CommitOutcome;

pub trait ComputeStore {
    fn submit_once(
        &mut self,
        entry: JobEntry,
        audit: AuditRow,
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

    /// Scientific-family counterparts over the second job table. Same
    /// atomicity and uniqueness fences as `submit_once`; replay compares the
    /// canonical inputs digest (never the stored JSON text — see
    /// `resolve_scientific_existing`).
    fn submit_scientific_once(
        &mut self,
        entry: ScientificEntry,
        audit: AuditRow,
    ) -> impl std::future::Future<Output = Result<CommitOutcome<ScientificEntry>, Denial>> + Send;
    fn list_scientific_jobs(
        &self,
        tenant: &TenantId,
        filter: &JobFilter,
        limit: u64,
        offset: u64,
    ) -> impl std::future::Future<Output = Result<Vec<ScientificEntry>, Denial>> + Send;
    fn count_scientific_jobs(
        &self,
        tenant: &TenantId,
        filter: &JobFilter,
    ) -> impl std::future::Future<Output = Result<u64, Denial>> + Send;
    fn get_scientific_job_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<Option<ScientificEntry>, Denial>> + Send;
    fn get_scientific_job_by_code(
        &self,
        tenant: &TenantId,
        code: &JobCode,
    ) -> impl std::future::Future<Output = Result<Option<ScientificEntry>, Denial>> + Send;
}

#[derive(Debug, Default)]
pub struct MemoryStore {
    by_key: BTreeMap<(String, String), JobEntry>,
    by_tenant: BTreeMap<String, Vec<JobEntry>>,
    sci_by_key: BTreeMap<(String, String), ScientificEntry>,
    sci_by_tenant: BTreeMap<String, Vec<ScientificEntry>>,
    audits: Vec<AuditRow>,
}

impl MemoryStore {
    pub fn audit_count(&self) -> usize {
        self.audits.len()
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

impl ComputeStore for MemoryStore {
    async fn submit_once(
        &mut self,
        entry: JobEntry,
        audit: AuditRow,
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

    async fn submit_scientific_once(
        &mut self,
        entry: ScientificEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<ScientificEntry>, Denial> {
        let key = (
            entry.tenant_id.to_string(),
            entry.idempotency_key.to_string(),
        );
        if let Some(existing) = self.sci_by_key.get(&key).cloned() {
            return resolve_scientific_existing(existing, &entry);
        }
        if self
            .sci_by_tenant
            .get(&entry.tenant_id.to_string())
            .is_some_and(|entries| entries.iter().any(|other| other.code == entry.code))
        {
            return Err(Denial::InvalidInput);
        }
        let tenant = entry.tenant_id.to_string();
        self.sci_by_key.insert(key, entry.clone());
        let rows = self.sci_by_tenant.entry(tenant).or_default();
        rows.push(entry.clone());
        rows.sort_by(|a, b| a.code.cmp(&b.code));
        self.audits.push(audit);
        Ok(CommitOutcome::Applied(entry))
    }

    async fn list_scientific_jobs(
        &self,
        tenant: &TenantId,
        filter: &JobFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<ScientificEntry>, Denial> {
        Ok(self
            .sci_by_tenant
            .get(&tenant.to_string())
            .map(|entries| {
                let filtered: Vec<_> = entries
                    .iter()
                    .filter(|entry| matches_scientific(entry, filter))
                    .cloned()
                    .collect();
                page_of_scientific(&filtered, limit, offset)
            })
            .unwrap_or_default())
    }

    async fn count_scientific_jobs(
        &self,
        tenant: &TenantId,
        filter: &JobFilter,
    ) -> Result<u64, Denial> {
        Ok(self
            .sci_by_tenant
            .get(&tenant.to_string())
            .map(|entries| {
                entries
                    .iter()
                    .filter(|entry| matches_scientific(entry, filter))
                    .count() as u64
            })
            .unwrap_or(0))
    }

    async fn get_scientific_job_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<ScientificEntry>, Denial> {
        Ok(self
            .sci_by_tenant
            .get(&tenant.to_string())
            .and_then(|entries| {
                entries
                    .iter()
                    .find(|entry| entry.public_id == public_id)
                    .cloned()
            }))
    }

    async fn get_scientific_job_by_code(
        &self,
        tenant: &TenantId,
        code: &JobCode,
    ) -> Result<Option<ScientificEntry>, Denial> {
        Ok(self
            .sci_by_tenant
            .get(&tenant.to_string())
            .and_then(|entries| entries.iter().find(|entry| &entry.code == code).cloned()))
    }
}

/// Replay returns the existing job when the full payload — including the
/// computed result — matches; a reused key with a different payload is
/// `IdempotencyConflict`. Both branches leave the store unchanged.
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
        && existing.inputs_digest == incoming.inputs_digest;
    if same {
        Ok(CommitOutcome::Replayed(existing))
    } else {
        Err(Denial::IdempotencyConflict)
    }
}

fn matches_scientific(entry: &ScientificEntry, filter: &JobFilter) -> bool {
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

fn page_of_scientific(
    entries: &[ScientificEntry],
    limit: u64,
    offset: u64,
) -> Vec<ScientificEntry> {
    entries
        .iter()
        .skip(offset as usize)
        .take(limit as usize)
        .cloned()
        .collect()
}

/// Scientific replay compares identity plus the inputs digest. Results are
/// deterministic functions of inputs, so digest equality is replay; anything
/// else under a reused key is conflict. The comparison deliberately avoids
/// the stored JSON payloads: PostgreSQL JSONB normalizes integral floats
/// (`100.0` reads back as `100`), which would make byte-identical resubmits
/// conflict on Postgres while replaying in memory. Digests derive from the
/// canonical typed encoding, never from the stored JSON text.
fn resolve_scientific_existing(
    existing: ScientificEntry,
    incoming: &ScientificEntry,
) -> Result<CommitOutcome<ScientificEntry>, Denial> {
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
