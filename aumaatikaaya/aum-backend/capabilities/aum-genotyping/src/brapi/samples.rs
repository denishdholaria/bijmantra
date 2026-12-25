use aum_contracts::{ContractError, PlateRegistrar, RegisterSample, brapi::metadata};
use aum_gateway::{AuthenticatedUser, HttpError};
use axum::Json;
use axum::extract::{
    Path, Query, State,
    rejection::{JsonRejection, QueryRejection},
};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{AppState, PgSampleStore, plate_wells::canonical_well};

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Filters {
    pub(crate) sample_db_id: Option<Uuid>,
    pub(crate) sample_name: Option<String>,
    pub(crate) germplasm_db_id: Option<Uuid>,
    pub(crate) observation_unit_db_id: Option<Uuid>,
    pub(crate) plate_db_id: Option<Uuid>,
    page: Option<usize>,
    page_size: Option<usize>,
}

#[derive(Deserialize)]
pub(crate) struct SampleView {
    pub(crate) id: Uuid,
    pub(crate) name: String,
    pub(crate) germplasm_id: Option<Uuid>,
    pub(crate) observation_unit_id: Option<Uuid>,
    pub(crate) sample_type: Option<String>,
    pub(crate) plate_id: Option<Uuid>,
    pub(crate) plate_name: Option<String>,
    pub(crate) well: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NewSample {
    sample_name: String,
    sample_type: Option<String>,
    germplasm_db_id: Option<Uuid>,
    observation_unit_db_id: Option<Uuid>,
    plate_db_id: Option<Uuid>,
    row: Option<String>,
    column: Option<u8>,
    well: Option<String>,
}

pub(crate) struct Placement {
    pub(crate) plate: Uuid,
    pub(crate) well: String,
}

pub(crate) struct Registration {
    pub(crate) sample: RegisterSample,
    pub(crate) sample_type: Option<String>,
    pub(crate) observation_unit: Option<Uuid>,
    pub(crate) placement: Option<Placement>,
}

fn sample_json(sample: &SampleView) -> Value {
    let mut body = json!({"sampleDbId": sample.id, "sampleName": sample.name});
    if let Some(id) = sample.germplasm_id {
        body["germplasmDbId"] = json!(id);
    }
    if let Some(id) = sample.observation_unit_id {
        body["observationUnitDbId"] = json!(id);
    }
    if let Some(kind) = &sample.sample_type {
        body["sampleType"] = json!(kind);
    }
    if let (Some(plate), Some(well)) = (sample.plate_id, sample.well.as_deref()) {
        let (row, column) = well.split_at(1);
        body["plateDbId"] = json!(plate);
        body["plateName"] = json!(sample.plate_name);
        body["well"] = json!(well);
        body["row"] = json!(row);
        body["column"] = json!(column.parse::<u8>().ok());
    }
    body
}

fn error(status: StatusCode, message: &str) -> HttpError {
    HttpError::new((
        status,
        Json(json!({
            "metadata": {"status": [{"messageType":"ERROR","message":message}],"datafiles":[]},
            "result":null,
        })),
    ))
}

fn storage_error(problem: ContractError) -> HttpError {
    match problem {
        ContractError::Invalid(message) | ContractError::Conflict(message) => {
            error(StatusCode::BAD_REQUEST, &message)
        }
        ContractError::NotFound => error(StatusCode::NOT_FOUND, "Sample not found"),
        ContractError::Internal(_) => {
            error(StatusCode::INTERNAL_SERVER_ERROR, "Sample operation failed")
        }
    }
}

fn access<'a>(
    state: &'a AppState,
    user: &AuthenticatedUser,
    permission: &str,
) -> Result<(Uuid, &'a PgSampleStore), HttpError> {
    let tenant = user
        .tenant_id
        .filter(|_| user.permissions.iter().any(|p| p == permission))
        .ok_or_else(|| {
            error(
                StatusCode::FORBIDDEN,
                "An active organization with sample access is required",
            )
        })?;
    let store = state.brapi_sample_store.as_deref().ok_or_else(|| {
        error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Sample exchange requires PostgreSQL",
        )
    })?;
    Ok((tenant, store))
}

pub(super) async fn list(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    query: Result<Query<Filters>, QueryRejection>,
) -> Result<Json<Value>, HttpError> {
    let (tenant, store) = access(&state, &user, "genotyping.read")?;
    let Query(filters) =
        query.map_err(|_| error(StatusCode::BAD_REQUEST, "Invalid sample filter or page"))?;
    let page = filters.page.unwrap_or(0);
    let size = filters.page_size.unwrap_or(100).clamp(1, 1000);
    let offset = page
        .checked_mul(size)
        .and_then(|offset| i64::try_from(offset).ok())
        .ok_or_else(|| error(StatusCode::BAD_REQUEST, "Sample page is out of range"))?;
    let (total, rows) = store
        .brapi_samples(tenant, filters, size, offset)
        .await
        .map_err(storage_error)?;
    let data: Vec<_> = rows.iter().map(sample_json).collect();
    Ok(Json(
        json!({"metadata":metadata(total,page,size), "result":{"data":data}}),
    ))
}

pub(super) async fn detail(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<String>,
) -> Result<Json<Value>, HttpError> {
    let (tenant, store) = access(&state, &user, "genotyping.read")?;
    let id = Uuid::parse_str(&id).map_err(|_| storage_error(ContractError::NotFound))?;
    let (_, rows) = store
        .brapi_samples(
            tenant,
            Filters {
                sample_db_id: Some(id),
                ..Default::default()
            },
            1,
            0,
        )
        .await
        .map_err(storage_error)?;
    let row = rows
        .first()
        .ok_or_else(|| storage_error(ContractError::NotFound))?;
    Ok(Json(
        json!({"metadata":metadata(1,0,1), "result":sample_json(row)}),
    ))
}

fn placement(input: &NewSample) -> aum_contracts::Result<Option<Placement>> {
    let Some(plate) = input.plate_db_id else {
        if input.well.is_some() || input.row.is_some() || input.column.is_some() {
            return Err(ContractError::Invalid(
                "Supply a plate ID when assigning a well".into(),
            ));
        }
        return Ok(None);
    };
    let well = match (&input.well, &input.row, input.column) {
        (Some(well), _, _) => canonical_well(well)?,
        (None, Some(row), Some(column)) => canonical_well(&format!("{row}{column}"))?,
        _ => {
            return Err(ContractError::Invalid(
                "Supply a well or both row and column for the plate".into(),
            ));
        }
    };
    let (row, column) = well.split_at(1);
    if input
        .row
        .as_ref()
        .is_some_and(|expected| !row.eq_ignore_ascii_case(expected.trim()))
        || input
            .column
            .is_some_and(|expected| column.parse().ok() != Some(expected))
    {
        return Err(ContractError::Invalid(
            "Row and column must agree with the well label".into(),
        ));
    }
    Ok(Some(Placement { plate, well }))
}

pub(super) async fn submit(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    body: Result<Json<Value>, JsonRejection>,
) -> Result<Response, HttpError> {
    let Json(body) =
        body.map_err(|_| error(StatusCode::BAD_REQUEST, "Submit a JSON sample request"))?;
    if body.is_object() && body.get("sampleName").is_none() {
        let input = serde_json::from_value::<RegisterSample>(body)
            .map_err(|_| error(StatusCode::BAD_REQUEST, "A sample name is required"))?;
        return Ok(
            crate::routes::create_sample(State(state), user, Json(input))
                .await
                .into_response(),
        );
    }
    let (tenant, store) = access(&state, &user, "genotyping.write")?;
    let body = if body.is_object() {
        Value::Array(vec![body])
    } else {
        body
    };
    let rows: Vec<NewSample> = serde_json::from_value(body).map_err(|_| {
        error(
            StatusCode::BAD_REQUEST,
            "Supply an array of samples with supported BrAPI fields",
        )
    })?;
    if !(1..=100).contains(&rows.len()) {
        return Err(error(StatusCode::BAD_REQUEST, "Submit 1 to 100 samples"));
    }
    let mut records = Vec::with_capacity(rows.len());
    for row in rows {
        let placement = placement(&row).map_err(storage_error)?;
        let mut accession = row.germplasm_db_id;
        if let Some(plot_id) = row.observation_unit_db_id {
            let plot = state
                .observation_unit_store
                .get(tenant, plot_id)
                .await
                .map_err(|problem| match problem {
                    ContractError::NotFound => error(
                        StatusCode::BAD_REQUEST,
                        "Choose a plot in the active organization",
                    ),
                    other => storage_error(other),
                })?;
            let assigned = plot.accession_id.ok_or_else(|| {
                error(
                    StatusCode::BAD_REQUEST,
                    "Choose a plot linked to an accession",
                )
            })?;
            if accession.is_some_and(|requested| requested != assigned) {
                return Err(error(
                    StatusCode::BAD_REQUEST,
                    "The accession must match the plot assignment",
                ));
            }
            accession = Some(assigned);
        }
        if placement.is_some() && accession.is_none() {
            return Err(error(
                StatusCode::BAD_REQUEST,
                "Link a sample to an accession before placing it in a plate",
            ));
        }
        let name = row.sample_name.trim().to_owned();
        let sample_type = row.sample_type.map(|kind| kind.trim().to_owned());
        if name.is_empty()
            || name.chars().count() > 200
            || sample_type
                .as_ref()
                .is_some_and(|kind| kind.is_empty() || kind.chars().count() > 128)
        {
            return Err(error(
                StatusCode::BAD_REQUEST,
                "Enter a sample name up to 200 characters and an optional type up to 128 characters",
            ));
        }
        records.push(Registration {
            sample: RegisterSample {
                name,
                germplasm_id: accession,
            },
            sample_type,
            observation_unit: row.observation_unit_db_id,
            placement,
        });
    }
    let actor = PlateRegistrar {
        subject: user.subject,
        issuer: user.issuer,
        email: user.email,
    };
    let rows = store
        .register_brapi_samples(tenant, records, actor)
        .await
        .map_err(storage_error)?;
    let data: Vec<_> = rows.iter().map(sample_json).collect();
    Ok(
        Json(json!({"metadata":metadata(data.len(),0,data.len()), "result":{"data":data}}))
            .into_response(),
    )
}
