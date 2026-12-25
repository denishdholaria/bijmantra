use aum_contracts::{
    ContractError, CorrectObservation, FieldTrait, Method, Observation, ObservationCorrection,
    ObservationEditor, ObservationUnit, Ontology, PEvent, RegisterFieldMeasurementBatch,
    RegisterFieldTrait, RegisterMethod, RegisterObservation, RegisterObservationUnit,
    RegisterOntology, RegisterPEvent, RegisterScale, RegisterTrait, RegisterVariable, Scale, Trait,
    Variable,
};
use aum_gateway::HttpError;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use uuid::Uuid;

use crate::AppState;
use crate::plot_layout::{LayoutImport, LayoutReceipt, PlotLayoutStore, parse_csv};
use crate::standard_variables::{
    RegisterStandardVariable, StandardVariable, StandardVariableFilter, StandardVariableStore,
};

#[derive(serde::Deserialize)]
struct PaginationParams {
    limit: Option<usize>,
    offset: Option<usize>,
    study_id: Option<Uuid>,
    observation_unit_id: Option<Uuid>,
}

/// Returns REST routes for phenotyping entities.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .merge(crate::plot_events::native_routes())
        .merge(crate::plot_images::routes())
        .route("/phenotyping/traits", post(create_trait).get(list_traits))
        .route("/phenotyping/traits/{id}", get(get_trait))
        .route(
            "/phenotyping/methods",
            post(create_method).get(list_methods),
        )
        .route("/phenotyping/methods/{id}", get(get_method))
        .route(
            "/phenotyping/variables",
            post(create_variable).get(list_variables),
        )
        .route("/phenotyping/variables/{id}", get(get_variable))
        .route(
            "/phenotyping/standard-variables",
            get(list_standard_variables).post(create_standard_variable),
        )
        .route(
            "/phenotyping/standard-variables/{id}",
            get(get_standard_variable),
        )
        .route("/phenotyping/scales", post(create_scale).get(list_scales))
        .route("/phenotyping/scales/{id}", get(get_scale))
        .route(
            "/phenotyping/observation-units",
            post(create_ou).get(list_ou),
        )
        .route("/phenotyping/observation-units/{id}", get(get_ou))
        .route(
            "/phenotyping/studies/{study_id}/plot-layouts/preview",
            post(preview_plot_layout),
        )
        .route(
            "/phenotyping/studies/{study_id}/plot-layouts",
            post(import_plot_layout),
        )
        .route("/phenotyping/observations", post(create_obs).get(list_obs))
        .route("/phenotyping/observations/batch", post(create_field_batch))
        .route(
            "/phenotyping/studies/{study_id}/measurement-batches",
            get(list_field_batches),
        )
        .route(
            "/phenotyping/studies/{study_id}/measurement-batches/{id}",
            get(get_field_batch),
        )
        .route(
            "/phenotyping/studies/{study_id}/measurement-exports/{id}",
            get(review_study_export),
        )
        .route(
            "/phenotyping/studies/{study_id}/measurements.csv",
            get(export_study_measurements).head(|| async { StatusCode::METHOD_NOT_ALLOWED }),
        )
        .route("/phenotyping/observations/{id}", get(get_obs))
        .route(
            "/phenotyping/observations/{id}/creation",
            get(measurement_creation),
        )
        .route(
            "/phenotyping/observations/{id}/corrections",
            get(list_corrections).post(correct_observation),
        )
        .route(
            "/phenotyping/field-traits",
            get(list_field_traits).post(create_field_trait),
        )
        .route(
            "/phenotyping/field-traits/{id}/variable",
            post(map_standard_variable),
        )
        .route(
            "/phenotyping/images",
            get(images_unavailable).post(images_unavailable),
        )
        .route("/phenotyping/images/{id}", get(images_unavailable))
        .route("/phenotyping/ontologies", post(create_ont).get(list_ont))
        .route("/phenotyping/ontologies/{id}", get(get_ont))
        .route("/phenotyping/events", post(create_event).get(list_events))
        .route("/phenotyping/events/{id}", get(get_event))
        // Frontend-facing aliases (Slice 4)
        .route("/phenotype/observations", post(create_obs).get(list_obs))
        .route("/phenotype/observations/{id}", get(get_obs))
        .route("/phenotype/units", post(create_ou).get(list_ou))
        .route("/phenotype/units/{id}", get(get_ou))
        .route("/ontology/traits", post(create_trait).get(list_traits))
        .route("/ontology/traits/{id}", get(get_trait))
        .route("/ontology/methods", post(create_method).get(list_methods))
        .route("/ontology/methods/{id}", get(get_method))
        .route("/ontology/scales", post(create_scale).get(list_scales))
        .route("/ontology/scales/{id}", get(get_scale))
        .route(
            "/ontology/variables",
            post(create_variable).get(list_variables),
        )
        .route("/ontology/variables/{id}", get(get_variable))
        // Frontend-facing aliases
        .route("/selection/methods", post(create_method).get(list_methods))
        .route("/selection/methods/{id}", get(get_method))
        .route(
            "/breeding-value/methods",
            post(create_method).get(list_methods),
        )
        .route("/breeding-value/methods/{id}", get(get_method))
        .route(
            "/breeding-value/traits",
            post(create_trait).get(list_traits),
        )
        .route("/breeding-value/traits/{id}", get(get_trait))
        .route(
            "/variety-comparison/traits",
            post(create_trait).get(list_traits),
        )
        .route("/variety-comparison/traits/{id}", get(get_trait))
        .with_state(state)
}

// trait handlers
#[utoipa::path(post, path = "/phenotyping/traits")]
async fn create_trait(
    State(s): State<AppState>,
    Json(i): Json<RegisterTrait>,
) -> std::result::Result<Json<Trait>, axum::http::StatusCode> {
    match s.trait_store.register(i).await {
        Ok(t) => Ok(Json(t)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/phenotyping/traits/{id}")]
async fn get_trait(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Trait>, axum::http::StatusCode> {
    match s.trait_store.get(id).await {
        Ok(t) => Ok(Json(t)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/phenotyping/traits")]
async fn list_traits(
    State(s): State<AppState>,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Trait>>, axum::http::StatusCode> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.trait_store.list_paginated(limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
// method handlers
#[utoipa::path(post, path = "/phenotyping/methods")]
async fn create_method(
    State(s): State<AppState>,
    Json(i): Json<RegisterMethod>,
) -> std::result::Result<Json<Method>, axum::http::StatusCode> {
    match s.method_store.register(i).await {
        Ok(m) => Ok(Json(m)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/phenotyping/methods/{id}")]
async fn get_method(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Method>, axum::http::StatusCode> {
    match s.method_store.get(id).await {
        Ok(m) => Ok(Json(m)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/phenotyping/methods")]
async fn list_methods(
    State(s): State<AppState>,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Method>>, axum::http::StatusCode> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.method_store.list_paginated(limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
// variable handlers
#[utoipa::path(post, path = "/phenotyping/variables")]
async fn create_variable(
    State(s): State<AppState>,
    Json(i): Json<RegisterVariable>,
) -> std::result::Result<Json<Variable>, axum::http::StatusCode> {
    match s.variable_store.register(i).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/phenotyping/variables/{id}")]
async fn get_variable(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Variable>, axum::http::StatusCode> {
    match s.variable_store.get(id).await {
        Ok(v) => Ok(Json(v)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/phenotyping/variables")]
async fn list_variables(
    State(s): State<AppState>,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Variable>>, axum::http::StatusCode> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.variable_store.list_paginated(limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

// scale handlers
#[utoipa::path(post, path = "/phenotyping/scales")]
async fn create_scale(
    State(s): State<AppState>,
    Json(i): Json<RegisterScale>,
) -> std::result::Result<Json<Scale>, axum::http::StatusCode> {
    match s.scale_store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/phenotyping/scales/{id}")]
async fn get_scale(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Scale>, axum::http::StatusCode> {
    match s.scale_store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/phenotyping/scales")]
async fn list_scales(
    State(s): State<AppState>,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Scale>>, axum::http::StatusCode> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.scale_store.list_paginated(limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

// observation unit handlers
fn write_error(error: ContractError) -> HttpError {
    let (status, message) = match error {
        ContractError::Invalid(message) => (StatusCode::BAD_REQUEST, message),
        ContractError::Conflict(message) => (StatusCode::CONFLICT, message),
        ContractError::NotFound => return StatusCode::NOT_FOUND.into(),
        _ => return StatusCode::INTERNAL_SERVER_ERROR.into(),
    };
    HttpError::new((
        status,
        Json(serde_json::json!({"error": {"message": message}})),
    ))
}

#[derive(serde::Deserialize)]
struct LayoutPreviewRequest {
    trial_id: Uuid,
    csv: String,
}

#[derive(serde::Deserialize)]
struct LayoutImportRequest {
    trial_id: Uuid,
    csv: String,
    request_id: Uuid,
    accession_ids: Vec<Uuid>,
}

fn layout_store<'a>(
    state: &'a AppState,
    user: &aum_gateway::AuthenticatedUser,
) -> Result<(Uuid, &'a dyn PlotLayoutStore), HttpError> {
    let tenant = user
        .tenant_id
        .filter(|id| !id.is_nil())
        .ok_or(StatusCode::FORBIDDEN)?;
    if !user
        .permissions
        .iter()
        .any(|permission| permission == "germplasm:accession:read")
    {
        return Err(StatusCode::FORBIDDEN.into());
    }
    let store = state.plot_layout_store.as_deref().ok_or_else(|| HttpError::new((
        StatusCode::SERVICE_UNAVAILABLE,
        Json(serde_json::json!({"error": {"message": "Study layout import requires a PostgreSQL deployment"}})),
    )))?;
    Ok((tenant, store))
}

async fn preview_plot_layout(
    State(state): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(study_id): Path<Uuid>,
    Json(input): Json<LayoutPreviewRequest>,
) -> Result<Json<serde_json::Value>, HttpError> {
    let (tenant, store) = layout_store(&state, &user)?;
    let rows = parse_csv(&input.csv).map_err(write_error)?;
    let plots = store
        .preview(tenant, study_id, input.trial_id, rows)
        .await
        .map_err(write_error)?;
    Ok(Json(serde_json::json!({"plots": plots})))
}

async fn import_plot_layout(
    State(state): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(study_id): Path<Uuid>,
    Json(input): Json<LayoutImportRequest>,
) -> Result<(StatusCode, Json<LayoutReceipt>), HttpError> {
    let (tenant, store) = layout_store(&state, &user)?;
    let rows = parse_csv(&input.csv).map_err(write_error)?;
    if input.request_id.is_nil() || input.accession_ids.len() != rows.len() {
        return Err(write_error(ContractError::Invalid(
            "Submit the request identifier and accession IDs from the preview".into(),
        )));
    }
    let request = LayoutImport {
        request_id: input.request_id,
        trial_id: input.trial_id,
        rows,
        accession_ids: input.accession_ids,
    };
    let actor = ObservationEditor {
        subject: user.subject,
        issuer: user.issuer,
        email: user.email,
    };
    let receipt = store
        .import(tenant, study_id, request, actor)
        .await
        .map_err(write_error)?;
    let status = if receipt.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((status, Json(receipt)))
}

async fn study_participation(s: &AppState, tenant: Uuid, study: Uuid) -> Result<(), StatusCode> {
    match s.study_store.get(tenant, study).await {
        Ok(record) if record.trial_id.is_some() => return Ok(()),
        Ok(_) | Err(ContractError::NotFound) => {}
        Err(_) => return Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
    match s.study_access_store.has_access(tenant, study).await {
        Ok(true) => Ok(()),
        Ok(false) => Err(StatusCode::FORBIDDEN),
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

#[utoipa::path(post, path = "/phenotyping/observation-units")]
async fn create_ou(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(input): Json<RegisterObservationUnit>,
) -> Result<Json<ObservationUnit>, HttpError> {
    let tenant = user.tenant_id.ok_or(StatusCode::FORBIDDEN)?;
    if let Some(accession_id) = input.accession_id {
        let study_id = input.study_id.ok_or_else(|| {
            write_error(ContractError::Invalid(
                "An assigned plot requires a study".into(),
            ))
        })?;
        let study = s
            .study_store
            .get(tenant, study_id)
            .await
            .map_err(write_error)?;
        if study.trial_id.is_none() {
            return Err(write_error(ContractError::Invalid(
                "Assign plots through a trial-backed study".into(),
            )));
        }
        let accession = s
            .germplasm_store
            .get(tenant, accession_id)
            .await
            .map_err(write_error)?;
        if accession.lifecycle_status != "active" {
            return Err(write_error(ContractError::Invalid(
                "Choose an active accession".into(),
            )));
        }
    } else if let Some(study_id) = input.study_id {
        study_participation(&s, tenant, study_id).await?;
    }
    s.observation_unit_store
        .register(tenant, input)
        .await
        .map(Json)
        .map_err(write_error)
}
#[utoipa::path(get, path = "/phenotyping/observation-units/{id}")]
async fn get_ou(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<ObservationUnit>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.observation_unit_store.get(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/phenotyping/observation-units")]
async fn list_ou(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<ObservationUnit>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    let result = match p.study_id {
        Some(id) => {
            s.observation_unit_store
                .list_for_study(tenant_id, id, limit, offset)
                .await
        }
        None => {
            s.observation_unit_store
                .list_paginated(tenant_id, limit, offset)
                .await
        }
    };
    result
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}
async fn list_field_traits(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> Result<Json<Vec<FieldTrait>>, HttpError> {
    let tenant = user.tenant_id.ok_or(StatusCode::FORBIDDEN)?;
    s.observation_store
        .field_traits(tenant)
        .await
        .map(Json)
        .map_err(write_error)
}

async fn create_field_trait(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(input): Json<RegisterFieldTrait>,
) -> Result<Json<FieldTrait>, HttpError> {
    let tenant = user.tenant_id.ok_or(StatusCode::FORBIDDEN)?;
    s.observation_store
        .register_field_trait(tenant, input)
        .await
        .map(Json)
        .map_err(write_error)
}

fn variable_store<'a>(
    state: &'a AppState,
    user: &aum_gateway::AuthenticatedUser,
) -> Result<(Uuid, &'a dyn StandardVariableStore), HttpError> {
    let tenant = user
        .tenant_id
        .filter(|id| !id.is_nil())
        .ok_or(StatusCode::FORBIDDEN)?;
    let store = state.standard_variable_store.as_deref().ok_or_else(|| HttpError::new((
        StatusCode::SERVICE_UNAVAILABLE,
        Json(serde_json::json!({"error": {"message": "Standard observation variables require a PostgreSQL deployment"}})),
    )))?;
    Ok((tenant, store))
}

async fn list_standard_variables(
    State(state): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    axum::extract::Query(query): axum::extract::Query<PaginationParams>,
) -> Result<Json<Vec<StandardVariable>>, HttpError> {
    let (tenant, store) = variable_store(&state, &user)?;
    let (_, variables) = store
        .definitions(
            tenant,
            Default::default(),
            query.limit.unwrap_or(100).clamp(1, 200),
            query.offset.unwrap_or(0),
        )
        .await
        .map_err(write_error)?;
    Ok(Json(variables))
}

async fn get_standard_variable(
    State(state): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> Result<Json<StandardVariable>, HttpError> {
    let (tenant, store) = variable_store(&state, &user)?;
    let (_, variables) = store
        .definitions(
            tenant,
            StandardVariableFilter {
                id: Some(id),
                ..Default::default()
            },
            1,
            0,
        )
        .await
        .map_err(write_error)?;
    variables
        .into_iter()
        .next()
        .map(Json)
        .ok_or_else(|| StatusCode::NOT_FOUND.into())
}

async fn create_standard_variable(
    State(state): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(input): Json<RegisterStandardVariable>,
) -> Result<Json<StandardVariable>, HttpError> {
    let (tenant, store) = variable_store(&state, &user)?;
    let actor = ObservationEditor {
        subject: user.subject,
        issuer: user.issuer,
        email: user.email,
    };
    store
        .register_definition(tenant, input, actor)
        .await
        .map(Json)
        .map_err(write_error)
}

#[derive(serde::Deserialize)]
struct FieldVariableRequest {
    variable_id: Uuid,
}

async fn map_standard_variable(
    State(state): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
    Json(input): Json<FieldVariableRequest>,
) -> Result<Json<FieldTrait>, HttpError> {
    let (tenant, store) = variable_store(&state, &user)?;
    let actor = ObservationEditor {
        subject: user.subject,
        issuer: user.issuer,
        email: user.email,
    };
    store
        .map_field_trait(tenant, id, input.variable_id, actor)
        .await
        .map(Json)
        .map_err(write_error)
}

async fn review_study_export(
    State(state): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path((study, id)): Path<(Uuid, Uuid)>,
) -> Result<Response, HttpError> {
    let tenant = user.tenant_id.ok_or(StatusCode::FORBIDDEN)?;
    let store = state
        .fieldbook_read_store
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let review = store
        .review_study_export(tenant, study, id)
        .await
        .map_err(write_error)?;
    Ok((
        [(axum::http::header::CACHE_CONTROL, "no-store")],
        Json(review),
    )
        .into_response())
}

async fn export_study_measurements(
    State(state): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(study): Path<Uuid>,
) -> Result<Response, HttpError> {
    use axum::http::header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE};

    let tenant = user.tenant_id.ok_or(StatusCode::FORBIDDEN)?;
    let store = state
        .fieldbook_read_store
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let actor = ObservationEditor {
        subject: user.subject,
        issuer: user.issuer,
        email: user.email,
    };
    let headers = [
        (CONTENT_TYPE.as_str(), "text/csv; charset=utf-8".to_owned()),
        (CACHE_CONTROL.as_str(), "no-store".to_owned()),
        (
            CONTENT_DISPOSITION.as_str(),
            format!("attachment; filename=study-{study}-measurements.csv"),
        ),
    ];
    let Some(export) = store
        .export_study(tenant, study, actor)
        .await
        .map_err(write_error)?
    else {
        return Ok((headers, Vec::<u8>::new()).into_response());
    };
    Ok((
        headers,
        [("x-study-export-id", export.id.to_string())],
        export.csv,
    )
        .into_response())
}

async fn list_corrections(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<ObservationCorrection>>, HttpError> {
    let tenant = user.tenant_id.ok_or(StatusCode::FORBIDDEN)?;
    s.observation_store
        .corrections(tenant, id)
        .await
        .map(Json)
        .map_err(write_error)
}

async fn correct_observation(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
    Json(input): Json<CorrectObservation>,
) -> Result<Json<Observation>, HttpError> {
    let tenant = user.tenant_id.ok_or(StatusCode::FORBIDDEN)?;
    let measurement = s
        .observation_store
        .get(tenant, id)
        .await
        .map_err(write_error)?;
    let current_plot_id = measurement.observation_unit_id.ok_or_else(|| {
        write_error(ContractError::Invalid(
            "This measurement has no assigned plot".into(),
        ))
    })?;
    let current = s
        .observation_unit_store
        .get(tenant, current_plot_id)
        .await
        .map_err(write_error)?;
    let study_id = current
        .study_id
        .ok_or_else(|| write_error(ContractError::Invalid("This plot has no study".into())))?;
    let study = s
        .study_store
        .get(tenant, study_id)
        .await
        .map_err(write_error)?;
    if study.trial_id.is_none() {
        return Err(write_error(ContractError::Invalid(
            "A correction requires a trial-backed study".into(),
        )));
    }
    let editor_permission = format!("phenotyping:study:{study_id}:correct");
    if !user.permissions.contains(&editor_permission) {
        return Err(HttpError::new((
            StatusCode::FORBIDDEN,
            Json(
                serde_json::json!({"error": {"message": "Correcting a reading requires study editor access"}}),
            ),
        )));
    }

    let target = s
        .observation_unit_store
        .get(tenant, input.observation_unit_id)
        .await
        .map_err(write_error)?;
    if target.study_id != Some(study_id) {
        return Err(write_error(ContractError::Invalid(
            "Choose a plot in the same study".into(),
        )));
    }
    let actor = ObservationEditor {
        subject: user.subject,
        issuer: user.issuer,
        email: user.email,
    };
    s.observation_store
        .correct(tenant, id, input, target, actor)
        .await
        .map(Json)
        .map_err(write_error)
}

// observation handlers
#[utoipa::path(post, path = "/phenotyping/observations")]
async fn create_obs(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(mut input): Json<RegisterObservation>,
) -> Result<Json<Observation>, HttpError> {
    let tenant = user.tenant_id.ok_or(StatusCode::FORBIDDEN)?;
    if let Some(id) = input.observation_unit_id {
        let plot = s
            .observation_unit_store
            .get(tenant, id)
            .await
            .map_err(write_error)?;
        if let Some(study) = plot.study_id {
            if plot.accession_id.is_some() {
                let owned_study = s
                    .study_store
                    .get(tenant, study)
                    .await
                    .map_err(write_error)?;
                if owned_study.trial_id.is_none() {
                    return Err(write_error(ContractError::Invalid(
                        "Record an assigned plot through a trial-backed study".into(),
                    )));
                }
            } else {
                study_participation(&s, tenant, study).await?;
            }
        }
        if let Some(accession) = plot.accession_id {
            if input
                .accession_id
                .is_some_and(|requested| requested != accession)
            {
                return Err(write_error(ContractError::Invalid(
                    "The accession must match the plot assignment".into(),
                )));
            }
            input.accession_id = Some(accession);
        } else if input.trait_name.is_some() || input.field_trait_id.is_some() {
            return Err(write_error(ContractError::Invalid(
                "Assign an accession to the plot before recording a measurement".into(),
            )));
        }
    }
    let saved = if let Some(store) = &s.fieldbook_read_store {
        let actor = ObservationEditor {
            subject: user.subject,
            issuer: user.issuer,
            email: user.email,
        };
        store.register_measurement(tenant, input, Some(actor)).await
    } else {
        s.observation_store.register(tenant, input).await
    };
    saved.map(Json).map_err(write_error)
}

async fn measurement_creation(
    State(state): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(observation): Path<Uuid>,
) -> Result<Response, HttpError> {
    let tenant_id = user.tenant_id.ok_or(StatusCode::FORBIDDEN)?;
    state
        .observation_store
        .get(tenant_id, observation)
        .await
        .map_err(write_error)?;
    let creation = match &state.fieldbook_read_store {
        Some(store) => store
            .measurement_creation(tenant_id, observation)
            .await
            .map_err(write_error)?,
        None => None,
    };
    Ok(fieldbook_read_response(Json(creation), None))
}

async fn create_field_batch(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(mut input): Json<RegisterFieldMeasurementBatch>,
) -> Result<Json<serde_json::Value>, HttpError> {
    let tenant = user.tenant_id.ok_or(StatusCode::FORBIDDEN)?;
    crate::field_measurements::validate_batch(&mut input).map_err(write_error)?;
    let study = s
        .study_store
        .get(tenant, input.study_id)
        .await
        .map_err(write_error)?;
    if study.trial_id.is_none() {
        return Err(write_error(ContractError::Invalid(
            "Choose a study linked to a trial".into(),
        )));
    }
    let mut plots = std::collections::HashMap::new();
    for (index, row) in input.rows.iter().enumerate() {
        if let std::collections::hash_map::Entry::Vacant(entry) =
            plots.entry(row.observation_unit_id)
        {
            let plot = match s
                .observation_unit_store
                .get(tenant, row.observation_unit_id)
                .await
            {
                Ok(plot) if plot.study_id == Some(study.id) && plot.accession_id.is_some() => plot,
                Ok(_) | Err(ContractError::NotFound) => {
                    return Err(write_error(crate::field_measurements::batch_row_error(
                        index,
                        "Choose an assigned plot in this study",
                    )));
                }
                Err(error) => return Err(write_error(error)),
            };
            entry.insert(plot);
        }
    }
    let actor = ObservationEditor {
        subject: user.subject,
        issuer: user.issuer,
        email: user.email,
    };
    let count = s
        .observation_store
        .register_field_batch(
            tenant,
            input,
            plots.into_values().collect(),
            actor,
            aum_contracts::FieldBatchSource::Native,
        )
        .await
        .map_err(write_error)?;
    Ok(Json(serde_json::json!({"saved": count})))
}

async fn list_field_batches(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(study_id): Path<Uuid>,
    axum::extract::Query(paging): axum::extract::Query<PaginationParams>,
) -> Result<Json<Vec<aum_contracts::FieldBatchSummary>>, HttpError> {
    let tenant = user.tenant_id.ok_or(StatusCode::FORBIDDEN)?;
    s.study_store
        .get(tenant, study_id)
        .await
        .map_err(write_error)?;
    s.observation_store
        .field_batches(
            tenant,
            study_id,
            paging.limit.unwrap_or(25).clamp(1, 100),
            paging.offset.unwrap_or(0).min(i64::MAX as usize),
        )
        .await
        .map(Json)
        .map_err(write_error)
}

async fn get_field_batch(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path((study_id, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Vec<aum_contracts::FieldBatchReading>>, HttpError> {
    let tenant = user.tenant_id.ok_or(StatusCode::FORBIDDEN)?;
    s.observation_store
        .field_batch_readings(tenant, study_id, id)
        .await
        .map(Json)
        .map_err(write_error)
}
#[utoipa::path(get, path = "/phenotyping/observations/{id}")]
async fn get_obs(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Observation>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.observation_store.get(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/phenotyping/observations")]
async fn list_obs(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    method: axum::http::Method,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Response, StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    if method == axum::http::Method::GET
        && let (Some(plot), Some(store)) = (p.observation_unit_id, &s.fieldbook_read_store)
    {
        let (rows, receipt) = store
            .read_plot_measurements(tenant_id, plot, limit, offset, &user)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        return Ok(fieldbook_read_response(Json(rows), receipt));
    }
    let result = match p.observation_unit_id {
        Some(id) => {
            s.observation_store
                .list_for_unit(tenant_id, id, limit, offset)
                .await
        }
        None => {
            s.observation_store
                .list_paginated(tenant_id, limit, offset)
                .await
        }
    };
    result
        .map(|rows| Json(rows).into_response())
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

pub(crate) fn fieldbook_read_response(body: impl IntoResponse, receipt: Option<Uuid>) -> Response {
    let mut response = ([(axum::http::header::CACHE_CONTROL, "no-store")], body).into_response();
    if let Some(receipt) = receipt {
        response.headers_mut().insert(
            "x-fieldbook-read-id",
            axum::http::HeaderValue::from_str(&receipt.to_string())
                .expect("UUID is a valid header value"),
        );
    }
    response
}

async fn images_unavailable() -> impl IntoResponse {
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(serde_json::json!({ "message": crate::IMAGES_UNAVAILABLE })),
    )
}
// ontology handlers
#[utoipa::path(post, path = "/phenotyping/ontologies")]
async fn create_ont(
    State(s): State<AppState>,
    Json(i): Json<RegisterOntology>,
) -> std::result::Result<Json<Ontology>, axum::http::StatusCode> {
    match s.ontology_store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/phenotyping/ontologies/{id}")]
async fn get_ont(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Ontology>, axum::http::StatusCode> {
    match s.ontology_store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/phenotyping/ontologies")]
async fn list_ont(
    State(s): State<AppState>,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Ontology>>, axum::http::StatusCode> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.ontology_store.list_paginated(limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

// event handlers
#[utoipa::path(post, path = "/phenotyping/events")]
async fn create_event(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterPEvent>,
) -> std::result::Result<Json<PEvent>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    if let Some(ou_id) = i.observation_unit_id {
        let ou = match s.observation_unit_store.get(tenant_id, ou_id).await {
            Ok(x) => x,
            Err(aum_contracts::ContractError::NotFound) => {
                return Err(axum::http::StatusCode::NOT_FOUND);
            }
            Err(_) => return Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
        };
        if let Some(sid) = ou.study_id {
            match s.study_access_store.has_access(tenant_id, sid).await {
                Ok(true) => {}
                Ok(false) => return Err(axum::http::StatusCode::FORBIDDEN),
                Err(_) => return Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
            }
        }
    }
    match s.event_store.register(tenant_id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/phenotyping/events/{id}")]
async fn get_event(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<PEvent>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.event_store.get(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/phenotyping/events")]
async fn list_events(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<PEvent>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.event_store.list_paginated(tenant_id, limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

#[derive(utoipa::OpenApi)]
#[openapi(
    paths(
        create_trait,
        list_traits,
        get_trait,
        create_method,
        list_methods,
        get_method,
        create_variable,
        list_variables,
        get_variable,
        create_scale,
        list_scales,
        get_scale,
        create_ou,
        list_ou,
        get_ou,
        create_obs,
        list_obs,
        get_obs,
        create_ont,
        list_ont,
        get_ont,
        create_event,
        list_events,
        get_event
    ),
    components(schemas())
)]
/// OpenAPI documentation for phenotyping routes.
pub struct ApiDoc;
