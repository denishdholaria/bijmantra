use crate::{GenomicsStore, GwasResult, Qtl, RegisterGwasResult, RegisterQtl};
use async_trait::async_trait;
use aum_contracts::{ContractError, RegisterVariant, Result, Variant, VariantStore};
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed store.
pub struct PgVariantStore {
    pool: PgPool,
}
impl PgVariantStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS genomic_variants (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    chromosome TEXT
);
CREATE TABLE IF NOT EXISTS gwas_results (
    id UUID PRIMARY KEY,
    trait_name TEXT NOT NULL,
    marker_name TEXT NOT NULL,
    chromosome TEXT NOT NULL,
    position BIGINT NOT NULL,
    p_value DOUBLE PRECISION NOT NULL,
    effect_size DOUBLE PRECISION NOT NULL
);
CREATE TABLE IF NOT EXISTS qtls (
    id UUID PRIMARY KEY,
    trait_name TEXT NOT NULL,
    chromosome TEXT NOT NULL,
    start_pos BIGINT NOT NULL,
    end_pos BIGINT NOT NULL,
    lod_score DOUBLE PRECISION NOT NULL,
    r_squared DOUBLE PRECISION NOT NULL
);"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl VariantStore for PgVariantStore {
    async fn register(&self, input: RegisterVariant) -> Result<Variant> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO genomic_variants (id, name, chromosome) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(&input.name)
            .bind(&input.chromosome)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Variant {
            id,
            name: input.name,
            chromosome: input.chromosome,
        })
    }
    async fn get(&self, id: Uuid) -> Result<Variant> {
        let row: Option<(Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, chromosome FROM genomic_variants WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, chromosome)) => Ok(Variant {
                id,
                name,
                chromosome,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Variant>> {
        let rows: Vec<(Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, chromosome FROM genomic_variants")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, chromosome)| Variant {
                id,
                name,
                chromosome,
            })
            .collect())
    }
}

#[async_trait::async_trait]
impl GenomicsStore for PgVariantStore {
    async fn register_variant(&self, input: crate::RegisterVariant) -> Result<Variant> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = uuid::Uuid::now_v7();
        sqlx::query("INSERT INTO genomic_variants (id, name, chromosome) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(&input.name)
            .bind(&input.chromosome)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Variant {
            id,
            name: input.name,
            chromosome: input.chromosome,
        })
    }
    async fn get_variant(&self, id: uuid::Uuid) -> Result<Variant> {
        let row: Option<(uuid::Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, chromosome FROM genomic_variants WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, chromosome)) => Ok(Variant {
                id,
                name,
                chromosome,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list_variants(&self) -> Result<Vec<Variant>> {
        let rows: Vec<(uuid::Uuid, String, Option<String>)> =
            sqlx::query_as("SELECT id, name, chromosome FROM genomic_variants")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, chromosome)| Variant {
                id,
                name,
                chromosome,
            })
            .collect())
    }
    async fn list_variants_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Variant>> {
        let rows: Vec<(uuid::Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT id, name, chromosome FROM genomic_variants ORDER BY id LIMIT $1 OFFSET $2",
        )
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, chromosome)| Variant {
                id,
                name,
                chromosome,
            })
            .collect())
    }
    async fn count_variants(&self) -> Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM genomic_variants")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
    async fn delete_variant(&self, id: uuid::Uuid) -> Result<()> {
        let res = sqlx::query("DELETE FROM genomic_variants WHERE id=$1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        if res.rows_affected() == 0 {
            return Err(ContractError::NotFound);
        }
        Ok(())
    }
    async fn register_gwas(&self, input: RegisterGwasResult) -> Result<GwasResult> {
        let id = uuid::Uuid::now_v7();
        sqlx::query("INSERT INTO gwas_results (id, trait_name, marker_name, chromosome, position, p_value, effect_size) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(id).bind(&input.trait_name).bind(&input.marker_name).bind(&input.chromosome).bind(input.position).bind(input.p_value).bind(input.effect_size)
            .execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(GwasResult {
            id,
            trait_name: input.trait_name,
            marker_name: input.marker_name,
            chromosome: input.chromosome,
            position: input.position,
            p_value: input.p_value,
            effect_size: input.effect_size,
        })
    }
    async fn get_gwas(&self, id: uuid::Uuid) -> Result<GwasResult> {
        let row: Option<(uuid::Uuid,String,String,String,i64,f64,f64)> = sqlx::query_as("SELECT id, trait_name, marker_name, chromosome, position, p_value, effect_size FROM gwas_results WHERE id = $1")
            .bind(id).fetch_optional(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, trait_name, marker_name, chromosome, position, p_value, effect_size)) => {
                Ok(GwasResult {
                    id,
                    trait_name,
                    marker_name,
                    chromosome,
                    position,
                    p_value,
                    effect_size,
                })
            }
            None => Err(ContractError::NotFound),
        }
    }
    async fn list_gwas(&self) -> Result<Vec<GwasResult>> {
        let rows: Vec<(uuid::Uuid,String,String,String,i64,f64,f64)> = sqlx::query_as("SELECT id, trait_name, marker_name, chromosome, position, p_value, effect_size FROM gwas_results")
            .fetch_all(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, trait_name, marker_name, chromosome, position, p_value, effect_size)| {
                    GwasResult {
                        id,
                        trait_name,
                        marker_name,
                        chromosome,
                        position,
                        p_value,
                        effect_size,
                    }
                },
            )
            .collect())
    }
    async fn list_gwas_paginated(&self, limit: usize, offset: usize) -> Result<Vec<GwasResult>> {
        let rows: Vec<(uuid::Uuid,String,String,String,i64,f64,f64)> = sqlx::query_as("SELECT id, trait_name, marker_name, chromosome, position, p_value, effect_size FROM gwas_results ORDER BY id LIMIT $1 OFFSET $2")
            .bind(limit as i64).bind(offset as i64).fetch_all(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, trait_name, marker_name, chromosome, position, p_value, effect_size)| {
                    GwasResult {
                        id,
                        trait_name,
                        marker_name,
                        chromosome,
                        position,
                        p_value,
                        effect_size,
                    }
                },
            )
            .collect())
    }
    async fn count_gwas(&self) -> Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM gwas_results")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
    async fn delete_gwas(&self, id: uuid::Uuid) -> Result<()> {
        let res = sqlx::query("DELETE FROM gwas_results WHERE id=$1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        if res.rows_affected() == 0 {
            return Err(ContractError::NotFound);
        }
        Ok(())
    }
    async fn register_qtl(&self, input: RegisterQtl) -> Result<Qtl> {
        let id = uuid::Uuid::now_v7();
        sqlx::query("INSERT INTO qtls (id, trait_name, chromosome, start_pos, end_pos, lod_score, r_squared) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(id).bind(&input.trait_name).bind(&input.chromosome).bind(input.start_pos).bind(input.end_pos).bind(input.lod_score).bind(input.r_squared)
            .execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Qtl {
            id,
            trait_name: input.trait_name,
            chromosome: input.chromosome,
            start_pos: input.start_pos,
            end_pos: input.end_pos,
            lod_score: input.lod_score,
            r_squared: input.r_squared,
        })
    }
    async fn get_qtl(&self, id: uuid::Uuid) -> Result<Qtl> {
        let row: Option<(uuid::Uuid,String,String,i64,i64,f64,f64)> = sqlx::query_as("SELECT id, trait_name, chromosome, start_pos, end_pos, lod_score, r_squared FROM qtls WHERE id = $1")
            .bind(id).fetch_optional(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, trait_name, chromosome, start_pos, end_pos, lod_score, r_squared)) => {
                Ok(Qtl {
                    id,
                    trait_name,
                    chromosome,
                    start_pos,
                    end_pos,
                    lod_score,
                    r_squared,
                })
            }
            None => Err(ContractError::NotFound),
        }
    }
    async fn list_qtls(&self) -> Result<Vec<Qtl>> {
        let rows: Vec<(uuid::Uuid, String, String, i64, i64, f64, f64)> = sqlx::query_as(
            "SELECT id, trait_name, chromosome, start_pos, end_pos, lod_score, r_squared FROM qtls",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, trait_name, chromosome, start_pos, end_pos, lod_score, r_squared)| Qtl {
                    id,
                    trait_name,
                    chromosome,
                    start_pos,
                    end_pos,
                    lod_score,
                    r_squared,
                },
            )
            .collect())
    }
    async fn list_qtls_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Qtl>> {
        let rows: Vec<(uuid::Uuid,String,String,i64,i64,f64,f64)> = sqlx::query_as("SELECT id, trait_name, chromosome, start_pos, end_pos, lod_score, r_squared FROM qtls ORDER BY id LIMIT $1 OFFSET $2")
            .bind(limit as i64).bind(offset as i64).fetch_all(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, trait_name, chromosome, start_pos, end_pos, lod_score, r_squared)| Qtl {
                    id,
                    trait_name,
                    chromosome,
                    start_pos,
                    end_pos,
                    lod_score,
                    r_squared,
                },
            )
            .collect())
    }
    async fn count_qtls(&self) -> Result<usize> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM qtls")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.0 as usize)
    }
    async fn delete_qtl(&self, id: uuid::Uuid) -> Result<()> {
        let res = sqlx::query("DELETE FROM qtls WHERE id=$1")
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
