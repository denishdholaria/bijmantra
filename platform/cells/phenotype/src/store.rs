//! Cell-owned store surface.
//!
//! The trait is the database boundary. `MemoryStore` exists so the cell logic
//! and denial suite can run without PostgreSQL. It is not a production adapter
//! and must not be promoted as one.
//!
//! Each `register_*_once` is deliberately one call: idempotency resolution,
//! the record insert, and the audit insert must be one atomic effect. A
//! check-then-commit split would race under concurrency. The per-kind code
//! uniqueness is a second, independent database guarantee.

use std::collections::BTreeMap;

use bij_kernel::{Denial, TenantId};

use crate::types::{
    AuditRow, ObservationEntry, ObservationFilter, PublicId, RecordCode, RecordFilter, UnitEntry,
};

/// Result of an idempotent registration attempt.
pub use bij_db::transaction::CommitOutcome;

pub trait PhenotypeStore {
    fn register_unit_once(
        &mut self,
        entry: UnitEntry,
        audit: AuditRow,
    ) -> impl std::future::Future<Output = Result<CommitOutcome<UnitEntry>, Denial>> + Send;

    fn register_observation_once(
        &mut self,
        entry: ObservationEntry,
        audit: AuditRow,
    ) -> impl std::future::Future<Output = Result<CommitOutcome<ObservationEntry>, Denial>> + Send;

    /// Existence probe for observation unit refs, tenant-scoped. Only units
    /// are gated: variable, germplasm, and study refs live in other cells
    /// and stay opaque by invariant.
    fn unit_exists(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<bool, Denial>> + Send;

    /// Tenant-scoped pages ordered by code in byte/codepoint order. Both
    /// adapters define the same order so pages are stable regardless of
    /// adapter; locale collation is never used. `limit`/`offset` are applied
    /// by the store so the page stays bounded at the query.
    fn list_units(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> impl std::future::Future<Output = Result<Vec<UnitEntry>, Denial>> + Send;
    fn count_units(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
    ) -> impl std::future::Future<Output = Result<u64, Denial>> + Send;
    fn get_unit_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<Option<UnitEntry>, Denial>> + Send;
    fn get_unit_by_code(
        &self,
        tenant: &TenantId,
        code: &RecordCode,
    ) -> impl std::future::Future<Output = Result<Option<UnitEntry>, Denial>> + Send;

    fn list_observations(
        &self,
        tenant: &TenantId,
        filter: &ObservationFilter,
        limit: u64,
        offset: u64,
    ) -> impl std::future::Future<Output = Result<Vec<ObservationEntry>, Denial>> + Send;
    fn count_observations(
        &self,
        tenant: &TenantId,
        filter: &ObservationFilter,
    ) -> impl std::future::Future<Output = Result<u64, Denial>> + Send;
    fn get_observation_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<Option<ObservationEntry>, Denial>> + Send;
    fn get_observation_by_code(
        &self,
        tenant: &TenantId,
        code: &RecordCode,
    ) -> impl std::future::Future<Output = Result<Option<ObservationEntry>, Denial>> + Send;
}

/// One entity table in memory: idempotency map plus tenant rows kept sorted
/// by code. The two kinds share the shape but never share a map — code
/// identity is per kind.
#[derive(Debug)]
struct KindTable<T: Clone> {
    by_key: BTreeMap<(String, String), T>,
    by_tenant: BTreeMap<String, Vec<T>>,
}

impl<T: Clone> Default for KindTable<T> {
    fn default() -> Self {
        Self {
            by_key: BTreeMap::new(),
            by_tenant: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Default)]
pub struct MemoryStore {
    units: KindTable<UnitEntry>,
    observations: KindTable<ObservationEntry>,
    audits: Vec<AuditRow>,
}

impl MemoryStore {
    pub fn audit_count(&self) -> usize {
        self.audits.len()
    }
}

fn matches_record(code: &str, name: &str, filter: &RecordFilter) -> bool {
    match filter.search.as_deref() {
        None => true,
        Some(prefix) => code.starts_with(prefix) || name.starts_with(prefix),
    }
}

/// Unit-only study gate: exact match against the stored opaque study ref.
/// A present filter matches nothing when the unit carries no study ref —
/// there is no prefix heuristic and no code inference.
fn matches_study_ref(entry: &UnitEntry, filter: &RecordFilter) -> bool {
    match filter.study_ref.as_deref() {
        None => true,
        Some(wanted) => entry
            .study_ref
            .as_ref()
            .is_some_and(|held| held.to_string() == wanted),
    }
}

fn page_of<T: Clone>(entries: &[T], limit: u64, offset: u64) -> Vec<T> {
    entries
        .iter()
        .skip(offset as usize)
        .take(limit as usize)
        .cloned()
        .collect()
}

/// Insert one record or fail closed. `code_of` selects the identity for
/// ordering and collision checks, `same` compares the full payload for replay
/// resolution. A reused key with a different payload is
/// `IdempotencyConflict`; a reused code under a fresh key is `InvalidInput`
/// — replay requires the original key.
struct Insert<'a, T: Clone> {
    table: &'a mut KindTable<T>,
    audits: &'a mut Vec<AuditRow>,
    entry: T,
    tenant: &'a str,
    code: &'a str,
    key: &'a str,
    audit: AuditRow,
}

impl<T: Clone> Insert<'_, T> {
    fn run(
        self,
        code_of: impl Fn(&T) -> &str,
        same: impl Fn(&T, &T) -> bool,
    ) -> Result<CommitOutcome<T>, Denial> {
        let map_key = (self.tenant.to_owned(), self.key.to_owned());
        if let Some(existing) = self.table.by_key.get(&map_key).cloned() {
            return if same(&existing, &self.entry) {
                Ok(CommitOutcome::Replayed(existing))
            } else {
                Err(Denial::IdempotencyConflict)
            };
        }
        if self
            .table
            .by_tenant
            .get(self.tenant)
            .is_some_and(|entries| entries.iter().any(|other| code_of(other) == self.code))
        {
            return Err(Denial::InvalidInput);
        }
        self.table.by_key.insert(map_key, self.entry.clone());
        let rows = self
            .table
            .by_tenant
            .entry(self.tenant.to_owned())
            .or_default();
        rows.push(self.entry.clone());
        rows.sort_by(|a, b| code_of(a).cmp(code_of(b)));
        self.audits.push(self.audit);
        Ok(CommitOutcome::Applied(self.entry))
    }
}

fn exists_in<T: Clone>(
    table: &KindTable<T>,
    tenant: &TenantId,
    public_id: PublicId,
    id_of: impl Fn(&T) -> PublicId,
) -> bool {
    table
        .by_tenant
        .get(&tenant.to_string())
        .is_some_and(|entries| entries.iter().any(|entry| id_of(entry) == public_id))
}

fn list_matching<T: Clone>(
    table: &KindTable<T>,
    tenant: &TenantId,
    limit: u64,
    offset: u64,
    matches: impl Fn(&T) -> bool,
) -> Vec<T> {
    table
        .by_tenant
        .get(&tenant.to_string())
        .map(|entries| {
            let filtered: Vec<_> = entries.iter().filter(|e| matches(e)).cloned().collect();
            page_of(&filtered, limit, offset)
        })
        .unwrap_or_default()
}

fn count_matching<T: Clone>(
    table: &KindTable<T>,
    tenant: &TenantId,
    matches: impl Fn(&T) -> bool,
) -> u64 {
    table
        .by_tenant
        .get(&tenant.to_string())
        .map(|entries| entries.iter().filter(|e| matches(e)).count() as u64)
        .unwrap_or(0)
}

fn get_by_id<T: Clone>(
    table: &KindTable<T>,
    tenant: &TenantId,
    public_id: PublicId,
    id_of: impl Fn(&T) -> PublicId,
) -> Option<T> {
    table
        .by_tenant
        .get(&tenant.to_string())
        .and_then(|entries| {
            entries
                .iter()
                .find(|entry| id_of(entry) == public_id)
                .cloned()
        })
}

fn get_by_code<T: Clone>(
    table: &KindTable<T>,
    tenant: &TenantId,
    code: &RecordCode,
    code_of: impl Fn(&T) -> &str,
) -> Option<T> {
    table
        .by_tenant
        .get(&tenant.to_string())
        .and_then(|entries| {
            entries
                .iter()
                .find(|entry| code_of(entry) == code.as_str())
                .cloned()
        })
}

impl PhenotypeStore for MemoryStore {
    async fn register_unit_once(
        &mut self,
        entry: UnitEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<UnitEntry>, Denial> {
        let tenant = entry.tenant_id.to_string();
        let code = entry.code.as_str().to_owned();
        let key = entry.idempotency_key.to_string();
        Insert {
            table: &mut self.units,
            audits: &mut self.audits,
            entry,
            tenant: &tenant,
            code: &code,
            key: &key,
            audit,
        }
        .run(
            |other| other.code.as_str(),
            |a, b| {
                a.code == b.code
                    && a.name == b.name
                    && a.level == b.level
                    && a.germplasm_ref == b.germplasm_ref
                    && a.study_ref == b.study_ref
            },
        )
    }

    async fn register_observation_once(
        &mut self,
        entry: ObservationEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<ObservationEntry>, Denial> {
        let tenant = entry.tenant_id.to_string();
        let code = entry.code.as_str().to_owned();
        let key = entry.idempotency_key.to_string();
        Insert {
            table: &mut self.observations,
            audits: &mut self.audits,
            entry,
            tenant: &tenant,
            code: &code,
            key: &key,
            audit,
        }
        .run(
            |other| other.code.as_str(),
            |a, b| {
                a.code == b.code
                    && a.variable_ref == b.variable_ref
                    && a.unit_ref == b.unit_ref
                    && a.value == b.value
                    && a.observed_at == b.observed_at
            },
        )
    }

    async fn unit_exists(&self, tenant: &TenantId, public_id: PublicId) -> Result<bool, Denial> {
        Ok(exists_in(&self.units, tenant, public_id, |e| e.public_id))
    }

    async fn list_units(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<UnitEntry>, Denial> {
        Ok(list_matching(&self.units, tenant, limit, offset, |entry| {
            matches_record(entry.code.as_str(), &entry.name, filter)
                && matches_study_ref(entry, filter)
        }))
    }

    async fn count_units(&self, tenant: &TenantId, filter: &RecordFilter) -> Result<u64, Denial> {
        Ok(count_matching(&self.units, tenant, |entry| {
            matches_record(entry.code.as_str(), &entry.name, filter)
                && matches_study_ref(entry, filter)
        }))
    }

    async fn get_unit_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<UnitEntry>, Denial> {
        Ok(get_by_id(&self.units, tenant, public_id, |e| e.public_id))
    }

    async fn get_unit_by_code(
        &self,
        tenant: &TenantId,
        code: &RecordCode,
    ) -> Result<Option<UnitEntry>, Denial> {
        Ok(get_by_code(&self.units, tenant, code, |e| e.code.as_str()))
    }

    async fn list_observations(
        &self,
        tenant: &TenantId,
        filter: &ObservationFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<ObservationEntry>, Denial> {
        Ok(list_matching(
            &self.observations,
            tenant,
            limit,
            offset,
            |entry| matches_observation(entry, filter, &self.units, tenant),
        ))
    }

    async fn count_observations(
        &self,
        tenant: &TenantId,
        filter: &ObservationFilter,
    ) -> Result<u64, Denial> {
        Ok(count_matching(&self.observations, tenant, |entry| {
            matches_observation(entry, filter, &self.units, tenant)
        }))
    }

    async fn get_observation_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<ObservationEntry>, Denial> {
        Ok(get_by_id(&self.observations, tenant, public_id, |e| {
            e.public_id
        }))
    }

    async fn get_observation_by_code(
        &self,
        tenant: &TenantId,
        code: &RecordCode,
    ) -> Result<Option<ObservationEntry>, Denial> {
        Ok(get_by_code(&self.observations, tenant, code, |e| {
            e.code.as_str()
        }))
    }
}

/// Observation filter matching: prefix search on code, plus optional exact
/// unit-code and variable-ref filters. Unit-code filtering resolves the unit
/// in-tenant (same cell); the variable filter matches the stored opaque ref
/// directly, never resolving it.
fn matches_observation(
    entry: &ObservationEntry,
    filter: &ObservationFilter,
    units: &KindTable<UnitEntry>,
    tenant: &TenantId,
) -> bool {
    if let Some(prefix) = filter.search.as_deref()
        && !entry.code.as_str().starts_with(prefix)
    {
        return false;
    }
    if let Some(unit_code) = filter.unit_code.as_deref() {
        let Some(rows) = units.by_tenant.get(&tenant.to_string()) else {
            return false;
        };
        let Some(unit_row) = rows.iter().find(|row| row.code.as_str() == unit_code) else {
            return false;
        };
        if entry.unit_ref != unit_row.public_id {
            return false;
        }
    }
    if let Some(variable_ref) = filter.variable_ref.as_deref()
        && entry.variable_ref.to_string() != variable_ref
    {
        return false;
    }
    true
}
