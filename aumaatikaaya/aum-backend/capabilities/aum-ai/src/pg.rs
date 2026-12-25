use crate::{ContractError, Model, ModelStore, RegisterModel, Result};
use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed model store.
pub struct PgModelStore {
    pool: PgPool,
}
impl PgModelStore {
    /// Create a new PostgreSQL model store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS models (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    provider TEXT NOT NULL DEFAULT '',
    version TEXT NOT NULL DEFAULT '',
    description TEXT
);
ALTER TABLE models ADD COLUMN IF NOT EXISTS provider TEXT NOT NULL DEFAULT '';
ALTER TABLE models ADD COLUMN IF NOT EXISTS version TEXT NOT NULL DEFAULT '';
ALTER TABLE models ADD COLUMN IF NOT EXISTS description TEXT;"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl ModelStore for PgModelStore {
    async fn register(&self, input: RegisterModel) -> Result<Model> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO models (id, name, provider, version, description) VALUES ($1, $2, $3, $4, $5)")
            .bind(id).bind(&input.name).bind(&input.provider).bind(&input.version).bind(&input.description)
            .execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Model {
            id,
            name: input.name,
            provider: input.provider,
            version: input.version,
            description: input.description,
        })
    }
    async fn get(&self, id: Uuid) -> Result<Model> {
        let row: Option<(Uuid, String, String, String, Option<String>)> = sqlx::query_as(
            "SELECT id, name, provider, version, description FROM models WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, provider, version, description)) => Ok(Model {
                id,
                name,
                provider,
                version,
                description,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Model>> {
        let rows: Vec<(Uuid, String, String, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, provider, version, description FROM models")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, provider, version, description)| Model {
                id,
                name,
                provider,
                version,
                description,
            })
            .collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Model>> {
        let rows: Vec<(Uuid, String, String, String, Option<String>)> = sqlx::query_as("SELECT id, name, provider, version, description FROM models ORDER BY id LIMIT $1 OFFSET $2")
            .bind(limit as i64).bind(offset as i64)
            .fetch_all(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, provider, version, description)| Model {
                id,
                name,
                provider,
                version,
                description,
            })
            .collect())
    }
    async fn count(&self) -> Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM models")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
    async fn update(&self, id: Uuid, input: RegisterModel) -> Result<Model> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let res = sqlx::query(
            "UPDATE models SET name=$2, provider=$3, version=$4, description=$5 WHERE id=$1",
        )
        .bind(id)
        .bind(&input.name)
        .bind(&input.provider)
        .bind(&input.version)
        .bind(&input.description)
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        if res.rows_affected() == 0 {
            return Err(ContractError::NotFound);
        }
        Ok(Model {
            id,
            name: input.name,
            provider: input.provider,
            version: input.version,
            description: input.description,
        })
    }
    async fn delete(&self, id: Uuid) -> Result<()> {
        let res = sqlx::query("DELETE FROM models WHERE id=$1")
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
