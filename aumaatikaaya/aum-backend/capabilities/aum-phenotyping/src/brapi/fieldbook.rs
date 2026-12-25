use std::collections::HashMap;

use aum_contracts::{
    ContractError, FieldBatchSource, FieldMeasurementRow, ObservationEditor,
    RegisterFieldMeasurementBatch, brapi::metadata,
};
use aum_gateway::{AuthenticatedUser, HttpError};
use axum::Json;
use axum::extract::{State, rejection::JsonRejection};
use axum::http::{HeaderMap, StatusCode};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::AppState;
use crate::field_measurements::{batch_row_error, validate_batch};

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ReadQuery {
    pub(crate) study_db_id: Option<Uuid>,
    pub(crate) observation_unit_db_id: Option<Uuid>,
    pub(crate) observation_variable_db_id: Option<Uuid>,
    pub(crate) observation_db_id: Option<Uuid>,
    pub(crate) germplasm_db_id: Option<Uuid>,
    page: Option<usize>,
    page_size: Option<usize>,
}

impl ReadQuery {
    pub(super) fn for_observation(id: Uuid) -> Self {
        Self {
            observation_db_id: Some(id),
            ..Self::default()
        }
    }

    pub(super) fn paging(&self) -> Result<(usize, usize, i64), HttpError> {
        let page = self.page.unwrap_or(0);
        let size = self.page_size.unwrap_or(100).clamp(1, 1000);
        let offset = page
            .checked_mul(size)
            .and_then(|offset| i64::try_from(offset).ok())
            .ok_or_else(|| error(StatusCode::BAD_REQUEST, "Observation page is out of range"))?;
        Ok((page, size, offset))
    }
}

#[derive(Deserialize)]
pub(crate) struct StudyObservation {
    #[serde(flatten)]
    pub(crate) observation: crate::Observation,
    pub(crate) study_id: Option<Uuid>,
}

pub(crate) enum ReadSource {
    List,
    Detail,
}

impl ReadSource {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::List => "brapi_list",
            Self::Detail => "brapi_detail",
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct SubmissionRow {
    observation_unit_db_id: Uuid,
    observation_variable_db_id: Uuid,
    value: String,
    study_db_id: Option<Uuid>,
    germplasm_db_id: Option<Uuid>,
}

pub(super) fn error(status: StatusCode, message: impl AsRef<str>) -> HttpError {
    HttpError::new((
        status,
        Json(json!({
            "metadata": {
                "status": [{"messageType": "ERROR", "message": message.as_ref()}],
                "datafiles": [],
            },
            "result": null,
        })),
    ))
}

pub(super) fn store_error(problem: ContractError) -> HttpError {
    match problem {
        ContractError::NotFound => error(StatusCode::NOT_FOUND, "Record not found"),
        ContractError::Invalid(message) | ContractError::Conflict(message) => {
            error(StatusCode::BAD_REQUEST, message)
        }
        ContractError::Internal(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Fieldbook operation failed",
        ),
    }
}

pub(super) fn with_study(observation: &crate::Observation, study: Option<Uuid>) -> Value {
    let mut data = super::observation_json(observation);
    if let Some(study) = study {
        data["studyDbId"] = json!(study);
    }
    data
}

pub(super) async fn submit(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    headers: HeaderMap,
    body: Result<Json<Vec<SubmissionRow>>, JsonRejection>,
) -> Result<Json<Value>, HttpError> {
    let tenant = user
        .tenant_id
        .ok_or_else(|| error(StatusCode::FORBIDDEN, "An active organization is required"))?;
    let Json(body) = body.map_err(|_| {
        error(
            StatusCode::BAD_REQUEST,
            "Submit an array of observations with plot and variable IDs and a string value",
        )
    })?;
    if !(1..=100).contains(&body.len()) {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "Submit 1 to 100 observations",
        ));
    }
    let request_id = match headers.get("idempotency-key") {
        Some(key) => key
            .to_str()
            .ok()
            .and_then(|value| Uuid::parse_str(value).ok())
            .filter(|id| !id.is_nil())
            .ok_or_else(|| {
                error(
                    StatusCode::BAD_REQUEST,
                    "Idempotency-Key must be a non-nil UUID",
                )
            })?,
        None => Uuid::now_v7(),
    };
    let study_id = match body[0].study_db_id {
        Some(study) => study,
        None => state
            .observation_unit_store
            .get(tenant, body[0].observation_unit_db_id)
            .await
            .map_err(store_error)?
            .study_id
            .ok_or_else(|| error(StatusCode::BAD_REQUEST, "The plot must belong to a study"))?,
    };
    let study = state
        .study_store
        .get(tenant, study_id)
        .await
        .map_err(store_error)?;
    if study.trial_id.is_none() {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "Choose a study linked to a trial",
        ));
    }

    let mut reverse_links = HashMap::new();
    for field in state
        .observation_store
        .field_traits(tenant)
        .await
        .map_err(store_error)?
    {
        if let Some(variable) = field.variable {
            reverse_links
                .entry(variable.id)
                .and_modify(|link| *link = None)
                .or_insert(Some(field.id));
        }
    }
    let mut plots = HashMap::new();
    let mut rows = Vec::with_capacity(body.len());
    for (index, item) in body.into_iter().enumerate() {
        use std::collections::hash_map::Entry;
        let plot = match plots.entry(item.observation_unit_db_id) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let plot = state
                    .observation_unit_store
                    .get(tenant, item.observation_unit_db_id)
                    .await
                    .map_err(|problem| match problem {
                        ContractError::NotFound => store_error(batch_row_error(
                            index,
                            "Choose an assigned plot in this study",
                        )),
                        other => store_error(other),
                    })?;
                entry.insert(plot)
            }
        };
        if plot.study_id != Some(study_id)
            || item.study_db_id.is_some_and(|id| id != study_id)
            || plot.accession_id.is_none()
            || item
                .germplasm_db_id
                .is_some_and(|id| Some(id) != plot.accession_id)
        {
            return Err(store_error(batch_row_error(
                index,
                "Choose an assigned plot and its accession in this study",
            )));
        }
        let field_trait_id = reverse_links
            .get(&item.observation_variable_db_id)
            .copied()
            .flatten()
            .ok_or_else(|| {
                store_error(batch_row_error(
                    index,
                    "Choose an approved variable with exactly one field-trait mapping",
                ))
            })?;
        rows.push(FieldMeasurementRow {
            observation_unit_id: plot.id,
            field_trait_id,
            value: item.value,
        });
    }

    let mut input = RegisterFieldMeasurementBatch {
        request_id,
        study_id,
        rows,
    };
    validate_batch(&mut input).map_err(store_error)?;
    let actor = ObservationEditor {
        subject: user.subject,
        issuer: user.issuer,
        email: user.email,
    };
    let store = state.observation_store;
    store
        .register_field_batch(
            tenant,
            input,
            plots.into_values().collect(),
            actor,
            FieldBatchSource::Brapi,
        )
        .await
        .map_err(store_error)?;
    let receipt = store
        .field_batch_readings(tenant, study_id, request_id)
        .await
        .map_err(store_error)?;
    let data = receipt
        .iter()
        .map(|reading| {
            reading
                .original
                .as_ref()
                .map(|observation| with_study(observation, Some(study_id)))
                .ok_or_else(|| {
                    error(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "The submitted observation is unavailable",
                    )
                })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Json(
        json!({"metadata":metadata(data.len(),0,data.len()), "result":{"data":data}}),
    ))
}
