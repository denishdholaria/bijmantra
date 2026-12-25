use aum_contracts::{Observation, Result};
use aum_gateway::AuthenticatedUser;
use serde::Serialize;
use sqlx::types::Json;
use uuid::Uuid;

use super::{PgObservationStore, observation_page_for_unit, phenotyping_db_error};
use crate::brapi::fieldbook::{ReadSource, StudyObservation};

#[derive(Serialize)]
struct ServedRevision {
    measurement_id: Uuid,
    revision: i32,
}

#[derive(Serialize)]
struct BrApiServedRevision {
    #[serde(flatten)]
    measurement: ServedRevision,
    study_id: Option<Uuid>,
    plot_id: Option<Uuid>,
}

pub(super) async fn record_brapi_read(
    tx: &mut sqlx::PgConnection,
    tenant: Uuid,
    actor: &AuthenticatedUser,
    source: ReadSource,
    rows: &[StudyObservation],
) -> Result<Uuid> {
    let revisions: Vec<_> = rows
        .iter()
        .map(|row| BrApiServedRevision {
            measurement: ServedRevision {
                measurement_id: row.observation.id,
                revision: row.observation.revision,
            },
            study_id: row.study_id,
            plot_id: row.observation.observation_unit_id,
        })
        .collect();
    let study = revisions
        .first()
        .and_then(|row| row.study_id)
        .filter(|id| revisions.iter().all(|row| row.study_id == Some(*id)));
    let plot = revisions
        .first()
        .and_then(|row| row.plot_id)
        .filter(|id| revisions.iter().all(|row| row.plot_id == Some(*id)));
    let receipt = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO field_measurement_reads
            (tenant_id,id,source,study_id,plot_id,actor_issuer,actor_subject,revisions)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
    )
    .bind(tenant)
    .bind(receipt)
    .bind(source.as_str())
    .bind(study)
    .bind(plot)
    .bind(&actor.issuer)
    .bind(&actor.subject)
    .bind(Json(revisions))
    .execute(tx)
    .await
    .map_err(phenotyping_db_error)?;
    Ok(receipt)
}

impl PgObservationStore {
    pub(crate) async fn read_plot_measurements(
        &self,
        tenant_id: Uuid,
        plot_id: Uuid,
        limit: usize,
        offset: usize,
        actor: &aum_gateway::AuthenticatedUser,
    ) -> Result<(Vec<Observation>, Option<Uuid>)> {
        let mut tx = self.pool.begin().await.map_err(phenotyping_db_error)?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
            .execute(&mut *tx)
            .await
            .map_err(phenotyping_db_error)?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(phenotyping_db_error)?;
        let rows = observation_page_for_unit(&mut tx, tenant_id, plot_id, limit, offset).await?;
        let receipt = if rows.is_empty() {
            None
        } else {
            let revisions: Vec<_> = rows
                .iter()
                .map(|row| ServedRevision {
                    measurement_id: row.id,
                    revision: row.revision,
                })
                .collect();
            sqlx::query_scalar(
                "INSERT INTO field_measurement_reads
                    (tenant_id, id, study_id, plot_id, actor_issuer, actor_subject, revisions)
                 SELECT tenant_id, $3, study_id, id, $4, $5, $6
                 FROM observation_units
                 WHERE tenant_id = $1 AND id = $2 AND study_id IS NOT NULL
                 RETURNING id",
            )
            .bind(tenant_id)
            .bind(plot_id)
            .bind(Uuid::now_v7())
            .bind(&actor.issuer)
            .bind(&actor.subject)
            .bind(Json(revisions))
            .fetch_optional(&mut *tx)
            .await
            .map_err(phenotyping_db_error)?
        };
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok((rows, receipt))
    }
}
