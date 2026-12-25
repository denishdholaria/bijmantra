use crate::{
    ContractError, DusCharacteristic, DusTestStore, DusTrial, RegisterDusCharacteristic,
    RegisterDusTrial, Result,
};
use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed DUS test store.
pub struct PgDusTestStore {
    pool: PgPool,
}
impl PgDusTestStore {
    /// Create a new PostgreSQL DUS test store.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS dus_trials (
    id UUID PRIMARY KEY,
    variety_name TEXT NOT NULL,
    crop TEXT NOT NULL,
    test_year INT NOT NULL,
    status TEXT NOT NULL DEFAULT 'draft'
);
CREATE TABLE IF NOT EXISTS dus_characteristics (
    id UUID PRIMARY KEY,
    trial_id UUID NOT NULL REFERENCES dus_trials(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    value TEXT NOT NULL,
    score INT
);"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl DusTestStore for PgDusTestStore {
    async fn register(&self, input: RegisterDusTrial) -> Result<DusTrial> {
        if input.variety_name.trim().is_empty() {
            return Err(ContractError::Invalid("variety_name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO dus_trials (id, variety_name, crop, test_year, status) VALUES ($1, $2, $3, $4, $5)")
            .bind(id).bind(&input.variety_name).bind(&input.crop).bind(input.test_year).bind("draft")
            .execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(DusTrial {
            id,
            variety_name: input.variety_name,
            crop: input.crop,
            test_year: input.test_year,
            status: "draft".into(),
        })
    }
    async fn get(&self, id: Uuid) -> Result<DusTrial> {
        let row: Option<(Uuid, String, String, i32, String)> = sqlx::query_as(
            "SELECT id, variety_name, crop, test_year, status FROM dus_trials WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, variety_name, crop, test_year, status)) => Ok(DusTrial {
                id,
                variety_name,
                crop,
                test_year,
                status,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<DusTrial>> {
        let rows: Vec<(Uuid, String, String, i32, String)> =
            sqlx::query_as("SELECT id, variety_name, crop, test_year, status FROM dus_trials")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, variety_name, crop, test_year, status)| DusTrial {
                id,
                variety_name,
                crop,
                test_year,
                status,
            })
            .collect())
    }
    async fn update_status(&self, id: Uuid, status: String) -> Result<DusTrial> {
        let res = sqlx::query("UPDATE dus_trials SET status=$2 WHERE id=$1")
            .bind(id)
            .bind(&status)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        if res.rows_affected() == 0 {
            return Err(ContractError::NotFound);
        }
        self.get(id).await
    }
    async fn delete(&self, id: Uuid) -> Result<()> {
        let res = sqlx::query("DELETE FROM dus_trials WHERE id=$1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        if res.rows_affected() == 0 {
            return Err(ContractError::NotFound);
        }
        Ok(())
    }
    async fn add_characteristic(
        &self,
        trial_id: Uuid,
        input: RegisterDusCharacteristic,
    ) -> Result<DusCharacteristic> {
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO dus_characteristics (id, trial_id, name, value, score) VALUES ($1, $2, $3, $4, $5)")
            .bind(id).bind(trial_id).bind(&input.name).bind(&input.value).bind(input.score)
            .execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(DusCharacteristic {
            id,
            trial_id,
            name: input.name,
            value: input.value,
            score: input.score,
        })
    }
    async fn list_characteristics(&self, trial_id: Uuid) -> Result<Vec<DusCharacteristic>> {
        let rows: Vec<(Uuid, Uuid, String, String, Option<i32>)> = sqlx::query_as(
            "SELECT id, trial_id, name, value, score FROM dus_characteristics WHERE trial_id = $1",
        )
        .bind(trial_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, trial_id, name, value, score)| DusCharacteristic {
                id,
                trial_id,
                name,
                value,
                score,
            })
            .collect())
    }
    async fn delete_characteristic(&self, id: Uuid) -> Result<()> {
        let res = sqlx::query("DELETE FROM dus_characteristics WHERE id=$1")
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
