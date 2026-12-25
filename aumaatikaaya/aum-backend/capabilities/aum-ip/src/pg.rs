use crate::{ContractError, License, LicenseStore, RegisterLicense, Result};
use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed license store.
pub struct PgLicenseStore {
    pool: PgPool,
}
impl PgLicenseStore {
    /// Create a new PostgreSQL license store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS licenses (
    id UUID PRIMARY KEY,
    variety_name TEXT NOT NULL,
    licensee_name TEXT NOT NULL,
    license_type TEXT NOT NULL,
    territory TEXT[] NOT NULL DEFAULT '{}',
    start_date TEXT NOT NULL,
    end_date TEXT NOT NULL,
    royalty_rate_percent DOUBLE PRECISION NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'draft'
);"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl LicenseStore for PgLicenseStore {
    async fn register(&self, input: RegisterLicense) -> Result<License> {
        if input.variety_name.trim().is_empty() {
            return Err(ContractError::Invalid("variety_name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO licenses (id, variety_name, licensee_name, license_type, territory, start_date, end_date, royalty_rate_percent, status) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)")
            .bind(id).bind(&input.variety_name).bind(&input.licensee_name).bind(&input.license_type).bind(&input.territory).bind(&input.start_date).bind(&input.end_date).bind(input.royalty_rate_percent).bind("draft")
            .execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(License {
            id,
            variety_name: input.variety_name,
            licensee_name: input.licensee_name,
            license_type: input.license_type,
            territory: input.territory,
            start_date: input.start_date,
            end_date: input.end_date,
            royalty_rate_percent: input.royalty_rate_percent,
            status: "draft".into(),
        })
    }
    async fn get(&self, id: Uuid) -> Result<License> {
        let row: Option<(Uuid, String, String, String, Vec<String>, String, String, f64, String)> = sqlx::query_as("SELECT id, variety_name, licensee_name, license_type, territory, start_date, end_date, royalty_rate_percent, status FROM licenses WHERE id = $1")
            .bind(id).fetch_optional(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((
                id,
                variety_name,
                licensee_name,
                license_type,
                territory,
                start_date,
                end_date,
                royalty_rate_percent,
                status,
            )) => Ok(License {
                id,
                variety_name,
                licensee_name,
                license_type,
                territory,
                start_date,
                end_date,
                royalty_rate_percent,
                status,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<License>> {
        let rows: Vec<(Uuid, String, String, String, Vec<String>, String, String, f64, String)> = sqlx::query_as("SELECT id, variety_name, licensee_name, license_type, territory, start_date, end_date, royalty_rate_percent, status FROM licenses")
            .fetch_all(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(
                    id,
                    variety_name,
                    licensee_name,
                    license_type,
                    territory,
                    start_date,
                    end_date,
                    royalty_rate_percent,
                    status,
                )| License {
                    id,
                    variety_name,
                    licensee_name,
                    license_type,
                    territory,
                    start_date,
                    end_date,
                    royalty_rate_percent,
                    status,
                },
            )
            .collect())
    }
    async fn list_paginated(&self, limit: usize, offset: usize) -> Result<Vec<License>> {
        let rows: Vec<(Uuid, String, String, String, Vec<String>, String, String, f64, String)> = sqlx::query_as("SELECT id, variety_name, licensee_name, license_type, territory, start_date, end_date, royalty_rate_percent, status FROM licenses ORDER BY id LIMIT $1 OFFSET $2")
            .bind(limit as i64).bind(offset as i64).fetch_all(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(
                    id,
                    variety_name,
                    licensee_name,
                    license_type,
                    territory,
                    start_date,
                    end_date,
                    royalty_rate_percent,
                    status,
                )| License {
                    id,
                    variety_name,
                    licensee_name,
                    license_type,
                    territory,
                    start_date,
                    end_date,
                    royalty_rate_percent,
                    status,
                },
            )
            .collect())
    }
    async fn count(&self) -> Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM licenses")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
    async fn activate(&self, id: Uuid) -> Result<License> {
        sqlx::query("UPDATE licenses SET status = 'active' WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        self.get(id).await
    }
    async fn terminate(&self, id: Uuid, _reason: String) -> Result<License> {
        sqlx::query("UPDATE licenses SET status = 'terminated' WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        self.get(id).await
    }
    async fn revoke(&self, id: Uuid, _reason: String) -> Result<License> {
        sqlx::query("UPDATE licenses SET status = 'revoked' WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        self.get(id).await
    }
    async fn delete(&self, id: Uuid) -> Result<()> {
        let res = sqlx::query("DELETE FROM licenses WHERE id=$1")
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
