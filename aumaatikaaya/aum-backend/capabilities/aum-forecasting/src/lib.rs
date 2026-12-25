//! Forecasting capability: forecasts.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
/// Re-exports of forecasting domain contracts.
pub mod interface;
/// PostgreSQL-backed store implementations.
pub mod pg;
/// REST API route handlers.
pub mod routes;
/// Re-export of PostgreSQL forecast store.
pub use pg::PgForecastStore;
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

/// A forecast.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Forecast {
    /// Forecast ID.
    pub id: Uuid,
    /// Forecast name.
    pub name: String,
    #[serde(default)]
    /// Forecast value.
    pub value: f64,
    #[serde(default)]
    /// Forecast unit.
    pub unit: String,
    #[serde(default)]
    /// Forecast type.
    pub forecast_type: String,
}

/// Registration input for a forecast.
#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterForecast {
    /// Forecast name.
    pub name: String,
    #[serde(default)]
    /// Forecast value.
    pub value: f64,
    #[serde(default)]
    /// Forecast unit.
    pub unit: String,
    #[serde(default)]
    /// Forecast type.
    pub forecast_type: String,
}

/// Store trait for forecasts.
#[async_trait]
pub trait ForecastStore: Send + Sync {
    /// Register a new forecast.
    async fn register(&self, input: RegisterForecast) -> Result<Forecast>;
    /// Get a forecast by ID.
    async fn get(&self, id: Uuid) -> Result<Forecast>;
    /// List all forecasts.
    async fn list(&self) -> Result<Vec<Forecast>>;
    /// List forecasts with pagination.
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Forecast>>;
    /// Count forecasts.
    async fn count(&self) -> Result<usize>;
    /// Update a forecast.
    async fn update(&self, id: Uuid, input: RegisterForecast) -> Result<Forecast>;
    /// Delete a forecast.
    async fn delete(&self, id: Uuid) -> Result<()>;
}

/// In-memory forecast store for development and testing.
#[derive(Clone)]
pub struct InMemoryForecastStore {
    inner: Arc<Mutex<HashMap<Uuid, Forecast>>>,
}
impl Default for InMemoryForecastStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryForecastStore {
    /// Create a new empty in-memory forecast store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl ForecastStore for InMemoryForecastStore {
    async fn register(&self, input: RegisterForecast) -> Result<Forecast> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let x = Forecast {
            id: Uuid::now_v7(),
            name: input.name,
            value: input.value,
            unit: input.unit,
            forecast_type: input.forecast_type,
        };
        self.inner.lock().unwrap().insert(x.id, x.clone());
        Ok(x)
    }
    async fn get(&self, id: Uuid) -> Result<Forecast> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Forecast>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Forecast>> {
        let all: Vec<Forecast> = self.inner.lock().unwrap().values().cloned().collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self) -> Result<usize> {
        Ok(self.inner.lock().unwrap().len())
    }
    async fn update(&self, id: Uuid, input: RegisterForecast) -> Result<Forecast> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let mut g = self.inner.lock().unwrap();
        if !g.contains_key(&id) {
            return Err(ContractError::NotFound);
        }
        let x = Forecast {
            id,
            name: input.name,
            value: input.value,
            unit: input.unit,
            forecast_type: input.forecast_type,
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

/// Application state for forecasting routes.
#[derive(Clone)]
pub struct AppState {
    /// Forecast store handle.
    pub store: Arc<dyn ForecastStore>,
}
