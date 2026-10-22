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
    AssetEntry, AuditRow, PromotionEntry, PromotionFilter, PublicId, RecordCode, RecordFilter,
};

/// Result of an idempotent registration attempt.
pub use bij_db::transaction::CommitOutcome;

pub trait ResearchStore {
    fn register_asset_once(
        &mut self,
        entry: AssetEntry,
        audit: AuditRow,
    ) -> impl std::future::Future<Output = Result<CommitOutcome<AssetEntry>, Denial>> + Send;

    fn register_promotion_once(
        &mut self,
        entry: PromotionEntry,
        audit: AuditRow,
    ) -> impl std::future::Future<Output = Result<CommitOutcome<PromotionEntry>, Denial>> + Send;

    /// Existence probe for promotion asset refs, tenant-scoped. Only asset
    /// refs are gated: source refs live in other cells and stay opaque by
    /// invariant.
    fn asset_exists(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<bool, Denial>> + Send;

    /// Tenant-scoped pages ordered by code in byte/codepoint order. Both
    /// adapters define the same order so pages are stable regardless of
    /// adapter; locale collation is never used. `limit`/`offset` are applied
    /// by the store so the page stays bounded at the query.
    fn list_assets(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> impl std::future::Future<Output = Result<Vec<AssetEntry>, Denial>> + Send;
    fn count_assets(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
    ) -> impl std::future::Future<Output = Result<u64, Denial>> + Send;
    fn get_asset_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<Option<AssetEntry>, Denial>> + Send;
    fn get_asset_by_code(
        &self,
        tenant: &TenantId,
        code: &RecordCode,
    ) -> impl std::future::Future<Output = Result<Option<AssetEntry>, Denial>> + Send;

    fn list_promotions(
        &self,
        tenant: &TenantId,
        filter: &PromotionFilter,
        limit: u64,
        offset: u64,
    ) -> impl std::future::Future<Output = Result<Vec<PromotionEntry>, Denial>> + Send;
    fn count_promotions(
        &self,
        tenant: &TenantId,
        filter: &PromotionFilter,
    ) -> impl std::future::Future<Output = Result<u64, Denial>> + Send;
    fn get_promotion_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> impl std::future::Future<Output = Result<Option<PromotionEntry>, Denial>> + Send;
    fn get_promotion_by_code(
        &self,
        tenant: &TenantId,
        code: &RecordCode,
    ) -> impl std::future::Future<Output = Result<Option<PromotionEntry>, Denial>> + Send;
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
    assets: KindTable<AssetEntry>,
    promotions: KindTable<PromotionEntry>,
    audits: Vec<AuditRow>,
}

impl MemoryStore {
    pub fn audit_count(&self) -> usize {
        self.audits.len()
    }
}

fn matches_record(code: &str, title: &str, filter: &RecordFilter) -> bool {
    match filter.search.as_deref() {
        None => true,
        Some(prefix) => code.starts_with(prefix) || title.starts_with(prefix),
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

impl ResearchStore for MemoryStore {
    async fn register_asset_once(
        &mut self,
        entry: AssetEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<AssetEntry>, Denial> {
        let tenant = entry.tenant_id.to_string();
        let code = entry.code.as_str().to_owned();
        let key = entry.idempotency_key.to_string();
        Insert {
            table: &mut self.assets,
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
                    && a.title == b.title
                    && a.description == b.description
                    && a.asset_kind == b.asset_kind
                    && a.license == b.license
                    && a.access == b.access
                    && a.creators == b.creators
                    && a.keywords == b.keywords
                    && a.version == b.version
                    && a.data_standard == b.data_standard
                    && a.source_refs == b.source_refs
            },
        )
    }

    async fn register_promotion_once(
        &mut self,
        entry: PromotionEntry,
        audit: AuditRow,
    ) -> Result<CommitOutcome<PromotionEntry>, Denial> {
        let tenant = entry.tenant_id.to_string();
        let code = entry.code.as_str().to_owned();
        let key = entry.idempotency_key.to_string();
        Insert {
            table: &mut self.promotions,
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
                    && a.asset_ref == b.asset_ref
                    && a.decision == b.decision
                    && a.notes == b.notes
            },
        )
    }

    async fn asset_exists(&self, tenant: &TenantId, public_id: PublicId) -> Result<bool, Denial> {
        Ok(exists_in(&self.assets, tenant, public_id, |e| e.public_id))
    }

    async fn list_assets(
        &self,
        tenant: &TenantId,
        filter: &RecordFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<AssetEntry>, Denial> {
        Ok(list_matching(
            &self.assets,
            tenant,
            limit,
            offset,
            |entry| matches_record(entry.code.as_str(), &entry.title, filter),
        ))
    }

    async fn count_assets(&self, tenant: &TenantId, filter: &RecordFilter) -> Result<u64, Denial> {
        Ok(count_matching(&self.assets, tenant, |entry| {
            matches_record(entry.code.as_str(), &entry.title, filter)
        }))
    }

    async fn get_asset_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<AssetEntry>, Denial> {
        Ok(get_by_id(&self.assets, tenant, public_id, |e| e.public_id))
    }

    async fn get_asset_by_code(
        &self,
        tenant: &TenantId,
        code: &RecordCode,
    ) -> Result<Option<AssetEntry>, Denial> {
        Ok(get_by_code(&self.assets, tenant, code, |e| e.code.as_str()))
    }

    async fn list_promotions(
        &self,
        tenant: &TenantId,
        filter: &PromotionFilter,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<PromotionEntry>, Denial> {
        Ok(list_matching(
            &self.promotions,
            tenant,
            limit,
            offset,
            |entry| matches_promotion(entry, filter, &self.assets, tenant),
        ))
    }

    async fn count_promotions(
        &self,
        tenant: &TenantId,
        filter: &PromotionFilter,
    ) -> Result<u64, Denial> {
        Ok(count_matching(&self.promotions, tenant, |entry| {
            matches_promotion(entry, filter, &self.assets, tenant)
        }))
    }

    async fn get_promotion_by_public_id(
        &self,
        tenant: &TenantId,
        public_id: PublicId,
    ) -> Result<Option<PromotionEntry>, Denial> {
        Ok(get_by_id(&self.promotions, tenant, public_id, |e| {
            e.public_id
        }))
    }

    async fn get_promotion_by_code(
        &self,
        tenant: &TenantId,
        code: &RecordCode,
    ) -> Result<Option<PromotionEntry>, Denial> {
        Ok(get_by_code(&self.promotions, tenant, code, |e| {
            e.code.as_str()
        }))
    }
}

/// Promotion filter matching: prefix search on code or name, plus an
/// optional exact asset-code filter resolved against the in-tenant asset
/// table.
fn matches_promotion(
    entry: &PromotionEntry,
    filter: &PromotionFilter,
    assets: &KindTable<AssetEntry>,
    tenant: &TenantId,
) -> bool {
    if let Some(prefix) = filter.search.as_deref()
        && !(entry.code.as_str().starts_with(prefix) || entry.name.starts_with(prefix))
    {
        return false;
    }
    if let Some(asset_code) = filter.asset_code.as_deref() {
        let Some(rows) = assets.by_tenant.get(&tenant.to_string()) else {
            return false;
        };
        let Some(asset_row) = rows.iter().find(|row| row.code.as_str() == asset_code) else {
            return false;
        };
        if entry.asset_ref != asset_row.public_id {
            return false;
        }
    }
    true
}
