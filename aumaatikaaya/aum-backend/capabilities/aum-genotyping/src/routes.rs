use aum_contracts::{
    AlleleMatrix, Call, CallSet, GenVariant, GenomeMap, MarkerPosition, Plate, Reference,
    ReferenceSet, RegisterAlleleMatrix, RegisterCall, RegisterCallSet, RegisterGenVariant,
    RegisterGenomeMap, RegisterMarkerPosition, RegisterPlate, RegisterReference,
    RegisterReferenceSet, RegisterReferenceSetShare, RegisterSample, RegisterVariantSet,
    RegisterVendorSample, Sample, VariantSet, VendorSample,
};
use aum_gateway::HttpError;
use axum::extract::{Path, State};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use uuid::Uuid;

use crate::AppState;

#[derive(serde::Deserialize)]
struct PaginationParams {
    limit: Option<usize>,
    offset: Option<usize>,
}

/// Returns REST routes for genotyping entities.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/genotyping/samples", post(create_sample).get(list_samples))
        .route("/genotyping/samples/{id}", get(get_sample))
        .route("/genotyping/variant-sets", post(create_vs).get(list_vs))
        .route("/genotyping/variant-sets/{id}", get(get_vs))
        .route("/genotyping/call-sets", post(create_cs).get(list_cs))
        .route("/genotyping/call-sets/{id}", get(get_cs))
        .route("/genotyping/variants", post(create_var).get(list_var))
        .route("/genotyping/variants/{id}", get(get_var))
        .route("/genotyping/markerpositions", post(create_mp).get(list_mp))
        .route("/genotyping/markerpositions/{id}", get(get_mp))
        .route("/genotyping/calls", post(create_call).get(list_call))
        .route("/genotyping/calls/{id}", get(get_call))
        .route("/genotyping/references", post(create_ref).get(list_ref))
        .route("/genotyping/references/{id}", get(get_ref))
        .route("/genotyping/plates", post(create_plate).get(list_plate))
        .route("/genotyping/plates/{id}", get(get_plate))
        .merge(crate::plate_map::routes())
        .merge(crate::plate_manifest::routes())
        .merge(crate::plate_handoff::routes())
        .merge(crate::mapped_coordinates::routes())
        .merge(crate::genotype_exchange::routes())
        .route(
            "/genotyping/plates/{id}/wells",
            get(list_plate_wells).post(assign_plate_well),
        )
        .route(
            "/genotyping/plates/{id}/wells/{well}/revisions",
            get(plate_well_history).post(correct_plate_well),
        )
        .route("/genotyping/reference-sets", post(create_rs).get(list_rs))
        .route("/genotyping/reference-sets/{id}", get(get_rs))
        .route(
            "/genotyping/reference-sets/{id}/shares",
            post(grant_rs_share).get(list_rs_shares),
        )
        .route(
            "/genotyping/reference-sets/{id}/shares/{recipient}",
            delete(revoke_rs_share),
        )
        .route("/genotyping/genome-maps", post(create_gm).get(list_gm))
        .route("/genotyping/genome-maps/{id}", get(get_gm))
        .route("/genotyping/vendor-samples", post(create_vs2).get(list_vs2))
        .route("/genotyping/vendor-samples/{id}", get(get_vs2))
        .route("/genotyping/allele-matrices", post(create_am).get(list_am))
        .route("/genotyping/allele-matrices/{id}", get(get_am))
        .with_state(state)
}

// sample handlers
#[utoipa::path(post, path = "/genotyping/samples")]
pub(crate) async fn create_sample(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterSample>,
) -> std::result::Result<Json<Sample>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.sample_store.register(tenant_id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genotyping/samples/{id}")]
async fn get_sample(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Sample>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.sample_store.get(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genotyping/samples")]
async fn list_samples(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Sample>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s
        .sample_store
        .list_paginated(tenant_id, limit, offset)
        .await
    {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
// variant-set handlers
#[utoipa::path(post, path = "/genotyping/variant-sets")]
async fn create_vs(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterVariantSet>,
) -> std::result::Result<Json<VariantSet>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.variant_set_store.register(tenant_id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genotyping/variant-sets/{id}")]
async fn get_vs(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<VariantSet>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.variant_set_store.get(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genotyping/variant-sets")]
async fn list_vs(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> std::result::Result<Json<Vec<VariantSet>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    let limit = 50usize;
    let offset = 0usize;
    match s
        .variant_set_store
        .list_paginated(tenant_id, limit, offset)
        .await
    {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
// call-set handlers
#[utoipa::path(post, path = "/genotyping/call-sets")]
async fn create_cs(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterCallSet>,
) -> std::result::Result<Json<CallSet>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.call_set_store.register(tenant_id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genotyping/call-sets/{id}")]
async fn get_cs(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<CallSet>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.call_set_store.get(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genotyping/call-sets")]
async fn list_cs(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> std::result::Result<Json<Vec<CallSet>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    let limit = 50usize;
    let offset = 0usize;
    match s
        .call_set_store
        .list_paginated(tenant_id, limit, offset)
        .await
    {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
// variant handlers
#[utoipa::path(post, path = "/genotyping/variants")]
async fn create_var(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterGenVariant>,
) -> std::result::Result<Json<GenVariant>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.variant_store.register(tenant_id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genotyping/variants/{id}")]
async fn get_var(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<GenVariant>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.variant_store.get(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genotyping/variants")]
async fn list_var(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> std::result::Result<Json<Vec<GenVariant>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    let limit = 50usize;
    let offset = 0usize;
    match s
        .variant_store
        .list_paginated(tenant_id, limit, offset)
        .await
    {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
// marker-position handlers
#[utoipa::path(post, path = "/genotyping/markerpositions")]
async fn create_mp(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterMarkerPosition>,
) -> std::result::Result<Json<MarkerPosition>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.marker_position_store.register(tenant_id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genotyping/markerpositions/{id}")]
async fn get_mp(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<MarkerPosition>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.marker_position_store.get(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genotyping/markerpositions")]
async fn list_mp(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> std::result::Result<Json<Vec<MarkerPosition>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    let limit = 50usize;
    let offset = 0usize;
    match s
        .marker_position_store
        .list_paginated(tenant_id, limit, offset)
        .await
    {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

// call handlers

#[utoipa::path(post, path = "/genotyping/calls")]
async fn create_call(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterCall>,
) -> std::result::Result<Json<Call>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.call_store.register(tenant_id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genotyping/calls/{id}")]
async fn get_call(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Call>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.call_store.get(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genotyping/calls")]
async fn list_call(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> std::result::Result<Json<Vec<Call>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    let limit = 50usize;
    let offset = 0usize;
    match s.call_store.list_paginated(tenant_id, limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

// reference handlers
#[utoipa::path(post, path = "/genotyping/references")]
async fn create_ref(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterReference>,
) -> std::result::Result<Json<Reference>, axum::http::StatusCode> {
    let (tenant_id, scope) = if user.is_admin {
        (None, "platform".to_string())
    } else {
        match user.tenant_id {
            Some(t) => (Some(t), "tenant".to_string()),
            None => return Err(axum::http::StatusCode::FORBIDDEN),
        }
    };
    match s.reference_store.register(tenant_id, scope, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genotyping/references/{id}")]
async fn get_ref(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Reference>, axum::http::StatusCode> {
    let tenant_id = user.tenant_id;
    match s.reference_store.get_visible(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genotyping/references")]
async fn list_ref(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> std::result::Result<Json<Vec<Reference>>, axum::http::StatusCode> {
    let tenant_id = user.tenant_id;
    match s.reference_store.list_visible(tenant_id).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
// plate handlers
#[utoipa::path(post, path = "/genotyping/plates")]
async fn create_plate(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterPlate>,
) -> std::result::Result<Json<Plate>, HttpError> {
    use aum_contracts::ContractError;
    use axum::http::StatusCode;
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(StatusCode::FORBIDDEN.into()),
    };
    let actor = aum_contracts::PlateRegistrar {
        subject: user.subject,
        issuer: user.issuer,
        email: user.email,
    };
    match s.plate_store.register(tenant_id, i, actor).await {
        Ok(x) => Ok(Json(x)),
        Err(ContractError::Invalid(message)) => Err(HttpError::new((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error":{"message":message}})),
        ))),
        Err(ContractError::Conflict(message)) => Err(HttpError::new((
            StatusCode::CONFLICT,
            Json(serde_json::json!({"error":{"message":message}})),
        ))),
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR.into()),
    }
}
#[utoipa::path(get, path = "/genotyping/plates/{id}")]
async fn get_plate(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Plate>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.plate_store.get(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
pub(crate) fn well_error(error: aum_contracts::ContractError) -> HttpError {
    use aum_contracts::ContractError;
    use axum::http::StatusCode;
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

async fn assign_plate_well(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(plate_id): Path<Uuid>,
    Json(input): Json<aum_contracts::AssignPlateWell>,
) -> Result<Json<aum_contracts::PlateWellAssignment>, HttpError> {
    let tenant = user.tenant_id.ok_or(axum::http::StatusCode::FORBIDDEN)?;
    let sample = s
        .sample_store
        .get(tenant, input.sample_id)
        .await
        .map_err(well_error)?;
    let actor = aum_contracts::PlateRegistrar {
        subject: user.subject,
        issuer: user.issuer,
        email: user.email,
    };
    s.plate_store
        .assign_well(tenant, plate_id, input, sample, actor)
        .await
        .map(Json)
        .map_err(well_error)
}

async fn list_plate_wells(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(plate_id): Path<Uuid>,
) -> Result<Json<Vec<aum_contracts::PlateWellAssignment>>, HttpError> {
    let tenant = user.tenant_id.ok_or(axum::http::StatusCode::FORBIDDEN)?;
    s.plate_store
        .wells(tenant, plate_id)
        .await
        .map(Json)
        .map_err(well_error)
}

async fn correct_plate_well(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path((plate_id, well)): Path<(Uuid, String)>,
    Json(input): Json<aum_contracts::CorrectPlateWell>,
) -> Result<Json<aum_contracts::PlateWellCorrection>, HttpError> {
    use axum::http::StatusCode;
    let tenant = user
        .tenant_id
        .filter(|_| user.permissions.iter().any(|p| p == "genotyping.write"))
        .ok_or(StatusCode::FORBIDDEN)?;
    let sample = s
        .sample_store
        .get(tenant, input.sample_id)
        .await
        .map_err(well_error)?;
    let actor = aum_contracts::PlateRegistrar {
        subject: user.subject,
        issuer: user.issuer,
        email: user.email,
    };
    s.plate_store
        .correct_well(tenant, plate_id, &well, input, sample, actor)
        .await
        .map(Json)
        .map_err(well_error)
}

async fn plate_well_history(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path((plate_id, well)): Path<(Uuid, String)>,
) -> Result<Json<aum_contracts::PlateWellHistory>, HttpError> {
    use axum::http::StatusCode;
    let tenant = user
        .tenant_id
        .filter(|_| user.permissions.iter().any(|p| p == "genotyping.read"))
        .ok_or(StatusCode::FORBIDDEN)?;
    s.plate_store
        .well_history(tenant, plate_id, &well)
        .await
        .map(Json)
        .map_err(well_error)
}

#[derive(serde::Deserialize)]
struct PlateListQuery {
    search: Option<String>,
    limit: Option<usize>,
    offset: Option<usize>,
}
#[utoipa::path(get, path = "/genotyping/plates")]
async fn list_plate(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    axum::extract::Query(paging): axum::extract::Query<PlateListQuery>,
) -> std::result::Result<Json<Vec<Plate>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    let filters = aum_contracts::PlateFilters {
        search: paging
            .search
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty()),
        ..Default::default()
    };
    let limit = paging.limit.unwrap_or(50).clamp(1, 100);
    let offset = paging.offset.unwrap_or(0);
    match s
        .plate_store
        .find_page(tenant_id, filters, limit, offset)
        .await
    {
        Ok((_, rows)) => Ok(Json(rows)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

// reference-set handlers
#[utoipa::path(post, path = "/genotyping/reference-sets")]
async fn create_rs(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterReferenceSet>,
) -> std::result::Result<Json<ReferenceSet>, axum::http::StatusCode> {
    let (tenant_id, scope) = if user.is_admin {
        (None, "platform".to_string())
    } else {
        match user.tenant_id {
            Some(t) => (Some(t), "tenant".to_string()),
            None => return Err(axum::http::StatusCode::FORBIDDEN),
        }
    };
    match s.reference_set_store.register(tenant_id, scope, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(aum_contracts::ContractError::Conflict(_)) => Err(axum::http::StatusCode::CONFLICT),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genotyping/reference-sets/{id}")]
async fn get_rs(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<ReferenceSet>, axum::http::StatusCode> {
    let tenant_id = user.tenant_id;
    match s.reference_set_store.get_visible(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genotyping/reference-sets")]
async fn list_rs(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> std::result::Result<Json<Vec<ReferenceSet>>, axum::http::StatusCode> {
    let tenant_id = user.tenant_id;
    match s.reference_set_store.list_visible(tenant_id).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
// genome-map handlers
#[utoipa::path(post, path = "/genotyping/genome-maps")]
async fn create_gm(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterGenomeMap>,
) -> std::result::Result<Json<GenomeMap>, axum::http::StatusCode> {
    let (tenant_id, scope) = if user.is_admin {
        (None, "platform".to_string())
    } else {
        match user.tenant_id {
            Some(t) => (Some(t), "tenant".to_string()),
            None => return Err(axum::http::StatusCode::FORBIDDEN),
        }
    };
    match s.genome_map_store.register(tenant_id, scope, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genotyping/genome-maps/{id}")]
async fn get_gm(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<GenomeMap>, axum::http::StatusCode> {
    let tenant_id = user.tenant_id;
    match s.genome_map_store.get_visible(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genotyping/genome-maps")]
async fn list_gm(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> std::result::Result<Json<Vec<GenomeMap>>, axum::http::StatusCode> {
    let tenant_id = user.tenant_id;
    match s.genome_map_store.list_visible(tenant_id).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

// reference-set sharing handlers
#[utoipa::path(post, path = "/genotyping/reference-sets/{id}/shares")]
async fn grant_rs_share(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
    Json(mut i): Json<RegisterReferenceSetShare>,
) -> std::result::Result<Json<aum_contracts::ReferenceSetShare>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    i.reference_set_id = id;
    if i.recipient_tenant_id == tenant_id {
        return Err(axum::http::StatusCode::BAD_REQUEST);
    }
    // Route-level ownership and platform-sharing guard.
    let rs = match s.reference_set_store.get_visible(Some(tenant_id), id).await {
        Ok(r) => r,
        Err(_) => return Err(axum::http::StatusCode::NOT_FOUND),
    };
    if rs.ownership_scope == "platform" {
        return Err(axum::http::StatusCode::BAD_REQUEST);
    }
    if rs.owner_tenant_id != Some(tenant_id) {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let owner = tenant_id;
    match s
        .reference_set_store
        .grant_share(owner, user.subject.parse().ok(), i)
        .await
    {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

#[utoipa::path(get, path = "/genotyping/reference-sets/{id}/shares")]
async fn list_rs_shares(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Vec<aum_contracts::ReferenceSetShare>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.reference_set_store.list_shares(tenant_id, id).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

#[utoipa::path(delete, path = "/genotyping/reference-sets/{id}/shares/{recipient}")]
async fn revoke_rs_share(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path((id, recipient)): Path<(Uuid, Uuid)>,
) -> std::result::Result<axum::http::StatusCode, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s
        .reference_set_store
        .revoke_share(tenant_id, id, recipient)
        .await
    {
        Ok(_) => Ok(axum::http::StatusCode::NO_CONTENT),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

// vendor-sample handlers
#[utoipa::path(post, path = "/genotyping/vendor-samples")]
async fn create_vs2(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterVendorSample>,
) -> std::result::Result<Json<VendorSample>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.vendor_sample_store.register(tenant_id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genotyping/vendor-samples/{id}")]
async fn get_vs2(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<VendorSample>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.vendor_sample_store.get(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genotyping/vendor-samples")]
async fn list_vs2(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> std::result::Result<Json<Vec<VendorSample>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    let limit = 50usize;
    let offset = 0usize;
    match s
        .vendor_sample_store
        .list_paginated(tenant_id, limit, offset)
        .await
    {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

// allele-matrix handlers
#[utoipa::path(post, path = "/genotyping/allele-matrices")]
async fn create_am(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterAlleleMatrix>,
) -> std::result::Result<Json<AlleleMatrix>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.allele_matrix_store.register(tenant_id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genotyping/allele-matrices/{id}")]
async fn get_am(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<AlleleMatrix>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.allele_matrix_store.get(tenant_id, id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genotyping/allele-matrices")]
async fn list_am(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> std::result::Result<Json<Vec<AlleleMatrix>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    let limit = 50usize;
    let offset = 0usize;
    match s
        .allele_matrix_store
        .list_paginated(tenant_id, limit, offset)
        .await
    {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

#[derive(utoipa::OpenApi)]
#[openapi(paths(
    create_sample,
    list_samples,
    get_sample,
    create_vs,
    list_vs,
    get_vs,
    create_cs,
    list_cs,
    get_cs,
    create_var,
    list_var,
    get_var,
    create_mp,
    list_mp,
    get_mp,
    create_call,
    list_call,
    get_call,
    create_ref,
    list_ref,
    get_ref,
    create_plate,
    list_plate,
    get_plate,
    create_rs,
    list_rs,
    get_rs,
    create_gm,
    list_gm,
    get_gm,
    create_vs2,
    list_vs2,
    get_vs2,
    create_am,
    list_am,
    get_am
))]
/// OpenAPI documentation for genotyping routes.
pub struct ApiDoc;
