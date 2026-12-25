//! Intellectual property capability: licenses.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
/// Re-exports of IP domain contracts.
pub mod interface;
/// PostgreSQL-backed store implementations.
pub mod pg;
/// REST API route handlers.
pub mod routes;
/// Re-export of PostgreSQL license store.
pub use pg::PgLicenseStore;
/// Re-export of API documentation.
pub use routes::ApiDoc;
/// Re-export of route builder.
pub use routes::routes;

use async_trait::async_trait;
use aum_contracts::{ContractError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

/// An intellectual property license.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
pub struct License {
    /// License ID.
    pub id: Uuid,
    /// Variety name.
    pub variety_name: String,
    /// Licensee name.
    pub licensee_name: String,
    /// License type.
    pub license_type: String,
    /// Licensed territory.
    pub territory: Vec<String>,
    /// Start date.
    pub start_date: String,
    /// End date.
    pub end_date: String,
    /// Royalty rate percentage.
    /// Royalty rate percentage.
    pub royalty_rate_percent: f64,
    /// License status.
    pub status: String,
}

#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
/// Registration input for a license.
pub struct RegisterLicense {
    /// Variety name.
    pub variety_name: String,
    /// Licensee name.
    pub licensee_name: String,
    /// License type.
    pub license_type: String,
    /// Licensed territory.
    pub territory: Vec<String>,
    /// Start date.
    pub start_date: String,
    /// End date.
    pub end_date: String,
    /// Royalty rate percentage.
    /// Royalty rate percentage.
    pub royalty_rate_percent: f64,
}

/// Store trait for licenses.
#[async_trait]
pub trait LicenseStore: Send + Sync {
    /// Register a new license.
    async fn register(&self, input: RegisterLicense) -> Result<License>;
    /// Get a license by ID.
    async fn get(&self, id: Uuid) -> Result<License>;
    /// List all licenses.
    async fn list(&self) -> Result<Vec<License>>;
    /// List licenses with pagination.
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<License>>;
    /// Count licenses.
    async fn count(&self) -> Result<usize>;
    /// Activate a license.
    async fn activate(&self, id: Uuid) -> Result<License>;
    /// Terminate a license.
    async fn terminate(&self, id: Uuid, reason: String) -> Result<License>;
    /// Revoke a license.
    async fn revoke(&self, id: Uuid, reason: String) -> Result<License>;
    /// Delete a license.
    async fn delete(&self, id: Uuid) -> Result<()>;
}

/// In-memory license store for development and testing.
#[derive(Clone)]
pub struct InMemoryLicenseStore {
    inner: Arc<Mutex<HashMap<Uuid, License>>>,
}
impl Default for InMemoryLicenseStore {
    fn default() -> Self {
        Self::new()
    }
}
impl InMemoryLicenseStore {
    /// Create a new empty in-memory license store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl LicenseStore for InMemoryLicenseStore {
    async fn register(&self, input: RegisterLicense) -> Result<License> {
        if input.variety_name.trim().is_empty() {
            return Err(ContractError::Invalid("variety_name required".into()));
        }
        let x = License {
            id: Uuid::now_v7(),
            variety_name: input.variety_name,
            licensee_name: input.licensee_name,
            license_type: input.license_type,
            territory: input.territory,
            start_date: input.start_date,
            end_date: input.end_date,
            royalty_rate_percent: input.royalty_rate_percent,
            status: "draft".into(),
        };
        self.inner.lock().unwrap().insert(x.id, x.clone());
        Ok(x)
    }
    async fn get(&self, id: Uuid) -> Result<License> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<License>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<License>> {
        let all: Vec<License> = self.inner.lock().unwrap().values().cloned().collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self) -> Result<usize> {
        Ok(self.inner.lock().unwrap().len())
    }
    async fn activate(&self, id: Uuid) -> Result<License> {
        let mut g = self.inner.lock().unwrap();
        let x = g.get_mut(&id).ok_or(ContractError::NotFound)?;
        x.status = "active".into();
        Ok(x.clone())
    }
    async fn terminate(&self, id: Uuid, _reason: String) -> Result<License> {
        let mut g = self.inner.lock().unwrap();
        let x = g.get_mut(&id).ok_or(ContractError::NotFound)?;
        x.status = "terminated".into();
        Ok(x.clone())
    }
    async fn revoke(&self, id: Uuid, _reason: String) -> Result<License> {
        let mut g = self.inner.lock().unwrap();
        let x = g.get_mut(&id).ok_or(ContractError::NotFound)?;
        x.status = "revoked".into();
        Ok(x.clone())
    }
    async fn delete(&self, id: Uuid) -> Result<()> {
        let mut g = self.inner.lock().unwrap();
        if g.remove(&id).is_none() {
            return Err(ContractError::NotFound);
        }
        Ok(())
    }
}

/// Application state for IP routes.
#[derive(Clone)]
pub struct AppState {
    /// License store handle.
    pub store: Arc<dyn LicenseStore>,
}
