use aum_contracts::{ContractError, ObservationEditor, Result};
use aum_gateway::AuthenticatedUser;
use sqlx::types::Json;
use uuid::Uuid;

use super::{PgPEventStore, phenotyping_db_error, phenotyping_tx};
use crate::plot_events::{EventFilter, EventInput, EventReadSource, PlotEvent};

macro_rules! event_fields {
    () => {
        "id,study_id,observation_unit_id,name,event_type,observed_time,measurement_value,
         measurement_unit,actor,(extract(epoch FROM recorded_at)*1000)::bigint AS recorded_at_ms"
    };
}

impl PgPEventStore {
    pub(crate) async fn record_plot_event(
        &self,
        tenant: Uuid,
        study: Uuid,
        input: EventInput,
        actor: ObservationEditor,
    ) -> Result<PlotEvent> {
        let mut tx = phenotyping_tx(&self.pool, tenant).await?;
        let result: Option<Json<PlotEvent>> = sqlx::query_scalar(concat!(
            "WITH saved AS (
                INSERT INTO events (id,tenant_id,study_id,observation_unit_id,name,event_type,observed_at,
                    observed_time,measurement_value,measurement_unit,request_id,actor,recorded_at)
                SELECT $1,p.tenant_id,p.assigned_study_id,p.id,$5,$6,$7::text::timestamptz,$7,$8,$9,$10,$11,clock_timestamp()
                  FROM observation_units p WHERE p.tenant_id=$2 AND p.assigned_study_id=$3 AND p.id=$4
                ON CONFLICT (tenant_id,request_id) WHERE request_id IS NOT NULL DO NOTHING
                RETURNING ", event_fields!(), "
             ) SELECT to_jsonb(saved) FROM saved",
        )).bind(Uuid::now_v7()).bind(tenant).bind(study).bind(input.observation_unit_id)
          .bind(&input.name).bind(&input.event_type).bind(&input.observed_time)
          .bind(&input.measurement_value).bind(&input.measurement_unit).bind(input.request_id).bind(Json(&actor))
          .fetch_optional(&mut *tx).await.map_err(phenotyping_db_error)?;
        let saved = if let Some(Json(saved)) = result {
            saved
        } else {
            let Json(previous): Json<PlotEvent> = sqlx::query_scalar(concat!(
                "SELECT to_jsonb(record) FROM (SELECT ",
                event_fields!(),
                " FROM events WHERE tenant_id=$1 AND request_id=$2) record",
            ))
            .bind(tenant)
            .bind(input.request_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(phenotyping_db_error)?
            .ok_or_else(|| {
                ContractError::Invalid("Choose an assigned plot in the selected study".into())
            })?;
            if previous.study_id != study
                || previous.observation_unit_id != input.observation_unit_id
                || previous.name != input.name
                || previous.event_type != input.event_type
                || previous.observed_time != input.observed_time
                || previous.measurement_value != input.measurement_value
                || previous.measurement_unit != input.measurement_unit
                || previous.actor.subject != actor.subject
                || previous.actor.issuer != actor.issuer
            {
                return Err(ContractError::Conflict(
                    "This request already recorded a different plot event".into(),
                ));
            }
            previous
        };
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(saved)
    }

    pub(crate) async fn plot_event_page(
        &self,
        tenant: Uuid,
        filter: EventFilter,
        limit: usize,
        offset: i64,
        audit: Option<(&AuthenticatedUser, EventReadSource)>,
    ) -> Result<(usize, Vec<PlotEvent>, Option<Uuid>)> {
        let mut tx = phenotyping_tx(&self.pool, tenant).await?;
        let (total, Json(rows)): (i64,Json<Vec<PlotEvent>>) = sqlx::query_as(concat!(
            "WITH matching AS NOT MATERIALIZED (
                SELECT * FROM events WHERE tenant_id=$1 AND request_id IS NOT NULL
                  AND ($2::uuid IS NULL OR study_id=$2)
                  AND ($3::uuid IS NULL OR observation_unit_id=$3)
                  AND ($4::uuid IS NULL OR id=$4)
                  AND ($5::text IS NULL OR event_type=$5)
                  AND ($6::text IS NULL OR observed_at >= $6::text::timestamptz)
                  AND ($7::text IS NULL OR observed_at <= $7::text::timestamptz)
             ), page AS (
                SELECT ", event_fields!(), ",observed_at FROM matching
                ORDER BY observed_at DESC,id DESC LIMIT $8 OFFSET $9
             ) SELECT (SELECT count(*) FROM matching),
                      coalesce(jsonb_agg(to_jsonb(page) ORDER BY observed_at DESC,id DESC),'[]'::jsonb)
               FROM page",
        )).bind(tenant).bind(filter.study).bind(filter.plot).bind(filter.event).bind(filter.kind)
          .bind(filter.start).bind(filter.end).bind(limit as i64).bind(offset).fetch_one(&mut *tx)
          .await.map_err(phenotyping_db_error)?;
        let receipt = if let Some((reader, source)) = audit.filter(|_| !rows.is_empty()) {
            let id = Uuid::now_v7();
            let source = match source {
                EventReadSource::NativeList => "native_list",
                EventReadSource::BrApiList => "brapi_list",
            };
            sqlx::query(
                "INSERT INTO plot_event_reads
                   (tenant_id, id, actor_issuer, actor_subject, source, event_ids)
                 VALUES ($1,$2,$3,$4,$5,$6)",
            )
            .bind(tenant)
            .bind(id)
            .bind(&reader.issuer)
            .bind(&reader.subject)
            .bind(source)
            .bind(rows.iter().map(|row| row.id).collect::<Vec<_>>())
            .execute(&mut *tx)
            .await
            .map_err(phenotyping_db_error)?;
            Some(id)
        } else {
            None
        };
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok((total as usize, rows, receipt))
    }
}
