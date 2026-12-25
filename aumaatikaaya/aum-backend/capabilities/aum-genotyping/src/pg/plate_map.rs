use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use aum_contracts::{ContractError, PlateRegistrar, PlateStore, Result};
use sqlx::{PgConnection, types::Json};
use uuid::Uuid;

use crate::plate_map::{ImportReceipt, ImportRow, Placement, PreviewRow, SnapshotRow, row_error};
use crate::plate_wells;

use super::{PgPlateStore, current_wells, plate_db_error};

pub(super) async fn snapshot_rows(
    connection: &mut PgConnection,
    tenant: Uuid,
    plate: Uuid,
) -> Result<Vec<SnapshotRow>> {
    let mut rows: Vec<_> = current_wells(connection, tenant, plate, None)
        .await?
        .into_iter()
        .map(|row| SnapshotRow {
            well: row.well,
            sample_id: row.sample_id,
            accession_id: row.accession_id,
            revision: row.revision,
        })
        .collect();
    // The database constrains labels to A1–H12. Order numeric columns in each row.
    rows.sort_by(|a, b| {
        a.well.as_bytes()[0]
            .cmp(&b.well.as_bytes()[0])
            .then_with(|| a.well.len().cmp(&b.well.len()))
            .then_with(|| a.well.cmp(&b.well))
    });
    Ok(rows)
}

impl PgPlateStore {
    pub(crate) async fn preview_map(
        &self,
        tenant: Uuid,
        plate: Uuid,
        mut rows: Vec<PreviewRow>,
    ) -> Result<Vec<PreviewRow>> {
        plate_wells::require_96(&self.get(tenant, plate).await?)?;
        let mut tx = self.transaction(tenant, true).await?;
        let sample_ids: Vec<_> = rows.iter().filter_map(|row| row.sample_id).collect();
        let samples: Vec<(Uuid, String, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, name, germplasm_id FROM samples WHERE tenant_id=$1 AND id=ANY($2)",
        )
        .bind(tenant)
        .bind(&sample_ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(plate_db_error)?;
        let samples: HashMap<_, _> = samples
            .into_iter()
            .map(|(id, name, accession)| (id, (name, accession)))
            .collect();
        let occupied: HashSet<String> = sqlx::query_scalar(
            "SELECT well FROM plate_well_assignments WHERE tenant_id=$1 AND plate_id=$2",
        )
        .bind(tenant)
        .bind(plate)
        .fetch_all(&mut *tx)
        .await
        .map_err(plate_db_error)?
        .into_iter()
        .collect();
        tx.commit().await.map_err(plate_db_error)?;
        for row in &mut rows {
            if occupied.contains(&row.well) {
                row.errors
                    .push("This well already has a sample. Use its correction action.".into());
            }
            if let Some(id) = row.sample_id {
                match samples.get(&id) {
                    Some((name, accession)) => {
                        row.sample_name = Some(name.clone());
                        row.accession_id = *accession;
                        if accession.is_none() {
                            row.errors
                                .push("This sample has no Seed Bank accession".into());
                        }
                    }
                    None => row
                        .errors
                        .push("This sample is unavailable in the organization".into()),
                }
            }
        }
        Ok(rows)
    }

    pub(crate) async fn import_map(
        &self,
        tenant: Uuid,
        plate: Uuid,
        request_id: Uuid,
        mut rows: Vec<ImportRow>,
        actor: PlateRegistrar,
    ) -> Result<ImportReceipt> {
        plate_wells::require_96(&self.get(tenant, plate).await?)?;
        let mut tx = self.transaction(tenant, false).await?;
        let placements: Vec<_> = rows.iter().map(|row| &row.placement).collect();
        let inserted = sqlx::query(
            "INSERT INTO plate_map_events (tenant_id, plate_id, id, action, actor, rows)
             VALUES ($1,$2,$3,'import',$4,$5) ON CONFLICT DO NOTHING",
        )
        .bind(tenant)
        .bind(plate)
        .bind(request_id)
        .bind(Json(&actor))
        .bind(Json(&placements))
        .execute(&mut *tx)
        .await
        .map_err(plate_db_error)?;
        let placed = rows.len();
        if inserted.rows_affected() == 0 {
            let (Json(original_actor), Json(original)): (
                Json<PlateRegistrar>,
                Json<Vec<Placement>>,
            ) = sqlx::query_as(
                "SELECT actor, rows FROM plate_map_events
                     WHERE tenant_id=$1 AND plate_id=$2 AND action='import' AND id=$3",
            )
            .bind(tenant)
            .bind(plate)
            .bind(request_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(plate_db_error)?;
            if original_actor.subject != actor.subject
                || original_actor.issuer != actor.issuer
                || !original.iter().eq(placements)
            {
                return Err(ContractError::Conflict(
                    "This request was used for a different plate-map import".into(),
                ));
            }
        } else {
            // Lock contested placement keys in the same order for concurrent maps.
            rows.sort_unstable_by(|left, right| left.placement.well.cmp(&right.placement.well));
            for row in rows {
                let accession: Option<Option<Uuid>> = sqlx::query_scalar(
                    "SELECT germplasm_id FROM samples WHERE tenant_id=$1 AND id=$2",
                )
                .bind(tenant)
                .bind(row.placement.sample_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(plate_db_error)?;
                let accession = accession
                    .ok_or_else(|| {
                        row_error(row.line, "This sample is unavailable in the organization")
                    })?
                    .ok_or_else(|| row_error(row.line, "This sample has no Seed Bank accession"))?;
                let saved = sqlx::query(
                    "INSERT INTO plate_well_assignments
                     (tenant_id, plate_id, well, sample_id, accession_id, request_id, assigned_by)
                     VALUES ($1,$2,$3,$4,$5,$6,$7)
                     ON CONFLICT (tenant_id,plate_id,well) DO NOTHING",
                )
                .bind(tenant)
                .bind(plate)
                .bind(&row.placement.well)
                .bind(row.placement.sample_id)
                .bind(accession)
                .bind(Uuid::now_v7())
                .bind(Json(&actor))
                .execute(&mut *tx)
                .await
                .map_err(plate_db_error)?;
                if saved.rows_affected() != 1 {
                    return Err(ContractError::Conflict(format!(
                        "Row {}. Well {} already has a sample. Use its correction action.",
                        row.line, row.placement.well,
                    )));
                }
            }
        }
        tx.commit().await.map_err(plate_db_error)?;
        Ok(ImportReceipt {
            id: request_id,
            placed,
        })
    }

    pub(crate) async fn export_map(
        &self,
        tenant: Uuid,
        plate: Uuid,
        actor: PlateRegistrar,
    ) -> Result<String> {
        plate_wells::require_96(&self.get(tenant, plate).await?)?;
        let mut tx = self.transaction(tenant, false).await?;
        let rows = snapshot_rows(&mut tx, tenant, plate).await?;
        let mut csv = String::from("well,sample_id,accession_id,revision\r\n");
        for row in &rows {
            write!(
                csv,
                "{},{},{},{}\r\n",
                row.well, row.sample_id, row.accession_id, row.revision
            )
            .map_err(|error| ContractError::Internal(error.to_string()))?;
        }
        sqlx::query(
            "INSERT INTO plate_map_events (tenant_id, plate_id, id, action, actor, rows)
             VALUES ($1,$2,$3,'export',$4,$5)",
        )
        .bind(tenant)
        .bind(plate)
        .bind(Uuid::now_v7())
        .bind(Json(&actor))
        .bind(Json(&rows))
        .execute(&mut *tx)
        .await
        .map_err(plate_db_error)?;
        tx.commit().await.map_err(plate_db_error)?;
        Ok(csv)
    }
}
