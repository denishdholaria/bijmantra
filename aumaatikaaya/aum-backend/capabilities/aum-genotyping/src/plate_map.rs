use std::collections::HashSet;

use aum_contracts::{ContractError, PlateRegistrar, Result};
use aum_gateway::{AuthenticatedUser, HttpError};
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{AppState, PgPlateStore, plate_wells, routes::well_error};

#[derive(Deserialize, Serialize)]
pub(crate) struct PreviewRow {
    pub(crate) line: u64,
    pub(crate) well: String,
    pub(crate) sample_id: Option<Uuid>,
    pub(crate) sample_name: Option<String>,
    pub(crate) accession_id: Option<Uuid>,
    pub(crate) errors: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct Placement {
    pub(crate) well: String,
    pub(crate) sample_id: Uuid,
}

pub(crate) struct ImportRow {
    pub(crate) line: u64,
    pub(crate) placement: Placement,
}

#[derive(Serialize)]
pub(crate) struct ImportReceipt {
    pub(crate) id: Uuid,
    pub(crate) placed: usize,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct SnapshotRow {
    pub(crate) well: String,
    pub(crate) sample_id: Uuid,
    pub(crate) accession_id: Uuid,
    pub(crate) revision: i32,
}

pub(crate) fn row_error(line: u64, message: &str) -> ContractError {
    ContractError::Invalid(format!("Row {line}. {message}"))
}

pub(crate) fn parse(csv: &str) -> Result<Vec<PreviewRow>> {
    parse_identity_csv(csv, &["well", "sample_id"], |_, _| Ok(()))
}

pub(crate) fn parse_identity_csv(
    csv: &str,
    columns: &[&str],
    mut validate_metadata: impl FnMut(&csv::StringRecord, u64) -> Result<()>,
) -> Result<Vec<PreviewRow>> {
    if csv.len() > 32 * 1024 {
        return Err(ContractError::Invalid(
            "Use a plate map under 32 KiB".into(),
        ));
    }
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .flexible(true)
        .from_reader(csv.as_bytes());
    let header = reader
        .headers()
        .map_err(|_| ContractError::Invalid("Invalid CSV header".into()))?;
    if header.iter().ne(columns.iter().copied()) {
        return Err(ContractError::Invalid(format!(
            "Use the CSV columns {} in that order",
            columns.join(","),
        )));
    }
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    for record in reader.records() {
        if rows.len() == 96 {
            return Err(ContractError::Invalid(
                "Use 1 to 96 data rows per plate map".into(),
            ));
        }
        let record = record
            .map_err(|_| ContractError::Invalid("Unable to read the plate-map CSV".into()))?;
        let line = record
            .position()
            .map_or(rows.len() as u64 + 2, |position| position.line());
        let mut errors = Vec::new();
        if record.len() == columns.len() {
            validate_metadata(&record, line)?;
        } else {
            errors.push(if columns.len() == 2 {
                "Each row needs exactly two columns".into()
            } else {
                format!("Each row needs exactly {} columns", columns.len())
            });
        }
        let raw_well = record.get(0).unwrap_or_default();
        let well = match plate_wells::canonical_well(raw_well) {
            Ok(well) => {
                if !seen.insert(well.clone()) {
                    errors.push("This well already appears in the file".into());
                }
                well
            }
            Err(_) => {
                errors.push("Choose a well from A1 to H12".into());
                raw_well.into()
            }
        };
        let sample_id = record
            .get(1)
            .and_then(|value| Uuid::parse_str(value).ok())
            .filter(|id| !id.is_nil());
        if sample_id.is_none() {
            errors.push("Enter the sample UUID".into());
        }
        rows.push(PreviewRow {
            line,
            well,
            sample_id,
            sample_name: None,
            accession_id: None,
            errors,
        });
    }
    if rows.is_empty() {
        return Err(ContractError::Invalid(
            "Use 1 to 96 data rows per plate map".into(),
        ));
    }
    Ok(rows)
}

#[derive(Deserialize)]
struct Preview {
    csv: String,
}

#[derive(Deserialize)]
struct Import {
    csv: String,
    request_id: Uuid,
}

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/genotyping/plates/{id}/well-imports/preview",
            post(preview),
        )
        .route("/genotyping/plates/{id}/well-imports", post(import))
        .route("/genotyping/plates/{id}/well-map.csv", get(export))
}

pub(crate) fn access<'a>(
    state: &'a AppState,
    user: &AuthenticatedUser,
    permission: &str,
) -> std::result::Result<(Uuid, &'a PgPlateStore), HttpError> {
    let tenant = user
        .tenant_id
        .filter(|_| user.permissions.iter().any(|p| p == permission))
        .ok_or(StatusCode::FORBIDDEN)?;
    let store = state
        .plate_map_store
        .as_deref()
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    Ok((tenant, store))
}

pub(crate) fn actor(user: AuthenticatedUser) -> PlateRegistrar {
    PlateRegistrar {
        subject: user.subject,
        issuer: user.issuer,
        email: user.email,
    }
}

async fn preview(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(plate): Path<Uuid>,
    Json(input): Json<Preview>,
) -> std::result::Result<Json<serde_json::Value>, HttpError> {
    let (tenant, store) = access(&state, &user, "genotyping.write")?;
    let rows = parse(&input.csv).map_err(well_error)?;
    let rows = store
        .preview_map(tenant, plate, rows)
        .await
        .map_err(well_error)?;
    let ready = rows.iter().all(|row| row.errors.is_empty());
    Ok(Json(serde_json::json!({ "rows": rows, "ready": ready })))
}

async fn import(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(plate): Path<Uuid>,
    Json(input): Json<Import>,
) -> std::result::Result<Json<ImportReceipt>, HttpError> {
    let (tenant, store) = access(&state, &user, "genotyping.write")?;
    if input.request_id.is_nil() {
        return Err(well_error(ContractError::Invalid(
            "Choose a non-nil request UUID".into(),
        )));
    }
    let rows = parse(&input.csv)
        .and_then(|rows| {
            rows.into_iter()
                .map(|row| {
                    if let Some(error) = row.errors.first() {
                        return Err(row_error(row.line, error));
                    }
                    let sample_id = row
                        .sample_id
                        .ok_or_else(|| row_error(row.line, "Enter the sample UUID"))?;
                    Ok(ImportRow {
                        line: row.line,
                        placement: Placement {
                            well: row.well,
                            sample_id,
                        },
                    })
                })
                .collect::<Result<Vec<_>>>()
        })
        .map_err(well_error)?;
    store
        .import_map(tenant, plate, input.request_id, rows, actor(user))
        .await
        .map(Json)
        .map_err(well_error)
}

async fn export(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(plate): Path<Uuid>,
) -> std::result::Result<Response, HttpError> {
    let (tenant, store) = access(&state, &user, "genotyping.read")?;
    let csv = store
        .export_map(tenant, plate, actor(user))
        .await
        .map_err(well_error)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"plate-map.csv\"",
            ),
            (header::CACHE_CONTROL, "no-store"),
        ],
        csv,
    )
        .into_response())
}
