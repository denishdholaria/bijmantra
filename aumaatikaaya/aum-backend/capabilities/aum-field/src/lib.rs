//! Field capability: fields and field events.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
/// Re-exports of field domain contracts.
pub mod interface;
/// PostgreSQL-backed store implementations.
pub mod pg;
/// REST API route handlers.
pub mod routes;
/// Re-export of PostgreSQL stores.
pub use pg::{PgFieldEventStore, PgFieldStore};
/// Re-export of API documentation.
pub use routes::ApiDoc;
/// Re-export of route builder.
pub use routes::routes;
use utoipa::ToSchema;

use async_trait::async_trait;
use aum_contracts::{ContractError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

/// A field.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Field {
    /// Field ID.
    pub id: Uuid,
    /// Field name.
    /// Field name.
    pub name: String,
    #[serde(default)]
    /// Location ID.
    pub location_id: Option<Uuid>,
}

/// A field event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct FieldEvent {
    /// Event ID.
    pub id: Uuid,
    /// Field ID.
    pub field_id: Uuid,
    /// Event type.
    /// Event type.
    pub event_type: String,
    /// Event payload.
    pub payload: serde_json::Value,
    /// Creation timestamp.
    pub created_at: u64,
}

/// Registration input for a field event.
#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterFieldEvent {
    /// Event type.
    pub event_type: String,
    #[serde(default)]
    /// Event payload.
    pub payload: serde_json::Value,
}

/// Registration input for a field.
#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterField {
    /// Field name.
    pub name: String,
    #[serde(default)]
    /// Location ID.
    pub location_id: Option<Uuid>,
}

/// Store trait for fields.
#[async_trait]
pub trait FieldStore: Send + Sync {
    /// Register a new field.
    async fn register(&self, input: RegisterField) -> Result<Field>;
    /// Get a field by ID.
    async fn get(&self, id: Uuid) -> Result<Field>;
    /// List all fields.
    async fn list(&self) -> Result<Vec<Field>>;
    /// List fields with pagination.
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Field>>;
    /// Count fields.
    async fn count(&self) -> Result<usize>;
    /// Update a field.
    async fn update(&self, id: Uuid, input: RegisterField) -> Result<Field>;
    /// Delete a field.
    async fn delete(&self, id: Uuid) -> Result<()>;
}

/// Store trait for field events.
#[async_trait]
pub trait FieldEventStore: Send + Sync {
    /// Record a field event.
    async fn record(&self, field_id: Uuid, input: RegisterFieldEvent) -> Result<FieldEvent>;
    /// List field events.
    async fn list(&self, field_id: Uuid) -> Result<Vec<FieldEvent>>;
}

/// In-memory field event store for development and testing.
#[derive(Clone, Default)]
pub struct InMemoryFieldEventStore {
    inner: Arc<Mutex<Vec<FieldEvent>>>,
}

impl InMemoryFieldEventStore {
    /// Create a new empty in-memory field event store.
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl FieldEventStore for InMemoryFieldEventStore {
    async fn record(&self, field_id: Uuid, input: RegisterFieldEvent) -> Result<FieldEvent> {
        if input.event_type.trim().is_empty() {
            return Err(ContractError::Invalid("event_type required".into()));
        }
        let event = FieldEvent {
            id: Uuid::now_v7(),
            field_id,
            event_type: input.event_type,
            payload: input.payload,
            created_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|error| ContractError::Internal(error.to_string()))?
                .as_secs(),
        };
        self.inner.lock().unwrap().push(event.clone());
        Ok(event)
    }
    async fn list(&self, field_id: Uuid) -> Result<Vec<FieldEvent>> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .iter()
            .filter(|e| e.field_id == field_id)
            .cloned()
            .collect())
    }
}

/// In-memory field store for development and testing.
#[derive(Clone)]
pub struct InMemoryFieldStore {
    inner: Arc<Mutex<HashMap<Uuid, Field>>>,
}
impl Default for InMemoryFieldStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryFieldStore {
    /// Create a new empty in-memory field store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl FieldStore for InMemoryFieldStore {
    async fn register(&self, input: RegisterField) -> Result<Field> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let x = Field {
            id: Uuid::now_v7(),
            name: input.name,
            location_id: input.location_id,
        };
        self.inner.lock().unwrap().insert(x.id, x.clone());
        Ok(x)
    }
    async fn get(&self, id: Uuid) -> Result<Field> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Field>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Field>> {
        let all: Vec<Field> = self.inner.lock().unwrap().values().cloned().collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self) -> Result<usize> {
        Ok(self.inner.lock().unwrap().len())
    }
    async fn update(&self, id: Uuid, input: RegisterField) -> Result<Field> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let mut g = self.inner.lock().unwrap();
        if !g.contains_key(&id) {
            return Err(ContractError::NotFound);
        }
        let x = Field {
            id,
            name: input.name,
            location_id: input.location_id,
        };
        g.insert(id, x.clone());
        Ok(x)
    }
    async fn delete(&self, id: Uuid) -> Result<()> {
        let mut g = self.inner.lock().unwrap();
        if g.remove(&id).is_none() {
            return Err(ContractError::NotFound);
        }
        Ok(())
    }
}

/// Application state for field routes.
#[derive(Clone)]
pub struct AppState {
    /// Field store handle.
    pub store: Arc<dyn FieldStore>,
    /// Field event store handle.
    pub event_store: Arc<dyn FieldEventStore>,
}
