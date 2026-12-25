use async_trait::async_trait;
use aum_contracts::{ContractError, Cross, CrossStore, RegisterCross, Result};
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed store for cross entities.
pub struct PgCrossStore {
    pool: PgPool,
}
impl PgCrossStore {
    /// Create a new PostgreSQL cross store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS breeding_crosses (
    id UUID PRIMARY KEY,
    female TEXT NOT NULL,
    male TEXT NOT NULL,
    cross_date TEXT,
    notes TEXT,
    status TEXT NOT NULL DEFAULT 'planned'
);
ALTER TABLE breeding_crosses ADD COLUMN IF NOT EXISTS cross_date TEXT;
ALTER TABLE breeding_crosses ADD COLUMN IF NOT EXISTS notes TEXT;
ALTER TABLE breeding_crosses ADD COLUMN IF NOT EXISTS status TEXT NOT NULL DEFAULT 'planned';"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl CrossStore for PgCrossStore {
    async fn register(&self, input: RegisterCross) -> Result<Cross> {
        if input.female.trim().is_empty() || input.male.trim().is_empty() {
            return Err(ContractError::Invalid("parents required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO breeding_crosses (id, female, male, cross_date, notes, status) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id).bind(&input.female).bind(&input.male).bind(&input.cross_date).bind(&input.notes).bind(&input.status)
            .execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Cross {
            id,
            female: input.female,
            male: input.male,
            cross_date: input.cross_date,
            notes: input.notes,
            status: input.status,
        })
    }
    async fn get(&self, id: Uuid) -> Result<Cross> {
        let row: Option<(Uuid, String, String, Option<String>, Option<String>, String)> = sqlx::query_as("SELECT id, female, male, cross_date, notes, status FROM breeding_crosses WHERE id = $1")
            .bind(id).fetch_optional(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, female, male, cross_date, notes, status)) => Ok(Cross {
                id,
                female,
                male,
                cross_date,
                notes,
                status,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Cross>> {
        let rows: Vec<(Uuid, String, String, Option<String>, Option<String>, String)> =
            sqlx::query_as(
                "SELECT id, female, male, cross_date, notes, status FROM breeding_crosses",
            )
            .fetch_all(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, female, male, cross_date, notes, status)| Cross {
                id,
                female,
                male,
                cross_date,
                notes,
                status,
            })
            .collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Cross>> {
        let rows: Vec<(Uuid, String, String, Option<String>, Option<String>, String)> = sqlx::query_as("SELECT id, female, male, cross_date, notes, status FROM breeding_crosses ORDER BY id LIMIT $1 OFFSET $2")
            .bind(limit as i64).bind(offset as i64)
            .fetch_all(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, female, male, cross_date, notes, status)| Cross {
                id,
                female,
                male,
                cross_date,
                notes,
                status,
            })
            .collect())
    }
    async fn count(&self) -> Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM breeding_crosses")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
    async fn update(&self, id: Uuid, input: RegisterCross) -> Result<Cross> {
        if input.female.trim().is_empty() || input.male.trim().is_empty() {
            return Err(ContractError::Invalid("parents required".into()));
        }
        let res = sqlx::query("UPDATE breeding_crosses SET female=$2, male=$3, cross_date=$4, notes=$5, status=$6 WHERE id=$1")
            .bind(id).bind(&input.female).bind(&input.male).bind(&input.cross_date).bind(&input.notes).bind(&input.status)
            .execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        if res.rows_affected() == 0 {
            return Err(ContractError::NotFound);
        }
        Ok(Cross {
            id,
            female: input.female,
            male: input.male,
            cross_date: input.cross_date,
            notes: input.notes,
            status: input.status,
        })
    }
    async fn delete(&self, id: Uuid) -> Result<()> {
        let res = sqlx::query("DELETE FROM breeding_crosses WHERE id=$1")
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
