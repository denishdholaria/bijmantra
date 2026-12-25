use crate::{
    ConsentStore, ContractError, DataConsent, Record, RecordStore, RegisterConsent, RegisterRecord,
    Result,
};
use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed record store.
pub struct PgRecordStore {
    pool: PgPool,
}
impl PgRecordStore {
    /// Create a new PostgreSQL store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS records (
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
impl RecordStore for PgRecordStore {
    async fn register(&self, input: RegisterRecord) -> Result<Record> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO records (id, name) VALUES ($1, $2)")
            .bind(id)
            .bind(&input.name)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Record {
            id,
            name: input.name,
        })
    }
    async fn get(&self, id: Uuid) -> Result<Record> {
        let row: Option<(Uuid, String)> =
            sqlx::query_as("SELECT id, name FROM records WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name)) => Ok(Record { id, name }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Record>> {
        let rows: Vec<(Uuid, String)> = sqlx::query_as("SELECT id, name FROM records")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name)| Record { id, name })
            .collect())
    }
}

/// PostgreSQL-backed consent store.
pub struct PgConsentStore {
    pool: PgPool,
}

impl PgConsentStore {
    /// Create a new PostgreSQL store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Run database migrations.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS data_consents (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    scope TEXT NOT NULL,
    granted BOOLEAN NOT NULL,
    created_at BIGINT NOT NULL CHECK (created_at >= 0)
);
CREATE INDEX IF NOT EXISTS data_consents_tenant_id_created_at_idx
    ON data_consents (tenant_id, created_at, id);"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|error| ContractError::Internal(error.to_string()))?;
        Ok(())
    }
}

#[async_trait]
impl ConsentStore for PgConsentStore {
    async fn grant(&self, tenant_id: Uuid, input: RegisterConsent) -> Result<DataConsent> {
        if input.scope.trim().is_empty() {
            return Err(ContractError::Invalid("scope required".into()));
        }
        let created_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|error| ContractError::Internal(error.to_string()))?
            .as_secs();
        let consent = DataConsent {
            id: Uuid::now_v7(),
            tenant_id,
            scope: input.scope,
            granted: input.granted,
            created_at,
        };
        let created_at = i64::try_from(consent.created_at)
            .map_err(|error| ContractError::Internal(error.to_string()))?;
        sqlx::query(
            "INSERT INTO data_consents (id, tenant_id, scope, granted, created_at) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(consent.id)
        .bind(tenant_id)
        .bind(&consent.scope)
        .bind(consent.granted)
        .bind(created_at)
        .execute(&self.pool)
        .await
        .map_err(|error| ContractError::Internal(error.to_string()))?;
        Ok(consent)
    }

    async fn list(&self, tenant_id: Uuid) -> Result<Vec<DataConsent>> {
        let rows: Vec<(Uuid, Uuid, String, bool, i64)> = sqlx::query_as(
            "SELECT id, tenant_id, scope, granted, created_at \
             FROM data_consents WHERE tenant_id = $1 ORDER BY created_at, id",
        )
        .bind(tenant_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| ContractError::Internal(error.to_string()))?;
        rows.into_iter()
            .map(|(id, tenant_id, scope, granted, created_at)| {
                let created_at = u64::try_from(created_at)
                    .map_err(|error| ContractError::Internal(error.to_string()))?;
                Ok(DataConsent {
                    id,
                    tenant_id,
                    scope,
                    granted,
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
    async fn consents_persist_and_are_scoped_by_tenant() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect(&std::env::var("DATABASE_URL").expect("DATABASE_URL"))
            .await
            .unwrap();
        let store = PgConsentStore::new(pool.clone());
        store.migrate().await.unwrap();

        let tenant_a = Uuid::now_v7();
        let tenant_b = Uuid::now_v7();
        let consent = store
            .grant(
                tenant_a,
                RegisterConsent {
                    scope: "records".into(),
                    granted: true,
                },
            )
            .await
            .unwrap();
        store
            .grant(
                tenant_b,
                RegisterConsent {
                    scope: "records".into(),
                    granted: false,
                },
            )
            .await
            .unwrap();

        let persisted = PgConsentStore::new(pool.clone())
            .list(tenant_a)
            .await
            .unwrap();
        assert_eq!(persisted, vec![consent.clone()]);
        assert!(
            PgConsentStore::new(pool.clone())
                .list(Uuid::now_v7())
                .await
                .unwrap()
                .is_empty()
        );

        sqlx::query("DELETE FROM data_consents WHERE tenant_id IN ($1, $2)")
            .bind(tenant_a)
            .bind(tenant_b)
            .execute(&pool)
            .await
            .unwrap();
    }
}
