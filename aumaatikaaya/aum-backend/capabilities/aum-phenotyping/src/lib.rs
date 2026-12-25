//! Phenotyping capability: traits, methods, variables, scales, observation units, observations, images, ontologies, events.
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
mod field_measurements;
/// Re-exports of phenotyping domain contracts.
pub mod interface;
/// PostgreSQL-backed store implementations.
pub mod pg;
mod plot_events;
mod plot_images;
/// Native study grid import contract.
pub mod plot_layout;
/// REST API route handlers.
pub mod routes;
/// Organization-scoped standardized observation variables.
pub mod standard_variables;

const IMAGES_UNAVAILABLE: &str =
    "Plot images are unavailable. Storage and retention policies are pending.";

pub use pg::PgMethodStore;
pub use pg::PgObservationStore;
pub use pg::PgObservationUnitStore;
pub use pg::PgOntologyStore;
pub use pg::PgPEventStore;
pub use pg::PgPImageStore;
pub use pg::PgScaleStore;
pub use pg::PgTraitStore;
pub use pg::PgVariableStore;
pub use plot_images::PlotImageStore;
pub use routes::ApiDoc;
pub use routes::routes;

use async_trait::async_trait;
use aum_contracts::{
    ContractError, CorrectObservation, FieldBatchReading, FieldBatchSource, FieldBatchSummary,
    FieldTrait, ObservationCorrection, ObservationEditor, RegisterFieldMeasurementBatch,
    RegisterFieldTrait, Result,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

pub use aum_contracts::{
    Method, MethodStore, Observation, ObservationStore, ObservationUnit, ObservationUnitStore,
    Ontology, OntologyStore, PEvent, PEventStore, PImage, PImageStore, RegisterMethod,
    RegisterObservation, RegisterObservationUnit, RegisterOntology, RegisterPEvent, RegisterPImage,
    RegisterScale, RegisterTrait, RegisterVariable, Scale, ScaleStore, Trait, TraitStore, Variable,
    VariableStore,
};

// --- Trait store ---
/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemoryTraitStore {
    inner: Arc<Mutex<HashMap<Uuid, Trait>>>,
}
impl Default for InMemoryTraitStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryTraitStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl TraitStore for InMemoryTraitStore {
    async fn register(&self, input: RegisterTrait) -> Result<Trait> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let t = Trait {
            id: Uuid::now_v7(),
            name: input.name,
            description: input.description,
        };
        self.inner.lock().unwrap().insert(t.id, t.clone());
        Ok(t)
    }
    async fn get(&self, id: Uuid) -> Result<Trait> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Trait>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Trait>> {
        let all: Vec<Trait> = self.inner.lock().unwrap().values().cloned().collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self) -> Result<usize> {
        Ok(self.inner.lock().unwrap().len())
    }
}

// --- Method store ---
/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemoryMethodStore {
    inner: Arc<Mutex<HashMap<Uuid, Method>>>,
}
impl Default for InMemoryMethodStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryMethodStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl MethodStore for InMemoryMethodStore {
    async fn register(&self, input: RegisterMethod) -> Result<Method> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let m = Method {
            id: Uuid::now_v7(),
            name: input.name,
            description: input.description,
        };
        self.inner.lock().unwrap().insert(m.id, m.clone());
        Ok(m)
    }
    async fn get(&self, id: Uuid) -> Result<Method> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Method>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Method>> {
        let all: Vec<Method> = self.inner.lock().unwrap().values().cloned().collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self) -> Result<usize> {
        Ok(self.inner.lock().unwrap().len())
    }
}

// --- Variable store ---
/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemoryVariableStore {
    inner: Arc<Mutex<HashMap<Uuid, Variable>>>,
}
impl Default for InMemoryVariableStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryVariableStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl VariableStore for InMemoryVariableStore {
    async fn register(&self, input: RegisterVariable) -> Result<Variable> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let v = Variable {
            id: Uuid::now_v7(),
            name: input.name,
            trait_id: input.trait_id,
        };
        self.inner.lock().unwrap().insert(v.id, v.clone());
        Ok(v)
    }
    async fn get(&self, id: Uuid) -> Result<Variable> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Variable>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Variable>> {
        let all: Vec<Variable> = self.inner.lock().unwrap().values().cloned().collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self) -> Result<usize> {
        Ok(self.inner.lock().unwrap().len())
    }
}

// --- AppState holds all three stores ---

// --- Scale store ---
/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemoryScaleStore {
    inner: Arc<Mutex<HashMap<Uuid, Scale>>>,
}
impl Default for InMemoryScaleStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryScaleStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl ScaleStore for InMemoryScaleStore {
    async fn register(&self, input: RegisterScale) -> Result<Scale> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let sc = Scale {
            id: Uuid::now_v7(),
            name: input.name,
            data_type: input.data_type,
            unit: input
                .unit
                .as_deref()
                .map(|unit| standard_variables::validate_text(unit, 32, "a scale unit"))
                .transpose()?,
        };
        self.inner.lock().unwrap().insert(sc.id, sc.clone());
        Ok(sc)
    }
    async fn get(&self, id: Uuid) -> Result<Scale> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Scale>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Scale>> {
        let all: Vec<Scale> = self.inner.lock().unwrap().values().cloned().collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self) -> Result<usize> {
        Ok(self.inner.lock().unwrap().len())
    }
}

// --- ObservationUnit store ---
/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemoryObservationUnitStore {
    inner: Arc<Mutex<HashMap<Uuid, ObservationUnit>>>,
}
impl Default for InMemoryObservationUnitStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryObservationUnitStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl ObservationUnitStore for InMemoryObservationUnitStore {
    async fn register(
        &self,
        tenant_id: Uuid,
        input: RegisterObservationUnit,
    ) -> Result<ObservationUnit> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let u = ObservationUnit {
            id: Uuid::now_v7(),
            tenant_id,
            name: input.name,
            study_id: input.study_id,
            accession_id: input.accession_id,
            grid_position: None,
        };
        self.inner.lock().unwrap().insert(u.id, u.clone());
        Ok(u)
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<ObservationUnit> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .filter(|u| u.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<ObservationUnit>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<ObservationUnit>> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|u| u.tenant_id == tenant_id)
            .cloned()
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<ObservationUnit>> {
        let all: Vec<ObservationUnit> = self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|u| u.tenant_id == tenant_id)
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
            .filter(|u| u.tenant_id == tenant_id)
            .count())
    }
}

// --- Observation store ---
#[derive(Default)]
struct InMemoryMeasurements {
    records: HashMap<Uuid, Observation>,
    traits: HashMap<Uuid, Vec<FieldTrait>>,
    corrections: HashMap<Uuid, Vec<(Uuid, ObservationCorrection)>>,
    batches: HashMap<(Uuid, Uuid), InMemoryFieldBatch>,
}

struct InMemoryFieldBatch {
    input: RegisterFieldMeasurementBatch,
    summary: FieldBatchSummary,
    observation_ids: Vec<Uuid>,
}

/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemoryObservationStore {
    inner: Arc<Mutex<InMemoryMeasurements>>,
    germplasm: Option<Arc<dyn aum_contracts::GermplasmStore>>,
}
impl Default for InMemoryObservationStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryObservationStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(InMemoryMeasurements::default())),
            germplasm: None,
        }
    }
    /// Create a new in-memory store wired to the supplied germplasm store.
    pub fn new_with_store(germplasm: Arc<dyn aum_contracts::GermplasmStore>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(InMemoryMeasurements::default())),
            germplasm: Some(germplasm),
        }
    }
    /// Supply the Germplasm store used for accession validation.
    pub fn set_germplasm_store(&mut self, store: Arc<dyn aum_contracts::GermplasmStore>) {
        self.germplasm = Some(store);
    }
}
#[async_trait]
impl ObservationStore for InMemoryObservationStore {
    async fn register(
        &self,
        tenant_id: Uuid,
        mut input: RegisterObservation,
    ) -> Result<Observation> {
        if let Some(aid) = input.accession_id
            && let Some(store) = &self.germplasm
        {
            store
                .get(tenant_id, aid)
                .await
                .map_err(|_| ContractError::Invalid("accession not found for tenant".into()))?;
        }
        let mut state = self.inner.lock().unwrap();
        if let Some(id) = input.field_trait_id {
            let field = state
                .traits
                .get(&tenant_id)
                .and_then(|traits| traits.iter().find(|field| field.id == id))
                .ok_or(ContractError::NotFound)?;
            input.trait_name = Some(field.name.clone());
            input.unit = Some(field.unit.clone());
        }
        validate_measurement(&input)?;
        let id = input.request_id.unwrap_or_else(Uuid::now_v7);
        if let Some(existing) = state.records.get(&id) {
            let original = state
                .corrections
                .get(&id)
                .and_then(|history| history.first())
                .map_or(existing, |(_, first)| &first.before);
            return if existing.tenant_id == tenant_id && same_measurement(original, &input) {
                Ok(existing.clone())
            } else {
                Err(field_measurements::request_conflict())
            };
        }
        let o = Observation {
            id,
            tenant_id,
            observation_unit_id: input.observation_unit_id,
            accession_id: input.accession_id,
            variable_id: input.variable_id,
            value: input.value,
            unit: input.unit,
            trait_name: input.trait_name,
            field_trait_id: input.field_trait_id,
            revision: 0,
        };
        state.records.insert(o.id, o.clone());
        Ok(o)
    }
    async fn register_field_batch(
        &self,
        tenant_id: Uuid,
        input: RegisterFieldMeasurementBatch,
        plots: Vec<ObservationUnit>,
        actor: ObservationEditor,
        source: FieldBatchSource,
    ) -> Result<usize> {
        let mut state = self.inner.lock().unwrap();
        let key = (tenant_id, input.request_id);
        let count = input.rows.len();
        if let Some(previous) = state.batches.get(&key) {
            return if previous.summary.source == source
                && field_measurements::same_batch(
                    previous.input.study_id,
                    &previous.input.rows,
                    &previous.summary.actor,
                    &input,
                    &actor,
                ) {
                Ok(count)
            } else {
                Err(ContractError::Conflict(
                    "This batch ID was used for a different submission".into(),
                ))
            };
        }
        let mut records = Vec::with_capacity(count);
        for (index, row) in input.rows.iter().enumerate() {
            let accession_id = plots
                .iter()
                .find(|plot| {
                    plot.id == row.observation_unit_id
                        && plot.study_id == Some(input.study_id)
                        && plot.tenant_id == tenant_id
                })
                .and_then(|plot| plot.accession_id)
                .ok_or_else(|| {
                    field_measurements::batch_row_error(
                        index,
                        "Choose an assigned plot in this study",
                    )
                })?;
            let field = state
                .traits
                .get(&tenant_id)
                .and_then(|traits| traits.iter().find(|field| field.id == row.field_trait_id))
                .ok_or_else(|| {
                    field_measurements::batch_row_error(index, "Choose an available trait")
                })?;
            let id = Uuid::now_v7();
            records.push((
                id,
                Observation {
                    id,
                    tenant_id,
                    observation_unit_id: Some(row.observation_unit_id),
                    accession_id: Some(accession_id),
                    variable_id: None,
                    value: Some(row.value.clone()),
                    unit: Some(field.unit.clone()),
                    trait_name: Some(field.name.clone()),
                    field_trait_id: Some(field.id),
                    revision: 0,
                },
            ));
        }
        let observation_ids = records.iter().map(|(id, _)| *id).collect();
        let summary = FieldBatchSummary {
            id: input.request_id,
            actor,
            source,
            reading_count: count,
            recorded_at_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as i64,
        };
        state.records.extend(records);
        state.batches.insert(
            key,
            InMemoryFieldBatch {
                input,
                summary,
                observation_ids,
            },
        );
        Ok(count)
    }
    async fn field_batches(
        &self,
        tenant_id: Uuid,
        study_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<FieldBatchSummary>> {
        let state = self.inner.lock().unwrap();
        let mut batches: Vec<_> = state
            .batches
            .iter()
            .filter(|((tenant, _), batch)| *tenant == tenant_id && batch.input.study_id == study_id)
            .map(|(_, batch)| &batch.summary)
            .collect();
        batches.sort_unstable_by_key(|batch| std::cmp::Reverse((batch.recorded_at_ms, batch.id)));
        Ok(batches
            .into_iter()
            .skip(offset)
            .take(limit)
            .cloned()
            .collect())
    }
    async fn field_batch_readings(
        &self,
        tenant_id: Uuid,
        study_id: Uuid,
        id: Uuid,
    ) -> Result<Vec<FieldBatchReading>> {
        let state = self.inner.lock().unwrap();
        let batch = state
            .batches
            .get(&(tenant_id, id))
            .filter(|batch| batch.input.study_id == study_id)
            .ok_or(ContractError::NotFound)?;
        Ok(batch
            .input
            .rows
            .iter()
            .cloned()
            .zip(&batch.observation_ids)
            .map(|(submitted, &observation_id)| {
                let current = state
                    .records
                    .get(&observation_id)
                    .filter(|row| row.tenant_id == tenant_id)
                    .cloned();
                let original = state
                    .corrections
                    .get(&observation_id)
                    .and_then(|entries| entries.first())
                    .map(|(_, correction)| correction.before.clone())
                    .or_else(|| current.as_ref().filter(|row| row.revision == 0).cloned());
                FieldBatchReading {
                    observation_id,
                    submitted,
                    original,
                    current,
                }
            })
            .collect())
    }
    async fn field_traits(&self, tenant_id: Uuid) -> Result<Vec<FieldTrait>> {
        let mut traits = self
            .inner
            .lock()
            .unwrap()
            .traits
            .get(&tenant_id)
            .cloned()
            .unwrap_or_default();
        traits.sort_unstable_by_key(|item| item.name.to_lowercase());
        Ok(traits)
    }

    async fn register_field_trait(
        &self,
        tenant_id: Uuid,
        input: RegisterFieldTrait,
    ) -> Result<FieldTrait> {
        let input = field_measurements::validate_trait(input)?;
        let mut state = self.inner.lock().unwrap();
        let definitions = state.traits.entry(tenant_id).or_default();
        if let Some(existing) = definitions
            .iter()
            .find(|item| item.name.to_lowercase() == input.name.to_lowercase())
        {
            return if existing.unit == input.unit {
                Ok(existing.clone())
            } else {
                Err(field_measurements::trait_conflict(&existing.unit))
            };
        }
        let field = FieldTrait {
            id: Uuid::now_v7(),
            name: input.name,
            unit: input.unit,
            variable: None,
        };
        definitions.push(field.clone());
        Ok(field)
    }

    async fn correct(
        &self,
        tenant_id: Uuid,
        id: Uuid,
        mut input: CorrectObservation,
        target: ObservationUnit,
        actor: ObservationEditor,
    ) -> Result<Observation> {
        field_measurements::validate_correction(&mut input)?;
        let mut state = self.inner.lock().unwrap();
        let before = state
            .records
            .get(&id)
            .filter(|record| record.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)?;
        if let Some((_, entry)) = state.corrections.get(&id).and_then(|history| {
            history
                .iter()
                .find(|(request, _)| *request == input.request_id)
        }) {
            return if field_measurements::is_retry(entry, &input, &actor) {
                Ok(before.clone())
            } else {
                Err(field_measurements::request_conflict())
            };
        }
        let field = state
            .traits
            .get(&tenant_id)
            .and_then(|definitions| {
                definitions
                    .iter()
                    .find(|field| field.id == input.field_trait_id)
            })
            .cloned()
            .ok_or(ContractError::NotFound)?;
        let after = field_measurements::corrected(before, &input, &target, field)?;
        let entry = ObservationCorrection {
            before: before.clone(),
            after: after.clone(),
            actor,
            reason: input.reason,
            changed_at_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as i64,
        };
        state
            .corrections
            .entry(id)
            .or_default()
            .push((input.request_id, entry));
        state.records.insert(id, after.clone());
        Ok(after)
    }

    async fn corrections(&self, tenant_id: Uuid, id: Uuid) -> Result<Vec<ObservationCorrection>> {
        let state = self.inner.lock().unwrap();
        if state
            .records
            .get(&id)
            .is_none_or(|row| row.tenant_id != tenant_id)
        {
            return Err(ContractError::NotFound);
        }
        Ok(state
            .corrections
            .get(&id)
            .into_iter()
            .flatten()
            .map(|(_, item)| item.clone())
            .collect())
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<Observation> {
        self.inner
            .lock()
            .unwrap()
            .records
            .get(&id)
            .cloned()
            .filter(|o| o.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Observation>> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .records
            .values()
            .cloned()
            .collect())
    }
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<Observation>> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .records
            .values()
            .filter(|o| o.tenant_id == tenant_id)
            .cloned()
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Observation>> {
        let all: Vec<Observation> = self
            .inner
            .lock()
            .unwrap()
            .records
            .values()
            .filter(|o| o.tenant_id == tenant_id)
            .cloned()
            .collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self, tenant_id: Uuid) -> Result<usize> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .records
            .values()
            .filter(|o| o.tenant_id == tenant_id)
            .count())
    }
}

// --- Image store ---
/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemoryPImageStore {
    inner: Arc<Mutex<HashMap<Uuid, PImage>>>,
}
impl Default for InMemoryPImageStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryPImageStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl PImageStore for InMemoryPImageStore {
    async fn register(&self, input: RegisterPImage) -> Result<PImage> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let i = PImage {
            id: Uuid::now_v7(),
            name: input.name,
            content_url: input.content_url,
        };
        self.inner.lock().unwrap().insert(i.id, i.clone());
        Ok(i)
    }
    async fn get(&self, id: Uuid) -> Result<PImage> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<PImage>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<PImage>> {
        let all: Vec<PImage> = self.inner.lock().unwrap().values().cloned().collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self) -> Result<usize> {
        Ok(self.inner.lock().unwrap().len())
    }
}

// --- Ontology store ---
/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemoryOntologyStore {
    inner: Arc<Mutex<HashMap<Uuid, Ontology>>>,
}
impl Default for InMemoryOntologyStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryOntologyStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl OntologyStore for InMemoryOntologyStore {
    async fn register(&self, input: RegisterOntology) -> Result<Ontology> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let o = Ontology {
            id: Uuid::now_v7(),
            name: input.name,
            version: input.version,
        };
        self.inner.lock().unwrap().insert(o.id, o.clone());
        Ok(o)
    }
    async fn get(&self, id: Uuid) -> Result<Ontology> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Ontology>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Ontology>> {
        let all: Vec<Ontology> = self.inner.lock().unwrap().values().cloned().collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self) -> Result<usize> {
        Ok(self.inner.lock().unwrap().len())
    }
}

// --- Event store ---
/// In-memory store for development and testing.
#[derive(Clone)]
pub struct InMemoryPEventStore {
    inner: Arc<Mutex<HashMap<Uuid, PEvent>>>,
}
impl Default for InMemoryPEventStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryPEventStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl PEventStore for InMemoryPEventStore {
    async fn register(&self, tenant_id: Uuid, input: RegisterPEvent) -> Result<PEvent> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let e = PEvent {
            id: Uuid::now_v7(),
            tenant_id,
            name: input.name,
            event_type: input.event_type,
            observation_unit_id: input.observation_unit_id,
        };
        self.inner.lock().unwrap().insert(e.id, e.clone());
        Ok(e)
    }
    async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<PEvent> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .filter(|e| e.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<PEvent>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<PEvent>> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|e| e.tenant_id == tenant_id)
            .cloned()
            .collect())
    }
    async fn list_paginated(
        &self,
        tenant_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<PEvent>> {
        let all: Vec<PEvent> = self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|e| e.tenant_id == tenant_id)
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
            .filter(|e| e.tenant_id == tenant_id)
            .count())
    }
}

/// Application state for phenotyping routes.
#[derive(Clone)]
pub struct AppState {
    /// Store handle.
    pub trait_store: Arc<dyn TraitStore>,
    /// Store handle.
    pub method_store: Arc<dyn MethodStore>,
    /// Store handle.
    pub variable_store: Arc<dyn VariableStore>,
    /// Store handle.
    pub scale_store: Arc<dyn ScaleStore>,
    /// Store handle.
    pub observation_unit_store: Arc<dyn ObservationUnitStore>,
    /// Transactional plot layout store, available in PostgreSQL mode.
    pub plot_layout_store: Option<Arc<dyn plot_layout::PlotLayoutStore>>,
    /// Observation variable definitions, available in PostgreSQL mode.
    pub standard_variable_store: Option<Arc<dyn standard_variables::StandardVariableStore>>,
    /// PostgreSQL observation store for fieldbook reads and creation receipts.
    pub fieldbook_read_store: Option<Arc<PgObservationStore>>,
    /// Store handle.
    pub observation_store: Arc<dyn ObservationStore>,
    /// Store handle.
    pub image_store: Arc<dyn PImageStore>,
    /// Store handle.
    pub ontology_store: Arc<dyn OntologyStore>,
    /// Store handle.
    pub event_store: Arc<dyn PEventStore>,
    /// PostgreSQL scientific plot events over the Phenotyping event store.
    pub plot_event_store: Option<Arc<PgPEventStore>>,
    /// Upload and retrieval of images for assigned plots with an explicitly configured store.
    pub plot_image_store: Option<Arc<PlotImageStore>>,
    /// Operator opt-in for publishing the BrAPI metadata-only image profile.
    pub brapi_plot_image_reads: bool,
    /// Owning study registry.
    pub study_store: Arc<dyn aum_contracts::StudyStore>,
    /// Accession registry used for plot assignment.
    pub germplasm_store: Arc<dyn aum_contracts::GermplasmStore>,
    /// Study access store (for participation enforcement).
    pub study_access_store: Arc<dyn aum_contracts::StudyAccessStore>,
    /// Search job store.
    pub search_store: Arc<dyn aum_search::SearchJobStore>,
    /// Search configuration.
    pub search_config: aum_search::SearchConfig,
}

fn same_measurement(row: &Observation, input: &RegisterObservation) -> bool {
    row.observation_unit_id == input.observation_unit_id
        && row.accession_id == input.accession_id
        && row.variable_id == input.variable_id
        && row.value == input.value
        && row.unit == input.unit
        && row.trait_name == input.trait_name
        && row.field_trait_id == input.field_trait_id
}

pub(crate) fn validate_measurement(input: &RegisterObservation) -> Result<()> {
    if let Some(trait_name) = &input.trait_name
        && (trait_name.trim().is_empty()
            || trait_name.chars().count() > 128
            || input.observation_unit_id.is_none()
            || input
                .unit
                .as_deref()
                .is_none_or(|unit| unit.trim().is_empty() || unit.chars().count() > 32)
            || !input
                .value
                .as_deref()
                .and_then(|value| value.parse::<f64>().ok())
                .is_some_and(f64::is_finite))
    {
        return Err(ContractError::Invalid(
            "Enter a trait name, a finite numeric value, a unit, and a plot".into(),
        ));
    }
    Ok(())
}

/// Background worker that processes queued phenotyping search jobs.
pub async fn run_phenotyping_search_worker(state: crate::AppState) {
    let worker_id = format!("pheno-search-worker-{}", uuid::Uuid::now_v7());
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
                &["observations"],
            )
            .await
        {
            Ok(Some(job)) => {
                let tenant_id = job.tenant_id;
                let result: std::result::Result<Vec<serde_json::Value>, String> =
                    match job.entity.as_str() {
                        "observations" => {
                            let req: crate::brapi::ObservationSearchRequest =
                                serde_json::from_value(job.filter.clone()).unwrap_or_default();
                            let all = state
                                .observation_store
                                .list_by_tenant(tenant_id)
                                .await
                                .unwrap_or_default();
                            Ok(all
                                .iter()
                                .filter(|x| {
                                    req.observation_db_ids
                                        .as_ref()
                                        .map(|ids| ids.iter().any(|id| x.id.to_string() == *id))
                                        .unwrap_or(true)
                                })
                                .map(crate::brapi::observation_json)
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
