use async_trait::async_trait;
use aum_contracts::{ContractError, ObservationEditor, Result};
use sqlx::{PgConnection, types::Json};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

use super::{
    ObservationUnitRow, PgObservationUnitStore, phenotyping_db_error, phenotyping_tx,
    to_observation_units,
};
use crate::plot_layout::{
    LayoutImport, LayoutReceipt, LayoutRow, PlotLayoutStore, PreviewPlot, row_error,
};

async fn match_study_trial(
    connection: &mut PgConnection,
    tenant: Uuid,
    study: Uuid,
    trial: Uuid,
    importing: bool,
) -> Result<()> {
    // Imports for one study can overlap on grid positions and labels in different row orders.
    let statement = if importing {
        "SELECT trial_id FROM studies WHERE tenant_id=$1 AND id=$2 FOR NO KEY UPDATE"
    } else {
        "SELECT trial_id FROM studies WHERE tenant_id=$1 AND id=$2 FOR SHARE"
    };
    let linked_trial: Option<Uuid> = sqlx::query_scalar(statement)
        .bind(tenant)
        .bind(study)
        .fetch_optional(&mut *connection)
        .await
        .map_err(phenotyping_db_error)?
        .ok_or(ContractError::NotFound)?;
    if linked_trial != Some(trial) {
        return Err(ContractError::Invalid(
            "Choose the trial linked to this study".into(),
        ));
    }
    Ok(())
}

async fn resolve_accessions(
    connection: &mut PgConnection,
    tenant: Uuid,
    trial: Uuid,
    rows: &[LayoutRow],
) -> Result<Vec<Uuid>> {
    let active: bool = sqlx::query_scalar(
        "SELECT coalesce(active, true) FROM trials WHERE tenant_id=$1 AND id=$2 FOR SHARE",
    )
    .bind(tenant)
    .bind(trial)
    .fetch_optional(&mut *connection)
    .await
    .map_err(phenotyping_db_error)?
    .ok_or(ContractError::NotFound)?;
    if !active {
        return Err(ContractError::Invalid(
            "Choose a study in an active trial".into(),
        ));
    }

    // Validate the live accession rows in the transaction that creates the FK links.
    let numbers: Vec<_> = rows
        .iter()
        .map(|row| row.accession_number.as_str())
        .collect();
    let matches: Vec<(String, Uuid)> = sqlx::query_as(
        "SELECT number,id FROM accessions WHERE tenant_id=$1 AND number=ANY($2)
         AND lifecycle_status='active' ORDER BY id FOR SHARE",
    )
    .bind(tenant)
    .bind(numbers)
    .fetch_all(&mut *connection)
    .await
    .map_err(phenotyping_db_error)?;
    let by_number: HashMap<_, _> = matches.into_iter().collect();
    rows.iter()
        .enumerate()
        .map(|(index, row)| {
            by_number
                .get(&row.accession_number)
                .copied()
                .ok_or_else(|| {
                    ContractError::Invalid(row_error(
                        index,
                        "Choose an active accession number in your organization",
                    ))
                })
        })
        .collect()
}

#[async_trait]
impl PlotLayoutStore for PgObservationUnitStore {
    async fn preview(
        &self,
        tenant: Uuid,
        study: Uuid,
        trial: Uuid,
        rows: Vec<LayoutRow>,
    ) -> Result<Vec<PreviewPlot>> {
        let mut tx = phenotyping_tx(&self.pool, tenant).await?;
        match_study_trial(&mut tx, tenant, study, trial, false).await?;
        let accessions = resolve_accessions(&mut tx, tenant, trial, &rows).await?;
        let existing: Vec<(String, Option<i32>, Option<i32>)> = sqlx::query_as(
            "SELECT lower(name), layout_grid_row, layout_grid_column FROM observation_units
             WHERE tenant_id=$1 AND study_id=$2 AND accession_id IS NOT NULL",
        )
        .bind(tenant)
        .bind(study)
        .fetch_all(&mut *tx)
        .await
        .map_err(phenotyping_db_error)?;
        let names: HashSet<_> = existing.iter().map(|(name, _, _)| name.as_str()).collect();
        let positions: HashSet<_> = existing
            .iter()
            .filter_map(|(_, row, column)| row.zip(*column))
            .collect();
        for (index, row) in rows.iter().enumerate() {
            if names.contains(row.plot_name.to_lowercase().as_str()) {
                return Err(ContractError::Conflict(row_error(
                    index,
                    "A plot with this name already exists in the study",
                )));
            }
            if positions.contains(&(row.position.grid_row, row.position.grid_column)) {
                return Err(ContractError::Conflict(row_error(
                    index,
                    "A plot already occupies this grid position in the study",
                )));
            }
        }
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(rows
            .into_iter()
            .zip(accessions)
            .map(|(row, accession_id)| PreviewPlot { row, accession_id })
            .collect())
    }

    async fn import(
        &self,
        tenant: Uuid,
        study: Uuid,
        input: LayoutImport,
        actor: ObservationEditor,
    ) -> Result<LayoutReceipt> {
        let mut tx = phenotyping_tx(&self.pool, tenant).await?;
        match_study_trial(&mut tx, tenant, study, input.trial_id, true).await?;
        let id = input.request_id;
        // Serialize concurrent attempts for the same organization and request ID.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("aum-phenotyping:plot-layout:{tenant}:{id}"))
            .execute(&mut *tx)
            .await
            .map_err(phenotyping_db_error)?;

        let prior: Option<(Uuid, Uuid, String, String, Json<Vec<LayoutRow>>, Vec<Uuid>, Vec<Uuid>)> = sqlx::query_as(
            "SELECT study_id, trial_id, actor_issuer, actor_subject, input_rows, input_accession_ids, plot_ids
             FROM plot_layout_batches WHERE tenant_id=$1 AND id=$2",
        )
        .bind(tenant).bind(id)
        .fetch_optional(&mut *tx).await.map_err(phenotyping_db_error)?;
        if let Some((old_study, trial, issuer, subject, Json(rows), accessions, ids)) = prior {
            if old_study != study
                || trial != input.trial_id
                || issuer != actor.issuer
                || subject != actor.subject
                || rows != input.rows
                || accessions != input.accession_ids
            {
                return Err(ContractError::Conflict(
                    "This layout request identifier already belongs to a different submission"
                        .into(),
                ));
            }
            let plots: Vec<ObservationUnitRow> = sqlx::query_as(concat!(
                "SELECT ",
                observation_unit_fields!(),
                " FROM observation_units
                 WHERE tenant_id=$1 AND layout_id=$2 AND id=ANY($3) ORDER BY array_position($3,id)",
            ))
            .bind(tenant)
            .bind(id)
            .bind(&ids)
            .fetch_all(&mut *tx)
            .await
            .map_err(phenotyping_db_error)?;
            if plots.len() != ids.len() {
                return Err(ContractError::Internal(
                    "Committed layout is missing an observation unit".into(),
                ));
            }
            tx.commit().await.map_err(phenotyping_db_error)?;
            return Ok(LayoutReceipt {
                id,
                plots: plots.into_iter().map(to_observation_units).collect(),
                replayed: true,
            });
        }

        let accessions = resolve_accessions(&mut tx, tenant, input.trial_id, &input.rows).await?;
        if accessions != input.accession_ids {
            return Err(ContractError::Conflict(
                "Accession assignments changed. Preview the layout again.".into(),
            ));
        }
        let ids: Vec<_> = input.rows.iter().map(|_| Uuid::now_v7()).collect();
        sqlx::query(
            "INSERT INTO plot_layout_batches (tenant_id,id,study_id,trial_id,actor_issuer,actor_subject,input_rows,input_accession_ids,plot_ids)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(tenant).bind(id).bind(study).bind(input.trial_id).bind(actor.issuer).bind(actor.subject)
        .bind(Json(&input.rows)).bind(&accessions).bind(&ids)
        .execute(&mut *tx).await.map_err(phenotyping_db_error)?;

        let mut plots = Vec::with_capacity(ids.len());
        for (index, ((row, accession_id), plot_id)) in
            input.rows.into_iter().zip(accessions).zip(ids).enumerate()
        {
            let plot: ObservationUnitRow = sqlx::query_as(concat!(
                "INSERT INTO observation_units (id,tenant_id,name,study_id,accession_id,layout_id,layout_replicate,layout_grid_row,layout_grid_column)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) RETURNING ", observation_unit_fields!(),
            ))
            .bind(plot_id).bind(tenant).bind(row.plot_name).bind(study).bind(accession_id).bind(id)
            .bind(row.position.replicate).bind(row.position.grid_row).bind(row.position.grid_column)
            .fetch_one(&mut *tx).await.map_err(|error| match phenotyping_db_error(error) {
                ContractError::Conflict(message) => ContractError::Conflict(row_error(index, &message)),
                error => error,
            })?;
            plots.push(to_observation_units(plot));
        }
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(LayoutReceipt {
            id,
            plots,
            replayed: false,
        })
    }
}
