use std::borrow::Cow;

use aum_contracts::{ContractError, ObservationEditor, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::types::Json;
use uuid::Uuid;

use super::{PgObservationStore, phenotyping_db_error};

const COLUMNS: [&str; 13] = [
    "study_id",
    "study_code",
    "study_name",
    "trial_id",
    "plot_id",
    "plot_name",
    "accession_id",
    "accession_number",
    "accession_name",
    "measurement_id",
    "trait",
    "value",
    "unit",
];

#[derive(sqlx::FromRow)]
struct MeasurementRow {
    measurement_id: Uuid,
    plot_id: Uuid,
    accession_id: Uuid,
    revision: i32,
    plot_name: String,
    accession_number: String,
    accession_name: Option<String>,
    trait_name: Option<String>,
    value: Option<String>,
    unit: Option<String>,
}

#[derive(Serialize)]
struct ExportedRevision {
    measurement_id: Uuid,
    plot_id: Uuid,
    accession_id: Uuid,
    revision: i32,
}

pub(crate) struct StudyExport {
    pub id: Uuid,
    pub csv: Vec<u8>,
}

#[derive(Serialize, sqlx::FromRow)]
pub(crate) struct ExportReview {
    id: Uuid,
    study_id: Uuid,
    actor_subject: String,
    actor_issuer: String,
    recorded_at_ms: i64,
    checked_at_ms: i64,
    csv_sha256: String,
    measurement_count: i64,
    changed: i64,
    missing: i64,
    added: i64,
}

impl PgObservationStore {
    pub(crate) async fn review_study_export(
        &self,
        tenant: Uuid,
        study: Uuid,
        id: Uuid,
    ) -> Result<ExportReview> {
        let mut tx = super::phenotyping_tx(&self.pool, tenant).await?;
        // Compare both sets in one snapshot. A value corrected back to its original
        // text is still a new revision. Never return measurements from this check.
        let review = sqlx::query_as::<_, ExportReview>(
            "WITH receipt AS (
                SELECT e.* FROM field_measurement_exports e
                JOIN studies s ON (s.tenant_id,s.id)=(e.tenant_id,e.study_id)
                WHERE e.tenant_id=$1 AND e.study_id=$2 AND e.id=$3 AND s.trial_id IS NOT NULL
            ), exported AS (
                SELECT x.* FROM receipt r CROSS JOIN LATERAL jsonb_to_recordset(r.rows)
                  AS x(measurement_id uuid, plot_id uuid, accession_id uuid, revision integer)
            ), live AS (
                SELECT o.id AS measurement_id, p.id AS plot_id, a.id AS accession_id, o.revision
                FROM receipt r JOIN observation_units p ON (p.tenant_id,p.study_id)=(r.tenant_id,r.study_id)
                JOIN observations o ON (o.tenant_id,o.observation_unit_id)=(p.tenant_id,p.id)
                JOIN accessions a ON (a.tenant_id,a.id)=(p.tenant_id,COALESCE(o.accession_id,p.accession_id))
                WHERE p.accession_id IS NOT NULL
            )
            SELECT r.id, r.study_id, r.actor->>'subject' AS actor_subject, r.actor->>'issuer' AS actor_issuer,
                (extract(epoch FROM r.recorded_at)*1000)::bigint AS recorded_at_ms,
                (extract(epoch FROM statement_timestamp())*1000)::bigint AS checked_at_ms,
                r.csv_sha256, counts.*
            FROM receipt r CROSS JOIN (
                SELECT count(e.measurement_id) AS measurement_count,
                    count(*) FILTER (WHERE e.measurement_id IS NOT NULL AND l.measurement_id IS NOT NULL
                        AND (e.revision,e.plot_id,e.accession_id) IS DISTINCT FROM
                            (l.revision,l.plot_id,l.accession_id)) AS changed,
                    count(*) FILTER (WHERE l.measurement_id IS NULL) AS missing,
                    count(*) FILTER (WHERE e.measurement_id IS NULL) AS added
                FROM exported e FULL JOIN live l USING (measurement_id)
            ) counts",
        )
        .bind(tenant)
        .bind(study)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(phenotyping_db_error)?
        .ok_or(ContractError::NotFound)?;
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(review)
    }

    pub(crate) async fn export_study(
        &self,
        tenant: Uuid,
        study: Uuid,
        actor: ObservationEditor,
    ) -> Result<Option<StudyExport>> {
        let mut tx = self.pool.begin().await.map_err(phenotyping_db_error)?;
        // Read study metadata and rows from the same snapshot, then commit the
        // receipt before handing the CSV to the caller.
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
            .execute(&mut *tx)
            .await
            .map_err(phenotyping_db_error)?;
        sqlx::query("SELECT set_config('app.current_tenant', $1, true)")
            .bind(tenant.to_string())
            .execute(&mut *tx)
            .await
            .map_err(phenotyping_db_error)?;
        let (code, name, trial): (Option<String>, String, Option<Uuid>) =
            sqlx::query_as("SELECT code, name, trial_id FROM studies WHERE tenant_id=$1 AND id=$2")
                .bind(tenant)
                .bind(study)
                .fetch_optional(&mut *tx)
                .await
                .map_err(phenotyping_db_error)?
                .ok_or(ContractError::NotFound)?;
        let trial = trial
            .ok_or_else(|| ContractError::Invalid("Choose a study linked to a trial".into()))?;
        let measurements: Vec<MeasurementRow> = sqlx::query_as(
            "SELECT o.id AS measurement_id, p.id AS plot_id, a.id AS accession_id, o.revision,
                    p.name AS plot_name, a.number AS accession_number, a.name AS accession_name,
                    o.trait_name, o.value, o.unit
             FROM observation_units p
             JOIN observations o ON (o.tenant_id,o.observation_unit_id)=(p.tenant_id,p.id)
             JOIN accessions a ON (a.tenant_id,a.id)=(p.tenant_id,COALESCE(o.accession_id,p.accession_id))
             WHERE p.tenant_id=$1 AND p.study_id=$2 AND p.accession_id IS NOT NULL
             ORDER BY p.id,o.id",
        )
        .bind(tenant)
        .bind(study)
        .fetch_all(&mut *tx)
        .await
        .map_err(phenotyping_db_error)?;
        if measurements.is_empty() {
            return Ok(None);
        }
        let code = code.unwrap_or_default();
        let mut writer = csv::Writer::from_writer(Vec::new());
        writer.write_record(COLUMNS).map_err(csv_error)?;
        let mut revisions = Vec::with_capacity(measurements.len());
        let study_id = study.to_string();
        let trial_id = trial.to_string();
        let study_code = spreadsheet_text(&code);
        let study_name = spreadsheet_text(&name);
        for row in measurements {
            let value = row.value.as_deref().unwrap_or_default();
            let value = if value.parse::<f64>().is_ok_and(f64::is_finite) {
                Cow::Borrowed(value)
            } else {
                spreadsheet_text(value)
            };
            writer
                .write_record([
                    study_id.as_str(),
                    study_code.as_ref(),
                    study_name.as_ref(),
                    trial_id.as_str(),
                    &row.plot_id.to_string(),
                    spreadsheet_text(&row.plot_name).as_ref(),
                    &row.accession_id.to_string(),
                    spreadsheet_text(&row.accession_number).as_ref(),
                    spreadsheet_text(row.accession_name.as_deref().unwrap_or_default()).as_ref(),
                    &row.measurement_id.to_string(),
                    spreadsheet_text(row.trait_name.as_deref().unwrap_or_default()).as_ref(),
                    value.as_ref(),
                    spreadsheet_text(row.unit.as_deref().unwrap_or_default()).as_ref(),
                ])
                .map_err(csv_error)?;
            revisions.push(ExportedRevision {
                measurement_id: row.measurement_id,
                plot_id: row.plot_id,
                accession_id: row.accession_id,
                revision: row.revision,
            });
        }
        let csv = writer
            .into_inner()
            .map_err(|error| csv_error(error.into_error().into()))?;
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO field_measurement_exports (id, tenant_id, study_id, actor, rows, csv_sha256)
                     VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id)
            .bind(tenant)
            .bind(study)
            .bind(Json(actor))
            .bind(Json(revisions))
            .bind(
                Sha256::digest(&csv)
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>(),
            )
            .execute(&mut *tx)
            .await
            .map_err(phenotyping_db_error)?;
        tx.commit().await.map_err(phenotyping_db_error)?;
        Ok(Some(StudyExport { id, csv }))
    }
}

fn spreadsheet_text(text: &str) -> Cow<'_, str> {
    let visible = text
        .trim_start_matches(|character: char| character.is_whitespace() || character == '\u{feff}');
    if text.starts_with(['\t', '\r', '\n'])
        || visible.starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠'])
    {
        Cow::Owned(format!("'{text}"))
    } else {
        Cow::Borrowed(text)
    }
}

fn csv_error(error: csv::Error) -> ContractError {
    ContractError::Internal(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::spreadsheet_text;

    #[test]
    fn csv_text_preserves_identifiers_and_defuses_formulas() {
        assert_eq!(spreadsheet_text("00123"), "00123");
        assert_eq!(spreadsheet_text("Line 1, Line 2"), "Line 1, Line 2");
        assert_eq!(spreadsheet_text("  =A1"), "'  =A1");
        assert_eq!(spreadsheet_text("\u{feff}＋2"), "'\u{feff}＋2");
        assert_eq!(spreadsheet_text("\treview"), "'\treview");
    }
}
