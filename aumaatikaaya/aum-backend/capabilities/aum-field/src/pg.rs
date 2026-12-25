use crate::{
    ContractError, Field, FieldEvent, FieldEventStore, FieldStore, RegisterField,
    RegisterFieldEvent, Result,
};
use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed field store.
pub struct PgFieldStore {
    pool: PgPool,
}
impl PgFieldStore {
    /// Create a new PostgreSQL store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS fields (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    location_id UUID
);
ALTER TABLE fields ADD COLUMN IF NOT EXISTS location_id UUID;"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl FieldStore for PgFieldStore {
    async fn register(&self, input: RegisterField) -> Result<Field> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO fields (id, name, location_id) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(&input.name)
            .bind(input.location_id)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Field {
            id,
            name: input.name,
            location_id: input.location_id,
        })
    }
    async fn get(&self, id: Uuid) -> Result<Field> {
        let row: Option<(Uuid, String, Option<Uuid>)> =
            sqlx::query_as("SELECT id, name, location_id FROM fields WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, location_id)) => Ok(Field {
                id,
                name,
                location_id,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Field>> {
        let rows: Vec<(Uuid, String, Option<Uuid>)> =
            sqlx::query_as("SELECT id, name, location_id FROM fields")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, location_id)| Field {
                id,
                name,
                location_id,
            })
            .collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Field>> {
        let rows: Vec<(Uuid, String, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, name, location_id FROM fields ORDER BY id LIMIT $1 OFFSET $2",
        )
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, location_id)| Field {
                id,
                name,
                location_id,
            })
            .collect())
    }
    async fn count(&self) -> Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM fields")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
    async fn update(&self, id: Uuid, input: RegisterField) -> Result<Field> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let res = sqlx::query("UPDATE fields SET name=$2, location_id=$3 WHERE id=$1")
            .bind(id)
            .bind(&input.name)
            .bind(input.location_id)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        if res.rows_affected() == 0 {
            return Err(ContractError::NotFound);
        }
        Ok(Field {
            id,
            name: input.name,
            location_id: input.location_id,
        })
    }
    async fn delete(&self, id: Uuid) -> Result<()> {
        let res = sqlx::query("DELETE FROM fields WHERE id=$1")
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

/// PostgreSQL-backed field event store.
pub struct PgFieldEventStore {
    pool: PgPool,
}

impl PgFieldEventStore {
    /// Create a new PostgreSQL store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Run database migrations.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS field_events (
    id UUID PRIMARY KEY,
    field_id UUID NOT NULL,
    event_type TEXT NOT NULL,
    payload JSONB NOT NULL,
    created_at BIGINT NOT NULL CHECK (created_at >= 0)
);
CREATE INDEX IF NOT EXISTS field_events_field_id_created_at_idx
    ON field_events (field_id, created_at, id);"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|error| ContractError::Internal(error.to_string()))?;
        Ok(())
    }
}

#[async_trait]
impl FieldEventStore for PgFieldEventStore {
    async fn record(&self, field_id: Uuid, input: RegisterFieldEvent) -> Result<FieldEvent> {
        if input.event_type.trim().is_empty() {
            return Err(ContractError::Invalid("event_type required".into()));
        }
        let created_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|error| ContractError::Internal(error.to_string()))?
            .as_secs();
        let event = FieldEvent {
            id: Uuid::now_v7(),
            field_id,
            event_type: input.event_type,
            payload: input.payload,
            created_at,
        };
        let created_at = i64::try_from(event.created_at)
            .map_err(|error| ContractError::Internal(error.to_string()))?;
        sqlx::query(
            "INSERT INTO field_events (id, field_id, event_type, payload, created_at) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(event.id)
        .bind(event.field_id)
        .bind(&event.event_type)
        .bind(&event.payload)
        .bind(created_at)
        .execute(&self.pool)
        .await
        .map_err(|error| ContractError::Internal(error.to_string()))?;
        Ok(event)
    }

    async fn list(&self, field_id: Uuid) -> Result<Vec<FieldEvent>> {
        let rows: Vec<(Uuid, Uuid, String, serde_json::Value, i64)> = sqlx::query_as(
            "SELECT id, field_id, event_type, payload, created_at \
             FROM field_events WHERE field_id = $1 ORDER BY created_at, id",
        )
        .bind(field_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| ContractError::Internal(error.to_string()))?;
        rows.into_iter()
            .map(|(id, field_id, event_type, payload, created_at)| {
                let created_at = u64::try_from(created_at)
                    .map_err(|error| ContractError::Internal(error.to_string()))?;
                Ok(FieldEvent {
                    id,
                    field_id,
                    event_type,
                    payload,
                    created_at,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires DATABASE_URL"]
    async fn field_events_persist_across_store_instances() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect(&std::env::var("DATABASE_URL").expect("DATABASE_URL"))
            .await
            .unwrap();
        let store = PgFieldEventStore::new(pool.clone());
        store.migrate().await.unwrap();

        let field_id = Uuid::now_v7();
        let event = store
            .record(
                field_id,
                RegisterFieldEvent {
                    event_type: "measurement".into(),
                    payload: serde_json::json!({"temperature": 22}),
                },
            )
            .await
            .unwrap();
        let persisted = PgFieldEventStore::new(pool.clone())
            .list(field_id)
            .await
            .unwrap();
        assert_eq!(persisted, vec![event.clone()]);

        sqlx::query("DELETE FROM field_events WHERE id = $1")
            .bind(event.id)
            .execute(&pool)
            .await
            .unwrap();
    }
}
