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
    AuditRow, LocationEntry, ProgramEntry, PublicId, RecordFilter, SeasonEntry, StudyEntry,
    StudyFilter, TrialCode, TrialEntry,
};

/// Result of an idempotent registration attempt.
pub use bij_db::transaction::CommitOutcome;

pub trait TrialStore {
    fn register_program_once(
        &mut self,
        entry: ProgramEntry,
        audit: AuditRow,
    ) -> impl std::future::Future<Output = Result<CommitOutcome<ProgramEntry>, Denial>> + Send;

    fn register_location_once(
        &mut self,
        entry: LocationEntry,
        audit: AuditRow,
    ) -> impl std::future::Future<Output = Result<CommitOutcome<LocationEntry>, Denial>> + Send;

    fn register_season_once(
        &mut self,
        entry: SeasonEntry,
        audit: AuditRow,
    ) -> impl std::future::Future<Output = Result<CommitOutcome<SeasonEntry>, Denial>> + Send;

    fn register_trial_once(
        &mut self,
        entry: TrialEntry,
        audit: AuditRow,
    ) -> impl std::future::Future<Output = Result<CommitOutcome<TrialEntry>, Denial>> + Send;

    fn register_study_once(
        &mut self,
        entry: StudyEntry,
        audit: AuditRow,
    ) -> impl std::future::Future<Output = Result<CommitOutcome<StudyEntry>, Denial>> + Send;

    /// Existence probes for trial and study component refs, tenant-scoped.
    fn program_exists(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<bool, Denial>> + Send;
    fn trial_exists(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<bool, Denial>> + Send;
    fn location_exists(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<bool, Denial>> + Send;
    fn season_exists(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<bool, Denial>> + Send;

    /// Tenant-scoped pages ordered by code in byte/codepoint order. Both
    /// adapters define the same order so pages are stable regardless of
    /// adapter; locale collation is never used. `limit`/`offset` are applied
    /// by the store so the page stays bounded at the query.
    fn list_programs(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> impl std::future::Future<Output = Result<Vec<ProgramEntry>, Denial>> + Send;
    fn count_programs(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
    ) -> impl std::future::Future<Output = Result<u64, Denial>> + Send;
    fn get_program_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<Option<ProgramEntry>, Denial>> + Send;
    fn get_program_by_code(
        &self,
        tenant: &TenantId,
        code: &TrialCode,
    ) -> impl std::future::Future<Output = Result<Option<ProgramEntry>, Denial>> + Send;

    fn list_locations(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> impl std::future::Future<Output = Result<Vec<LocationEntry>, Denial>> + Send;
    fn count_locations(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
    ) -> impl std::future::Future<Output = Result<u64, Denial>> + Send;
    fn get_location_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<Option<LocationEntry>, Denial>> + Send;
    fn get_location_by_code(
        &self,
        tenant: &TenantId,
        code: &TrialCode,
    ) -> impl std::future::Future<Output = Result<Option<LocationEntry>, Denial>> + Send;

    fn list_seasons(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> impl std::future::Future<Output = Result<Vec<SeasonEntry>, Denial>> + Send;
    fn count_seasons(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
    ) -> impl std::future::Future<Output = Result<u64, Denial>> + Send;
    fn get_season_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<Option<SeasonEntry>, Denial>> + Send;
    fn get_season_by_code(
        &self,
        tenant: &TenantId,
        code: &TrialCode,
    ) -> impl std::future::Future<Output = Result<Option<SeasonEntry>, Denial>> + Send;

    fn list_trials(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> impl std::future::Future<Output = Result<Vec<TrialEntry>, Denial>> + Send;
    fn count_trials(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
    ) -> impl std::future::Future<Output = Result<u64, Denial>> + Send;
    fn get_trial_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<Option<TrialEntry>, Denial>> + Send;
    fn get_trial_by_code(
        &self,
        tenant: &TenantId,
        code: &TrialCode,
    ) -> impl std::future::Future<Output = Result<Option<TrialEntry>, Denial>> + Send;

    fn list_studies(
        &self,
        tenant: &TenantId,
        filter: &StudyFilter,
        limit: u64,
        offset: u64,
    ) -> impl std::future::Future<Output = Result<Vec<StudyEntry>, Denial>> + Send;
    fn count_studies(
        &self,
        tenant: &TenantId,
        filter: &StudyFilter,
    ) -> impl std::future::Future<Output = Result<u64, Denial>> + Send;
    fn get_study_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<Option<StudyEntry>, Denial>> + Send;
    fn get_study_by_code(
        &self,
        tenant: &TenantId,
        code: &TrialCode,
    ) -> impl std::future::Future<Output = Result<Option<StudyEntry>, Denial>> + Send;
}

/// One entity table in memory: idempotency map plus tenant rows kept sorted
/// by code. The five kinds share the shape but never share a map — code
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
    programs: KindTable<ProgramEntry>,
    locations: KindTable<LocationEntry>,
    seasons: KindTable<SeasonEntry>,
    trials: KindTable<TrialEntry>,
    studies: KindTable<StudyEntry>,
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
    code: &TrialCode,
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

impl TrialStore for MemoryStore {
    async fn register_program_once(
        &mut self,
        entry: ProgramEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<ProgramEntry>, Denial> {
        let tenant = entry.tenant_id.to_string();
        let code = entry.code.as_str().to_owned();
        let key = entry.idempotency_key.to_string();
        Insert {
            table: &mut self.programs,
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
                    && a.objective == b.objective
                    && a.lead_person == b.lead_person
            },
        )
    }

    async fn register_location_once(
        &mut self,
        entry: LocationEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<LocationEntry>, Denial> {
        let tenant = entry.tenant_id.to_string();
        let code = entry.code.as_str().to_owned();
        let key = entry.idempotency_key.to_string();
        Insert {
            table: &mut self.locations,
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
                    && a.location_type == b.location_type
                    && a.country_code == b.country_code
            },
        )
    }

    async fn register_season_once(
        &mut self,
        entry: SeasonEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<SeasonEntry>, Denial> {
        let tenant = entry.tenant_id.to_string();
        let code = entry.code.as_str().to_owned();
        let key = entry.idempotency_key.to_string();
        Insert {
            table: &mut self.seasons,
            audits: &mut self.audits,
            entry,
            tenant: &tenant,
            code: &code,
            key: &key,
            audit,
        }
        .run(
            |other| other.code.as_str(),
            |a, b| a.code == b.code && a.name == b.name && a.year == b.year,
        )
    }

    async fn register_trial_once(
        &mut self,
        entry: TrialEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<TrialEntry>, Denial> {
        let tenant = entry.tenant_id.to_string();
        let code = entry.code.as_str().to_owned();
        let key = entry.idempotency_key.to_string();
        Insert {
            table: &mut self.trials,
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
                    && a.program_id == b.program_id
                    && a.description == b.description
            },
        )
    }

    async fn register_study_once(
        &mut self,
        entry: StudyEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<StudyEntry>, Denial> {
        let tenant = entry.tenant_id.to_string();
        let code = entry.code.as_str().to_owned();
        let key = entry.idempotency_key.to_string();
        Insert {
            table: &mut self.studies,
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
                    && a.trial_id == b.trial_id
                    && a.location_id == b.location_id
                    && a.season_id == b.season_id
                    && a.study_type == b.study_type
                    && a.description == b.description
                    && a.layout_refs == b.layout_refs
            },
        )
    }

    async fn program_exists(&self, tenant: &TenantId, public_id: PublicId) -> Result<bool, Denial> {
        Ok(exists_in(&self.programs, tenant, public_id, |e| {
            e.public_id
        }))
    }

    async fn trial_exists(&self, tenant: &TenantId, public_id: PublicId) -> Result<bool, Denial> {
        Ok(exists_in(&self.trials, tenant, public_id, |e| e.public_id))
    }

    async fn location_exists(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<bool, Denial> {
        Ok(exists_in(&self.locations, tenant, public_id, |e| {
            e.public_id
        }))
    }

    async fn season_exists(&self, tenant: &TenantId, public_id: PublicId) -> Result<bool, Denial> {
        Ok(exists_in(&self.seasons, tenant, public_id, |e| e.public_id))
    }

    async fn list_programs(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<ProgramEntry>, Denial> {
        Ok(list_matching(
            &self.programs,
            tenant,
            limit,
            offset,
            |entry| matches_record(entry.code.as_str(), &entry.name, filter),
        ))
    }

    async fn count_programs(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
    ) -> Result<u64, Denial> {
        Ok(count_matching(&self.programs, tenant, |entry| {
            matches_record(entry.code.as_str(), &entry.name, filter)
        }))
    }

    async fn get_program_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<ProgramEntry>, Denial> {
        Ok(get_by_id(&self.programs, tenant, public_id, |e| {
            e.public_id
        }))
    }

    async fn get_program_by_code(
        &self,
        tenant: &TenantId,
        code: &TrialCode,
    ) -> Result<Option<ProgramEntry>, Denial> {
        Ok(get_by_code(&self.programs, tenant, code, |e| {
            e.code.as_str()
        }))
    }

    async fn list_locations(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<LocationEntry>, Denial> {
        Ok(list_matching(
            &self.locations,
            tenant,
            limit,
            offset,
            |entry| matches_record(entry.code.as_str(), &entry.name, filter),
        ))
    }

    async fn count_locations(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
    ) -> Result<u64, Denial> {
        Ok(count_matching(&self.locations, tenant, |entry| {
            matches_record(entry.code.as_str(), &entry.name, filter)
        }))
    }

    async fn get_location_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<LocationEntry>, Denial> {
        Ok(get_by_id(&self.locations, tenant, public_id, |e| {
            e.public_id
        }))
    }

    async fn get_location_by_code(
        &self,
        tenant: &TenantId,
        code: &TrialCode,
    ) -> Result<Option<LocationEntry>, Denial> {
        Ok(get_by_code(&self.locations, tenant, code, |e| {
            e.code.as_str()
        }))
    }

    async fn list_seasons(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<SeasonEntry>, Denial> {
        Ok(list_matching(
            &self.seasons,
            tenant,
            limit,
            offset,
            |entry| matches_record(entry.code.as_str(), &entry.name, filter),
        ))
    }

    async fn count_seasons(&self, tenant: &TenantId, filter: &RecordFilter) -> Result<u64, Denial> {
        Ok(count_matching(&self.seasons, tenant, |entry| {
            matches_record(entry.code.as_str(), &entry.name, filter)
        }))
    }

    async fn get_season_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<SeasonEntry>, Denial> {
        Ok(get_by_id(&self.seasons, tenant, public_id, |e| e.public_id))
    }

    async fn get_season_by_code(
        &self,
        tenant: &TenantId,
        code: &TrialCode,
    ) -> Result<Option<SeasonEntry>, Denial> {
        Ok(get_by_code(&self.seasons, tenant, code, |e| {
            e.code.as_str()
        }))
    }

    async fn list_trials(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<TrialEntry>, Denial> {
        Ok(list_matching(
            &self.trials,
            tenant,
            limit,
            offset,
            |entry| matches_record(entry.code.as_str(), &entry.name, filter),
        ))
    }

    async fn count_trials(&self, tenant: &TenantId, filter: &RecordFilter) -> Result<u64, Denial> {
        Ok(count_matching(&self.trials, tenant, |entry| {
            matches_record(entry.code.as_str(), &entry.name, filter)
        }))
    }

    async fn get_trial_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<TrialEntry>, Denial> {
        Ok(get_by_id(&self.trials, tenant, public_id, |e| e.public_id))
    }

    async fn get_trial_by_code(
        &self,
        tenant: &TenantId,
        code: &TrialCode,
    ) -> Result<Option<TrialEntry>, Denial> {
        Ok(get_by_code(&self.trials, tenant, code, |e| e.code.as_str()))
    }

    async fn list_studies(
        &self,
        tenant: &TenantId,
        filter: &StudyFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<StudyEntry>, Denial> {
        Ok(list_matching(
            &self.studies,
            tenant,
            limit,
            offset,
            |entry| matches_study(entry, filter, &self.trials, tenant),
        ))
    }

    async fn count_studies(&self, tenant: &TenantId, filter: &StudyFilter) -> Result<u64, Denial> {
        Ok(count_matching(&self.studies, tenant, |entry| {
            matches_study(entry, filter, &self.trials, tenant)
        }))
    }

    async fn get_study_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<StudyEntry>, Denial> {
        Ok(get_by_id(&self.studies, tenant, public_id, |e| e.public_id))
    }

    async fn get_study_by_code(
        &self,
        tenant: &TenantId,
        code: &TrialCode,
    ) -> Result<Option<StudyEntry>, Denial> {
        Ok(get_by_code(&self.studies, tenant, code, |e| {
            e.code.as_str()
        }))
    }
}

/// Study filter matching: prefix search on code or name, plus an optional
/// exact trial-code filter resolved against the in-tenant trial table.
fn matches_study(
    entry: &StudyEntry,
    filter: &StudyFilter,
    trials: &KindTable<TrialEntry>,
    tenant: &TenantId,
) -> bool {
    if let Some(prefix) = filter.search.as_deref()
        && !(entry.code.as_str().starts_with(prefix) || entry.name.starts_with(prefix))
    {
        return false;
    }
    if let Some(trial_code) = filter.trial_code.as_deref() {
        let Some(rows) = trials.by_tenant.get(&tenant.to_string()) else {
            return false;
        };
        let Some(trial_row) = rows.iter().find(|row| row.code.as_str() == trial_code) else {
            return false;
        };
        if entry.trial_id != trial_row.public_id {
            return false;
        }
    }
    true
}
