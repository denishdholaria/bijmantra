//! Genotyping capability: samples, variants, calls, plates, reference sets, allele matrices.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
//!
//! Concurrency note: in-memory stores in this crate use `Arc<Mutex<...>>` (shared store handles).
//! This is a deliberate, documented exception to BRE-001 §6.1 for in-memory development stores;
//! production uses `Pg*Store` adapters with single ownership. See the engineering standard §6.1
//! and §23 for the exception record.
/// BrAPI v2 compatibility endpoints.
pub mod brapi;
mod genotype_exchange;
/// Re-exports of genotyping domain contracts.
pub mod interface;
mod mapped_coordinates;
/// PostgreSQL-backed store implementations.
pub mod pg;
mod plate_handoff;
mod plate_manifest;
mod plate_map;
mod plate_registration;
mod plate_wells;
/// REST API route handlers.
pub mod routes;
pub use pg::PgAlleleMatrixStore;
pub use pg::PgCallSetStore;
pub use pg::PgCallStore;
pub use pg::PgGenVariantStore;
pub use pg::PgGenotypeExchange;
pub use pg::PgMarkerPositionStore;
// InMemory export not needed (used via crate path)
pub use pg::PgGenomeMapStore;
pub use pg::PgPlateStore;
pub use pg::PgReferenceCatalog;
pub use pg::PgReferenceSetStore;
pub use pg::PgReferenceStore;
pub use pg::PgSampleStore;
pub use pg::PgVariantSetStore;
pub use pg::PgVendorSampleStore;
pub use routes::ApiDoc;
pub use routes::routes;

use async_trait::async_trait;
use aum_contracts::{
    AssignPlateWell, ContractError, CorrectPlateWell, PlateFilters, PlateRegistrar,
    PlateWellAssignment, PlateWellCorrection, PlateWellHistory, Result,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

pub use aum_contracts::{
    AlleleMatrix, AlleleMatrixStore, Call, CallSet, CallSetStore, CallStore, GenVariant,
    GenVariantStore, GenomeMap, GenomeMapStore, MarkerPosition, MarkerPositionStore, Plate,
    PlateStore, Reference, ReferenceSet, ReferenceSetShare, ReferenceSetStore, ReferenceStore,
    RegisterAlleleMatrix, RegisterCall, RegisterCallSet, RegisterGenVariant, RegisterGenomeMap,
    RegisterMarkerPosition, RegisterPlate, RegisterReference, RegisterReferenceSet,
    RegisterReferenceSetShare, RegisterSample, RegisterVariantSet, RegisterVendorSample, Sample,
    SampleStore, VariantSet, VariantSetStore, VendorSample, VendorSampleStore,
};

// Sample store
/// In-memory store for development and testing.
pub struct InMemorySampleStore {
    inner: Arc<Mutex<HashMap<Uuid, Sample>>>,
    germplasm: Option<Arc<dyn aum_contracts::GermplasmStore>>,
}
impl Default for InMemorySampleStore {
    fn default() -> Self {
        Self::new()
    }
}
impl InMemorySampleStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            germplasm: None,
        }
    }
    /// Create a new in-memory store wired to the supplied germplasm store.
    pub fn new_with_store(germplasm: Arc<dyn aum_contracts::GermplasmStore>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            germplasm: Some(germplasm),
        }
    }
    /// Supply the Germplasm store used for accession validation.
    pub fn set_germplasm_store(&mut self, store: Arc<dyn aum_contracts::GermplasmStore>) {
        self.germplasm = Some(store);
    }
}
#[async_trait]
impl SampleStore for InMemorySampleStore {
    async fn register(&self, tenant_id: Uuid, input: RegisterSample) -> Result<Sample> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        if let Some(gid) = input.germplasm_id
            && let Some(store) = &self.germplasm
        {
            store
                .get(tenant_id, gid)
                .await
                .map_err(|_| ContractError::Invalid("germplasm not found for tenant".into()))?;
        }
        let s = Sample {
            id: Uuid::now_v7(),
            tenant_id,
            name: input.name,
            germplasm_id: input.germplasm_id,
        };
        self.inner.lock().unwrap().insert(s.id, s.clone());
        Ok(s)
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<Sample> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .filter(|s| s.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Sample>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<Sample>> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|s| s.tenant_id == tenant_id)
            .cloned()
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Sample>> {
        let all: Vec<Sample> = self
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

// VariantSet store
/// In-memory store.
pub struct InMemoryVariantSetStore {
    inner: Arc<Mutex<HashMap<Uuid, VariantSet>>>,
}
impl Default for InMemoryVariantSetStore {
    fn default() -> Self {
        Self::new()
    }
}
impl InMemoryVariantSetStore {
    /// Create.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl VariantSetStore for InMemoryVariantSetStore {
    async fn register(&self, tenant_id: Uuid, input: RegisterVariantSet) -> Result<VariantSet> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let v = VariantSet {
            id: Uuid::now_v7(),
            tenant_id,
            name: input.name,
            reference_set_id: input.reference_set_id,
        };
        self.inner.lock().unwrap().insert(v.id, v.clone());
        Ok(v)
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<VariantSet> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .filter(|v| v.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<VariantSet>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<VariantSet>> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|v| v.tenant_id == tenant_id)
            .cloned()
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<VariantSet>> {
        let all: Vec<VariantSet> = self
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

// CallSet store
/// In-memory store.
pub struct InMemoryCallSetStore {
    inner: Arc<Mutex<HashMap<Uuid, CallSet>>>,
    variant_set_store: Option<Arc<dyn VariantSetStore>>,
}
impl Default for InMemoryCallSetStore {
    fn default() -> Self {
        Self::new()
    }
}
impl InMemoryCallSetStore {
    /// Create.
    /// Create.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            variant_set_store: None,
        }
    }
    /// Create wired to a variant set store.
    pub fn new_with_store(variant_set_store: Arc<dyn VariantSetStore>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            variant_set_store: Some(variant_set_store),
        }
    }
    /// Set variant set store.
    pub fn set_variant_set_store(&mut self, store: Arc<dyn VariantSetStore>) {
        self.variant_set_store = Some(store);
    }
}
#[async_trait]
impl CallSetStore for InMemoryCallSetStore {
    async fn register(&self, tenant_id: Uuid, input: RegisterCallSet) -> Result<CallSet> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        if let Some(vsid) = input.variant_set_id
            && let Some(store) = &self.variant_set_store
        {
            store
                .get(tenant_id, vsid)
                .await
                .map_err(|_| ContractError::Invalid("variant set not found for tenant".into()))?;
        }
        let c = CallSet {
            id: Uuid::now_v7(),
            tenant_id,
            name: input.name,
            variant_set_id: input.variant_set_id,
        };
        self.inner.lock().unwrap().insert(c.id, c.clone());
        Ok(c)
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<CallSet> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .filter(|c| c.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<CallSet>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<CallSet>> {
        Ok(self
            .inner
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
    ) -> Result<Vec<CallSet>> {
        let all: Vec<CallSet> = self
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

// GenVariant store
/// In-memory store.
pub struct InMemoryGenVariantStore {
    inner: Arc<Mutex<HashMap<Uuid, GenVariant>>>,
    variant_set_store: Option<Arc<dyn VariantSetStore>>,
}
impl Default for InMemoryGenVariantStore {
    fn default() -> Self {
        Self::new()
    }
}
impl InMemoryGenVariantStore {
    /// Create.
    /// Create.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            variant_set_store: None,
        }
    }
    /// Create wired to a variant set store.
    pub fn new_with_store(variant_set_store: Arc<dyn VariantSetStore>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            variant_set_store: Some(variant_set_store),
        }
    }
    /// Set variant set store.
    pub fn set_variant_set_store(&mut self, store: Arc<dyn VariantSetStore>) {
        self.variant_set_store = Some(store);
    }
}
#[async_trait]
impl GenVariantStore for InMemoryGenVariantStore {
    async fn register(&self, tenant_id: Uuid, input: RegisterGenVariant) -> Result<GenVariant> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        if let Some(vsid) = input.variant_set_id
            && let Some(store) = &self.variant_set_store
        {
            store
                .get(tenant_id, vsid)
                .await
                .map_err(|_| ContractError::Invalid("variant set not found for tenant".into()))?;
        }
        let v = GenVariant {
            id: Uuid::now_v7(),
            tenant_id,
            name: input.name,
            variant_set_id: input.variant_set_id,
        };
        self.inner.lock().unwrap().insert(v.id, v.clone());
        Ok(v)
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<GenVariant> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .filter(|v| v.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<GenVariant>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<GenVariant>> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|v| v.tenant_id == tenant_id)
            .cloned()
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<GenVariant>> {
        let all: Vec<GenVariant> = self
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

// Call store
/// In-memory store.
pub struct InMemoryCallStore {
    inner: Arc<Mutex<HashMap<Uuid, Call>>>,
    call_set_store: Option<Arc<dyn CallSetStore>>,
    gen_variant_store: Option<Arc<dyn GenVariantStore>>,
}
impl Default for InMemoryCallStore {
    fn default() -> Self {
        Self::new()
    }
}
impl InMemoryCallStore {
    /// Create.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            call_set_store: None,
            gen_variant_store: None,
        }
    }
    /// Create wired to stores.
    pub fn new_with_stores(
        call_set_store: Arc<dyn CallSetStore>,
        gen_variant_store: Arc<dyn GenVariantStore>,
    ) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            call_set_store: Some(call_set_store),
            gen_variant_store: Some(gen_variant_store),
        }
    }
    /// Set call set store.
    pub fn set_call_set_store(&mut self, store: Arc<dyn CallSetStore>) {
        self.call_set_store = Some(store);
    }
    /// Set gen variant store.
    pub fn set_gen_variant_store(&mut self, store: Arc<dyn GenVariantStore>) {
        self.gen_variant_store = Some(store);
    }
}
#[async_trait]
impl CallStore for InMemoryCallStore {
    async fn register(&self, tenant_id: Uuid, input: RegisterCall) -> Result<Call> {
        if let Some(csid) = input.call_set_id
            && let Some(store) = &self.call_set_store
        {
            store
                .get(tenant_id, csid)
                .await
                .map_err(|_| ContractError::Invalid("call set not found for tenant".into()))?;
        }
        if let Some(vid) = input.variant_id
            && let Some(store) = &self.gen_variant_store
        {
            store
                .get(tenant_id, vid)
                .await
                .map_err(|_| ContractError::Invalid("variant not found for tenant".into()))?;
        }
        let c = Call {
            id: Uuid::now_v7(),
            tenant_id,
            call_set_id: input.call_set_id,
            variant_id: input.variant_id,
            genotype: input.genotype,
        };
        self.inner.lock().unwrap().insert(c.id, c.clone());
        Ok(c)
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<Call> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .filter(|c| c.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Call>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<Call>> {
        Ok(self
            .inner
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
    ) -> Result<Vec<Call>> {
        let all: Vec<Call> = self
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

// --- AppState ---

// --- Reference store ---
/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemoryReferenceStore {
    inner: Arc<Mutex<HashMap<Uuid, Reference>>>,
    reference_set_store: Option<Arc<dyn ReferenceSetStore>>,
}
impl Default for InMemoryReferenceStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryReferenceStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            reference_set_store: None,
        }
    }
    /// Create wired to a reference set store.
    pub fn new_with_store(reference_set_store: Arc<dyn ReferenceSetStore>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            reference_set_store: Some(reference_set_store),
        }
    }
    /// Set reference set store.
    pub fn set_reference_set_store(&mut self, store: Arc<dyn ReferenceSetStore>) {
        self.reference_set_store = Some(store);
    }
}
#[async_trait]
impl ReferenceStore for InMemoryReferenceStore {
    async fn register(
        &self,
        tenant_id: Option<Uuid>,
        scope: String,
        input: RegisterReference,
    ) -> Result<Reference> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        // validate scope/owner
        match scope.as_str() {
            "platform" => {
                if tenant_id.is_some() {
                    return Err(ContractError::Invalid(
                        "platform records must have no owner".into(),
                    ));
                }
            }
            "tenant" => {
                if tenant_id.is_none() {
                    return Err(ContractError::Invalid(
                        "tenant records require owner".into(),
                    ));
                }
            }
            _ => return Err(ContractError::Invalid("invalid ownership scope".into())),
        }
        // parent inheritance
        let mut scope = scope;
        let mut tenant_id = tenant_id;
        if let Some(rsid) = input.reference_set_id
            && let Some(store) = &self.reference_set_store
        {
            let parent = store
                .get(rsid)
                .await
                .map_err(|_| ContractError::Invalid("reference set not found".into()))?;
            // validate parent visible? at least exists
            if parent.ownership_scope != scope || parent.owner_tenant_id != tenant_id {
                // derive from parent instead of rejecting? Enforce match
                // Actually inherit: override with parent
                scope = parent.ownership_scope.clone();
                tenant_id = parent.owner_tenant_id;
            }
        } else if input.reference_set_id.is_some() {
            // no store available; cannot validate; keep provided
        }
        // if parent provided but no store, skip
        let r = Reference {
            id: Uuid::now_v7(),
            ownership_scope: scope,
            owner_tenant_id: tenant_id,
            reference_set_id: input.reference_set_id,
            name: input.name,
            length: input.length,
        };
        self.inner.lock().unwrap().insert(r.id, r.clone());
        Ok(r)
    }
    async fn get(&self, id: Uuid) -> Result<Reference> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn get_visible(&self, tenant_id: Option<Uuid>, id: Uuid) -> Result<Reference> {
        let r = self.get(id).await?;
        if self.is_visible(tenant_id, &r).await {
            Ok(r)
        } else {
            Err(ContractError::NotFound)
        }
    }
    async fn list(&self) -> Result<Vec<Reference>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_visible(&self, tenant_id: Option<Uuid>) -> Result<Vec<Reference>> {
        let items: Vec<Reference> = self.inner.lock().unwrap().values().cloned().collect();
        let mut out = Vec::new();
        for r in items {
            if self.is_visible(tenant_id, &r).await {
                out.push(r);
            }
        }
        Ok(out)
    }
}
impl InMemoryReferenceStore {
    async fn is_visible(&self, tenant_id: Option<Uuid>, r: &Reference) -> bool {
        if r.ownership_scope == "platform" {
            return true;
        }
        if r.owner_tenant_id == tenant_id {
            return true;
        }
        // shared via parent reference set
        if let Some(rsid) = r.reference_set_id
            && let Some(store) = &self.reference_set_store
            && store.get_visible(tenant_id, rsid).await.is_ok()
        {
            return true;
        }
        false
    }
}

// --- Plate store ---
/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemoryPlateStore {
    inner: Arc<Mutex<InMemoryPlates>>,
}
#[derive(Default)]
struct InMemoryPlates {
    plates: HashMap<Uuid, Plate>,
    requests: HashMap<(Uuid, Uuid), Uuid>,
    wells: HashMap<(Uuid, String), (Uuid, PlateWellAssignment)>,
    corrections: HashMap<(Uuid, String), Vec<(Uuid, PlateWellCorrection)>>,
}
impl Default for InMemoryPlateStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryPlateStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(InMemoryPlates::default())),
        }
    }
}
#[async_trait]
impl PlateStore for InMemoryPlateStore {
    async fn register(
        &self,
        tenant_id: Uuid,
        input: RegisterPlate,
        actor: PlateRegistrar,
    ) -> Result<Plate> {
        let input = plate_registration::validate(input)?;
        let mut state = self.inner.lock().unwrap();
        if let Some(id) = input
            .request_id
            .and_then(|request| state.requests.get(&(tenant_id, request)))
        {
            return plate_registration::replay(state.plates[id].clone(), &input, &actor);
        }
        if input.plate_barcode.is_some()
            && state.plates.values().any(|plate| {
                plate.tenant_id == tenant_id && plate.plate_barcode == input.plate_barcode
            })
        {
            return Err(plate_registration::barcode_conflict());
        }
        let p = Plate {
            id: Uuid::now_v7(),
            tenant_id,
            name: input.name,
            plate_format: input.plate_format,
            plate_barcode: input.plate_barcode,
            sample_type: input.sample_type,
            registered_by: Some(actor),
            registered_at_ms: Some(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as i64,
            ),
        };
        if let Some(request) = input.request_id {
            state.requests.insert((tenant_id, request), p.id);
        }
        state.plates.insert(p.id, p.clone());
        Ok(p)
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<Plate> {
        self.inner
            .lock()
            .unwrap()
            .plates
            .get(&id)
            .cloned()
            .filter(|p| p.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)
    }
    async fn assign_well(
        &self,
        tenant_id: Uuid,
        plate_id: Uuid,
        mut input: AssignPlateWell,
        sample: Sample,
        actor: PlateRegistrar,
    ) -> Result<PlateWellAssignment> {
        let mut state = self.inner.lock().unwrap();
        let plate = state
            .plates
            .get(&plate_id)
            .filter(|plate| plate.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)?;
        plate_wells::require_96(plate)?;
        input.well = plate_wells::canonical_well(&input.well)?;
        let accession_id = plate_wells::accession(tenant_id, &sample, input.sample_id)?;
        let key = (plate_id, input.well.clone());
        if let Some((request, assignment)) = state
            .wells
            .iter()
            .find(|((id, _), (request, _))| *id == plate_id && *request == input.request_id)
            .map(|(_, existing)| existing)
            .or_else(|| state.wells.get(&key))
        {
            return plate_wells::replay(assignment.clone(), *request, &input, &actor);
        }
        let assignment = PlateWellAssignment {
            well: input.well,
            revision: 0,
            sample_id: sample.id,
            accession_id,
            assigned_by: actor,
            assigned_at_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as i64,
        };
        state
            .wells
            .insert(key, (input.request_id, assignment.clone()));
        Ok(assignment)
    }
    async fn wells(&self, tenant_id: Uuid, plate_id: Uuid) -> Result<Vec<PlateWellAssignment>> {
        self.get(tenant_id, plate_id).await?;
        let state = self.inner.lock().unwrap();
        Ok(state
            .wells
            .iter()
            .filter(|((id, _), _)| *id == plate_id)
            .map(|(key, (_, original))| {
                state
                    .corrections
                    .get(key)
                    .and_then(|history| history.last())
                    .map_or(original, |(_, correction)| &correction.assignment)
                    .clone()
            })
            .collect())
    }
    async fn correct_well(
        &self,
        tenant_id: Uuid,
        plate_id: Uuid,
        well: &str,
        mut input: CorrectPlateWell,
        sample: Sample,
        actor: PlateRegistrar,
    ) -> Result<PlateWellCorrection> {
        let plate = self.get(tenant_id, plate_id).await?;
        plate_wells::require_96(&plate)?;
        let well = plate_wells::canonical_well(well)?;
        plate_wells::validate_correction(&mut input)?;
        let accession_id = plate_wells::accession(tenant_id, &sample, input.sample_id)?;
        let mut state = self.inner.lock().unwrap();
        let key = (plate_id, well.clone());
        let (_, original) = state.wells.get(&key).ok_or(ContractError::NotFound)?;
        if let Some((_, existing)) = state
            .corrections
            .iter()
            .filter(|((id, _), _)| *id == plate_id)
            .flat_map(|(_, history)| history)
            .find(|(request, _)| *request == input.request_id)
        {
            return plate_wells::replay_correction(existing.clone(), &well, &input, &actor);
        }
        let current = state
            .corrections
            .get(&key)
            .and_then(|history| history.last())
            .map_or(original, |(_, correction)| &correction.assignment);
        let revision = plate_wells::next_revision(current, &input)?;
        let correction = PlateWellCorrection {
            previous_sample_id: current.sample_id,
            previous_accession_id: current.accession_id,
            assignment: PlateWellAssignment {
                well,
                revision,
                sample_id: sample.id,
                accession_id,
                assigned_by: actor,
                assigned_at_ms: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as i64,
            },
            reason: input.reason,
        };
        state
            .corrections
            .entry(key)
            .or_default()
            .push((input.request_id, correction.clone()));
        Ok(correction)
    }
    async fn well_history(
        &self,
        tenant_id: Uuid,
        plate_id: Uuid,
        well: &str,
    ) -> Result<PlateWellHistory> {
        self.get(tenant_id, plate_id).await?;
        let key = (plate_id, plate_wells::canonical_well(well)?);
        let state = self.inner.lock().unwrap();
        let (_, original) = state.wells.get(&key).ok_or(ContractError::NotFound)?;
        let corrections = state
            .corrections
            .get(&key)
            .into_iter()
            .flatten()
            .map(|(_, correction)| correction.clone())
            .collect();
        Ok(PlateWellHistory {
            original: original.clone(),
            corrections,
        })
    }
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<Plate>> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .plates
            .values()
            .filter(|p| p.tenant_id == tenant_id)
            .cloned()
            .collect())
    }
    async fn find_page(
        &self,
        tenant_id: Uuid,
        filters: PlateFilters,
        limit: usize,
        offset: usize,
    ) -> Result<(usize, Vec<Plate>)> {
        let state = self.inner.lock().unwrap();
        let search = filters.search.as_deref().map(str::to_lowercase);
        let mut matching: Vec<_> = state
            .plates
            .values()
            .filter(|plate| {
                plate.tenant_id == tenant_id
                    && filters.id.is_none_or(|id| plate.id == id)
                    && filters.name.as_ref().is_none_or(|name| &plate.name == name)
                    && filters
                        .barcode
                        .as_ref()
                        .is_none_or(|barcode| plate.plate_barcode.as_ref() == Some(barcode))
                    && search.as_ref().is_none_or(|query| {
                        plate.name.to_lowercase().contains(query)
                            || plate
                                .plate_barcode
                                .as_ref()
                                .is_some_and(|barcode| barcode.to_lowercase().contains(query))
                    })
            })
            .collect();
        matching.sort_unstable_by_key(|plate| std::cmp::Reverse(plate.id));
        Ok((
            matching.len(),
            matching
                .into_iter()
                .skip(offset)
                .take(limit)
                .cloned()
                .collect(),
        ))
    }
    async fn count(&self, tenant_id: Uuid) -> Result<usize> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .plates
            .values()
            .filter(|p| p.tenant_id == tenant_id)
            .count())
    }
}

// --- ReferenceSet store ---

fn validate_assembly_pui(value: Option<&str>) -> Result<()> {
    if value.is_some_and(|value| {
        !(1..=256).contains(&value.len()) || !value.bytes().all(|byte| byte.is_ascii_graphic())
    }) {
        return Err(ContractError::Invalid(
            "Assembly PUI must have 1 to 256 printable ASCII characters without spaces".into(),
        ));
    }
    Ok(())
}

fn validate_reference_source(input: &RegisterReferenceSet) -> Result<()> {
    validate_assembly_pui(input.assembly_pui.as_deref())?;
    if input.assembly_pui.is_none() && (input.source_uri.is_some() || input.source_sha256.is_some())
    {
        return Err(ContractError::Invalid(
            "Supply the assembly PUI, report URL, and digest together".into(),
        ));
    }
    validate_source_report(input.source_uri.as_deref(), input.source_sha256.as_deref())
}

fn validate_source_report(source_uri: Option<&str>, source_sha256: Option<&str>) -> Result<()> {
    match (source_uri, source_sha256) {
        (None, None) => Ok(()),
        (Some(uri), Some(sha256)) => {
            let valid_uri = uri.len() <= 2048
                && uri.starts_with("https://")
                && uri.bytes().all(|byte| byte.is_ascii_graphic())
                && url::Url::parse(uri).is_ok_and(|url| {
                    url.host_str().is_some()
                        && url.username().is_empty()
                        && url.password().is_none()
                });
            if !valid_uri
                || sha256.len() != 64
                || !sha256
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            {
                return Err(ContractError::Invalid(
                    "Supply a credential-free HTTPS report URL and a lowercase SHA-256 digest"
                        .into(),
                ));
            }
            Ok(())
        }
        _ => Err(ContractError::Invalid(
            "Supply the source report URL and digest together".into(),
        )),
    }
}
/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemoryReferenceSetStore {
    inner: Arc<Mutex<HashMap<Uuid, ReferenceSet>>>,
    shares: Arc<Mutex<HashMap<Uuid, ReferenceSetShare>>>,
}
impl Default for InMemoryReferenceSetStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryReferenceSetStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            shares: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl ReferenceSetStore for InMemoryReferenceSetStore {
    async fn register(
        &self,
        tenant_id: Option<Uuid>,
        scope: String,
        input: RegisterReferenceSet,
    ) -> Result<ReferenceSet> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        match scope.as_str() {
            "platform" => {
                if tenant_id.is_some() {
                    return Err(ContractError::Invalid(
                        "platform records must have no owner".into(),
                    ));
                }
            }
            "tenant" => {
                if tenant_id.is_none() {
                    return Err(ContractError::Invalid(
                        "tenant records require owner".into(),
                    ));
                }
            }
            _ => return Err(ContractError::Invalid("invalid ownership scope".into())),
        }
        validate_reference_source(&input)?;
        let mut sets = self.inner.lock().unwrap();
        if input.assembly_pui.as_ref().is_some_and(|pui| {
            sets.values().any(|set| {
                set.owner_tenant_id == tenant_id && set.assembly_pui.as_ref() == Some(pui)
            })
        }) {
            return Err(ContractError::Conflict(
                "Assembly PUI already exists in this catalog".into(),
            ));
        }
        let r = ReferenceSet {
            id: Uuid::now_v7(),
            ownership_scope: scope,
            owner_tenant_id: tenant_id,
            name: input.name,
            assembly_pui: input.assembly_pui,
            source_uri: input.source_uri,
            source_sha256: input.source_sha256,
        };
        sets.insert(r.id, r.clone());
        Ok(r)
    }
    async fn get(&self, id: Uuid) -> Result<ReferenceSet> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn get_visible(&self, tenant_id: Option<Uuid>, id: Uuid) -> Result<ReferenceSet> {
        let r = self.get(id).await?;
        if r.ownership_scope == "platform" || r.owner_tenant_id == tenant_id {
            return Ok(r);
        }
        // shared?
        if let Some(owner) = r.owner_tenant_id
            && let Some(tid) = tenant_id
        {
            let shared = self.shares.lock().unwrap().values().any(|s| {
                s.reference_set_id == id
                    && s.owner_tenant_id == owner
                    && s.recipient_tenant_id == tid
                    && s.status == "active"
            });
            if shared {
                return Ok(r);
            }
        }
        Err(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<ReferenceSet>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_visible(&self, tenant_id: Option<Uuid>) -> Result<Vec<ReferenceSet>> {
        let items: Vec<ReferenceSet> = self.inner.lock().unwrap().values().cloned().collect();
        let mut out = Vec::new();
        for r in items {
            if r.ownership_scope == "platform" || r.owner_tenant_id == tenant_id {
                out.push(r);
                continue;
            }
            if let (Some(owner), Some(tid)) = (r.owner_tenant_id, tenant_id) {
                let shared = self.shares.lock().unwrap().values().any(|s| {
                    s.reference_set_id == r.id
                        && s.owner_tenant_id == owner
                        && s.recipient_tenant_id == tid
                        && s.status == "active"
                });
                if shared {
                    out.push(r);
                }
            }
        }
        Ok(out)
    }
    async fn grant_share(
        &self,
        owner_tenant_id: Uuid,
        granted_by: Option<Uuid>,
        input: RegisterReferenceSetShare,
    ) -> Result<ReferenceSetShare> {
        // validate parent exists and owned by owner
        let rs = self.get(input.reference_set_id).await?;
        if rs.ownership_scope == "platform" {
            return Err(ContractError::Invalid(
                "platform reference sets cannot be shared".into(),
            ));
        }
        if rs.owner_tenant_id != Some(owner_tenant_id) {
            return Err(ContractError::Invalid("not owner".into()));
        }
        if input.recipient_tenant_id == owner_tenant_id {
            return Err(ContractError::Invalid("cannot grant to self".into()));
        }
        // recipient valid tenant? cannot validate tenants here; assume valid
        let share = ReferenceSetShare {
            id: Uuid::now_v7(),
            reference_set_id: input.reference_set_id,
            owner_tenant_id,
            recipient_tenant_id: input.recipient_tenant_id,
            granted_by,
            created_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs() as i64,
            status: "active".into(),
        };
        self.shares.lock().unwrap().insert(share.id, share.clone());
        Ok(share)
    }
    async fn revoke_share(
        &self,
        owner_tenant_id: Uuid,
        reference_set_id: Uuid,
        recipient_tenant_id: Uuid,
    ) -> Result<()> {
        // mark active shares revoked
        let mut shares = self.shares.lock().unwrap();
        for s in shares.values_mut() {
            if s.reference_set_id == reference_set_id
                && s.owner_tenant_id == owner_tenant_id
                && s.recipient_tenant_id == recipient_tenant_id
                && s.status == "active"
            {
                s.status = "revoked".into();
            }
        }
        Ok(())
    }
    async fn list_shares(
        &self,
        owner_tenant_id: Uuid,
        reference_set_id: Uuid,
    ) -> Result<Vec<ReferenceSetShare>> {
        Ok(self
            .shares
            .lock()
            .unwrap()
            .values()
            .filter(|s| {
                s.owner_tenant_id == owner_tenant_id && s.reference_set_id == reference_set_id
            })
            .cloned()
            .collect())
    }
    async fn has_share(&self, recipient_tenant_id: Uuid, reference_set_id: Uuid) -> Result<bool> {
        Ok(self.shares.lock().unwrap().values().any(|s| {
            s.reference_set_id == reference_set_id
                && s.recipient_tenant_id == recipient_tenant_id
                && s.status == "active"
        }))
    }
}

// --- GenomeMap store ---
/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemoryGenomeMapStore {
    inner: Arc<Mutex<HashMap<Uuid, GenomeMap>>>,
    reference_set_store: Option<Arc<dyn ReferenceSetStore>>,
}
impl Default for InMemoryGenomeMapStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryGenomeMapStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            reference_set_store: None,
        }
    }
    /// Create wired to a reference set store.
    pub fn new_with_store(reference_set_store: Arc<dyn ReferenceSetStore>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            reference_set_store: Some(reference_set_store),
        }
    }
    /// Set reference set store.
    pub fn set_reference_set_store(&mut self, store: Arc<dyn ReferenceSetStore>) {
        self.reference_set_store = Some(store);
    }
}
#[async_trait]
impl GenomeMapStore for InMemoryGenomeMapStore {
    async fn register(
        &self,
        tenant_id: Option<Uuid>,
        scope: String,
        input: RegisterGenomeMap,
    ) -> Result<GenomeMap> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        match scope.as_str() {
            "platform" => {
                if tenant_id.is_some() {
                    return Err(ContractError::Invalid(
                        "platform records must have no owner".into(),
                    ));
                }
            }
            "tenant" => {
                if tenant_id.is_none() {
                    return Err(ContractError::Invalid(
                        "tenant records require owner".into(),
                    ));
                }
            }
            _ => return Err(ContractError::Invalid("invalid ownership scope".into())),
        }
        let mut scope = scope;
        let mut tenant_id = tenant_id;
        if let Some(rsid) = input.reference_set_id
            && let Some(store) = &self.reference_set_store
        {
            let parent = store
                .get(rsid)
                .await
                .map_err(|_| ContractError::Invalid("reference set not found".into()))?;
            scope = parent.ownership_scope.clone();
            tenant_id = parent.owner_tenant_id;
        }
        let g = GenomeMap {
            id: Uuid::now_v7(),
            ownership_scope: scope,
            owner_tenant_id: tenant_id,
            reference_set_id: input.reference_set_id,
            name: input.name,
            species: input.species,
        };
        self.inner.lock().unwrap().insert(g.id, g.clone());
        Ok(g)
    }
    async fn get(&self, id: Uuid) -> Result<GenomeMap> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn get_visible(&self, tenant_id: Option<Uuid>, id: Uuid) -> Result<GenomeMap> {
        let g = self.get(id).await?;
        if self.is_visible(tenant_id, &g).await {
            Ok(g)
        } else {
            Err(ContractError::NotFound)
        }
    }
    async fn list(&self) -> Result<Vec<GenomeMap>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_visible(&self, tenant_id: Option<Uuid>) -> Result<Vec<GenomeMap>> {
        let items: Vec<GenomeMap> = self.inner.lock().unwrap().values().cloned().collect();
        let mut out = Vec::new();
        for g in items {
            if self.is_visible(tenant_id, &g).await {
                out.push(g);
            }
        }
        Ok(out)
    }
}
impl InMemoryGenomeMapStore {
    async fn is_visible(&self, tenant_id: Option<Uuid>, g: &GenomeMap) -> bool {
        if g.ownership_scope == "platform" {
            return true;
        }
        if g.owner_tenant_id == tenant_id {
            return true;
        }
        if let Some(rsid) = g.reference_set_id
            && let Some(store) = &self.reference_set_store
            && store.get_visible(tenant_id, rsid).await.is_ok()
        {
            return true;
        }
        false
    }
}

// --- VendorSample store ---
/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemoryVendorSampleStore {
    inner: Arc<Mutex<HashMap<Uuid, VendorSample>>>,
}
impl Default for InMemoryVendorSampleStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryVendorSampleStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl VendorSampleStore for InMemoryVendorSampleStore {
    async fn register(&self, tenant_id: Uuid, input: RegisterVendorSample) -> Result<VendorSample> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let v = VendorSample {
            id: Uuid::now_v7(),
            tenant_id,
            name: input.name,
            order_id: input.order_id,
            status: input.status,
        };
        self.inner.lock().unwrap().insert(v.id, v.clone());
        Ok(v)
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<VendorSample> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .filter(|v| v.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<VendorSample>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<VendorSample>> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|v| v.tenant_id == tenant_id)
            .cloned()
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<VendorSample>> {
        let all: Vec<VendorSample> = self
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

// --- AlleleMatrix store ---
/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemoryAlleleMatrixStore {
    inner: Arc<Mutex<HashMap<Uuid, AlleleMatrix>>>,
}
impl Default for InMemoryAlleleMatrixStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryAlleleMatrixStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl AlleleMatrixStore for InMemoryAlleleMatrixStore {
    async fn register(&self, tenant_id: Uuid, input: RegisterAlleleMatrix) -> Result<AlleleMatrix> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let a = AlleleMatrix {
            id: Uuid::now_v7(),
            tenant_id,
            name: input.name,
            data: input.data,
        };
        self.inner.lock().unwrap().insert(a.id, a.clone());
        Ok(a)
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<AlleleMatrix> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .filter(|a| a.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<AlleleMatrix>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<AlleleMatrix>> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|a| a.tenant_id == tenant_id)
            .cloned()
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<AlleleMatrix>> {
        let all: Vec<AlleleMatrix> = self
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

// --- MarkerPosition store ---
/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemoryMarkerPositionStore {
    inner: Arc<Mutex<HashMap<Uuid, MarkerPosition>>>,
}
impl Default for InMemoryMarkerPositionStore {
    fn default() -> Self {
        Self::new()
    }
}
impl InMemoryMarkerPositionStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl MarkerPositionStore for InMemoryMarkerPositionStore {
    async fn register(
        &self,
        tenant_id: Uuid,
        input: RegisterMarkerPosition,
    ) -> Result<MarkerPosition> {
        let m = MarkerPosition {
            id: Uuid::now_v7(),
            tenant_id,
            variant_id: input.variant_id,
            map_id: input.map_id,
            linkage_group_name: input.linkage_group_name,
            position: input.position,
        };
        self.inner.lock().unwrap().insert(m.id, m.clone());
        Ok(m)
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<MarkerPosition> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .filter(|m| m.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<MarkerPosition>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<MarkerPosition>> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|m| m.tenant_id == tenant_id)
            .cloned()
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<MarkerPosition>> {
        let all: Vec<MarkerPosition> = self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|m| m.tenant_id == tenant_id)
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
            .filter(|m| m.tenant_id == tenant_id)
            .count())
    }
}

/// Application state for genotyping routes.
#[derive(Clone)]
pub struct AppState {
    /// Store handle.
    pub sample_store: Arc<dyn SampleStore>,
    /// PostgreSQL sample interoperability.
    pub brapi_sample_store: Option<Arc<PgSampleStore>>,
    /// Public observation-unit lookup for verifying sample provenance.
    pub observation_unit_store: Arc<dyn aum_contracts::ObservationUnitStore>,
    /// Store handle.
    pub variant_set_store: Arc<dyn VariantSetStore>,
    /// Store handle.
    pub call_set_store: Arc<dyn CallSetStore>,
    /// Store handle.
    pub variant_store: Arc<dyn GenVariantStore>,
    /// Store handle.
    pub marker_position_store: Arc<dyn MarkerPositionStore>,
    /// Store handle.
    pub call_store: Arc<dyn CallStore>,
    /// Store handle.
    pub reference_store: Arc<dyn ReferenceStore>,
    /// Store handle.
    pub plate_store: Arc<dyn PlateStore>,
    /// Authoritative store for transactional plate maps in PostgreSQL mode.
    pub plate_map_store: Option<Arc<PgPlateStore>>,
    /// Store handle.
    pub reference_set_store: Arc<dyn ReferenceSetStore>,
    /// PostgreSQL projection of the visible reference catalog.
    pub reference_catalog: Option<Arc<PgReferenceCatalog>>,
    /// PostgreSQL genotype dataset exchange.
    pub genotype_exchange: Option<Arc<PgGenotypeExchange>>,
    /// Store handle.
    pub genome_map_store: Arc<dyn GenomeMapStore>,
    /// Store handle.
    pub vendor_sample_store: Arc<dyn VendorSampleStore>,
    /// Store handle.
    pub allele_matrix_store: Arc<dyn AlleleMatrixStore>,
    /// Search job store.
    pub search_store: Arc<dyn aum_search::SearchJobStore>,
    /// Search configuration.
    pub search_config: aum_search::SearchConfig,
}

/// Background worker that processes queued genotyping search jobs.
pub async fn run_genotyping_search_worker(state: crate::AppState) {
    let worker_id = format!("geno-search-worker-{}", uuid::Uuid::now_v7());
    loop {
        let _ = state.search_store.recover_abandoned().await;
        let _ = state.search_store.expire_jobs().await;
        let _ = state.search_store.cleanup_expired().await;
        match state
            .search_store
            .claim_job_for_entities(
                worker_id.clone(),
                state.search_config.worker_lease_seconds,
                state.search_config.max_attempts,
                &["samples", "variants"],
            )
            .await
        {
            Ok(Some(job)) => {
                let tenant_id = job.tenant_id;
                let result: std::result::Result<Vec<serde_json::Value>, String> =
                    match job.entity.as_str() {
                        "samples" => {
                            let req: crate::brapi::SampleSearchRequest =
                                serde_json::from_value(job.filter.clone()).unwrap_or_default();
                            let all = state
                                .sample_store
                                .list_by_tenant(tenant_id)
                                .await
                                .unwrap_or_default();
                            Ok(all
                            .iter()
                            .filter(|x| {
                                req.sample_names
                                    .as_ref()
                                    .map(|ns| ns.iter().any(|n| x.name.contains(n)))
                                    .unwrap_or(true)
                            })
                            .map(|x| serde_json::json!({"sampleDbId": x.id, "sampleName": x.name}))
                            .collect())
                        }
                        "variants" => {
                            let req: crate::brapi::VariantSearchRequest =
                                serde_json::from_value(job.filter.clone()).unwrap_or_default();
                            let all = state
                                .variant_store
                                .list_by_tenant(tenant_id)
                                .await
                                .unwrap_or_default();
                            Ok(all
                            .iter()
                            .filter(|x| {
                                req.variant_names
                                    .as_ref()
                                    .map(|ns| ns.iter().any(|n| x.name.contains(n)))
                                    .unwrap_or(true)
                            })
                            .map(
                                |x| serde_json::json!({"variantDbId": x.id, "variantName": x.name}),
                            )
                            .collect())
                        }
                        _ => Err("unknown entity".to_string()),
                    };
                match result {
                    Ok(data) => {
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
                    Err(e) => {
                        let _ = state
                            .search_store
                            .fail_job(
                                job.id,
                                job.lease_token,
                                serde_json::json!({"message": e}),
                                false,
                            )
                            .await;
                    }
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
