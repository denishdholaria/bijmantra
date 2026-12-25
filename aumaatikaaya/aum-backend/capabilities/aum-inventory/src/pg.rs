use crate::{ContractError, Item, ItemStore, RegisterItem, Result};
use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed item store.
pub struct PgItemStore {
    pool: PgPool,
}
impl PgItemStore {
    /// Create a new PostgreSQL item store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS items (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    quantity BIGINT NOT NULL DEFAULT 0,
    unit TEXT NOT NULL DEFAULT '',
    location TEXT,
    status TEXT NOT NULL DEFAULT 'available'
);
ALTER TABLE items ADD COLUMN IF NOT EXISTS quantity BIGINT NOT NULL DEFAULT 0;
ALTER TABLE items ADD COLUMN IF NOT EXISTS unit TEXT NOT NULL DEFAULT '';
ALTER TABLE items ADD COLUMN IF NOT EXISTS location TEXT;
ALTER TABLE items ADD COLUMN IF NOT EXISTS status TEXT NOT NULL DEFAULT 'available';"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl ItemStore for PgItemStore {
    async fn register(&self, input: RegisterItem) -> Result<Item> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO items (id, name, quantity, unit, location, status) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id).bind(&input.name).bind(input.quantity).bind(&input.unit).bind(&input.location).bind(&input.status)
            .execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Item {
            id,
            name: input.name,
            quantity: input.quantity,
            unit: input.unit,
            location: input.location,
            status: input.status,
        })
    }
    async fn get(&self, id: Uuid) -> Result<Item> {
        let row: Option<(Uuid, String, i64, String, Option<String>, String)> = sqlx::query_as(
            "SELECT id, name, quantity, unit, location, status FROM items WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, quantity, unit, location, status)) => Ok(Item {
                id,
                name,
                quantity,
                unit,
                location,
                status,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Item>> {
        let rows: Vec<(Uuid, String, i64, String, Option<String>, String)> =
            sqlx::query_as("SELECT id, name, quantity, unit, location, status FROM items")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, quantity, unit, location, status)| Item {
                id,
                name,
                quantity,
                unit,
                location,
                status,
            })
            .collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Item>> {
        let rows: Vec<(Uuid, String, i64, String, Option<String>, String)> = sqlx::query_as("SELECT id, name, quantity, unit, location, status FROM items ORDER BY id LIMIT $1 OFFSET $2")
            .bind(limit as i64).bind(offset as i64)
            .fetch_all(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, quantity, unit, location, status)| Item {
                id,
                name,
                quantity,
                unit,
                location,
                status,
            })
            .collect())
    }
    async fn count(&self) -> Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM items")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
    async fn update(&self, id: Uuid, input: RegisterItem) -> Result<Item> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let res = sqlx::query(
            "UPDATE items SET name=$2, quantity=$3, unit=$4, location=$5, status=$6 WHERE id=$1",
        )
        .bind(id)
        .bind(&input.name)
        .bind(input.quantity)
        .bind(&input.unit)
        .bind(&input.location)
        .bind(&input.status)
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        if res.rows_affected() == 0 {
            return Err(ContractError::NotFound);
        }
        Ok(Item {
            id,
            name: input.name,
            quantity: input.quantity,
            unit: input.unit,
            location: input.location,
            status: input.status,
        })
    }
    async fn delete(&self, id: Uuid) -> Result<()> {
        let res = sqlx::query("DELETE FROM items WHERE id=$1")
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
