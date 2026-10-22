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
    AuditRow, CrossEntry, CrossFilter, PlannedCrossEntry, ProgenyEntry, ProjectEntry, PublicId,
    RecordCode, RecordFilter, SelectionEntry,
};

/// Result of an idempotent registration attempt.
pub use bij_db::transaction::CommitOutcome;

pub trait BreedingStore {
    fn register_project_once(
        &mut self,
        entry: ProjectEntry,
        audit: AuditRow,
    ) -> impl std::future::Future<Output = Result<CommitOutcome<ProjectEntry>, Denial>> + Send;

    fn register_planned_cross_once(
        &mut self,
        entry: PlannedCrossEntry,
        audit: AuditRow,
    ) -> impl std::future::Future<Output = Result<CommitOutcome<PlannedCrossEntry>, Denial>> + Send;

    fn register_cross_once(
        &mut self,
        entry: CrossEntry,
        audit: AuditRow,
    ) -> impl std::future::Future<Output = Result<CommitOutcome<CrossEntry>, Denial>> + Send;

    fn register_selection_once(
        &mut self,
        entry: SelectionEntry,
        audit: AuditRow,
    ) -> impl std::future::Future<Output = Result<CommitOutcome<SelectionEntry>, Denial>> + Send;

    fn register_progeny_once(
        &mut self,
        entry: ProgenyEntry,
        audit: AuditRow,
    ) -> impl std::future::Future<Output = Result<CommitOutcome<ProgenyEntry>, Denial>> + Send;

    /// Existence probes for in-tenant refs, tenant-scoped. Project,
    /// planned-cross, and actual-cross refs are gated: parent, subject,
    /// trial, and individual refs live in other cells and stay opaque by
    /// invariant.
    fn project_exists(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<bool, Denial>> + Send;
    fn planned_cross_exists(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<bool, Denial>> + Send;
    fn cross_exists(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<bool, Denial>> + Send;

    /// Tenant-scoped pages ordered by code in byte/codepoint order. Both
    /// adapters define the same order so pages are stable regardless of
    /// adapter; locale collation is never used. `limit`/`offset` are applied
    /// by the store so the page stays bounded at the query.
    fn list_projects(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> impl std::future::Future<Output = Result<Vec<ProjectEntry>, Denial>> + Send;
    fn count_projects(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
    ) -> impl std::future::Future<Output = Result<u64, Denial>> + Send;
    fn get_project_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<Option<ProjectEntry>, Denial>> + Send;
    fn get_project_by_code(
        &self,
        tenant: &TenantId,
        code: &RecordCode,
    ) -> impl std::future::Future<Output = Result<Option<ProjectEntry>, Denial>> + Send;

    fn list_planned_crosses(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> impl std::future::Future<Output = Result<Vec<PlannedCrossEntry>, Denial>> + Send;
    fn count_planned_crosses(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
    ) -> impl std::future::Future<Output = Result<u64, Denial>> + Send;
    fn get_planned_cross_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<Option<PlannedCrossEntry>, Denial>> + Send;
    fn get_planned_cross_by_code(
        &self,
        tenant: &TenantId,
        code: &RecordCode,
    ) -> impl std::future::Future<Output = Result<Option<PlannedCrossEntry>, Denial>> + Send;

    fn list_crosses(
        &self,
        tenant: &TenantId,
        filter: &CrossFilter,
        limit: u64,
        offset: u64,
    ) -> impl std::future::Future<Output = Result<Vec<CrossEntry>, Denial>> + Send;
    fn count_crosses(
        &self,
        tenant: &TenantId,
        filter: &CrossFilter,
    ) -> impl std::future::Future<Output = Result<u64, Denial>> + Send;
    fn get_cross_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<Option<CrossEntry>, Denial>> + Send;
    fn get_cross_by_code(
        &self,
        tenant: &TenantId,
        code: &RecordCode,
    ) -> impl std::future::Future<Output = Result<Option<CrossEntry>, Denial>> + Send;

    fn list_selections(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> impl std::future::Future<Output = Result<Vec<SelectionEntry>, Denial>> + Send;
    fn count_selections(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
    ) -> impl std::future::Future<Output = Result<u64, Denial>> + Send;
    fn get_selection_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<Option<SelectionEntry>, Denial>> + Send;
    fn get_selection_by_code(
        &self,
        tenant: &TenantId,
        code: &RecordCode,
    ) -> impl std::future::Future<Output = Result<Option<SelectionEntry>, Denial>> + Send;

    /// Progeny row for one offspring individual, tenant-scoped. At most one
    /// row names an individual (the store enforces the per-tenant
    /// individual uniqueness fence); the resolver treats a second claim as
    /// an identity collision, never a merge.
    fn get_progeny_by_individual(
        &self,
        tenant: &TenantId,
        individual: PublicId,
    ) -> impl std::future::Future<Output = Result<Option<ProgenyEntry>, Denial>> + Send;
}

/// One entity table in memory: idempotency map plus tenant rows kept sorted
/// by code. The four kinds share the shape but never share a map — code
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
    projects: KindTable<ProjectEntry>,
    planned_crosses: KindTable<PlannedCrossEntry>,
    crosses: KindTable<CrossEntry>,
    selections: KindTable<SelectionEntry>,
    progeny: KindTable<ProgenyEntry>,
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

/// Selection match: the shared prefix search plus an exact opaque
/// subject-ref match on the stored string. No parsing, no resolution: a
/// malformed subject simply matches nothing.
fn matches_selection(entry: &SelectionEntry, filter: &RecordFilter) -> bool {
    if !matches_record(entry.code.as_str(), &entry.name, filter) {
        return false;
    }
    match filter.subject_ref.as_deref() {
        None => true,
        Some(subject) => entry.subject_ref.to_string() == subject,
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

impl BreedingStore for MemoryStore {
    async fn register_project_once(
        &mut self,
        entry: ProjectEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<ProjectEntry>, Denial> {
        let tenant = entry.tenant_id.to_string();
        let code = entry.code.as_str().to_owned();
        let key = entry.idempotency_key.to_string();
        Insert {
            table: &mut self.projects,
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
                    && a.description == b.description
                    && a.crossing_year == b.crossing_year
            },
        )
    }

    async fn register_planned_cross_once(
        &mut self,
        entry: PlannedCrossEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<PlannedCrossEntry>, Denial> {
        let tenant = entry.tenant_id.to_string();
        let code = entry.code.as_str().to_owned();
        let key = entry.idempotency_key.to_string();
        Insert {
            table: &mut self.planned_crosses,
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
                    && a.project_ref == b.project_ref
                    && a.female_parent == b.female_parent
                    && a.male_parent == b.male_parent
                    && a.crossing_method == b.crossing_method
            },
        )
    }

    async fn register_cross_once(
        &mut self,
        entry: CrossEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<CrossEntry>, Denial> {
        let tenant = entry.tenant_id.to_string();
        let code = entry.code.as_str().to_owned();
        let key = entry.idempotency_key.to_string();
        Insert {
            table: &mut self.crosses,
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
                    && a.project_ref == b.project_ref
                    && a.planned_cross_ref == b.planned_cross_ref
                    && a.female_parent == b.female_parent
                    && a.male_parent == b.male_parent
                    && a.cross_type == b.cross_type
                    && a.generation == b.generation
            },
        )
    }

    async fn register_selection_once(
        &mut self,
        entry: SelectionEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<SelectionEntry>, Denial> {
        let tenant = entry.tenant_id.to_string();
        let code = entry.code.as_str().to_owned();
        let key = entry.idempotency_key.to_string();
        Insert {
            table: &mut self.selections,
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
                    && a.subject_ref == b.subject_ref
                    && a.decision == b.decision
                    && a.trial_ref == b.trial_ref
                    && a.notes == b.notes
            },
        )
    }

    async fn register_progeny_once(
        &mut self,
        entry: ProgenyEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<ProgenyEntry>, Denial> {
        // One offspring names exactly one producing cross: a second claim
        // under a different key is an identity collision (mirrors the
        // database uniqueness fence). Same-key resubmits fall through to
        // the standard replay/conflict path below.
        let tenant = entry.tenant_id.to_string();
        let clash = self
            .progeny
            .by_tenant
            .get(&tenant)
            .and_then(|entries| {
                entries
                    .iter()
                    .find(|other| other.individual_ref == entry.individual_ref)
            })
            .is_some_and(|other| {
                other.idempotency_key.to_string() != entry.idempotency_key.to_string()
            });
        if clash {
            return Err(Denial::InvalidInput);
        }
        let code = entry.code.as_str().to_owned();
        let key = entry.idempotency_key.to_string();
        Insert {
            table: &mut self.progeny,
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
                    && a.cross_ref == b.cross_ref
                    && a.individual_ref == b.individual_ref
            },
        )
    }

    async fn project_exists(&self, tenant: &TenantId, public_id: PublicId) -> Result<bool, Denial> {
        Ok(exists_in(&self.projects, tenant, public_id, |e| {
            e.public_id
        }))
    }

    async fn planned_cross_exists(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<bool, Denial> {
        Ok(exists_in(&self.planned_crosses, tenant, public_id, |e| {
            e.public_id
        }))
    }

    async fn cross_exists(&self, tenant: &TenantId, public_id: PublicId) -> Result<bool, Denial> {
        Ok(exists_in(&self.crosses, tenant, public_id, |e| e.public_id))
    }

    async fn list_projects(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<ProjectEntry>, Denial> {
        Ok(list_matching(
            &self.projects,
            tenant,
            limit,
            offset,
            |entry| matches_record(entry.code.as_str(), &entry.name, filter),
        ))
    }

    async fn count_projects(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
    ) -> Result<u64, Denial> {
        Ok(count_matching(&self.projects, tenant, |entry| {
            matches_record(entry.code.as_str(), &entry.name, filter)
        }))
    }

    async fn get_project_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<ProjectEntry>, Denial> {
        Ok(get_by_id(&self.projects, tenant, public_id, |e| {
            e.public_id
        }))
    }

    async fn get_project_by_code(
        &self,
        tenant: &TenantId,
        code: &RecordCode,
    ) -> Result<Option<ProjectEntry>, Denial> {
        Ok(get_by_code(&self.projects, tenant, code, |e| {
            e.code.as_str()
        }))
    }

    async fn list_planned_crosses(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<PlannedCrossEntry>, Denial> {
        Ok(list_matching(
            &self.planned_crosses,
            tenant,
            limit,
            offset,
            |entry| matches_record(entry.code.as_str(), &entry.name, filter),
        ))
    }

    async fn count_planned_crosses(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
    ) -> Result<u64, Denial> {
        Ok(count_matching(&self.planned_crosses, tenant, |entry| {
            matches_record(entry.code.as_str(), &entry.name, filter)
        }))
    }

    async fn get_planned_cross_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<PlannedCrossEntry>, Denial> {
        Ok(get_by_id(&self.planned_crosses, tenant, public_id, |e| {
            e.public_id
        }))
    }

    async fn get_planned_cross_by_code(
        &self,
        tenant: &TenantId,
        code: &RecordCode,
    ) -> Result<Option<PlannedCrossEntry>, Denial> {
        Ok(get_by_code(&self.planned_crosses, tenant, code, |e| {
            e.code.as_str()
        }))
    }

    async fn list_crosses(
        &self,
        tenant: &TenantId,
        filter: &CrossFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<CrossEntry>, Denial> {
        Ok(list_matching(
            &self.crosses,
            tenant,
            limit,
            offset,
            |entry| matches_cross(entry, filter, &self.projects, tenant),
        ))
    }

    async fn count_crosses(&self, tenant: &TenantId, filter: &CrossFilter) -> Result<u64, Denial> {
        Ok(count_matching(&self.crosses, tenant, |entry| {
            matches_cross(entry, filter, &self.projects, tenant)
        }))
    }

    async fn get_cross_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<CrossEntry>, Denial> {
        Ok(get_by_id(&self.crosses, tenant, public_id, |e| e.public_id))
    }

    async fn get_cross_by_code(
        &self,
        tenant: &TenantId,
        code: &RecordCode,
    ) -> Result<Option<CrossEntry>, Denial> {
        Ok(get_by_code(&self.crosses, tenant, code, |e| {
            e.code.as_str()
        }))
    }

    async fn list_selections(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<SelectionEntry>, Denial> {
        Ok(list_matching(
            &self.selections,
            tenant,
            limit,
            offset,
            |entry| matches_selection(entry, filter),
        ))
    }

    async fn count_selections(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
    ) -> Result<u64, Denial> {
        Ok(count_matching(&self.selections, tenant, |entry| {
            matches_selection(entry, filter)
        }))
    }

    async fn get_selection_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<SelectionEntry>, Denial> {
        Ok(get_by_id(&self.selections, tenant, public_id, |e| {
            e.public_id
        }))
    }

    async fn get_selection_by_code(
        &self,
        tenant: &TenantId,
        code: &RecordCode,
    ) -> Result<Option<SelectionEntry>, Denial> {
        Ok(get_by_code(&self.selections, tenant, code, |e| {
            e.code.as_str()
        }))
    }

    async fn get_progeny_by_individual(
        &self,
        tenant: &TenantId,
        individual: PublicId,
    ) -> Result<Option<ProgenyEntry>, Denial> {
        Ok(self
            .progeny
            .by_tenant
            .get(&tenant.to_string())
            .and_then(|entries| {
                entries
                    .iter()
                    .find(|entry| entry.individual_ref == individual)
                    .cloned()
            }))
    }
}

/// Cross filter matching: prefix search on code or name, plus an optional
/// exact project-code filter resolved against the in-tenant project table.
fn matches_cross(
    entry: &CrossEntry,
    filter: &CrossFilter,
    projects: &KindTable<ProjectEntry>,
    tenant: &TenantId,
) -> bool {
    if let Some(prefix) = filter.search.as_deref()
        && !(entry.code.as_str().starts_with(prefix) || entry.name.starts_with(prefix))
    {
        return false;
    }
    if let Some(project_code) = filter.project_code.as_deref() {
        let Some(rows) = projects.by_tenant.get(&tenant.to_string()) else {
            return false;
        };
        let Some(project_row) = rows.iter().find(|row| row.code.as_str() == project_code) else {
            return false;
        };
        if entry.project_ref != project_row.public_id {
            return false;
        }
    }
    true
}
