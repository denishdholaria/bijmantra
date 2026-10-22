//! Cell-owned store surface.
//!
//! The trait is the database boundary. `MemoryStore` exists so the cell logic
//! and denial suite can run without PostgreSQL. It is not a production adapter
//! and must not be promoted as one.
//!
//! `register_once` is deliberately one call: idempotency resolution, the
//! accession insert, and the audit insert must be one atomic effect. A
//! check-then-commit split would race under concurrency. The accession-number
//! uniqueness is a second, independent database guarantee.

use std::collections::BTreeMap;

use bij_kernel::{Denial, TenantId};

use crate::types::{
    AccessionEntry, AccessionFilter, AccessionNumber, AuditRow, FilterValues, PublicId,
};

/// Result of an idempotent registration attempt.
/// Result of an idempotent commit attempt, shared. `AccessionEntry` stays
/// this cell's type: the shared enum knows the two outcomes, never what
/// was committed.
pub use bij_db::transaction::CommitOutcome;

pub trait GermplasmStore {
    /// Resolve idempotency and apply accession + audit in one atomic commit.
    fn register_once(
        &mut self,
        entry: AccessionEntry,
        audit: AuditRow,
    ) -> impl std::future::Future<Output = Result<CommitOutcome<AccessionEntry>, Denial>> + Send;

    /// Tenant-scoped page of accessions ordered by accession number in
    /// byte/codepoint order. Both adapters define the same order so pages
    /// are stable regardless of adapter; locale collation is never used.
    /// `limit`/`offset` are applied by the store so the page stays bounded
    /// at the query.
    fn list_accessions(
        &self,
        tenant: &TenantId,
        filter: &AccessionFilter,
        limit: u64,
        offset: u64,
    ) -> impl std::future::Future<Output = Result<Vec<AccessionEntry>, Denial>> + Send;

    /// Total matching accessions under the same filter. Drives the
    /// pagination envelope without pulling the full registry.
    fn count_accessions(
        &self,
        tenant: &TenantId,
        filter: &AccessionFilter,
    ) -> impl std::future::Future<Output = Result<u64, Denial>> + Send;

    /// One accession by public id within the tenant's scope.
    fn get_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<Option<AccessionEntry>, Denial>> + Send;

    /// One accession by curator-assigned number within the tenant's scope.
    fn get_by_accession_number(
        &self,
        tenant: &TenantId,
        number: &AccessionNumber,
    ) -> impl std::future::Future<Output = Result<Option<AccessionEntry>, Denial>> + Send;

    /// Tenant-scoped distinct value lists for discovery filter controls.
    /// Sorted, deduplicated, and derived from the tenant's own rows only.
    fn distinct_filter_values(
        &self,
        tenant: &TenantId,
    ) -> impl std::future::Future<Output = Result<FilterValues, Denial>> + Send;
}

#[derive(Debug, Default)]
pub struct MemoryStore {
    by_key: BTreeMap<(String, String), AccessionEntry>,
    by_tenant: BTreeMap<String, Vec<AccessionEntry>>,
    audits: Vec<AuditRow>,
}

impl MemoryStore {
    pub fn audit_count(&self) -> usize {
        self.audits.len()
    }
}

fn matches(entry: &AccessionEntry, filter: &AccessionFilter) -> bool {
    if let Some(genus) = filter.genus.as_deref()
        && entry.genus != genus
    {
        return false;
    }
    if let Some(species) = filter.species.as_deref()
        && entry.species != species
    {
        return false;
    }
    if let Some(search) = filter.search.as_deref() {
        // Case-insensitive literal substring: both sides are Unicode-lowercased
        // before `contains`, mirroring the PostgreSQL adapter's
        // `lower(column) LIKE lower(pattern)`. LIKE metacharacters need no
        // escaping here because `contains` is already literal.
        let needle = search.to_lowercase();
        let hit_number = entry
            .accession_number
            .as_str()
            .to_lowercase()
            .contains(&needle);
        let hit_name = entry
            .accession_name
            .as_deref()
            .is_some_and(|name| name.to_lowercase().contains(&needle));
        if !(hit_number || hit_name) {
            return false;
        }
    }
    if let Some(origin) = filter.origin_country.as_deref()
        && entry.origin_country.as_deref() != Some(origin)
    {
        return false;
    }
    true
}

impl GermplasmStore for MemoryStore {
    async fn register_once(
        &mut self,
        entry: AccessionEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<AccessionEntry>, Denial> {
        let key = (
            entry.tenant_id.to_string(),
            entry.idempotency_key.to_string(),
        );
        if let Some(existing) = self.by_key.get(&key).cloned() {
            return resolve_existing(existing, &entry);
        }
        // Identity collision independent of the idempotency key: the same
        // accession number under a fresh key is a duplicate registration,
        // never a silent overwrite and never an implicit replay. Replaying
        // requires the original key.
        if self
            .by_tenant
            .get(&entry.tenant_id.to_string())
            .is_some_and(|entries| {
                entries
                    .iter()
                    .any(|other| other.accession_number == entry.accession_number)
            })
        {
            return Err(Denial::InvalidInput);
        }

        let tenant = entry.tenant_id.to_string();
        self.by_key.insert(key, entry.clone());
        let entries = self.by_tenant.entry(tenant).or_default();
        entries.push(entry.clone());
        entries.sort_by(|a, b| a.accession_number.cmp(&b.accession_number));
        self.audits.push(audit);
        Ok(CommitOutcome::Applied(entry))
    }

    async fn list_accessions(
        &self,
        tenant: &TenantId,
        filter: &AccessionFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<AccessionEntry>, Denial> {
        Ok(self
            .by_tenant
            .get(&tenant.to_string())
            .map(|entries| {
                entries
                    .iter()
                    .filter(|entry| matches(entry, filter))
                    .skip(offset as usize)
                    .take(limit as usize)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default())
    }

    async fn count_accessions(
        &self,
        tenant: &TenantId,
        filter: &AccessionFilter,
    ) -> Result<u64, Denial> {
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

    async fn get_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<AccessionEntry>, Denial> {
        Ok(self.by_tenant.get(&tenant.to_string()).and_then(|entries| {
            entries
                .iter()
                .find(|entry| entry.public_id == public_id)
                .cloned()
        }))
    }

    async fn get_by_accession_number(
        &self,
        tenant: &TenantId,
        number: &AccessionNumber,
    ) -> Result<Option<AccessionEntry>, Denial> {
        Ok(self.by_tenant.get(&tenant.to_string()).and_then(|entries| {
            entries
                .iter()
                .find(|entry| &entry.accession_number == number)
                .cloned()
        }))
    }

    async fn distinct_filter_values(&self, tenant: &TenantId) -> Result<FilterValues, Denial> {
        let mut values = FilterValues::default();
        if let Some(entries) = self.by_tenant.get(&tenant.to_string()) {
            for entry in entries {
                push_distinct(&mut values.genus, entry.genus.clone());
                push_distinct(&mut values.species, entry.species.clone());
                if let Some(origin) = entry.origin_country.clone() {
                    push_distinct(&mut values.origins, origin);
                }
                if let Some(institute) = entry.institute_code.clone() {
                    push_distinct(&mut values.institutes, institute);
                }
            }
        }
        values.genus.sort();
        values.species.sort();
        values.origins.sort();
        values.institutes.sort();
        Ok(values)
    }
}

fn push_distinct(into: &mut Vec<String>, value: String) {
    if !into.iter().any(|existing| existing == &value) {
        into.push(value);
    }
}

/// Replay returns the existing accession when the passport matches; a reused
/// key with a different passport is `IdempotencyConflict`. Both branches
/// leave the store unchanged. Callers only reach this path with a matching
/// key; accession-number collisions under a fresh key are rejected as
/// `InvalidInput` before this point.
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
