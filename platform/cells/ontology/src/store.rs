//! Cell-owned store surface.
//!
//! The trait is the database boundary. `MemoryStore` exists so the cell logic
//! and denial suite can run without PostgreSQL. It is not a production adapter
//! and must not be promoted as one.
//!
//! Each `register_*_once` is deliberately one call: idempotency resolution,
//! the definition insert, and the audit insert must be one atomic effect. A
//! check-then-commit split would race under concurrency. The per-kind code
//! uniqueness is a second, independent database guarantee.

use std::collections::BTreeMap;

use bij_kernel::{Denial, TenantId};

use crate::types::{
    AuditRow, MethodEntry, PublicId, ScaleEntry, TermCode, TermFilter, TraitEntry, VariableEntry,
    VariableFilter,
};

/// Result of an idempotent registration attempt.
pub use bij_db::transaction::CommitOutcome;

pub trait OntologyStore {
    fn register_trait_once(
        &mut self,
        entry: TraitEntry,
        audit: AuditRow,
    ) -> impl std::future::Future<Output = Result<CommitOutcome<TraitEntry>, Denial>> + Send;

    fn register_scale_once(
        &mut self,
        entry: ScaleEntry,
        audit: AuditRow,
    ) -> impl std::future::Future<Output = Result<CommitOutcome<ScaleEntry>, Denial>> + Send;

    fn register_method_once(
        &mut self,
        entry: MethodEntry,
        audit: AuditRow,
    ) -> impl std::future::Future<Output = Result<CommitOutcome<MethodEntry>, Denial>> + Send;

    fn register_variable_once(
        &mut self,
        entry: VariableEntry,
        audit: AuditRow,
    ) -> impl std::future::Future<Output = Result<CommitOutcome<VariableEntry>, Denial>> + Send;

    /// Existence probes for variable component refs, tenant-scoped.
    fn trait_exists(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<bool, Denial>> + Send;
    fn method_exists(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<bool, Denial>> + Send;
    fn scale_exists(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<bool, Denial>> + Send;

    /// Tenant-scoped pages ordered by code in byte/codepoint order. Both
    /// adapters define the same order so pages are stable regardless of
    /// adapter; locale collation is never used. `limit`/`offset` are applied
    /// by the store so the page stays bounded at the query.
    fn list_traits(
        &self,
        tenant: &TenantId,
        filter: &TermFilter,
        limit: u64,
        offset: u64,
    ) -> impl std::future::Future<Output = Result<Vec<TraitEntry>, Denial>> + Send;
    fn count_traits(
        &self,
        tenant: &TenantId,
        filter: &TermFilter,
    ) -> impl std::future::Future<Output = Result<u64, Denial>> + Send;
    fn get_trait_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<Option<TraitEntry>, Denial>> + Send;
    fn get_trait_by_code(
        &self,
        tenant: &TenantId,
        code: &TermCode,
    ) -> impl std::future::Future<Output = Result<Option<TraitEntry>, Denial>> + Send;

    fn list_scales(
        &self,
        tenant: &TenantId,
        filter: &TermFilter,
        limit: u64,
        offset: u64,
    ) -> impl std::future::Future<Output = Result<Vec<ScaleEntry>, Denial>> + Send;
    fn count_scales(
        &self,
        tenant: &TenantId,
        filter: &TermFilter,
    ) -> impl std::future::Future<Output = Result<u64, Denial>> + Send;
    fn get_scale_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<Option<ScaleEntry>, Denial>> + Send;
    fn get_scale_by_code(
        &self,
        tenant: &TenantId,
        code: &TermCode,
    ) -> impl std::future::Future<Output = Result<Option<ScaleEntry>, Denial>> + Send;

    fn list_methods(
        &self,
        tenant: &TenantId,
        filter: &TermFilter,
        limit: u64,
        offset: u64,
    ) -> impl std::future::Future<Output = Result<Vec<MethodEntry>, Denial>> + Send;
    fn count_methods(
        &self,
        tenant: &TenantId,
        filter: &TermFilter,
    ) -> impl std::future::Future<Output = Result<u64, Denial>> + Send;
    fn get_method_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<Option<MethodEntry>, Denial>> + Send;
    fn get_method_by_code(
        &self,
        tenant: &TenantId,
        code: &TermCode,
    ) -> impl std::future::Future<Output = Result<Option<MethodEntry>, Denial>> + Send;

    fn list_variables(
        &self,
        tenant: &TenantId,
        filter: &VariableFilter,
        limit: u64,
        offset: u64,
    ) -> impl std::future::Future<Output = Result<Vec<VariableEntry>, Denial>> + Send;
    fn count_variables(
        &self,
        tenant: &TenantId,
        filter: &VariableFilter,
    ) -> impl std::future::Future<Output = Result<u64, Denial>> + Send;
    fn get_variable_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<Option<VariableEntry>, Denial>> + Send;
    fn get_variable_by_code(
        &self,
        tenant: &TenantId,
        code: &TermCode,
    ) -> impl std::future::Future<Output = Result<Option<VariableEntry>, Denial>> + Send;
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
    traits: KindTable<TraitEntry>,
    scales: KindTable<ScaleEntry>,
    methods: KindTable<MethodEntry>,
    variables: KindTable<VariableEntry>,
    audits: Vec<AuditRow>,
}

impl MemoryStore {
    pub fn audit_count(&self) -> usize {
        self.audits.len()
    }
}

fn matches_term(code: &str, name: &str, filter: &TermFilter) -> bool {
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

/// Insert one definition or fail closed. `code_of` selects the identity for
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

impl OntologyStore for MemoryStore {
    async fn register_trait_once(
        &mut self,
        entry: TraitEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<TraitEntry>, Denial> {
        let tenant = entry.tenant_id.to_string();
        let code = entry.code.as_str().to_owned();
        let key = entry.idempotency_key.to_string();
        Insert {
            table: &mut self.traits,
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
                    && a.trait_class == b.trait_class
                    && a.description == b.description
                    && a.ontology_refs == b.ontology_refs
            },
        )
    }

    async fn register_scale_once(
        &mut self,
        entry: ScaleEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<ScaleEntry>, Denial> {
        let tenant = entry.tenant_id.to_string();
        let code = entry.code.as_str().to_owned();
        let key = entry.idempotency_key.to_string();
        Insert {
            table: &mut self.scales,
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
                    && a.datatype == b.datatype
                    && a.decimal_places == b.decimal_places
                    && a.valid_values == b.valid_values
                    && a.unit == b.unit
            },
        )
    }

    async fn register_method_once(
        &mut self,
        entry: MethodEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<MethodEntry>, Denial> {
        let tenant = entry.tenant_id.to_string();
        let code = entry.code.as_str().to_owned();
        let key = entry.idempotency_key.to_string();
        Insert {
            table: &mut self.methods,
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
                    && a.method_class == b.method_class
                    && a.description == b.description
                    && a.formula == b.formula
            },
        )
    }

    async fn register_variable_once(
        &mut self,
        entry: VariableEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<VariableEntry>, Denial> {
        let tenant = entry.tenant_id.to_string();
        let code = entry.code.as_str().to_owned();
        let key = entry.idempotency_key.to_string();
        Insert {
            table: &mut self.variables,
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
                    && a.trait_id == b.trait_id
                    && a.method_id == b.method_id
                    && a.scale_id == b.scale_id
                    && a.growth_stage == b.growth_stage
                    && a.status == b.status
            },
        )
    }

    async fn trait_exists(&self, tenant: &TenantId, public_id: PublicId) -> Result<bool, Denial> {
        Ok(self
            .traits
            .by_tenant
            .get(&tenant.to_string())
            .is_some_and(|entries| entries.iter().any(|entry| entry.public_id == public_id)))
    }

    async fn method_exists(&self, tenant: &TenantId, public_id: PublicId) -> Result<bool, Denial> {
        Ok(self
            .methods
            .by_tenant
            .get(&tenant.to_string())
            .is_some_and(|entries| entries.iter().any(|entry| entry.public_id == public_id)))
    }

    async fn scale_exists(&self, tenant: &TenantId, public_id: PublicId) -> Result<bool, Denial> {
        Ok(self
            .scales
            .by_tenant
            .get(&tenant.to_string())
            .is_some_and(|entries| entries.iter().any(|entry| entry.public_id == public_id)))
    }

    async fn list_traits(
        &self,
        tenant: &TenantId,
        filter: &TermFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<TraitEntry>, Denial> {
        Ok(self
            .traits
            .by_tenant
            .get(&tenant.to_string())
            .map(|entries| {
                let filtered: Vec<_> = entries
                    .iter()
                    .filter(|entry| matches_term(entry.code.as_str(), &entry.name, filter))
                    .cloned()
                    .collect();
                page_of(&filtered, limit, offset)
            })
            .unwrap_or_default())
    }

    async fn count_traits(&self, tenant: &TenantId, filter: &TermFilter) -> Result<u64, Denial> {
        Ok(self
            .traits
            .by_tenant
            .get(&tenant.to_string())
            .map(|entries| {
                entries
                    .iter()
                    .filter(|entry| matches_term(entry.code.as_str(), &entry.name, filter))
                    .count() as u64
            })
            .unwrap_or(0))
    }

    async fn get_trait_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<TraitEntry>, Denial> {
        Ok(self
            .traits
            .by_tenant
            .get(&tenant.to_string())
            .and_then(|entries| {
                entries
                    .iter()
                    .find(|entry| entry.public_id == public_id)
                    .cloned()
            }))
    }

    async fn get_trait_by_code(
        &self,
        tenant: &TenantId,
        code: &TermCode,
    ) -> Result<Option<TraitEntry>, Denial> {
        Ok(self
            .traits
            .by_tenant
            .get(&tenant.to_string())
            .and_then(|entries| entries.iter().find(|entry| &entry.code == code).cloned()))
    }

    async fn list_scales(
        &self,
        tenant: &TenantId,
        filter: &TermFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<ScaleEntry>, Denial> {
        Ok(self
            .scales
            .by_tenant
            .get(&tenant.to_string())
            .map(|entries| {
                let filtered: Vec<_> = entries
                    .iter()
                    .filter(|entry| matches_term(entry.code.as_str(), &entry.name, filter))
                    .cloned()
                    .collect();
                page_of(&filtered, limit, offset)
            })
            .unwrap_or_default())
    }

    async fn count_scales(&self, tenant: &TenantId, filter: &TermFilter) -> Result<u64, Denial> {
        Ok(self
            .scales
            .by_tenant
            .get(&tenant.to_string())
            .map(|entries| {
                entries
                    .iter()
                    .filter(|entry| matches_term(entry.code.as_str(), &entry.name, filter))
                    .count() as u64
            })
            .unwrap_or(0))
    }

    async fn get_scale_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<ScaleEntry>, Denial> {
        Ok(self
            .scales
            .by_tenant
            .get(&tenant.to_string())
            .and_then(|entries| {
                entries
                    .iter()
                    .find(|entry| entry.public_id == public_id)
                    .cloned()
            }))
    }

    async fn get_scale_by_code(
        &self,
        tenant: &TenantId,
        code: &TermCode,
    ) -> Result<Option<ScaleEntry>, Denial> {
        Ok(self
            .scales
            .by_tenant
            .get(&tenant.to_string())
            .and_then(|entries| entries.iter().find(|entry| &entry.code == code).cloned()))
    }

    async fn list_methods(
        &self,
        tenant: &TenantId,
        filter: &TermFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<MethodEntry>, Denial> {
        Ok(self
            .methods
            .by_tenant
            .get(&tenant.to_string())
            .map(|entries| {
                let filtered: Vec<_> = entries
                    .iter()
                    .filter(|entry| matches_term(entry.code.as_str(), &entry.name, filter))
                    .cloned()
                    .collect();
                page_of(&filtered, limit, offset)
            })
            .unwrap_or_default())
    }

    async fn count_methods(&self, tenant: &TenantId, filter: &TermFilter) -> Result<u64, Denial> {
        Ok(self
            .methods
            .by_tenant
            .get(&tenant.to_string())
            .map(|entries| {
                entries
                    .iter()
                    .filter(|entry| matches_term(entry.code.as_str(), &entry.name, filter))
                    .count() as u64
            })
            .unwrap_or(0))
    }

    async fn get_method_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<MethodEntry>, Denial> {
        Ok(self
            .methods
            .by_tenant
            .get(&tenant.to_string())
            .and_then(|entries| {
                entries
                    .iter()
                    .find(|entry| entry.public_id == public_id)
                    .cloned()
            }))
    }

    async fn get_method_by_code(
        &self,
        tenant: &TenantId,
        code: &TermCode,
    ) -> Result<Option<MethodEntry>, Denial> {
        Ok(self
            .methods
            .by_tenant
            .get(&tenant.to_string())
            .and_then(|entries| entries.iter().find(|entry| &entry.code == code).cloned()))
    }

    async fn list_variables(
        &self,
        tenant: &TenantId,
        filter: &VariableFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<VariableEntry>, Denial> {
        Ok(self
            .variables
            .by_tenant
            .get(&tenant.to_string())
            .map(|entries| {
                let filtered: Vec<_> = entries
                    .iter()
                    .filter(|entry| matches_variable(entry, filter, &self.traits, tenant))
                    .cloned()
                    .collect();
                page_of(&filtered, limit, offset)
            })
            .unwrap_or_default())
    }

    async fn count_variables(
        &self,
        tenant: &TenantId,
        filter: &VariableFilter,
    ) -> Result<u64, Denial> {
        Ok(self
            .variables
            .by_tenant
            .get(&tenant.to_string())
            .map(|entries| {
                entries
                    .iter()
                    .filter(|entry| matches_variable(entry, filter, &self.traits, tenant))
                    .count() as u64
            })
            .unwrap_or(0))
    }

    async fn get_variable_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<VariableEntry>, Denial> {
        Ok(self
            .variables
            .by_tenant
            .get(&tenant.to_string())
            .and_then(|entries| {
                entries
                    .iter()
                    .find(|entry| entry.public_id == public_id)
                    .cloned()
            }))
    }

    async fn get_variable_by_code(
        &self,
        tenant: &TenantId,
        code: &TermCode,
    ) -> Result<Option<VariableEntry>, Denial> {
        Ok(self
            .variables
            .by_tenant
            .get(&tenant.to_string())
            .and_then(|entries| entries.iter().find(|entry| &entry.code == code).cloned()))
    }
}

/// Variable filter matching: prefix search on code or name, plus an optional
/// exact trait-code filter resolved against the in-tenant trait table.
fn matches_variable(
    entry: &VariableEntry,
    filter: &VariableFilter,
    traits: &KindTable<TraitEntry>,
    tenant: &TenantId,
) -> bool {
    if let Some(prefix) = filter.search.as_deref()
        && !(entry.code.as_str().starts_with(prefix) || entry.name.starts_with(prefix))
    {
        return false;
    }
    if let Some(trait_code) = filter.trait_code.as_deref() {
        let Some(rows) = traits.by_tenant.get(&tenant.to_string()) else {
            return false;
        };
        let Some(trait_row) = rows.iter().find(|row| row.code.as_str() == trait_code) else {
            return false;
        };
        if entry.trait_id != trait_row.public_id {
            return false;
        }
    }
    true
}
