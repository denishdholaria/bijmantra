//! Environment capability: weather stations and observations.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
/// Re-exports of environment domain contracts.
pub mod interface;
/// PostgreSQL-backed store implementations.
pub mod pg;
/// REST API route handlers.
pub mod routes;
/// Re-export of PostgreSQL station store.
pub use pg::PgStationStore;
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

/// A weather station.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
pub struct Station {
    /// Station ID.
    pub id: Uuid,
    /// Station name.
    pub name: String,
    /// Station location.
    pub location: Option<String>,
    /// Station elevation in meters.
    pub elevation_m: Option<f64>,
}

/// Registration input for a weather station.
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
pub struct RegisterStation {
    /// Station name.
    pub name: String,
    /// Station location.
    pub location: Option<String>,
    /// Station elevation in meters.
    pub elevation_m: Option<f64>,
}

/// A weather observation.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
pub struct WeatherObservation {
    /// Observation ID.
    pub id: Uuid,
    /// Station ID.
    /// Station ID.
    pub station_id: Uuid,
    /// Observation timestamp.
    pub observed_at: String,
    /// Temperature in Celsius.
    pub temperature_c: Option<f64>,
    /// Humidity percentage.
    pub humidity_pct: Option<f64>,
    /// Rainfall in millimeters.
    /// Rainfall in millimeters.
    pub rainfall_mm: Option<f64>,
    /// Wind speed in meters per second.
    pub wind_speed_ms: Option<f64>,
}

/// Registration input for a weather observation.
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
pub struct RegisterWeatherObservation {
    /// Station ID.
    pub station_id: Uuid,
    /// Observation timestamp.
    pub observed_at: String,
    /// Temperature in Celsius.
    pub temperature_c: Option<f64>,
    /// Humidity percentage.
    pub humidity_pct: Option<f64>,
    /// Rainfall in millimeters.
    /// Rainfall in millimeters.
    pub rainfall_mm: Option<f64>,
    /// Wind speed in meters per second.
    pub wind_speed_ms: Option<f64>,
}

/// A soil profile.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
pub struct SoilProfile {
    /// Profile ID.
    pub id: Uuid,
    /// Location.
    pub location: String,
    /// pH level.
    pub ph: Option<f64>,
    /// Organic matter percentage.
    pub organic_matter_pct: Option<f64>,
    /// Nitrogen in ppm.
    pub nitrogen_ppm: Option<f64>,
    /// Phosphorus in ppm.
    pub phosphorus_ppm: Option<f64>,
    /// Potassium in ppm.
    pub potassium_ppm: Option<f64>,
    /// Sampling timestamp.
    pub sampled_at: String,
}

/// Registration input for a soil profile.
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
pub struct RegisterSoilProfile {
    /// Location.
    pub location: String,
    /// pH level.
    pub ph: Option<f64>,
    /// Organic matter percentage.
    pub organic_matter_pct: Option<f64>,
    /// Nitrogen in ppm.
    pub nitrogen_ppm: Option<f64>,
    /// Phosphorus in ppm.
    pub phosphorus_ppm: Option<f64>,
    /// Potassium in ppm.
    pub potassium_ppm: Option<f64>,
    /// Sampling timestamp.
    /// Sampling timestamp.
    pub sampled_at: String,
}

/// Store trait for weather stations.
#[async_trait]
pub trait StationStore: Send + Sync {
    /// Register a new station.
    async fn register(&self, input: RegisterStation) -> Result<Station>;
    /// Get a station by ID.
    async fn get(&self, id: Uuid) -> Result<Station>;
    /// List all stations.
    async fn list(&self) -> Result<Vec<Station>>;
    /// List stations with pagination.
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Station>>;
    /// Count stations.
    async fn count(&self) -> Result<usize>;
    /// Add a weather observation.
    async fn add_weather(&self, input: RegisterWeatherObservation) -> Result<WeatherObservation>;
    /// Get a weather observation by ID.
    async fn get_weather(&self, id: Uuid) -> Result<WeatherObservation>;
    /// List weather observations for a station.
    async fn list_weather(&self, station_id: Uuid) -> Result<Vec<WeatherObservation>>;
    /// Update a weather observation.
    async fn update_weather(
        &self,
        id: Uuid,
        input: RegisterWeatherObservation,
    ) -> Result<WeatherObservation>;
    /// Delete a weather observation.
    async fn delete_weather(&self, id: Uuid) -> Result<()>;
    /// Register a soil profile.
    async fn register_soil(&self, input: RegisterSoilProfile) -> Result<SoilProfile>;
    /// Get a soil profile by ID.
    async fn get_soil(&self, id: Uuid) -> Result<SoilProfile>;
    /// List all soil profiles.
    async fn list_soil(&self) -> Result<Vec<SoilProfile>>;
    /// Update a soil profile.
    async fn update_soil(&self, id: Uuid, input: RegisterSoilProfile) -> Result<SoilProfile>;
    /// Delete a soil profile.
    async fn delete_soil(&self, id: Uuid) -> Result<()>;
}

type StationStoreInner = Arc<Mutex<HashMap<Uuid, (Station, Vec<WeatherObservation>)>>>;
/// In-memory station store for development and testing.
#[derive(Clone)]
pub struct InMemoryStationStore {
    inner: StationStoreInner,
    soil: Arc<Mutex<Vec<SoilProfile>>>,
}
impl Default for InMemoryStationStore {
    fn default() -> Self {
        Self::new()
    }
}
impl InMemoryStationStore {
    /// Create a new empty in-memory station store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            soil: Arc::new(Mutex::new(Vec::new())),
        }
    }
}
#[async_trait]
impl StationStore for InMemoryStationStore {
    async fn register(&self, input: RegisterStation) -> Result<Station> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let s = Station {
            id: Uuid::now_v7(),
            name: input.name,
            location: input.location,
            elevation_m: input.elevation_m,
        };
        self.inner.lock().unwrap().insert(s.id, (s.clone(), vec![]));
        Ok(s)
    }
    async fn get(&self, id: Uuid) -> Result<Station> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .map(|(s, _)| s.clone())
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Station>> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .values()
            .map(|(s, _)| s.clone())
            .collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Station>> {
        let all: Vec<Station> = self
            .inner
            .lock()
            .unwrap()
            .values()
            .map(|(s, _)| s.clone())
            .collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    async fn count(&self) -> Result<usize> {
        Ok(self.inner.lock().unwrap().len())
    }
    async fn add_weather(&self, input: RegisterWeatherObservation) -> Result<WeatherObservation> {
        let mut g = self.inner.lock().unwrap();
        let entry = g
            .get_mut(&input.station_id)
            .ok_or(ContractError::NotFound)?;
        let w = WeatherObservation {
            id: Uuid::now_v7(),
            station_id: input.station_id,
            observed_at: input.observed_at,
            temperature_c: input.temperature_c,
            humidity_pct: input.humidity_pct,
            rainfall_mm: input.rainfall_mm,
            wind_speed_ms: input.wind_speed_ms,
        };
        entry.1.push(w.clone());
        Ok(w)
    }
    async fn get_weather(&self, id: Uuid) -> Result<WeatherObservation> {
        let g = self.inner.lock().unwrap();
        for (_, ws) in g.values() {
            for w in ws {
                if w.id == id {
                    return Ok(w.clone());
                }
            }
        }
        Err(ContractError::NotFound)
    }
    async fn list_weather(&self, station_id: Uuid) -> Result<Vec<WeatherObservation>> {
        let g = self.inner.lock().unwrap();
        let entry = g.get(&station_id).ok_or(ContractError::NotFound)?;
        Ok(entry.1.clone())
    }
    async fn update_weather(
        &self,
        id: Uuid,
        input: RegisterWeatherObservation,
    ) -> Result<WeatherObservation> {
        let mut g = self.inner.lock().unwrap();
        for (_, ws) in g.values_mut() {
            if let Some(w) = ws.iter_mut().find(|w| w.id == id) {
                w.station_id = input.station_id;
                w.observed_at = input.observed_at.clone();
                w.temperature_c = input.temperature_c;
                w.humidity_pct = input.humidity_pct;
                w.rainfall_mm = input.rainfall_mm;
                w.wind_speed_ms = input.wind_speed_ms;
                return Ok(w.clone());
            }
        }
        Err(ContractError::NotFound)
    }
    async fn delete_weather(&self, id: Uuid) -> Result<()> {
        let mut g = self.inner.lock().unwrap();
        for (_, ws) in g.values_mut() {
            let before = ws.len();
            ws.retain(|w| w.id != id);
            if ws.len() < before {
                return Ok(());
            }
        }
        Err(ContractError::NotFound)
    }
    async fn register_soil(&self, input: RegisterSoilProfile) -> Result<SoilProfile> {
        let p = SoilProfile {
            id: Uuid::now_v7(),
            location: input.location,
            ph: input.ph,
            organic_matter_pct: input.organic_matter_pct,
            nitrogen_ppm: input.nitrogen_ppm,
            phosphorus_ppm: input.phosphorus_ppm,
            potassium_ppm: input.potassium_ppm,
            sampled_at: input.sampled_at,
        };
        self.soil.lock().unwrap().push(p.clone());
        Ok(p)
    }
    async fn get_soil(&self, id: Uuid) -> Result<SoilProfile> {
        self.soil
            .lock()
            .unwrap()
            .iter()
            .find(|p| p.id == id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list_soil(&self) -> Result<Vec<SoilProfile>> {
        Ok(self.soil.lock().unwrap().clone())
    }
    async fn update_soil(&self, id: Uuid, input: RegisterSoilProfile) -> Result<SoilProfile> {
        let mut g = self.soil.lock().unwrap();
        let p = g
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or(ContractError::NotFound)?;
        p.location = input.location;
        p.ph = input.ph;
        p.organic_matter_pct = input.organic_matter_pct;
        p.nitrogen_ppm = input.nitrogen_ppm;
        p.phosphorus_ppm = input.phosphorus_ppm;
        p.potassium_ppm = input.potassium_ppm;
        p.sampled_at = input.sampled_at;
        Ok(p.clone())
    }
    async fn delete_soil(&self, id: Uuid) -> Result<()> {
        let mut g = self.soil.lock().unwrap();
        let before = g.len();
        g.retain(|p| p.id != id);
        if g.len() == before {
            return Err(ContractError::NotFound);
        }
        Ok(())
    }
}

/// Application state for environment routes.
#[derive(Clone)]
pub struct AppState {
    /// Station store handle.
    pub store: Arc<dyn StationStore>,
}
