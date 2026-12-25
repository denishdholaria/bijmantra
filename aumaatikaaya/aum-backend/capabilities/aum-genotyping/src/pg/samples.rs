use aum_contracts::{ContractError, PlateRegistrar, Result};
use sqlx::types::Json;
use uuid::Uuid;

use crate::brapi::samples::{Filters, Registration, SampleView};

use super::{PgSampleStore, plate_db_error};

impl PgSampleStore {
    async fn scoped_transaction(
        &self,
        tenant: Uuid,
    ) -> Result<sqlx::Transaction<'_, sqlx::Postgres>> {
        let mut tx = self.pool.begin().await.map_err(plate_db_error)?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant.to_string())
            .execute(&mut *tx)
            .await
            .map_err(plate_db_error)?;
        Ok(tx)
    }

    pub(crate) async fn brapi_samples(
        &self,
        tenant: Uuid,
        filters: Filters,
        size: usize,
        offset: i64,
    ) -> Result<(usize, Vec<SampleView>)> {
        let mut tx = self.scoped_transaction(tenant).await?;
        let (total, Json(samples)): (i64, Json<Vec<SampleView>>) = sqlx::query_as(concat!(
            "WITH placements AS MATERIALIZED (
                SELECT original.plate_id, original.well,
                    COALESCE(latest.sample_id, original.sample_id) AS sample_id",
            current_well_source!(),
            "WHERE original.tenant_id=$1 AND ($6::uuid IS NULL OR original.plate_id=$6)
             ), matching AS NOT MATERIALIZED (
                SELECT s.id, s.name, s.germplasm_id, s.observation_unit_id, s.sample_type
                FROM samples s WHERE s.tenant_id=$1
                  AND ($2::uuid IS NULL OR s.id=$2)
                  AND ($3::text IS NULL OR strpos(lower(s.name), lower($3)) > 0)
                  AND ($4::uuid IS NULL OR s.germplasm_id=$4)
                  AND ($5::uuid IS NULL OR s.observation_unit_id=$5)
                  AND ($6::uuid IS NULL OR EXISTS (SELECT FROM placements WHERE sample_id=s.id))
             ), requested_page AS (
                SELECT * FROM matching ORDER BY id LIMIT $7 OFFSET $8
             ), projected AS (
                SELECT s.*, chosen.plate_id, chosen.well, plate.name AS plate_name
                FROM requested_page s
                LEFT JOIN LATERAL (
                    SELECT (array_agg(w.plate_id))[1] AS plate_id, min(w.well) AS well
                    FROM placements w WHERE w.sample_id=s.id HAVING count(*)=1
                ) chosen ON true
                LEFT JOIN plates plate ON plate.tenant_id=$1 AND plate.id=chosen.plate_id
             )
             SELECT (SELECT count(*) FROM matching),
                    coalesce(jsonb_agg(to_jsonb(projected) ORDER BY id), '[]'::jsonb)
             FROM projected",
        ))
        .bind(tenant)
        .bind(filters.sample_db_id)
        .bind(filters.sample_name)
        .bind(filters.germplasm_db_id)
        .bind(filters.observation_unit_db_id)
        .bind(filters.plate_db_id)
        .bind(size as i64)
        .bind(offset)
        .fetch_one(&mut *tx)
        .await
        .map_err(plate_db_error)?;
        tx.commit().await.map_err(plate_db_error)?;
        Ok((total as usize, samples))
    }

    pub(crate) async fn register_brapi_samples(
        &self,
        tenant: Uuid,
        records: Vec<Registration>,
        actor: PlateRegistrar,
    ) -> Result<Vec<SampleView>> {
        let mut tx = self.scoped_transaction(tenant).await?;
        let mut inserted = Vec::with_capacity(records.len());
        for row in &records {
            let id = Uuid::now_v7();
            let saved = sqlx::query(
                "INSERT INTO samples (id, tenant_id, name, germplasm_id, observation_unit_id,
                                      sample_type, registered_by, registered_at)
                 SELECT $1,$2,$3,$4,$5,$6,$7,clock_timestamp()
                 WHERE $4::uuid IS NULL OR EXISTS (
                    SELECT FROM accessions WHERE tenant_id=$2 AND id=$4
                 )",
            )
            .bind(id)
            .bind(tenant)
            .bind(&row.sample.name)
            .bind(row.sample.germplasm_id)
            .bind(row.observation_unit)
            .bind(&row.sample_type)
            .bind(Json(&actor))
            .execute(&mut *tx)
            .await
            .map_err(plate_db_error)?;
            if saved.rows_affected() != 1 {
                return Err(ContractError::Invalid(
                    "Choose an accession in the active organization".into(),
                ));
            }
            inserted.push(SampleView {
                id,
                name: row.sample.name.clone(),
                germplasm_id: row.sample.germplasm_id,
                observation_unit_id: row.observation_unit,
                sample_type: row.sample_type.clone(),
                plate_id: None,
                plate_name: None,
                well: None,
            });
        }

        // Reserve contested well keys in one order, including across concurrent bulk imports.
        let mut placements: Vec<_> = records
            .iter()
            .enumerate()
            .filter_map(|(index, record)| {
                record.placement.as_ref().map(|position| (index, position))
            })
            .collect();
        placements.sort_unstable_by(|(_, left), (_, right)| {
            left.plate
                .cmp(&right.plate)
                .then_with(|| left.well.cmp(&right.well))
        });
        for (index, position) in placements {
            let sample = &mut inserted[index];
            let plate_name: Option<String> = sqlx::query_scalar(
                "WITH saved AS (
                    INSERT INTO plate_well_assignments
                        (tenant_id, plate_id, well, sample_id, accession_id, request_id, assigned_by)
                    SELECT p.tenant_id,p.id,$3,$4,$5,$6,$7 FROM plates p
                    WHERE p.tenant_id=$1 AND p.id=$2 AND p.plate_format='PLATE_96'
                    ON CONFLICT (tenant_id,plate_id,well) DO NOTHING
                    RETURNING plate_id
                 )
                 SELECT name FROM plates WHERE tenant_id=$1 AND id IN (SELECT plate_id FROM saved)",
            )
            .bind(tenant).bind(position.plate).bind(&position.well).bind(sample.id)
            .bind(sample.germplasm_id).bind(Uuid::now_v7()).bind(Json(&actor))
            .fetch_optional(&mut *tx).await.map_err(plate_db_error)?;
            sample.plate_name = Some(plate_name.ok_or_else(|| {
                ContractError::Invalid(format!("Choose an available well in a registered 96-well plate. {} could not be assigned.", position.well))
            })?);
            sample.plate_id = Some(position.plate);
            sample.well = Some(position.well.clone());
        }
        tx.commit().await.map_err(plate_db_error)?;
        Ok(inserted)
    }
}
