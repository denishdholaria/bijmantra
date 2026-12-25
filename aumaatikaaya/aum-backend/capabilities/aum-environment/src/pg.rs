use crate::{
    ContractError, RegisterSoilProfile, RegisterStation, RegisterWeatherObservation, Result,
    SoilProfile, Station, StationStore, WeatherObservation,
};
use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed station store.
pub struct PgStationStore {
    pool: PgPool,
}
impl PgStationStore {
    /// Create a new PostgreSQL station store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS env_stations (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    location TEXT,
    elevation_m DOUBLE PRECISION
);
CREATE TABLE IF NOT EXISTS env_weather (
    id UUID PRIMARY KEY,
    station_id UUID NOT NULL REFERENCES env_stations(id) ON DELETE CASCADE,
    observed_at TEXT NOT NULL,
    temperature_c DOUBLE PRECISION,
    humidity_pct DOUBLE PRECISION,
    rainfall_mm DOUBLE PRECISION,
    wind_speed_ms DOUBLE PRECISION
);
CREATE TABLE IF NOT EXISTS env_soil (
    id UUID PRIMARY KEY,
    location TEXT NOT NULL,
    ph DOUBLE PRECISION,
    organic_matter_pct DOUBLE PRECISION,
    nitrogen_ppm DOUBLE PRECISION,
    phosphorus_ppm DOUBLE PRECISION,
    potassium_ppm DOUBLE PRECISION,
    sampled_at TEXT NOT NULL
);"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl StationStore for PgStationStore {
    async fn register(&self, input: RegisterStation) -> Result<Station> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO env_stations (id, name, location, elevation_m) VALUES ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(&input.name)
        .bind(&input.location)
        .bind(input.elevation_m)
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Station {
            id,
            name: input.name,
            location: input.location,
            elevation_m: input.elevation_m,
        })
    }
    async fn get(&self, id: Uuid) -> Result<Station> {
        let row: Option<(Uuid, String, Option<String>, Option<f64>)> = sqlx::query_as(
            "SELECT id, name, location, elevation_m FROM env_stations WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, location, elevation_m)) => Ok(Station {
                id,
                name,
                location,
                elevation_m,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Station>> {
        let rows: Vec<(Uuid, String, Option<String>, Option<f64>)> =
            sqlx::query_as("SELECT id, name, location, elevation_m FROM env_stations")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, location, elevation_m)| Station {
                id,
                name,
                location,
                elevation_m,
            })
            .collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Station>> {
        let rows: Vec<(Uuid, String, Option<String>, Option<f64>)> = sqlx::query_as("SELECT id, name, location, elevation_m FROM env_stations ORDER BY id LIMIT $1 OFFSET $2")
            .bind(limit as i64).bind(offset as i64).fetch_all(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, location, elevation_m)| Station {
                id,
                name,
                location,
                elevation_m,
            })
            .collect())
    }
    async fn count(&self) -> Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM env_stations")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
    async fn add_weather(&self, input: RegisterWeatherObservation) -> Result<WeatherObservation> {
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO env_weather (id, station_id, observed_at, temperature_c, humidity_pct, rainfall_mm, wind_speed_ms) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(id).bind(input.station_id).bind(&input.observed_at).bind(input.temperature_c).bind(input.humidity_pct).bind(input.rainfall_mm).bind(input.wind_speed_ms)
            .execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(WeatherObservation {
            id,
            station_id: input.station_id,
            observed_at: input.observed_at,
            temperature_c: input.temperature_c,
            humidity_pct: input.humidity_pct,
            rainfall_mm: input.rainfall_mm,
            wind_speed_ms: input.wind_speed_ms,
        })
    }
    async fn get_weather(&self, id: Uuid) -> Result<WeatherObservation> {
        let row: Option<(Uuid, Uuid, String, Option<f64>, Option<f64>, Option<f64>, Option<f64>)> = sqlx::query_as("SELECT id, station_id, observed_at, temperature_c, humidity_pct, rainfall_mm, wind_speed_ms FROM env_weather WHERE id = $1")
            .bind(id).fetch_optional(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((
                id,
                station_id,
                observed_at,
                temperature_c,
                humidity_pct,
                rainfall_mm,
                wind_speed_ms,
            )) => Ok(WeatherObservation {
                id,
                station_id,
                observed_at,
                temperature_c,
                humidity_pct,
                rainfall_mm,
                wind_speed_ms,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list_weather(&self, station_id: Uuid) -> Result<Vec<WeatherObservation>> {
        let rows: Vec<(Uuid, Uuid, String, Option<f64>, Option<f64>, Option<f64>, Option<f64>)> = sqlx::query_as("SELECT id, station_id, observed_at, temperature_c, humidity_pct, rainfall_mm, wind_speed_ms FROM env_weather WHERE station_id = $1")
            .bind(station_id).fetch_all(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(
                    id,
                    station_id,
                    observed_at,
                    temperature_c,
                    humidity_pct,
                    rainfall_mm,
                    wind_speed_ms,
                )| WeatherObservation {
                    id,
                    station_id,
                    observed_at,
                    temperature_c,
                    humidity_pct,
                    rainfall_mm,
                    wind_speed_ms,
                },
            )
            .collect())
    }
    async fn register_soil(&self, input: RegisterSoilProfile) -> Result<SoilProfile> {
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO env_soil (id, location, ph, organic_matter_pct, nitrogen_ppm, phosphorus_ppm, potassium_ppm, sampled_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(id).bind(&input.location).bind(input.ph).bind(input.organic_matter_pct).bind(input.nitrogen_ppm).bind(input.phosphorus_ppm).bind(input.potassium_ppm).bind(&input.sampled_at)
            .execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(SoilProfile {
            id,
            location: input.location,
            ph: input.ph,
            organic_matter_pct: input.organic_matter_pct,
            nitrogen_ppm: input.nitrogen_ppm,
            phosphorus_ppm: input.phosphorus_ppm,
            potassium_ppm: input.potassium_ppm,
            sampled_at: input.sampled_at,
        })
    }
    async fn get_soil(&self, id: Uuid) -> Result<SoilProfile> {
        let row: Option<(Uuid, String, Option<f64>, Option<f64>, Option<f64>, Option<f64>, Option<f64>, String)> = sqlx::query_as("SELECT id, location, ph, organic_matter_pct, nitrogen_ppm, phosphorus_ppm, potassium_ppm, sampled_at FROM env_soil WHERE id = $1")
            .bind(id).fetch_optional(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((
                id,
                location,
                ph,
                organic_matter_pct,
                nitrogen_ppm,
                phosphorus_ppm,
                potassium_ppm,
                sampled_at,
            )) => Ok(SoilProfile {
                id,
                location,
                ph,
                organic_matter_pct,
                nitrogen_ppm,
                phosphorus_ppm,
                potassium_ppm,
                sampled_at,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list_soil(&self) -> Result<Vec<SoilProfile>> {
        let rows: Vec<(Uuid, String, Option<f64>, Option<f64>, Option<f64>, Option<f64>, Option<f64>, String)> = sqlx::query_as("SELECT id, location, ph, organic_matter_pct, nitrogen_ppm, phosphorus_ppm, potassium_ppm, sampled_at FROM env_soil")
            .fetch_all(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(
                    id,
                    location,
                    ph,
                    organic_matter_pct,
                    nitrogen_ppm,
                    phosphorus_ppm,
                    potassium_ppm,
                    sampled_at,
                )| SoilProfile {
                    id,
                    location,
                    ph,
                    organic_matter_pct,
                    nitrogen_ppm,
                    phosphorus_ppm,
                    potassium_ppm,
                    sampled_at,
                },
            )
            .collect())
    }
    async fn update_weather(
        &self,
        id: Uuid,
        input: RegisterWeatherObservation,
    ) -> Result<WeatherObservation> {
        let res = sqlx::query("UPDATE env_weather SET station_id=$2, observed_at=$3, temperature_c=$4, humidity_pct=$5, rainfall_mm=$6, wind_speed_ms=$7 WHERE id=$1")
            .bind(id).bind(input.station_id).bind(&input.observed_at).bind(input.temperature_c).bind(input.humidity_pct).bind(input.rainfall_mm).bind(input.wind_speed_ms)
            .execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        if res.rows_affected() == 0 {
            return Err(ContractError::NotFound);
        }
        Ok(WeatherObservation {
            id,
            station_id: input.station_id,
            observed_at: input.observed_at,
            temperature_c: input.temperature_c,
            humidity_pct: input.humidity_pct,
            rainfall_mm: input.rainfall_mm,
            wind_speed_ms: input.wind_speed_ms,
        })
    }
    async fn delete_weather(&self, id: Uuid) -> Result<()> {
        let res = sqlx::query("DELETE FROM env_weather WHERE id=$1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        if res.rows_affected() == 0 {
            return Err(ContractError::NotFound);
        }
        Ok(())
    }
    async fn update_soil(&self, id: Uuid, input: RegisterSoilProfile) -> Result<SoilProfile> {
        let res = sqlx::query("UPDATE env_soil SET location=$2, ph=$3, organic_matter_pct=$4, nitrogen_ppm=$5, phosphorus_ppm=$6, potassium_ppm=$7, sampled_at=$8 WHERE id=$1")
            .bind(id).bind(&input.location).bind(input.ph).bind(input.organic_matter_pct).bind(input.nitrogen_ppm).bind(input.phosphorus_ppm).bind(input.potassium_ppm).bind(&input.sampled_at)
            .execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        if res.rows_affected() == 0 {
            return Err(ContractError::NotFound);
        }
        Ok(SoilProfile {
            id,
            location: input.location,
            ph: input.ph,
            organic_matter_pct: input.organic_matter_pct,
            nitrogen_ppm: input.nitrogen_ppm,
            phosphorus_ppm: input.phosphorus_ppm,
            potassium_ppm: input.potassium_ppm,
            sampled_at: input.sampled_at,
        })
    }
    async fn delete_soil(&self, id: Uuid) -> Result<()> {
        let res = sqlx::query("DELETE FROM env_soil WHERE id=$1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        if res.rows_affected() == 0 {
            return Err(ContractError::NotFound);
        }
        Ok(())
    }
}
