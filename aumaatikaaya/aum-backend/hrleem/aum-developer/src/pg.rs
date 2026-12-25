use crate::{ContractError, RegisterTool, Result, Tool, ToolStore};
use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed tool store.
pub struct PgToolStore {
    pool: PgPool,
}
impl PgToolStore {
    /// Create a new PostgreSQL tool store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS tools (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL
);"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl ToolStore for PgToolStore {
    async fn register(&self, input: RegisterTool) -> Result<Tool> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO tools (id, name) VALUES ($1, $2)")
            .bind(id)
            .bind(&input.name)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Tool {
            id,
            name: input.name,
        })
    }
    async fn get(&self, id: Uuid) -> Result<Tool> {
        let row: Option<(Uuid, String)> =
            sqlx::query_as("SELECT id, name FROM tools WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name)) => Ok(Tool { id, name }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Tool>> {
        let rows: Vec<(Uuid, String)> = sqlx::query_as("SELECT id, name FROM tools")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name)| Tool { id, name })
            .collect())
    }
}
