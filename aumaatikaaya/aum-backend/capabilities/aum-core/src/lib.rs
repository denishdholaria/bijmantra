//! Core capability: programs, studies, trials, locations, people, seasons, lists, common crop names.
//!
//! Owner: BijMantra contributors.
//!
//! Concurrency note: in-memory stores in this crate use `Arc<Mutex<...>>` (shared store handles).
//! This is a deliberate, documented exception to BRE-001 §6.1 for in-memory development stores;
//! production uses `Pg*Store` adapters with single ownership. See the engineering standard §6.1
//! and §23 for the exception record.

#![warn(missing_docs)]

/// BrAPI v2 compatibility endpoints for core domain entities.
pub mod brapi;
/// Re-exports of core domain contracts from `aum-contracts`.
pub mod interface;
/// PostgreSQL-backed store implementations for core domain entities.
pub mod pg;
/// REST API route handlers for core domain entities.
pub mod routes;
pub use pg::PgBListStore;
pub use pg::PgCommonCropNameStore;
pub use pg::PgLocationStore;
pub use pg::PgPersonStore;
pub use pg::PgProgramStore;
pub use pg::PgSeasonStore;
pub use pg::PgStudyAccessStore;
pub use pg::PgStudyStore;
pub use pg::PgTrialStore;
pub use routes::ApiDoc;
pub use routes::routes;

use async_trait::async_trait;
use aum_contracts::{ContractError, Result};
use chrono::NaiveDate;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

pub use aum_contracts::{
    BList, BListStore, CommonCropName, CommonCropNameStore, Location, LocationStore, Person,
    PersonStore, Program, ProgramStore, RegisterBList, RegisterCommonCropName, RegisterLocation,
    RegisterPerson, RegisterProgram, RegisterSeason, RegisterStudy, RegisterStudyTenantAccess,
    RegisterTrial, Season, SeasonStore, Study, StudyAccessStore, StudyStore, StudyTenantAccess,
    Trial, TrialDetails, TrialStore, UpdateTrial,
};

/// In-memory development stores keep an independent map for each organization.
macro_rules! tenant_mem_store {
    ($store:ident, $entity:ident, $input:ident, $($field:ident),+ $(; $computed:ident)?) => {
        /// In-memory store partitioned by tenant.
        #[derive(Clone, Default)]
        pub struct $store {
            inner: Arc<Mutex<HashMap<Uuid, HashMap<Uuid, $entity>>>>,
        }

        impl $store {
            /// Create an empty in-memory store.
            pub fn new() -> Self {
                Self::default()
            }

            fn register_record(&self, tenant_id: Uuid, input: $input) -> Result<$entity> {
                let record = Self::record(Uuid::now_v7(), input)?;
                self.inner.lock().unwrap().entry(tenant_id).or_default()
                    .insert(record.id, record.clone());
                Ok(record)
            }

            fn record(id: Uuid, input: $input) -> Result<$entity> {
                if input.name.trim().is_empty() {
                    return Err(ContractError::Invalid("name required".into()));
                }
                Ok($entity { id, name: input.name, $($field: input.$field),+ $(, $computed: None)? })
            }

            fn get_record(&self, tenant_id: Uuid, id: Uuid) -> Result<$entity> {
                self.inner.lock().unwrap().get(&tenant_id)
                    .and_then(|records| records.get(&id)).cloned()
                    .ok_or(ContractError::NotFound)
            }

            fn list_records(&self, tenant_id: Uuid) -> Vec<$entity> {
                let records = self.inner.lock().unwrap();
                let mut rows: Vec<_> = records.get(&tenant_id).into_iter()
                    .flat_map(|records| records.values()).cloned().collect();
                rows.sort_unstable_by_key(|record| record.id);
                rows
            }

            fn count_records(&self, tenant_id: Uuid) -> usize {
                self.inner.lock().unwrap().get(&tenant_id).map_or(0, HashMap::len)
            }
        }
    };
}

macro_rules! tenant_mem_methods {
    ($store:ident, $contract:ident, $entity:ident, $input:ident $(; $validate:ident)? $(, $extra:item)*) => {
        #[async_trait]
        impl $contract for $store {
        async fn register(&self, tenant_id: Uuid, input: $input) -> Result<$entity> {
            $($validate(&input)?;)?
            self.register_record(tenant_id, input)
        }

        async fn get(&self, tenant_id: Uuid, id: Uuid) -> Result<$entity> {
            self.get_record(tenant_id, id)
        }

        async fn list(&self, tenant_id: Uuid) -> Result<Vec<$entity>> {
            Ok(self.list_records(tenant_id))
        }

        async fn list_paginated(&self, tenant_id: Uuid, limit: usize, offset: usize) -> Result<Vec<$entity>> {
            Ok(self.list_records(tenant_id).into_iter().skip(offset).take(limit).collect())
        }

        async fn count(&self, tenant_id: Uuid) -> Result<usize> {
            Ok(self.count_records(tenant_id))
        }
            $($extra)*
        }
    };
}

tenant_mem_store!(
    InMemoryProgramStore,
    Program,
    RegisterProgram,
    crop,
    abbreviation,
    objective
);
tenant_mem_methods!(InMemoryProgramStore, ProgramStore, Program, RegisterProgram; validate_program,
    async fn update(&self, tenant_id: Uuid, id: Uuid, input: RegisterProgram) -> Result<Program> {
        validate_program(&input)?;
        let mut tenants = self.inner.lock().unwrap();
        let record = tenants.get_mut(&tenant_id).and_then(|rows| rows.get_mut(&id)).ok_or(ContractError::NotFound)?;
        record.name = input.name;
        record.abbreviation = input.abbreviation;
        record.objective = input.objective;
        Ok(record.clone())
    }
);

tenant_mem_store!(
    InMemoryStudyStore,
    Study,
    RegisterStudy,
    program_id,
    trial_id,
    code,
    description,
    study_type,
    location_id,
    season_id,
    layout_refs
);
tenant_mem_methods!(InMemoryStudyStore, StudyStore, Study, RegisterStudy; validate_study);

tenant_mem_store!(InMemoryTrialStore, Trial, RegisterTrial, study_id, details; program_name);
tenant_mem_methods!(
    InMemoryTrialStore,
    TrialStore,
    Trial,
    RegisterTrial; trial_dates,
    async fn update(&self, tenant_id: Uuid, id: Uuid, input: UpdateTrial) -> Result<Trial> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let mut tenants = self.inner.lock().unwrap();
        let record = tenants
            .get_mut(&tenant_id)
            .and_then(|records| records.get_mut(&id))
            .ok_or(ContractError::NotFound)?;
        record.name = input.name;
        record.study_id = input.study_id;
        Ok(record.clone())
    },
    async fn edit_details(&self, tenant_id: Uuid, id: Uuid, input: RegisterTrial) -> Result<Trial> {
        trial_dates(&input)?;
        let mut tenants = self.inner.lock().unwrap();
        let record = tenants.get_mut(&tenant_id).and_then(|rows| rows.get_mut(&id)).ok_or(ContractError::NotFound)?;
        record.name = input.name;
        record.details = input.details;
        record.program_name = None;
        Ok(record.clone())
    },
    async fn delete(&self, tenant_id: Uuid, id: Uuid) -> Result<()> {
        self.inner
            .lock()
            .unwrap()
            .get_mut(&tenant_id)
            .and_then(|records| records.remove(&id))
            .ok_or(ContractError::NotFound)?;
        Ok(())
    }
);

fn validate_study(input: &RegisterStudy) -> Result<()> {
    if input.name.trim().is_empty() {
        return Err(ContractError::Invalid("Study name is required".into()));
    }
    if input
        .code
        .as_ref()
        .is_some_and(|code| code.trim().is_empty() || code.chars().count() > 128)
    {
        return Err(ContractError::Invalid(
            "Study code must contain 1 to 128 characters".into(),
        ));
    }
    if input.layout_refs.len() > 16
        || input
            .layout_refs
            .iter()
            .any(|reference| reference.chars().count() > 128)
    {
        return Err(ContractError::Invalid(
            "Use up to 16 layout references of 128 characters each".into(),
        ));
    }
    Ok(())
}

fn validate_program(input: &RegisterProgram) -> Result<()> {
    if input.name.trim().is_empty() {
        return Err(ContractError::Invalid("Program name is required".into()));
    }
    if input
        .abbreviation
        .as_ref()
        .is_some_and(|value| value.chars().count() > 10)
    {
        return Err(ContractError::Invalid(
            "Program abbreviation must be 10 characters or fewer".into(),
        ));
    }
    Ok(())
}

fn trial_dates(input: &RegisterTrial) -> Result<(Option<NaiveDate>, Option<NaiveDate>)> {
    if input.name.trim().is_empty() {
        return Err(ContractError::Invalid("Trial name is required".into()));
    }

    fn parse_date(value: &str) -> Result<NaiveDate> {
        NaiveDate::parse_from_str(value, "%Y-%m-%d")
            .ok()
            .filter(|date| {
                value.len() == 10 && !value.starts_with("0000-") && date.to_string() == value
            })
            .ok_or_else(|| {
                ContractError::Invalid("Trial dates must use a valid YYYY-MM-DD date".into())
            })
    }

    let start = input
        .details
        .start_date
        .as_deref()
        .map(parse_date)
        .transpose()?;
    let end = input
        .details
        .end_date
        .as_deref()
        .map(parse_date)
        .transpose()?;
    if matches!((start, end), (Some(start), Some(end)) if end < start) {
        return Err(ContractError::Invalid(
            "Trial end date cannot precede its start date".into(),
        ));
    }
    Ok((start, end))
}

/// In-memory location store backed by `Arc<Mutex<HashMap>>` for development and testing.
#[derive(Clone)]
pub struct InMemoryLocationStore {
    inner: Arc<Mutex<HashMap<Uuid, Location>>>,
}
impl Default for InMemoryLocationStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryLocationStore {
    /// Create a new empty in-memory location store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl LocationStore for InMemoryLocationStore {
    async fn register(&self, input: RegisterLocation) -> Result<Location> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let l = Location {
            id: Uuid::now_v7(),
            name: input.name,
            country: input.country,
        };
        self.inner.lock().unwrap().insert(l.id, l.clone());
        Ok(l)
    }
    async fn get(&self, id: Uuid) -> Result<Location> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Location>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Location>> {
        let all: Vec<Location> = self.inner.lock().unwrap().values().cloned().collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self) -> Result<usize> {
        Ok(self.inner.lock().unwrap().len())
    }
}

/// In-memory person store backed by `Arc<Mutex<HashMap>>` for development and testing.
#[derive(Clone)]
pub struct InMemoryPersonStore {
    inner: Arc<Mutex<HashMap<Uuid, Person>>>,
}
impl Default for InMemoryPersonStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryPersonStore {
    /// Create a new empty in-memory person store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl PersonStore for InMemoryPersonStore {
    async fn register(&self, input: RegisterPerson) -> Result<Person> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let p = Person {
            id: Uuid::now_v7(),
            name: input.name,
            email: input.email,
        };
        self.inner.lock().unwrap().insert(p.id, p.clone());
        Ok(p)
    }
    async fn get(&self, id: Uuid) -> Result<Person> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Person>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Person>> {
        let all: Vec<Person> = self.inner.lock().unwrap().values().cloned().collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self) -> Result<usize> {
        Ok(self.inner.lock().unwrap().len())
    }
}

/// In-memory season store backed by `Arc<Mutex<HashMap>>` for development and testing.
#[derive(Clone)]
pub struct InMemorySeasonStore {
    inner: Arc<Mutex<HashMap<Uuid, Season>>>,
}
impl Default for InMemorySeasonStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemorySeasonStore {
    /// Create a new empty in-memory season store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl SeasonStore for InMemorySeasonStore {
    async fn register(&self, input: RegisterSeason) -> Result<Season> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let s = Season {
            id: Uuid::now_v7(),
            name: input.name,
            year: input.year,
        };
        self.inner.lock().unwrap().insert(s.id, s.clone());
        Ok(s)
    }
    async fn get(&self, id: Uuid) -> Result<Season> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Season>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Season>> {
        let all: Vec<Season> = self.inner.lock().unwrap().values().cloned().collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self) -> Result<usize> {
        Ok(self.inner.lock().unwrap().len())
    }
}

/// In-memory BList store backed by `Arc<Mutex<HashMap>>` for development and testing.
#[derive(Clone)]
pub struct InMemoryBListStore {
    inner: Arc<Mutex<HashMap<Uuid, BList>>>,
}
impl Default for InMemoryBListStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryBListStore {
    /// Create a new empty in-memory BList store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl BListStore for InMemoryBListStore {
    async fn register(&self, input: RegisterBList) -> Result<BList> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let b = BList {
            id: Uuid::now_v7(),
            name: input.name,
            list_type: input.list_type,
        };
        self.inner.lock().unwrap().insert(b.id, b.clone());
        Ok(b)
    }
    async fn get(&self, id: Uuid) -> Result<BList> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<BList>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<BList>> {
        let all: Vec<BList> = self.inner.lock().unwrap().values().cloned().collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self) -> Result<usize> {
        Ok(self.inner.lock().unwrap().len())
    }
}

/// In-memory common crop name store backed by `Arc<Mutex<HashMap>>` for development and testing.
#[derive(Clone)]
pub struct InMemoryCommonCropNameStore {
    inner: Arc<Mutex<HashMap<Uuid, CommonCropName>>>,
}
impl Default for InMemoryCommonCropNameStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryCommonCropNameStore {
    /// Create a new empty in-memory common crop name store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl CommonCropNameStore for InMemoryCommonCropNameStore {
    async fn register(&self, input: RegisterCommonCropName) -> Result<CommonCropName> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let c = CommonCropName {
            id: Uuid::now_v7(),
            name: input.name,
        };
        self.inner.lock().unwrap().insert(c.id, c.clone());
        Ok(c)
    }
    async fn get(&self, id: Uuid) -> Result<CommonCropName> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<CommonCropName>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
}

/// In-memory store for study access.
#[derive(Clone)]
pub struct InMemoryStudyAccessStore {
    inner:
        std::sync::Arc<std::sync::Mutex<std::collections::HashMap<uuid::Uuid, StudyTenantAccess>>>,
}
impl Default for InMemoryStudyAccessStore {
    fn default() -> Self {
        Self::new()
    }
}
impl InMemoryStudyAccessStore {
    /// Create an empty, process-local store for study access grants.
    pub fn new() -> Self {
        Self {
            inner: std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
        }
    }
}
#[async_trait]
impl StudyAccessStore for InMemoryStudyAccessStore {
    async fn grant(
        &self,
        tenant_id: Uuid,
        granted_by: Option<Uuid>,
        input: RegisterStudyTenantAccess,
    ) -> Result<StudyTenantAccess> {
        let id = Uuid::now_v7();
        let a = StudyTenantAccess {
            id,
            tenant_id,
            study_id: input.study_id,
            access_role: input.access_role,
            status: "active".into(),
            granted_by,
        };
        self.inner.lock().unwrap().insert(id, a.clone());
        Ok(a)
    }
    async fn revoke(&self, tenant_id: Uuid, study_id: Uuid) -> Result<()> {
        for v in self.inner.lock().unwrap().values_mut() {
            if v.tenant_id == tenant_id && v.study_id == study_id && v.status == "active" {
                v.status = "revoked".into();
            }
        }
        Ok(())
    }
    async fn list_by_tenant(&self, tenant_id: Uuid) -> Result<Vec<StudyTenantAccess>> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|a| a.tenant_id == tenant_id)
            .cloned()
            .collect())
    }
    async fn has_access(&self, tenant_id: Uuid, study_id: Uuid) -> Result<bool> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .values()
            .any(|a| a.tenant_id == tenant_id && a.study_id == study_id && a.status == "active"))
    }
}

/// Store handles and search configuration shared by the Core routes and worker.
#[derive(Clone)]
pub struct AppState {
    /// Program store handle.
    pub program_store: Arc<dyn ProgramStore>,
    /// Study store handle.
    pub study_store: Arc<dyn StudyStore>,
    /// Study access store handle.
    pub study_access_store: Arc<dyn StudyAccessStore>,
    /// Trial store handle.
    pub trial_store: Arc<dyn TrialStore>,
    /// Location store handle.
    pub location_store: Arc<dyn LocationStore>,
    /// Person store handle.
    pub person_store: Arc<dyn PersonStore>,
    /// Season store handle.
    pub season_store: Arc<dyn SeasonStore>,
    /// BList store handle.
    pub list_store: Arc<dyn BListStore>,
    /// Common crop name store handle.
    pub crop_name_store: Arc<dyn CommonCropNameStore>,
    /// Search job store.
    pub search_store: Arc<dyn aum_search::SearchJobStore>,
    /// Search configuration.
    pub search_config: aum_search::SearchConfig,
}

/// Background worker that processes queued core search jobs.
pub async fn run_core_search_worker(state: crate::AppState) {
    let worker_id = format!("core-search-worker-{}", uuid::Uuid::now_v7());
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
                &[
                    crate::brapi::STUDY_SEARCH,
                    crate::brapi::PROGRAM_SEARCH,
                    crate::brapi::TRIAL_SEARCH,
                    "locations",
                ],
            )
            .await
        {
            Ok(Some(job)) => {
                let tenant_id = job.tenant_id;
                let result: std::result::Result<Vec<serde_json::Value>, String> = match job
                    .entity
                    .as_str()
                {
                    crate::brapi::STUDY_SEARCH => {
                        let req: crate::brapi::StudySearchRequest =
                            serde_json::from_value(job.filter.clone()).unwrap_or_default();
                        state
                            .study_store
                            .list(tenant_id)
                            .await
                            .map_err(|error| error.to_string())
                            .map(|all| {
                                all.iter()
                                    .filter(|x| {
                                        let name_ok = req
                                            .study_names
                                            .as_ref()
                                            .map(|ns| ns.iter().any(|n| x.name.contains(n)))
                                            .unwrap_or(true);
                                        let prog_ok = req
                                            .program_db_ids
                                            .as_ref()
                                            .map(|ids| {
                                                ids.iter().any(|pid| {
                                                    x.program_id
                                                        .map(|p| p.to_string() == *pid)
                                                        .unwrap_or(false)
                                                })
                                            })
                                            .unwrap_or(true);
                                        name_ok && prog_ok
                                    })
                                    .map(crate::brapi::study_json)
                                    .collect()
                            })
                    }
                    crate::brapi::PROGRAM_SEARCH => {
                        let req: crate::brapi::ProgramSearchRequest =
                            serde_json::from_value(job.filter.clone()).unwrap_or_default();
                        state
                            .program_store
                            .list(tenant_id)
                            .await
                            .map_err(|error| error.to_string())
                            .map(|all| {
                                all.iter()
                                    .filter(|x| {
                                        req.program_names
                                            .as_ref()
                                            .map(|ns| ns.iter().any(|n| x.name.contains(n)))
                                            .unwrap_or(true)
                                    })
                                    .map(crate::brapi::program_json)
                                    .collect()
                            })
                    }
                    crate::brapi::TRIAL_SEARCH => {
                        let req: crate::brapi::TrialSearchRequest =
                            serde_json::from_value(job.filter.clone()).unwrap_or_default();
                        state
                            .trial_store
                            .list(tenant_id)
                            .await
                            .map_err(|error| error.to_string())
                            .map(|all| {
                                all.iter()
                                    .filter(|x| {
                                        req.trial_names
                                            .as_ref()
                                            .map(|ns| ns.iter().any(|n| x.name.contains(n)))
                                            .unwrap_or(true)
                                    })
                                    .map(crate::brapi::trial_json)
                                    .collect()
                            })
                    }
                    "locations" => {
                        let req: crate::brapi::LocationSearchRequest =
                            serde_json::from_value(job.filter.clone()).unwrap_or_default();
                        let all = state.location_store.list().await.unwrap_or_default();
                        Ok(all.iter().filter(|x| req.location_names.as_ref().map(|ns| ns.iter().any(|n| x.name.contains(n))).unwrap_or(true)).map(|x| serde_json::json!({"locationDbId": x.id, "locationName": x.name, "country": x.country})).collect())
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
