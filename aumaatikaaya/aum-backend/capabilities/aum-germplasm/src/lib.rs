//! Germplasm capability: accessions, seed lots, crosses, pedigree, attributes.
//!
//! Owner: BijMantra contributors.
//!
#![warn(missing_docs)]
//!
//! Concurrency note: in-memory stores in this crate use `Arc<Mutex<...>>` (shared store handles).
//! This is a deliberate, documented exception to BRE-001 §6.1 for in-memory development stores;
//! production uses `Pg*Store` adapters with single ownership. See the engineering standard §6.1
//! and §23 for the exception record.
mod accession_import;
/// BrAPI v2 compatibility endpoints.
pub mod brapi;
/// Re-exports of germplasm domain contracts.
pub mod interface;
mod lineage;
mod passport;
/// PostgreSQL-backed store implementations.
pub mod pg;
/// REST API route handlers.
pub mod routes;
pub use pg::PgCrossingProjectStore;
pub use pg::PgGPCrossStore;
pub use pg::PgGermplasmAttributeStore;
pub use pg::PgGermplasmAttributeValueStore;
pub use pg::PgGermplasmCollectionStore;
pub use pg::PgGermplasmStore;
pub use pg::PgPedigreeStore;
pub use pg::PgPlannedCrossStore;
pub use pg::PgSeedLotStore;
pub use routes::ApiDoc;
pub use routes::routes;

use async_trait::async_trait;
use aum_contracts::accession_import::{
    AccessionImportActor, AccessionImportAttempt, AccessionImportReceipt,
};
use aum_contracts::passport::{
    EnrichmentTarget, PassportAccession, PassportActor, PassportExport, PassportFilter,
    PassportImportAttempt, PassportImportMode, PassportInput, PassportPreview, PassportReadAudit,
    PassportReadPage, PassportReceipt, PassportReview,
};
use aum_contracts::{ContractError, ProgramStore, Result};
use std::collections::HashMap;

/// Controls whether unscoped germplasm routes are mounted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnscopedAccess {
    /// Unscoped access is allowed.
    Allowed,
    /// Unscoped access is denied.
    Denied,
}
use std::sync::{Arc, Mutex};
use uuid::Uuid;

pub use aum_contracts::{
    Accession, AccessionLifecycleEvent, CrossingProject, CrossingProjectStore, GPCross,
    GPCrossStore, GermplasmAttribute, GermplasmAttributeStore, GermplasmAttributeValue,
    GermplasmAttributeValueStore, GermplasmCollection, GermplasmCollectionStore, GermplasmStore,
    Pedigree, PedigreeStore, PlannedCross, PlannedCrossStore, RegisterAccession,
    RegisterCrossingProject, RegisterGPCross, RegisterGermplasmAttribute,
    RegisterGermplasmAttributeValue, RegisterGermplasmCollection, RegisterPedigree,
    RegisterPlannedCross, RegisterSeedLot, SeedLot, SeedLotStore,
};

/// Process-local accession, passport, and import receipt storage for development and tests.
pub struct InMemoryGermplasmStore {
    inner: Arc<Mutex<HashMap<Uuid, Accession>>>,
    events: Arc<Mutex<Vec<AccessionLifecycleEvent>>>,
    passports: Mutex<HashMap<Uuid, StoredPassport>>,
    accession_attempts: Mutex<HashMap<(Uuid, Uuid), CompletedImport>>,
    passport_attempts: Mutex<HashMap<(Uuid, Uuid), CompletedImport>>,
}

struct StoredPassport {
    passport: PassportAccession,
    batch_id: Uuid,
}

struct CompletedImport {
    mode: Option<PassportImportMode>,
    actor: AccessionImportActor,
    attempt: AccessionImportAttempt,
    receipt: AccessionImportReceipt,
}
impl Default for InMemoryGermplasmStore {
    fn default() -> Self {
        Self::new()
    }
}
impl InMemoryGermplasmStore {
    /// Create an empty in-memory accession store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            events: Arc::new(Mutex::new(Vec::new())),
            passports: Mutex::new(HashMap::new()),
            accession_attempts: Mutex::new(HashMap::new()),
            passport_attempts: Mutex::new(HashMap::new()),
        }
    }
}

fn new_accession(tenant_id: Uuid, input: RegisterAccession) -> Result<Accession> {
    if input.number.trim().is_empty() {
        return Err(ContractError::Invalid("number required".into()));
    }
    Ok(Accession {
        id: Uuid::now_v7(),
        tenant_id,
        number: input.number,
        name: input.name,
        lifecycle_status: "active".into(),
        retired_at: None,
        retired_by: None,
        retirement_reason: None,
        retirement_note: None,
        superseded_by_accession_id: None,
    })
}
impl InMemoryGermplasmStore {
    fn apply_passport_import(
        &self,
        tenant_id: Uuid,
        mode: PassportImportMode,
        rows: Vec<PassportInput>,
        batch_id: Option<Uuid>,
        review: Option<&PassportReview>,
    ) -> Result<PassportPreview> {
        let mut targets = Vec::new();
        let mut accessions = self.inner.lock().unwrap();
        let mut passports = self.passports.lock().unwrap();
        let by_number: HashMap<_, _> = accessions
            .values()
            .filter(|a| a.tenant_id == tenant_id)
            .map(|a| (a.number.as_str(), a))
            .collect();
        let mut identifiers: std::collections::HashSet<_> = by_number
            .values()
            .filter_map(|a| passports.get(&a.id))
            .map(|p| p.passport.germplasm_pui.clone())
            .collect();
        let mut references: std::collections::HashSet<_> = by_number
            .values()
            .filter_map(|a| passports.get(&a.id))
            .filter_map(|p| p.passport.details.reference_key())
            .map(|(source, id)| (source.to_owned(), id.to_owned()))
            .collect();
        let mut numbers = std::collections::HashSet::new();
        let mut additions = Vec::new();
        let mut pending = Vec::new();
        for input in rows {
            let row = input.record;
            let existing = by_number.get(input.accession.number.as_str());
            if !numbers.insert(input.accession.number.clone())
                || !identifiers.insert(input.germplasm_pui.clone())
                || input.details.reference_key().is_some_and(|(source, id)| {
                    !references.insert((source.to_owned(), id.to_owned()))
                })
            {
                return Err(passport::duplicate_conflict(row));
            }
            let accession = match mode {
                PassportImportMode::Register if existing.is_none() => {
                    let accession = new_accession(tenant_id, input.accession)?;
                    additions.push(accession.clone());
                    accession
                }
                PassportImportMode::Register => return Err(passport::duplicate_conflict(row)),
                PassportImportMode::Enrich => {
                    let accession = existing
                        .copied()
                        .ok_or_else(|| passport::resolve_conflict(row))?;
                    if passport::name_conflicts(
                        accession.name.as_deref(),
                        input.accession.name.as_deref(),
                    ) {
                        return Err(passport::resolve_conflict(row));
                    }
                    if passports.contains_key(&accession.id) {
                        return Err(passport::duplicate_conflict(row));
                    }
                    targets.push(EnrichmentTarget {
                        record: row,
                        number: accession.number.clone(),
                        accession_id: accession.id,
                        name: accession.name.clone(),
                        lifecycle_status: accession.lifecycle_status.clone(),
                    });
                    accession.clone()
                }
            };
            pending.push(PassportAccession {
                accession_id: accession.id,
                number: accession.number,
                name: accession.name,
                common_crop_name: input.common_crop_name,
                germplasm_pui: input.germplasm_pui,
                details: input.details,
            });
        }
        passport::verify_targets(review, &targets)?;
        let count = pending.len();
        if let Some(batch_id) = batch_id {
            accessions.extend(additions.into_iter().map(|a| (a.id, a)));
            passports.extend(
                pending
                    .into_iter()
                    .map(|passport| (passport.accession_id, StoredPassport { passport, batch_id })),
            );
        }
        Ok(PassportPreview {
            valid: count,
            targets,
        })
    }
}

impl InMemoryGermplasmStore {
    fn register_accession_batch(
        &self,
        tenant_id: Uuid,
        inputs: Vec<RegisterAccession>,
    ) -> Result<Vec<Accession>> {
        let accessions = inputs
            .into_iter()
            .map(|input| new_accession(tenant_id, input))
            .collect::<Result<Vec<_>>>()?;
        let mut stored = self.inner.lock().unwrap();
        let mut numbers: std::collections::HashSet<&str> = stored
            .values()
            .filter(|accession| accession.tenant_id == tenant_id)
            .map(|accession| accession.number.as_str())
            .collect();
        for accession in &accessions {
            if !numbers.insert(&accession.number) {
                return Err(ContractError::Conflict(format!(
                    "Accession number {} already exists",
                    accession.number
                )));
            }
        }
        stored.extend(
            accessions
                .iter()
                .cloned()
                .map(|accession| (accession.id, accession)),
        );
        Ok(accessions)
    }

    fn import_once(
        &self,
        tenant_id: Uuid,
        mode: Option<PassportImportMode>,
        actor: AccessionImportActor,
        attempt: Option<AccessionImportAttempt>,
        commit: impl FnOnce(Uuid) -> Result<usize>,
    ) -> Result<AccessionImportReceipt> {
        let attempts = if mode.is_some() {
            &self.passport_attempts
        } else {
            &self.accession_attempts
        };
        let mut attempts = attempts.lock().expect("accession import attempt lock");
        if let Some(attempt) = &attempt
            && let Some(saved) = attempts.get(&(tenant_id, attempt.request_id))
        {
            if saved.mode != mode || saved.actor != actor || saved.attempt != *attempt {
                return Err(accession_import::import_attempt_conflict());
            }
            return Ok(saved.receipt.clone());
        }
        let batch_id = Uuid::now_v7();
        let receipt = AccessionImportReceipt {
            batch_id,
            imported: commit(batch_id)?,
        };
        if let Some(attempt) = attempt {
            attempts.insert(
                (tenant_id, attempt.request_id),
                CompletedImport {
                    mode,
                    actor,
                    attempt,
                    receipt: receipt.clone(),
                },
            );
        }
        Ok(receipt)
    }
}

#[async_trait]
impl GermplasmStore for InMemoryGermplasmStore {
    async fn register(&self, tenant_id: Uuid, input: RegisterAccession) -> Result<Accession> {
        Ok(self
            .register_accession_batch(tenant_id, vec![input])?
            .remove(0))
    }

    async fn register_batch(
        &self,
        tenant_id: Uuid,
        inputs: Vec<RegisterAccession>,
    ) -> Result<Vec<Accession>> {
        self.register_accession_batch(tenant_id, inputs)
    }

    async fn import_accession_csv(
        &self,
        tenant_id: Uuid,
        actor: AccessionImportActor,
        rows: Vec<RegisterAccession>,
        attempt: Option<AccessionImportAttempt>,
    ) -> Result<AccessionImportReceipt> {
        self.import_once(tenant_id, None, actor, attempt, |_| {
            self.register_accession_batch(tenant_id, rows)
                .map(|accessions| accessions.len())
        })
    }

    async fn import_passports(
        &self,
        tenant_id: Uuid,
        mode: PassportImportMode,
        actor: PassportActor,
        rows: Vec<PassportInput>,
        attempt: Option<PassportImportAttempt>,
    ) -> Result<PassportReceipt> {
        let (submission, review) = attempt.map(|a| (a.submission, a.review)).unzip();
        self.import_once(tenant_id, Some(mode), actor, submission, |batch_id| {
            if matches!(review, Some(PassportReview::ReplayOnly)) {
                return Err(passport::stale_review());
            }
            self.apply_passport_import(tenant_id, mode, rows, Some(batch_id), review.as_ref())
                .map(|checked| checked.valid)
        })
    }

    async fn preview_passport_import(
        &self,
        tenant_id: Uuid,
        mode: PassportImportMode,
        _actor: PassportActor,
        rows: Vec<PassportInput>,
    ) -> Result<PassportPreview> {
        self.apply_passport_import(tenant_id, mode, rows, None, None)
    }

    async fn read_passport_page(
        &self,
        tenant_id: Uuid,
        filter: PassportFilter,
        limit: usize,
        offset: usize,
        _audit: Option<PassportReadAudit>,
    ) -> Result<PassportReadPage> {
        if filter.import_batch_id.is_some() {
            return Err(ContractError::NotFound);
        }
        let accessions = self.inner.lock().unwrap();
        let passports = self.passports.lock().unwrap();
        let mut rows: Vec<_> = accessions
            .values()
            .filter(|a| a.tenant_id == tenant_id)
            .filter_map(|a| passports.get(&a.id))
            .map(|p| &p.passport)
            .filter(|row| passport::matches(row, &filter))
            .collect();
        rows.sort_unstable_by_key(|row| row.accession_id);
        Ok(PassportReadPage {
            total: rows.len(),
            rows: rows.into_iter().skip(offset).take(limit).cloned().collect(),
            receipt_id: None,
            creation: None,
        })
    }

    async fn export_passports(
        &self,
        tenant_id: Uuid,
        filter: PassportFilter,
        actor: Option<PassportActor>,
    ) -> Result<PassportExport> {
        let (total, rows) = self
            .passport_page(tenant_id, filter, accession_import::MAX_ACCESSIONS, 0)
            .await?;
        let mut export = passport::prepare_export(total, &rows)?;
        export.receipt_id = actor.map(|_| Uuid::now_v7());
        Ok(export)
    }

    async fn search_accessions(
        &self,
        tenant_id: Uuid,
        search: &str,
        import_batch_id: Option<Uuid>,
        limit: usize,
        offset: usize,
    ) -> Result<(Vec<Accession>, usize)> {
        let search = search.to_lowercase();
        let stored = self.inner.lock().unwrap();
        let batch = import_batch_id.map(|id| (id, self.passports.lock().unwrap()));
        let mut matches = stored
            .values()
            .filter(|accession| {
                accession.tenant_id == tenant_id
                    && batch.as_ref().is_none_or(|(id, passports)| {
                        passports
                            .get(&accession.id)
                            .is_some_and(|p| p.batch_id == *id)
                    })
                    && (accession.number.to_lowercase().contains(&search)
                        || accession
                            .name
                            .as_ref()
                            .is_some_and(|name| name.to_lowercase().contains(&search)))
            })
            .collect::<Vec<_>>();
        matches.sort_unstable_by_key(|accession| accession.id);
        let total = matches.len();
        Ok((
            matches
                .into_iter()
                .skip(offset)
                .take(limit)
                .cloned()
                .collect(),
            total,
        ))
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<Accession> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .filter(|a| a.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Accession>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Accession>> {
        let all: Vec<Accession> = self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|a| a.tenant_id == tenant_id)
            .cloned()
            .collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self, tenant_id: Uuid) -> Result<usize> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|a| a.tenant_id == tenant_id)
            .count())
    }
    async fn retire_accession(
        &self,
        tenant_id: Uuid,
        id: Uuid,
        reason: Option<String>,
        note: Option<String>,
        superseded_by: Option<Uuid>,
        actor_id: Option<Uuid>,
    ) -> Result<Accession> {
        // validate reason
        let reason = reason.ok_or(ContractError::Invalid("retirement reason required".into()))?;
        let reason = reason.trim().to_string();
        if ![
            "discontinued",
            "superseded",
            "duplicate",
            "incorrect_record",
            "other",
        ]
        .contains(&reason.as_str())
        {
            return Err(ContractError::Invalid("invalid retirement reason".into()));
        }
        let note = note.ok_or(ContractError::Invalid("retirement note required".into()))?;
        if note.trim().is_empty() {
            return Err(ContractError::Invalid("retirement note required".into()));
        }
        if (reason == "superseded" || reason == "duplicate") && superseded_by.is_none() {
            return Err(ContractError::Invalid(
                "replacement accession required".into(),
            ));
        }
        if let Some(sb) = superseded_by {
            if sb == id {
                return Err(ContractError::Invalid(
                    "cannot reference same accession".into(),
                ));
            }
            let sb_acc = self.inner.lock().unwrap().get(&sb).cloned();
            match sb_acc {
                Some(a) if a.tenant_id == tenant_id => {}
                _ => {
                    return Err(ContractError::Invalid(
                        "replacement accession not found for tenant".into(),
                    ));
                }
            }
        }
        let mut inner = self.inner.lock().unwrap();
        let acc = inner
            .get(&id)
            .cloned()
            .filter(|a| a.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)?;
        if acc.lifecycle_status == "retired" {
            return Err(ContractError::Conflict("already retired".into()));
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
            .to_string();
        let mut updated = acc.clone();
        updated.lifecycle_status = "retired".into();
        updated.retired_at = Some(now.clone());
        updated.retired_by = actor_id;
        updated.retirement_reason = Some(reason.clone());
        updated.retirement_note = Some(note.clone());
        updated.superseded_by_accession_id = superseded_by;
        inner.insert(id, updated.clone());
        drop(inner);
        self.events.lock().unwrap().push(AccessionLifecycleEvent {
            id: Uuid::now_v7(),
            tenant_id,
            accession_id: id,
            event_type: "retired".into(),
            reason: Some(reason.clone()),
            note: Some(note.clone()),
            actor_id,
            occurred_at: now,
        });
        Ok(updated)
    }
    async fn restore_accession(
        &self,
        tenant_id: Uuid,
        id: Uuid,
        reason: Option<String>,
        actor_id: Option<Uuid>,
    ) -> Result<Accession> {
        if reason.as_ref().map(|r| r.trim().is_empty()).unwrap_or(true) {
            return Err(ContractError::Invalid("restoration reason required".into()));
        }
        let mut inner = self.inner.lock().unwrap();
        let acc = inner
            .get(&id)
            .cloned()
            .filter(|a| a.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)?;
        if acc.lifecycle_status != "retired" {
            return Err(ContractError::Conflict("not retired".into()));
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
            .to_string();
        let mut updated = acc.clone();
        updated.lifecycle_status = "active".into();
        updated.retired_at = None;
        updated.retired_by = None;
        updated.retirement_reason = None;
        updated.retirement_note = None;
        updated.superseded_by_accession_id = None;
        inner.insert(id, updated.clone());
        drop(inner);
        self.events.lock().unwrap().push(AccessionLifecycleEvent {
            id: Uuid::now_v7(),
            tenant_id,
            accession_id: id,
            event_type: "restored".into(),
            reason,
            note: None,
            actor_id,
            occurred_at: now,
        });
        Ok(updated)
    }
    async fn list_lifecycle_events(
        &self,
        tenant_id: Uuid,
        accession_id: Uuid,
    ) -> Result<Vec<AccessionLifecycleEvent>> {
        Ok(self
            .events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| e.tenant_id == tenant_id && e.accession_id == accession_id)
            .cloned()
            .collect())
    }
}

/// Process-local collections and accession membership for development and tests.
pub struct InMemoryGermplasmCollectionStore {
    collections: Arc<Mutex<HashMap<Uuid, GermplasmCollection>>>,
    members: Arc<Mutex<HashMap<Uuid, Vec<Uuid>>>>, // collection_id -> accession_ids
    germplasm: Option<Arc<dyn GermplasmStore>>,
}
impl Default for InMemoryGermplasmCollectionStore {
    fn default() -> Self {
        Self::new()
    }
}
impl InMemoryGermplasmCollectionStore {
    /// Create an empty collection store without an accession lookup.
    pub fn new() -> Self {
        Self {
            collections: Arc::new(Mutex::new(HashMap::new())),
            members: Arc::new(Mutex::new(HashMap::new())),
            germplasm: None,
        }
    }
    /// Create an empty store that validates member accessions using the supplied store.
    pub fn new_with_store(germplasm: Arc<dyn GermplasmStore>) -> Self {
        Self {
            collections: Arc::new(Mutex::new(HashMap::new())),
            members: Arc::new(Mutex::new(HashMap::new())),
            germplasm: Some(germplasm),
        }
    }
    /// Set the store used to validate future member accession IDs.
    pub fn set_germplasm_store(&mut self, store: Arc<dyn GermplasmStore>) {
        self.germplasm = Some(store);
    }
}
#[async_trait]
impl GermplasmCollectionStore for InMemoryGermplasmCollectionStore {
    async fn register(
        &self,
        tenant_id: Uuid,
        input: RegisterGermplasmCollection,
    ) -> Result<GermplasmCollection> {
        if input.name.trim().is_empty() || input.collection_code.trim().is_empty() {
            return Err(ContractError::Invalid(
                "name and collection_code required".into(),
            ));
        }
        let c = GermplasmCollection {
            id: Uuid::now_v7(),
            tenant_id,
            collection_code: input.collection_code,
            name: input.name,
            description: input.description,
            status: "active".into(),
        };
        self.collections.lock().unwrap().insert(c.id, c.clone());
        self.members.lock().unwrap().insert(c.id, Vec::new());
        Ok(c)
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<GermplasmCollection> {
        self.collections
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .filter(|c| c.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<GermplasmCollection>> {
        Ok(self.collections.lock().unwrap().values().cloned().collect())
    }
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<GermplasmCollection>> {
        Ok(self
            .collections
            .lock()
            .unwrap()
            .values()
            .filter(|c| c.tenant_id == tenant_id)
            .cloned()
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<GermplasmCollection>> {
        let all: Vec<GermplasmCollection> = self
            .collections
            .lock()
            .unwrap()
            .values()
            .filter(|c| c.tenant_id == tenant_id)
            .cloned()
            .collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self, tenant_id: Uuid) -> Result<usize> {
        Ok(self
            .collections
            .lock()
            .unwrap()
            .values()
            .filter(|c| c.tenant_id == tenant_id)
            .count())
    }
    async fn archive(&self, tenant_id: Uuid, id: Uuid) -> Result<GermplasmCollection> {
        let mut colls = self.collections.lock().unwrap();
        let c = colls
            .get(&id)
            .cloned()
            .filter(|c| c.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)?;
        let mut updated = c.clone();
        updated.status = "archived".into();
        colls.insert(id, updated.clone());
        Ok(updated)
    }
    async fn restore(&self, tenant_id: Uuid, id: Uuid) -> Result<GermplasmCollection> {
        let mut colls = self.collections.lock().unwrap();
        let c = colls
            .get(&id)
            .cloned()
            .filter(|c| c.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)?;
        let mut updated = c.clone();
        updated.status = "active".into();
        colls.insert(id, updated.clone());
        Ok(updated)
    }
    async fn add_member(
        &self,
        tenant_id: Uuid,
        collection_id: Uuid,
        accession_id: Uuid,
    ) -> Result<()> {
        // validate accession belongs to tenant
        if let Some(store) = &self.germplasm {
            store
                .get(tenant_id, accession_id)
                .await
                .map_err(|_| ContractError::Invalid("accession not found for tenant".into()))?;
        }
        let colls = self.collections.lock().unwrap();
        colls
            .get(&collection_id)
            .filter(|c| c.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)?;
        drop(colls);
        let mut members = self.members.lock().unwrap();
        let list = members.entry(collection_id).or_default();
        if !list.contains(&accession_id) {
            list.push(accession_id);
        }
        Ok(())
    }
    async fn remove_member(
        &self,
        tenant_id: Uuid,
        collection_id: Uuid,
        accession_id: Uuid,
    ) -> Result<()> {
        let colls = self.collections.lock().unwrap();
        colls
            .get(&collection_id)
            .filter(|c| c.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)?;
        drop(colls);
        let mut members = self.members.lock().unwrap();
        if let Some(list) = members.get_mut(&collection_id) {
            list.retain(|a| *a != accession_id);
        }
        Ok(())
    }
    async fn list_members(&self, tenant_id: Uuid, collection_id: Uuid) -> Result<Vec<Uuid>> {
        let colls = self.collections.lock().unwrap();
        colls
            .get(&collection_id)
            .filter(|c| c.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)?;
        drop(colls);
        Ok(self
            .members
            .lock()
            .unwrap()
            .get(&collection_id)
            .cloned()
            .unwrap_or_default())
    }
}

// SeedLot store
/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemorySeedLotStore {
    inner: Arc<Mutex<HashMap<Uuid, SeedLot>>>,
    germplasm: Option<Arc<dyn GermplasmStore>>,
}
impl Default for InMemorySeedLotStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemorySeedLotStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            germplasm: None,
        }
    }
    /// Create a new in-memory store wired to the supplied germplasm store.
    pub fn new_with_store(germplasm: Arc<dyn GermplasmStore>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            germplasm: Some(germplasm),
        }
    }
    /// Alias for [`InMemorySeedLotStore::new_with_store`].
    pub fn with_store(germplasm: Arc<dyn GermplasmStore>) -> Self {
        Self::new_with_store(germplasm)
    }
    /// Supply the Germplasm store used for accession validation.
    pub fn set_germplasm_store(&mut self, store: Arc<dyn GermplasmStore>) {
        self.germplasm = Some(store);
    }
}
#[async_trait]
impl SeedLotStore for InMemorySeedLotStore {
    async fn register(&self, tenant_id: Uuid, input: RegisterSeedLot) -> Result<SeedLot> {
        if input.lot_number.trim().is_empty() {
            return Err(ContractError::Invalid("lot_number required".into()));
        }
        // Validate optional accession reference belongs to tenant.
        if let Some(aid) = input.accession_id
            && let Some(store) = &self.germplasm
        {
            store
                .get(tenant_id, aid)
                .await
                .map_err(|_| ContractError::Invalid("accession not found for tenant".into()))?;
        }
        let sl = SeedLot {
            id: Uuid::now_v7(),
            tenant_id,
            lot_number: input.lot_number,
            accession_id: input.accession_id,
            quantity: input.quantity,
        };
        self.inner.lock().unwrap().insert(sl.id, sl.clone());
        Ok(sl)
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<SeedLot> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .filter(|s| s.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<SeedLot>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<SeedLot>> {
        let all: Vec<SeedLot> = self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|s| s.tenant_id == tenant_id)
            .cloned()
            .collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self, tenant_id: Uuid) -> Result<usize> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|s| s.tenant_id == tenant_id)
            .count())
    }
}

// Cross store
/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemoryGPCrossStore {
    inner: Arc<Mutex<HashMap<Uuid, GPCross>>>,
    germplasm: Option<Arc<dyn GermplasmStore>>,
}
impl Default for InMemoryGPCrossStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryGPCrossStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            germplasm: None,
        }
    }
    /// Create a new in-memory store wired to the supplied germplasm store.
    pub fn new_with_store(germplasm: Arc<dyn GermplasmStore>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            germplasm: Some(germplasm),
        }
    }
    /// Alias for [`InMemoryGPCrossStore::new_with_store`].
    pub fn with_store(germplasm: Arc<dyn GermplasmStore>) -> Self {
        Self::new_with_store(germplasm)
    }
    /// Supply the Germplasm store used for parent-accession validation.
    pub fn set_germplasm_store(&mut self, store: Arc<dyn GermplasmStore>) {
        self.germplasm = Some(store);
    }
}
#[async_trait]
impl GPCrossStore for InMemoryGPCrossStore {
    async fn register(&self, tenant_id: Uuid, input: RegisterGPCross) -> Result<GPCross> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        // Validate optional parent accession references belong to tenant.
        for pid in [input.parent1_id, input.parent2_id].into_iter().flatten() {
            if let Some(store) = &self.germplasm {
                store.get(tenant_id, pid).await.map_err(|_| {
                    ContractError::Invalid("parent accession not found for tenant".into())
                })?;
            }
        }
        let c = GPCross {
            id: Uuid::now_v7(),
            tenant_id,
            name: input.name,
            parent1_id: input.parent1_id,
            parent2_id: input.parent2_id,
        };
        self.inner.lock().unwrap().insert(c.id, c.clone());
        Ok(c)
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<GPCross> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .filter(|c| c.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<GPCross>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<GPCross>> {
        let all: Vec<GPCross> = self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|c| c.tenant_id == tenant_id)
            .cloned()
            .collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self, tenant_id: Uuid) -> Result<usize> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|c| c.tenant_id == tenant_id)
            .count())
    }
}

// --- Pedigree store ---
/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemoryPedigreeStore {
    inner: Arc<Mutex<HashMap<Uuid, Pedigree>>>,
    germplasm: Option<Arc<dyn GermplasmStore>>,
}
impl Default for InMemoryPedigreeStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryPedigreeStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            germplasm: None,
        }
    }
    /// Create a new in-memory store wired to the supplied germplasm store.
    pub fn new_with_store(germplasm: Arc<dyn GermplasmStore>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            germplasm: Some(germplasm),
        }
    }
    /// Alias for [`InMemoryPedigreeStore::new_with_store`].
    pub fn with_store(germplasm: Arc<dyn GermplasmStore>) -> Self {
        Self::new_with_store(germplasm)
    }
    /// Supply the Germplasm store used for accession validation.
    pub fn set_germplasm_store(&mut self, store: Arc<dyn GermplasmStore>) {
        self.germplasm = Some(store);
    }
}
#[async_trait]
impl PedigreeStore for InMemoryPedigreeStore {
    async fn register(&self, tenant_id: Uuid, input: RegisterPedigree) -> Result<Pedigree> {
        // Validate focal accession belongs to tenant.
        if let Some(store) = &self.germplasm {
            store
                .get(tenant_id, input.germplasm_id)
                .await
                .map_err(|_| {
                    ContractError::Invalid("germplasm accession not found for tenant".into())
                })?;
        }
        // Validate optional parent accession references belong to tenant.
        for pid in [input.parent1_id, input.parent2_id].into_iter().flatten() {
            if let Some(store) = &self.germplasm {
                store.get(tenant_id, pid).await.map_err(|_| {
                    ContractError::Invalid("parent accession not found for tenant".into())
                })?;
            }
        }
        let p = Pedigree {
            id: Uuid::now_v7(),
            tenant_id,
            germplasm_id: input.germplasm_id,
            parent1_id: input.parent1_id,
            parent2_id: input.parent2_id,
        };
        self.inner.lock().unwrap().insert(p.id, p.clone());
        Ok(p)
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<Pedigree> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .filter(|p| p.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Pedigree>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Pedigree>> {
        let all: Vec<Pedigree> = self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|p| p.tenant_id == tenant_id)
            .cloned()
            .collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self, tenant_id: Uuid) -> Result<usize> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|p| p.tenant_id == tenant_id)
            .count())
    }
}

// --- AppState ---

// --- GermplasmAttribute store ---
/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemoryGermplasmAttributeStore {
    inner: Arc<Mutex<HashMap<Uuid, GermplasmAttribute>>>,
}
impl Default for InMemoryGermplasmAttributeStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryGermplasmAttributeStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl GermplasmAttributeStore for InMemoryGermplasmAttributeStore {
    async fn register(
        &self,
        tenant_id: Uuid,
        input: RegisterGermplasmAttribute,
    ) -> Result<GermplasmAttribute> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let a = GermplasmAttribute {
            id: Uuid::now_v7(),
            tenant_id,
            name: input.name,
            data_type: input.data_type,
        };
        self.inner.lock().unwrap().insert(a.id, a.clone());
        Ok(a)
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<GermplasmAttribute> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .filter(|a| a.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<GermplasmAttribute>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<GermplasmAttribute>> {
        let all: Vec<GermplasmAttribute> = self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|a| a.tenant_id == tenant_id)
            .cloned()
            .collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self, tenant_id: Uuid) -> Result<usize> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|a| a.tenant_id == tenant_id)
            .count())
    }
}

// --- GermplasmAttributeValue store ---
/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemoryGermplasmAttributeValueStore {
    inner: Arc<Mutex<HashMap<Uuid, GermplasmAttributeValue>>>,
    germplasm: Option<Arc<dyn GermplasmStore>>,
    attribute: Option<Arc<dyn GermplasmAttributeStore>>,
}
impl Default for InMemoryGermplasmAttributeValueStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryGermplasmAttributeValueStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            germplasm: None,
            attribute: None,
        }
    }
    /// Create a new in-memory store wired to the supplied stores.
    pub fn new_with_stores(
        germplasm: Arc<dyn GermplasmStore>,
        attribute: Arc<dyn GermplasmAttributeStore>,
    ) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            germplasm: Some(germplasm),
            attribute: Some(attribute),
        }
    }
    /// Alias for [`InMemoryGermplasmAttributeValueStore::new_with_stores`].
    pub fn with_stores(
        germplasm: Arc<dyn GermplasmStore>,
        attribute: Arc<dyn GermplasmAttributeStore>,
    ) -> Self {
        Self::new_with_stores(germplasm, attribute)
    }
    /// Supply the Germplasm store used for accession validation.
    pub fn set_germplasm_store(&mut self, store: Arc<dyn GermplasmStore>) {
        self.germplasm = Some(store);
    }
    /// Supply the GermplasmAttribute store used for attribute validation.
    pub fn set_attribute_store(&mut self, store: Arc<dyn GermplasmAttributeStore>) {
        self.attribute = Some(store);
    }
}
#[async_trait]
impl GermplasmAttributeValueStore for InMemoryGermplasmAttributeValueStore {
    async fn register(
        &self,
        tenant_id: Uuid,
        input: RegisterGermplasmAttributeValue,
    ) -> Result<GermplasmAttributeValue> {
        // Validate referenced Germplasm belongs to tenant.
        if let Some(store) = &self.germplasm {
            store
                .get(tenant_id, input.germplasm_id)
                .await
                .map_err(|_| {
                    ContractError::Invalid("germplasm accession not found for tenant".into())
                })?;
        }
        // Validate referenced GermplasmAttribute belongs to tenant.
        if let Some(store) = &self.attribute {
            store
                .get(tenant_id, input.attribute_id)
                .await
                .map_err(|_| {
                    ContractError::Invalid("germplasm attribute not found for tenant".into())
                })?;
        }
        let v = GermplasmAttributeValue {
            id: Uuid::now_v7(),
            tenant_id,
            germplasm_id: input.germplasm_id,
            attribute_id: input.attribute_id,
            value: input.value,
        };
        self.inner.lock().unwrap().insert(v.id, v.clone());
        Ok(v)
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<GermplasmAttributeValue> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .filter(|v| v.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<GermplasmAttributeValue>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<GermplasmAttributeValue>> {
        let all: Vec<GermplasmAttributeValue> = self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|v| v.tenant_id == tenant_id)
            .cloned()
            .collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self, tenant_id: Uuid) -> Result<usize> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|v| v.tenant_id == tenant_id)
            .count())
    }
}

// --- CrossingProject store ---
/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemoryCrossingProjectStore {
    inner: Arc<Mutex<HashMap<Uuid, CrossingProject>>>,
    program: Option<Arc<dyn ProgramStore>>,
}
impl Default for InMemoryCrossingProjectStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryCrossingProjectStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            program: None,
        }
    }
    /// Create a new in-memory store wired to the supplied Program store.
    pub fn new_with_program_store(program: Arc<dyn ProgramStore>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            program: Some(program),
        }
    }
    /// Alias for [`InMemoryCrossingProjectStore::new_with_program_store`].
    pub fn with_program_store(program: Arc<dyn ProgramStore>) -> Self {
        Self::new_with_program_store(program)
    }
    /// Supply the Program store used for reference validation.
    pub fn set_program_store(&mut self, store: Arc<dyn ProgramStore>) {
        self.program = Some(store);
    }
}
#[async_trait]
impl CrossingProjectStore for InMemoryCrossingProjectStore {
    async fn register(
        &self,
        tenant_id: Uuid,
        input: RegisterCrossingProject,
    ) -> Result<CrossingProject> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        // Validate the optional program in the crossing project’s organization.
        if let Some(pid) = input.program_id
            && let Some(store) = &self.program
        {
            store
                .get(tenant_id, pid)
                .await
                .map_err(|_| ContractError::Invalid("program not found".into()))?;
        }
        let c = CrossingProject {
            id: Uuid::now_v7(),
            tenant_id,
            name: input.name,
            program_id: input.program_id,
        };
        self.inner.lock().unwrap().insert(c.id, c.clone());
        Ok(c)
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<CrossingProject> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .filter(|c| c.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<CrossingProject>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<CrossingProject>> {
        let all: Vec<CrossingProject> = self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|c| c.tenant_id == tenant_id)
            .cloned()
            .collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self, tenant_id: Uuid) -> Result<usize> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|c| c.tenant_id == tenant_id)
            .count())
    }
}

// --- PlannedCross store ---
/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemoryPlannedCrossStore {
    inner: Arc<Mutex<HashMap<Uuid, PlannedCross>>>,
    crossing_project: Option<Arc<dyn CrossingProjectStore>>,
    germplasm: Option<Arc<dyn GermplasmStore>>,
}
impl Default for InMemoryPlannedCrossStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryPlannedCrossStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            crossing_project: None,
            germplasm: None,
        }
    }
    /// Create a new in-memory store wired to the supplied same-capability stores.
    pub fn new_with_stores(
        crossing_project: Arc<dyn CrossingProjectStore>,
        germplasm: Arc<dyn GermplasmStore>,
    ) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            crossing_project: Some(crossing_project),
            germplasm: Some(germplasm),
        }
    }
    /// Alias for [`InMemoryPlannedCrossStore::new_with_stores`].
    pub fn with_stores(
        crossing_project: Arc<dyn CrossingProjectStore>,
        germplasm: Arc<dyn GermplasmStore>,
    ) -> Self {
        Self::new_with_stores(crossing_project, germplasm)
    }
    /// Alias for [`InMemoryPlannedCrossStore::new_with_stores`].
    pub fn with(
        crossing_project: Arc<dyn CrossingProjectStore>,
        germplasm: Arc<dyn GermplasmStore>,
    ) -> Self {
        Self::new_with_stores(crossing_project, germplasm)
    }
    /// Supply the CrossingProject store used for reference validation.
    pub fn set_crossing_project_store(&mut self, store: Arc<dyn CrossingProjectStore>) {
        self.crossing_project = Some(store);
    }
    /// Supply the Germplasm store used for parent-accession validation.
    pub fn set_germplasm_store(&mut self, store: Arc<dyn GermplasmStore>) {
        self.germplasm = Some(store);
    }
}
#[async_trait]
impl PlannedCrossStore for InMemoryPlannedCrossStore {
    async fn register(&self, tenant_id: Uuid, input: RegisterPlannedCross) -> Result<PlannedCross> {
        // Validate optional CrossingProject reference.
        if let Some(pid) = input.crossing_project_id
            && let Some(store) = &self.crossing_project
        {
            store.get(tenant_id, pid).await.map_err(|_| {
                ContractError::Invalid("crossing project not found for tenant".into())
            })?;
        }
        // Validate optional parent accession references.
        for pid in [input.parent1_id, input.parent2_id].into_iter().flatten() {
            if let Some(store) = &self.germplasm {
                store.get(tenant_id, pid).await.map_err(|_| {
                    ContractError::Invalid("parent accession not found for tenant".into())
                })?;
            }
        }
        let p = PlannedCross {
            id: Uuid::now_v7(),
            tenant_id,
            crossing_project_id: input.crossing_project_id,
            parent1_id: input.parent1_id,
            parent2_id: input.parent2_id,
        };
        self.inner.lock().unwrap().insert(p.id, p.clone());
        Ok(p)
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<PlannedCross> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .filter(|p| p.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<PlannedCross>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<PlannedCross>> {
        let all: Vec<PlannedCross> = self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|p| p.tenant_id == tenant_id)
            .cloned()
            .collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self, tenant_id: Uuid) -> Result<usize> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|p| p.tenant_id == tenant_id)
            .count())
    }
}

/// Application state for germplasm routes.
#[derive(Clone)]
pub struct AppState {
    /// Store handle.
    pub germplasm: Arc<dyn GermplasmStore>,
    /// Transactional crossing and pedigree workflow in PostgreSQL mode.
    pub lineage: Option<Arc<PgGermplasmStore>>,
    /// Store handle.
    pub seedlot: Arc<dyn SeedLotStore>,
    /// Scoped accession-linked seed lot reads in PostgreSQL mode.
    pub seedlot_catalog: Option<Arc<PgSeedLotStore>>,
    /// Store handle.
    pub cross: Arc<dyn GPCrossStore>,
    /// Store handle.
    pub pedigree: Arc<dyn PedigreeStore>,
    /// Store handle.
    pub attribute: Arc<dyn GermplasmAttributeStore>,
    /// Store handle.
    pub attribute_value: Arc<dyn GermplasmAttributeValueStore>,
    /// Store handle.
    pub crossing_project: Arc<dyn CrossingProjectStore>,
    /// Store handle.
    pub planned_cross: Arc<dyn PlannedCrossStore>,
    /// Store handle.
    pub collection: Arc<dyn GermplasmCollectionStore>,
    /// Search job store.
    pub search_store: Arc<dyn aum_search::SearchJobStore>,
    /// Search configuration.
    pub search_config: aum_search::SearchConfig,
}

/// Background worker that processes queued germplasm search jobs.
pub async fn run_germplasm_search_worker(state: crate::AppState) {
    let worker_id = format!("germplasm-worker-{}", uuid::Uuid::now_v7());
    loop {
        // recover abandoned handled by claim_job logic
        let _ = state.search_store.recover_abandoned().await;
        let _ = state.search_store.expire_jobs().await;
        let _ = state.search_store.cleanup_expired().await;
        match state
            .search_store
            .claim_job_for_entities(
                worker_id.clone(),
                state.search_config.worker_lease_seconds,
                state.search_config.max_attempts,
                &["germplasm"],
            )
            .await
        {
            Ok(Some(job)) => {
                // compute results
                let tenant_id = job.tenant_id;
                let all = state
                    .germplasm
                    .list_by_tenant(tenant_id)
                    .await
                    .unwrap_or_default();
                let req: crate::brapi::GermplasmSearchRequest =
                    serde_json::from_value(job.filter.clone()).unwrap_or_default();
                let data: Vec<serde_json::Value> = all
                    .iter()
                    .filter(|a| {
                        let name_ok = req
                            .germplasm_names
                            .as_ref()
                            .map(|names| names.iter().any(|n| a.number.contains(n) || a.name.as_ref().map(|nm| nm.contains(n)).unwrap_or(false)))
                            .unwrap_or(true);
                        let acc_ok = req
                            .accession_numbers
                            .as_ref()
                            .map(|nums| nums.contains(&a.number))
                            .unwrap_or(true);
                        name_ok && acc_ok
                    })
                    .map(|a| {
                        serde_json::json!({"germplasmDbId": a.id, "germplasmName": a.number, "accessionNumber": a.number, "defaultDisplayName": a.name.clone().unwrap_or_else(|| a.number.clone())})
                    })
                    .collect();
                let total = data.len() as i64;
                if let Err(e) = state
                    .search_store
                    .complete_job(job.id, tenant_id, job.lease_token, total, data)
                    .await
                {
                    let _ = state
                        .search_store
                        .fail_job(
                            job.id,
                            job.lease_token,
                            serde_json::json!({"message": e}),
                            true,
                        )
                        .await;
                }
            }
            Ok(None) => {
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
            Err(_) => {
                tokio::time::sleep(std::time::Duration::from_millis(1000)).await;
            }
        }
    }
}
