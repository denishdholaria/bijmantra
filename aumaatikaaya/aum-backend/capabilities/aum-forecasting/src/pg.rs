use crate::{ContractError, Forecast, ForecastStore, RegisterForecast, Result};
use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed forecast store.
pub struct PgForecastStore {
    pool: PgPool,
}
impl PgForecastStore {
    /// Create a new PostgreSQL forecast store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS forecasts (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    value DOUBLE PRECISION NOT NULL DEFAULT 0,
    unit TEXT NOT NULL DEFAULT '',
    forecast_type TEXT NOT NULL DEFAULT ''
);
ALTER TABLE forecasts ADD COLUMN IF NOT EXISTS value DOUBLE PRECISION NOT NULL DEFAULT 0;
ALTER TABLE forecasts ADD COLUMN IF NOT EXISTS unit TEXT NOT NULL DEFAULT '';
ALTER TABLE forecasts ADD COLUMN IF NOT EXISTS forecast_type TEXT NOT NULL DEFAULT '';"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl ForecastStore for PgForecastStore {
    async fn register(&self, input: RegisterForecast) -> Result<Forecast> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO forecasts (id, name, value, unit, forecast_type) VALUES ($1, $2, $3, $4, $5)")
            .bind(id).bind(&input.name).bind(input.value).bind(&input.unit).bind(&input.forecast_type)
            .execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Forecast {
            id,
            name: input.name,
            value: input.value,
            unit: input.unit,
            forecast_type: input.forecast_type,
        })
    }
    async fn get(&self, id: Uuid) -> Result<Forecast> {
        let row: Option<(Uuid, String, f64, String, String)> = sqlx::query_as(
            "SELECT id, name, value, unit, forecast_type FROM forecasts WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, value, unit, forecast_type)) => Ok(Forecast {
                id,
                name,
                value,
                unit,
                forecast_type,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Forecast>> {
        let rows: Vec<(Uuid, String, f64, String, String)> =
            sqlx::query_as("SELECT id, name, value, unit, forecast_type FROM forecasts")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, value, unit, forecast_type)| Forecast {
                id,
                name,
                value,
                unit,
                forecast_type,
            })
            .collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Forecast>> {
        let rows: Vec<(Uuid, String, f64, String, String)> = sqlx::query_as("SELECT id, name, value, unit, forecast_type FROM forecasts ORDER BY id LIMIT $1 OFFSET $2")
            .bind(limit as i64).bind(offset as i64)
            .fetch_all(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, value, unit, forecast_type)| Forecast {
                id,
                name,
                value,
                unit,
                forecast_type,
            })
            .collect())
    }
    async fn count(&self) -> Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM forecasts")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
    async fn update(&self, id: Uuid, input: RegisterForecast) -> Result<Forecast> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let res = sqlx::query(
            "UPDATE forecasts SET name=$2, value=$3, unit=$4, forecast_type=$5 WHERE id=$1",
        )
        .bind(id)
        .bind(&input.name)
        .bind(input.value)
        .bind(&input.unit)
        .bind(&input.forecast_type)
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        if res.rows_affected() == 0 {
            return Err(ContractError::NotFound);
        }
        Ok(Forecast {
            id,
            name: input.name,
            value: input.value,
            unit: input.unit,
            forecast_type: input.forecast_type,
        })
    }
    async fn delete(&self, id: Uuid) -> Result<()> {
        let res = sqlx::query("DELETE FROM forecasts WHERE id=$1")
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
