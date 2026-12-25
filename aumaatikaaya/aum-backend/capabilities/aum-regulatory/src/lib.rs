//! Regulatory capability: DUS tests.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
/// Re-exports of regulatory domain contracts.
pub mod interface;
/// PostgreSQL-backed store implementations.
pub mod pg;
/// REST API route handlers.
pub mod routes;
/// Re-export of PostgreSQL DUS test store.
pub use pg::PgDusTestStore;
/// Re-export of route handlers.
pub use routes::*;

use async_trait::async_trait;
use aum_contracts::{ContractError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

/// A DUS trial.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
pub struct DusTrial {
    /// Trial ID.
    pub id: Uuid,
    /// Variety name.
    pub variety_name: String,
    /// Crop name.
    pub crop: String,
    /// Test year.
    /// Test year.
    pub test_year: i32,
    /// Trial status.
    pub status: String,
}

/// Registration input for a DUS trial.
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
pub struct RegisterDusTrial {
    /// Variety name.
    pub variety_name: String,
    /// Crop name.
    pub crop: String,
    /// Test year.
    pub test_year: i32,
}

/// A DUS characteristic.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
pub struct DusCharacteristic {
    /// Characteristic ID.
    pub id: Uuid,
    /// Trial ID.
    pub trial_id: Uuid,
    /// Characteristic name.
    pub name: String,
    /// Characteristic value.
    /// Characteristic value.
    pub value: String,
    /// Characteristic score.
    pub score: Option<i32>,
}

/// Registration input for a DUS characteristic.
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
pub struct RegisterDusCharacteristic {
    /// Characteristic name.
    pub name: String,
    /// Characteristic value.
    pub value: String,
    /// Characteristic score.
    pub score: Option<i32>,
}

/// Store trait for DUS tests.
#[async_trait]
pub trait DusTestStore: Send + Sync {
    /// Register a new DUS trial.
    async fn register(&self, input: RegisterDusTrial) -> Result<DusTrial>;
    /// Get a DUS trial by ID.
    async fn get(&self, id: Uuid) -> Result<DusTrial>;
    /// List all DUS trials.
    async fn list(&self) -> Result<Vec<DusTrial>>;
    /// Update trial status.
    async fn update_status(&self, id: Uuid, status: String) -> Result<DusTrial>;
    /// Delete a DUS trial.
    async fn delete(&self, id: Uuid) -> Result<()>;
    /// Add a characteristic to a trial.
    async fn add_characteristic(
        &self,
        trial_id: Uuid,
        input: RegisterDusCharacteristic,
    ) -> Result<DusCharacteristic>;
    /// List characteristics for a trial.
    async fn list_characteristics(&self, trial_id: Uuid) -> Result<Vec<DusCharacteristic>>;
    /// Delete a characteristic.
    async fn delete_characteristic(&self, id: Uuid) -> Result<()>;
}

type TrialStore = Arc<Mutex<HashMap<Uuid, (DusTrial, Vec<DusCharacteristic>)>>>;
/// In-memory DUS test store for development and testing.
#[derive(Clone)]
pub struct InMemoryDusTestStore {
    inner: TrialStore,
}
impl Default for InMemoryDusTestStore {
    fn default() -> Self {
        Self::new()
    }
}
impl InMemoryDusTestStore {
    /// Create a new empty in-memory DUS test store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl DusTestStore for InMemoryDusTestStore {
    async fn register(&self, input: RegisterDusTrial) -> Result<DusTrial> {
        if input.variety_name.trim().is_empty() {
            return Err(ContractError::Invalid("variety_name required".into()));
        }
        let t = DusTrial {
            id: Uuid::now_v7(),
            variety_name: input.variety_name,
            crop: input.crop,
            test_year: input.test_year,
            status: "draft".into(),
        };
        self.inner.lock().unwrap().insert(t.id, (t.clone(), vec![]));
        Ok(t)
    }
    async fn get(&self, id: Uuid) -> Result<DusTrial> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .map(|(t, _)| t.clone())
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<DusTrial>> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .values()
            .map(|(t, _)| t.clone())
            .collect())
    }
    async fn update_status(&self, id: Uuid, status: String) -> Result<DusTrial> {
        let mut g = self.inner.lock().unwrap();
        let entry = g.get_mut(&id).ok_or(ContractError::NotFound)?;
        entry.0.status = status;
        Ok(entry.0.clone())
    }
    async fn delete(&self, id: Uuid) -> Result<()> {
        let mut g = self.inner.lock().unwrap();
        if g.remove(&id).is_none() {
            return Err(ContractError::NotFound);
        }
        Ok(())
    }
    async fn add_characteristic(
        &self,
        trial_id: Uuid,
        input: RegisterDusCharacteristic,
    ) -> Result<DusCharacteristic> {
        let mut g = self.inner.lock().unwrap();
        let entry = g.get_mut(&trial_id).ok_or(ContractError::NotFound)?;
        let c = DusCharacteristic {
            id: Uuid::now_v7(),
            trial_id,
            name: input.name,
            value: input.value,
            score: input.score,
        };
        entry.1.push(c.clone());
        Ok(c)
    }
    async fn list_characteristics(&self, trial_id: Uuid) -> Result<Vec<DusCharacteristic>> {
        let g = self.inner.lock().unwrap();
        let entry = g.get(&trial_id).ok_or(ContractError::NotFound)?;
        Ok(entry.1.clone())
    }
    async fn delete_characteristic(&self, id: Uuid) -> Result<()> {
        let mut g = self.inner.lock().unwrap();
        for (_, chars) in g.values_mut() {
            let before = chars.len();
            chars.retain(|c| c.id != id);
            if chars.len() < before {
                return Ok(());
            }
        }
        Err(ContractError::NotFound)
    }
}

/// Application state for regulatory routes.
#[derive(Clone)]
pub struct AppState {
    /// DUS test store handle.
    pub store: Arc<dyn DusTestStore>,
}
