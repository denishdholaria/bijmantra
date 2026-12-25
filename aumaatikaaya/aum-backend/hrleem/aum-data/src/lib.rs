//! Data capability: records and consent management.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
/// Re-exports of data domain contracts.
pub mod interface;
/// PostgreSQL-backed store implementations.
pub mod pg;
/// REST API route handlers.
pub mod routes;
/// Re-export of PostgreSQL stores.
pub use pg::{PgConsentStore, PgRecordStore};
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

/// A data record.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Record {
    /// Record ID.
    pub id: Uuid,
    /// Record name.
    pub name: String,
}

/// Registration input for a data record.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct RegisterRecord {
    /// Record name.
    pub name: String,
}

/// Store trait for data records.
#[async_trait]
pub trait RecordStore: Send + Sync {
    /// Register a new record.
    async fn register(&self, input: RegisterRecord) -> Result<Record>;
    /// Get a record by ID.
    async fn get(&self, id: Uuid) -> Result<Record>;
    /// List all records.
    async fn list(&self) -> Result<Vec<Record>>;
}

/// In-memory record store for development and testing.
#[derive(Clone)]
pub struct InMemoryRecordStore {
    inner: Arc<Mutex<HashMap<Uuid, Record>>>,
}
impl Default for InMemoryRecordStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryRecordStore {
    /// Create a new empty in-memory record store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl RecordStore for InMemoryRecordStore {
    async fn register(&self, input: RegisterRecord) -> Result<Record> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let x = Record {
            id: Uuid::now_v7(),
            name: input.name,
        };
        self.inner.lock().unwrap().insert(x.id, x.clone());
        Ok(x)
    }
    async fn get(&self, id: Uuid) -> Result<Record> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Record>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
}

/// A data consent record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct DataConsent {
    /// Consent ID.
    pub id: Uuid,
    /// Tenant ID.
    pub tenant_id: Uuid,
    /// Consent scope.
    pub scope: String,
    /// Whether consent is granted.
    pub granted: bool,
    /// Creation timestamp.
    pub created_at: u64,
}

/// Registration input for data consent.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct RegisterConsent {
    /// Consent scope.
    pub scope: String,
    /// Whether consent is granted.
    pub granted: bool,
}

/// Store trait for data consents.
#[async_trait]
pub trait ConsentStore: Send + Sync {
    /// Grant a new consent.
    async fn grant(&self, tenant_id: Uuid, input: RegisterConsent) -> Result<DataConsent>;
    /// List consents for a tenant.
    async fn list(&self, tenant_id: Uuid) -> Result<Vec<DataConsent>>;
}

/// In-memory consent store for development and testing.
#[derive(Clone, Default)]
pub struct InMemoryConsentStore {
    inner: Arc<Mutex<Vec<DataConsent>>>,
}

impl InMemoryConsentStore {
    /// Create a new empty in-memory consent store.
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl ConsentStore for InMemoryConsentStore {
    async fn grant(&self, tenant_id: Uuid, input: RegisterConsent) -> Result<DataConsent> {
        if input.scope.trim().is_empty() {
            return Err(ContractError::Invalid("scope required".into()));
        }
        let c = DataConsent {
            id: Uuid::now_v7(),
            tenant_id,
            scope: input.scope,
            granted: input.granted,
            created_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|error| ContractError::Internal(error.to_string()))?
                .as_secs(),
        };
        self.inner.lock().unwrap().push(c.clone());
        Ok(c)
    }
    async fn list(&self, tenant_id: Uuid) -> Result<Vec<DataConsent>> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .iter()
            .filter(|consent| consent.tenant_id == tenant_id)
            .cloned()
            .collect())
    }
}

/// A data export package.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct DataPackage {
    /// Exported records.
    pub records: Vec<Record>,
    /// Export timestamp.
    pub exported_at: u64,
}

/// Application state for data routes.
#[derive(Clone)]
pub struct AppState {
    /// Record store handle.
    pub store: Arc<dyn RecordStore>,
    /// Consent store handle.
    pub consents: Arc<dyn ConsentStore>,
}
