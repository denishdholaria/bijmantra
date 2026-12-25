use crate::{ContractError, Forum, ForumStore, RegisterForum, Result};
use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed forum store.
pub struct PgForumStore {
    pool: PgPool,
}
impl PgForumStore {
    /// Create a new PostgreSQL forum store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS forums (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT,
    topic TEXT NOT NULL DEFAULT ''
);
ALTER TABLE forums ADD COLUMN IF NOT EXISTS description TEXT;
ALTER TABLE forums ADD COLUMN IF NOT EXISTS topic TEXT NOT NULL DEFAULT '';"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl ForumStore for PgForumStore {
    async fn register(&self, input: RegisterForum) -> Result<Forum> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO forums (id, name, description, topic) VALUES ($1, $2, $3, $4)")
            .bind(id)
            .bind(&input.name)
            .bind(&input.description)
            .bind(&input.topic)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Forum {
            id,
            name: input.name,
            description: input.description,
            topic: input.topic,
        })
    }
    async fn get(&self, id: Uuid) -> Result<Forum> {
        let row: Option<(Uuid, String, Option<String>, String)> =
            sqlx::query_as("SELECT id, name, description, topic FROM forums WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, description, topic)) => Ok(Forum {
                id,
                name,
                description,
                topic,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Forum>> {
        let rows: Vec<(Uuid, String, Option<String>, String)> =
            sqlx::query_as("SELECT id, name, description, topic FROM forums")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, description, topic)| Forum {
                id,
                name,
                description,
                topic,
            })
            .collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Forum>> {
        let rows: Vec<(Uuid, String, Option<String>, String)> = sqlx::query_as(
            "SELECT id, name, description, topic FROM forums ORDER BY id LIMIT $1 OFFSET $2",
        )
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, description, topic)| Forum {
                id,
                name,
                description,
                topic,
            })
            .collect())
    }
    async fn count(&self) -> Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM forums")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
    async fn update(&self, id: Uuid, input: RegisterForum) -> Result<Forum> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let res = sqlx::query("UPDATE forums SET name=$2, description=$3, topic=$4 WHERE id=$1")
            .bind(id)
            .bind(&input.name)
            .bind(&input.description)
            .bind(&input.topic)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        if res.rows_affected() == 0 {
            return Err(ContractError::NotFound);
        }
        Ok(Forum {
            id,
            name: input.name,
            description: input.description,
            topic: input.topic,
        })
    }
    async fn delete(&self, id: Uuid) -> Result<()> {
        let res = sqlx::query("DELETE FROM forums WHERE id=$1")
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
