use crate::{
    ContractError, Knowledge, KnowledgeStore, RegisterKnowledge, RegisterReport, Report,
    ReportStore, Result,
};
use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed report store.
pub struct PgReportStore {
    pool: PgPool,
}
impl PgReportStore {
    /// Create a new PostgreSQL store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS reports (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT,
    category TEXT NOT NULL DEFAULT ''
);
ALTER TABLE reports ADD COLUMN IF NOT EXISTS description TEXT;
ALTER TABLE reports ADD COLUMN IF NOT EXISTS category TEXT NOT NULL DEFAULT '';"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl ReportStore for PgReportStore {
    async fn register(&self, input: RegisterReport) -> Result<Report> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO reports (id, name, description, category) VALUES ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(&input.name)
        .bind(&input.description)
        .bind(&input.category)
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Report {
            id,
            name: input.name,
            description: input.description,
            category: input.category,
        })
    }
    async fn get(&self, id: Uuid) -> Result<Report> {
        let row: Option<(Uuid, String, Option<String>, String)> =
            sqlx::query_as("SELECT id, name, description, category FROM reports WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, description, category)) => Ok(Report {
                id,
                name,
                description,
                category,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Report>> {
        let rows: Vec<(Uuid, String, Option<String>, String)> =
            sqlx::query_as("SELECT id, name, description, category FROM reports")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, description, category)| Report {
                id,
                name,
                description,
                category,
            })
            .collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Report>> {
        let rows: Vec<(Uuid, String, Option<String>, String)> = sqlx::query_as(
            "SELECT id, name, description, category FROM reports ORDER BY id LIMIT $1 OFFSET $2",
        )
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, description, category)| Report {
                id,
                name,
                description,
                category,
            })
            .collect())
    }
    async fn count(&self) -> Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM reports")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
    async fn update(&self, id: Uuid, input: RegisterReport) -> Result<Report> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let res =
            sqlx::query("UPDATE reports SET name=$2, description=$3, category=$4 WHERE id=$1")
                .bind(id)
                .bind(&input.name)
                .bind(&input.description)
                .bind(&input.category)
                .execute(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        if res.rows_affected() == 0 {
            return Err(ContractError::NotFound);
        }
        Ok(Report {
            id,
            name: input.name,
            description: input.description,
            category: input.category,
        })
    }
    async fn delete(&self, id: Uuid) -> Result<()> {
        let res = sqlx::query("DELETE FROM reports WHERE id=$1")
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

/// PostgreSQL-backed knowledge store.
pub struct PgKnowledgeStore {
    pool: PgPool,
}
impl PgKnowledgeStore {
    /// Create a new PostgreSQL store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS knowledge (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT,
    category TEXT NOT NULL DEFAULT '',
    tags TEXT[] NOT NULL DEFAULT '{}'
);"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl KnowledgeStore for PgKnowledgeStore {
    async fn register(&self, input: RegisterKnowledge) -> Result<Knowledge> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO knowledge (id, name, description, category, tags) VALUES ($1, $2, $3, $4, $5)")
            .bind(id).bind(&input.name).bind(&input.description).bind(&input.category).bind(&input.tags)
            .execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Knowledge {
            id,
            name: input.name,
            description: input.description,
            category: input.category,
            tags: input.tags,
        })
    }
    async fn get(&self, id: Uuid) -> Result<Knowledge> {
        let row: Option<(Uuid, String, Option<String>, String, Vec<String>)> = sqlx::query_as(
            "SELECT id, name, description, category, tags FROM knowledge WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, description, category, tags)) => Ok(Knowledge {
                id,
                name,
                description,
                category,
                tags,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Knowledge>> {
        let rows: Vec<(Uuid, String, Option<String>, String, Vec<String>)> =
            sqlx::query_as("SELECT id, name, description, category, tags FROM knowledge")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, description, category, tags)| Knowledge {
                id,
                name,
                description,
                category,
                tags,
            })
            .collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Knowledge>> {
        let rows: Vec<(Uuid, String, Option<String>, String, Vec<String>)> = sqlx::query_as("SELECT id, name, description, category, tags FROM knowledge ORDER BY id LIMIT $1 OFFSET $2")
            .bind(limit as i64).bind(offset as i64)
            .fetch_all(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, description, category, tags)| Knowledge {
                id,
                name,
                description,
                category,
                tags,
            })
            .collect())
    }
    async fn count(&self) -> Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM knowledge")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
    async fn update(&self, id: Uuid, input: RegisterKnowledge) -> Result<Knowledge> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let res = sqlx::query(
            "UPDATE knowledge SET name=$2, description=$3, category=$4, tags=$5 WHERE id=$1",
        )
        .bind(id)
        .bind(&input.name)
        .bind(&input.description)
        .bind(&input.category)
        .bind(&input.tags)
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        if res.rows_affected() == 0 {
            return Err(ContractError::NotFound);
        }
        Ok(Knowledge {
            id,
            name: input.name,
            description: input.description,
            category: input.category,
            tags: input.tags,
        })
    }
    async fn delete(&self, id: Uuid) -> Result<()> {
        let res = sqlx::query("DELETE FROM knowledge WHERE id=$1")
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
