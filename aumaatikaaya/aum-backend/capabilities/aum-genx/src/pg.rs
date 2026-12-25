use async_trait::async_trait;
use aum_contracts::{ContractError, Job, JobStore, RegisterJob, Result};
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed job store.
pub struct PgJobStore {
    pool: PgPool,
}
impl PgJobStore {
    /// Create a new PostgreSQL job store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS jobs (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    status TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS models (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    model_type TEXT
);
CREATE TABLE IF NOT EXISTS provenance (
    id UUID PRIMARY KEY,
    entity_type TEXT NOT NULL,
    entity_id UUID NOT NULL,
    source TEXT
);"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl JobStore for PgJobStore {
    async fn register(&self, input: RegisterJob) -> Result<Job> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO jobs (id, name, status) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(&input.name)
            .bind("queued")
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Job {
            id,
            name: input.name,
            status: "queued".into(),
        })
    }
    async fn get(&self, id: Uuid) -> Result<Job> {
        let row: Option<(Uuid, String, String)> =
            sqlx::query_as("SELECT id, name, status FROM jobs WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, status)) => Ok(Job { id, name, status }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Job>> {
        let rows: Vec<(Uuid, String, String)> = sqlx::query_as("SELECT id, name, status FROM jobs")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, status)| Job { id, name, status })
            .collect())
    }
    async fn update_status(&self, id: Uuid, status: String) -> Result<Job> {
        let res = sqlx::query("UPDATE jobs SET status=$2 WHERE id=$1")
            .bind(id)
            .bind(&status)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        if res.rows_affected() == 0 {
            return Err(ContractError::NotFound);
        }
        let row: Option<(Uuid, String, String)> =
            sqlx::query_as("SELECT id, name, status FROM jobs WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, status)) => Ok(Job { id, name, status }),
            None => Err(ContractError::NotFound),
        }
    }
}
/// PostgreSQL-backed model store.
pub struct PgModelStore {
    pool: sqlx::PgPool,
}
impl PgModelStore {
    /// Create a new PostgreSQL model store.
    /// Create a new PostgreSQL provenance store.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations.
    /// Run database migrations.
    /// Run database migrations.
    pub async fn migrate(&self) -> crate::Result<()> {
        let sql = r#"CREATE TABLE IF NOT EXISTS jobs (id UUID PRIMARY KEY, name TEXT NOT NULL, status TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS models (id UUID PRIMARY KEY, name TEXT NOT NULL, model_type TEXT);"#;
        sqlx::query(sql)
            .execute(&self.pool)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait::async_trait]
impl crate::ModelStore for PgModelStore {
    async fn register(&self, input: crate::RegisterModel) -> crate::Result<crate::Model> {
        if input.name.trim().is_empty() {
            return Err(crate::ContractError::Invalid("name required".into()));
        }
        let id = uuid::Uuid::now_v7();
        sqlx::query("INSERT INTO models (id, name, model_type) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(&input.name)
            .bind(&input.model_type)
            .execute(&self.pool)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(crate::Model {
            id,
            name: input.name,
            model_type: input.model_type,
        })
    }
    async fn get(&self, id: uuid::Uuid) -> crate::Result<crate::Model> {
        let row: Option<(uuid::Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, model_type FROM models WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, model_type)) => Ok(crate::Model {
                id,
                name,
                model_type,
            }),
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::Model>> {
        let rows: Vec<(uuid::Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, model_type FROM models")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, model_type)| crate::Model {
                id,
                name,
                model_type,
            })
            .collect())
    }
}

/// PostgreSQL-backed provenance store.
pub struct PgProvenanceStore {
    pool: sqlx::PgPool,
}
impl PgProvenanceStore {
    /// Create a new PostgreSQL model store.
    /// Create a new PostgreSQL provenance store.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations.
    pub async fn migrate(&self) -> crate::Result<()> {
        sqlx::raw_sql(r#"CREATE TABLE IF NOT EXISTS provenance (id UUID PRIMARY KEY, entity_type TEXT NOT NULL, entity_id UUID NOT NULL, source TEXT);"#).execute(&self.pool).await.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait::async_trait]
impl crate::ProvenanceStore for PgProvenanceStore {
    async fn register(&self, input: crate::RegisterProvenance) -> crate::Result<crate::Provenance> {
        if input.entity_type.trim().is_empty() {
            return Err(crate::ContractError::Invalid("entity_type required".into()));
        }
        let id = uuid::Uuid::now_v7();
        sqlx::query(
            "INSERT INTO provenance (id, entity_type, entity_id, source) VALUES ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(&input.entity_type)
        .bind(input.entity_id)
        .bind(&input.source)
        .execute(&self.pool)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(crate::Provenance {
            id,
            entity_type: input.entity_type,
            entity_id: input.entity_id,
            source: input.source,
        })
    }
    async fn get(&self, id: uuid::Uuid) -> crate::Result<crate::Provenance> {
        let row: Option<(uuid::Uuid, String, uuid::Uuid, Option<String>)> = sqlx::query_as(
            "SELECT id, entity_type, entity_id, source FROM provenance WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, entity_type, entity_id, source)) => Ok(crate::Provenance {
                id,
                entity_type,
                entity_id,
                source,
            }),
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::Provenance>> {
        let rows: Vec<(uuid::Uuid, String, uuid::Uuid, Option<String>)> =
            sqlx::query_as("SELECT id, entity_type, entity_id, source FROM provenance")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, entity_type, entity_id, source)| crate::Provenance {
                id,
                entity_type,
                entity_id,
                source,
            })
            .collect())
    }
}
