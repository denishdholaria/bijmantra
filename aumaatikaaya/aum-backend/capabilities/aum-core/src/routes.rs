use aum_contracts::{
    BList, CommonCropName, ContractError, Location, Person, Program, RegisterBList,
    RegisterCommonCropName, RegisterLocation, RegisterPerson, RegisterProgram, RegisterSeason,
    RegisterStudy, RegisterStudyTenantAccess, RegisterTrial, Season, Study, StudyTenantAccess,
    Trial, UpdateTrial,
};
use aum_gateway::{AuthenticatedUser, HttpError};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use uuid::Uuid;

/// Pagination query parameters for list endpoints.
#[derive(serde::Deserialize)]
#[allow(dead_code, unused)]
pub struct PaginationParams {
    limit: Option<usize>,
    offset: Option<usize>,
}

use crate::AppState;

/// routes.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/core/programs", post(create_program).get(list_programs))
        .route("/core/programs/{id}", get(get_program).put(update_program))
        .route("/core/studies", post(create_study).get(list_studies))
        .route("/core/studies/{id}", get(get_study))
        .route(
            "/core/study-access",
            post(grant_study_access).get(list_study_access),
        )
        .route(
            "/core/study-access/{tenant_id}/{study_id}",
            delete(revoke_study_access),
        )
        .route("/core/trials", post(create_trial).get(list_trials))
        .route(
            "/core/trials/{id}",
            get(get_trial)
                .put(update_trial)
                .patch(edit_trial)
                .delete(delete_trial),
        )
        .route("/core/locations", post(create_location).get(list_locations))
        .route("/core/locations/{id}", get(get_location))
        .route("/core/people", post(create_person).get(list_people))
        .route("/core/people/{id}", get(get_person))
        .route("/core/seasons", post(create_season).get(list_seasons))
        .route("/core/seasons/{id}", get(get_season))
        .route("/core/lists", post(create_list).get(list_lists))
        .route("/core/lists/{id}", get(get_list))
        .route(
            "/core/common-crop-names",
            post(create_cropname).get(list_cropnames),
        )
        .route("/core/common-crop-names/{id}", get(get_cropname))
        .route("/core/serverinfo", get(server_info))
        // Frontend-facing aliases (Slice 3)
        .route("/trials/programs", post(create_program).get(list_programs))
        .route(
            "/trials/programs/{id}",
            get(get_program).put(update_program),
        )
        .route(
            "/trials/locations",
            post(create_location).get(list_locations),
        )
        .route("/trials/locations/{id}", get(get_location))
        .route("/trials/seasons", post(create_season).get(list_seasons))
        .route("/trials/seasons/{id}", get(get_season))
        .route("/trials/studies", post(create_study).get(list_studies))
        .route("/trials/studies/{id}", get(get_study))
        // Frontend-facing aliases (Slice 3)
        .route("/programs", post(create_program).get(list_programs))
        .route("/programs/{id}", get(get_program).put(update_program))
        .route("/studies", post(create_study).get(list_studies))
        .route("/studies/{id}", get(get_study))
        .route("/trials", post(create_trial).get(list_trials))
        .route(
            "/trials/{id}",
            get(get_trial)
                .put(update_trial)
                .patch(edit_trial)
                .delete(delete_trial),
        )
        .route("/locations", post(create_location).get(list_locations))
        .route("/locations/{id}", get(get_location))
        .route("/people", post(create_person).get(list_people))
        .route("/people/{id}", get(get_person))
        .route("/seasons", post(create_season).get(list_seasons))
        .route("/seasons/{id}", get(get_season))
        .route("/lists", post(create_list).get(list_lists))
        .route("/lists/{id}", get(get_list))
        .route(
            "/common-crop-names",
            post(create_cropname).get(list_cropnames),
        )
        .route("/common-crop-names/{id}", get(get_cropname))
        .route("/serverinfo", get(server_info))
        .with_state(state)
}

pub(crate) fn breeding_tenant(user: &AuthenticatedUser) -> Result<Uuid, StatusCode> {
    user.tenant_id
        .filter(|tenant| !tenant.is_nil())
        .ok_or(StatusCode::FORBIDDEN)
}

pub(crate) fn breeding_status(error: ContractError) -> StatusCode {
    match error {
        ContractError::Invalid(_) => StatusCode::BAD_REQUEST,
        ContractError::NotFound => StatusCode::NOT_FOUND,
        ContractError::Conflict(_) => StatusCode::CONFLICT,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

fn breeding_write_error(error: ContractError) -> HttpError {
    match error {
        ContractError::Invalid(detail) => HttpError::new((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": {"message": detail}})),
        )),
        ContractError::Conflict(detail) => HttpError::new((
            StatusCode::CONFLICT,
            Json(serde_json::json!({"error": {"message": detail}})),
        )),
        other => breeding_status(other).into(),
    }
}

fn reference_error(error: ContractError, missing: &str) -> HttpError {
    match error {
        ContractError::NotFound => breeding_write_error(ContractError::Invalid(missing.into())),
        other => breeding_write_error(other),
    }
}

// program handlers
#[utoipa::path(post, path = "/core/programs", request_body = RegisterProgram, responses((status = 200, body = Program)))]
async fn create_program(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Json(i): Json<RegisterProgram>,
) -> Result<Json<Program>, HttpError> {
    let tenant_id = breeding_tenant(&user)?;
    s.program_store
        .register(tenant_id, i)
        .await
        .map(Json)
        .map_err(breeding_write_error)
}
#[utoipa::path(put, path = "/core/programs/{id}", params(("id" = Uuid, Path)), request_body = RegisterProgram, responses((status = 200, body = Program), (status = 404)))]
async fn update_program(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<Uuid>,
    Json(input): Json<RegisterProgram>,
) -> Result<Json<Program>, HttpError> {
    let tenant = breeding_tenant(&user)?;
    s.program_store
        .update(tenant, id, input)
        .await
        .map(Json)
        .map_err(breeding_write_error)
}

#[utoipa::path(get, path = "/core/programs/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = Program), (status = 404)))]
async fn get_program(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Program>, StatusCode> {
    let tenant_id = breeding_tenant(&user)?;
    s.program_store
        .get(tenant_id, id)
        .await
        .map(Json)
        .map_err(breeding_status)
}
#[utoipa::path(get, path = "/core/programs", responses((status = 200, body = Vec<Program>)))]
async fn list_programs(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Program>>, StatusCode> {
    let tenant_id = breeding_tenant(&user)?;
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    s.program_store
        .list_paginated(tenant_id, limit, offset)
        .await
        .map(Json)
        .map_err(breeding_status)
}
// study handlers
#[utoipa::path(post, path = "/core/studies", request_body = RegisterStudy, responses((status = 200, body = Study)))]
async fn create_study(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Json(input): Json<RegisterStudy>,
) -> Result<Json<Study>, HttpError> {
    let tenant = breeding_tenant(&user)?;
    if let Some(trial_id) = input.trial_id {
        let trial = s
            .trial_store
            .get(tenant, trial_id)
            .await
            .map_err(|error| reference_error(error, "Trial not found in your organization"))?;
        if input.program_id.is_some() && input.program_id != trial.details.program_id {
            return Err(breeding_write_error(ContractError::Invalid(
                "The study program must match the trial program".into(),
            )));
        }
    }
    if let Some(id) = input.program_id {
        s.program_store
            .get(tenant, id)
            .await
            .map_err(|error| reference_error(error, "Program not found in your organization"))?;
    }
    if let Some(id) = input.location_id {
        s.location_store
            .get(id)
            .await
            .map_err(|error| reference_error(error, "Location not found"))?;
    }
    if let Some(id) = input.season_id {
        s.season_store
            .get(id)
            .await
            .map_err(|error| reference_error(error, "Season not found"))?;
    }
    s.study_store
        .register(tenant, input)
        .await
        .map(Json)
        .map_err(breeding_write_error)
}
#[utoipa::path(get, path = "/core/studies/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = Study), (status = 404)))]
async fn get_study(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Study>, StatusCode> {
    let tenant_id = breeding_tenant(&user)?;
    s.study_store
        .get(tenant_id, id)
        .await
        .map(Json)
        .map_err(breeding_status)
}
#[utoipa::path(post, path = "/core/study-access")]
async fn grant_study_access(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterStudyTenantAccess>,
) -> std::result::Result<Json<StudyTenantAccess>, axum::http::StatusCode> {
    if !user.is_admin {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let owner = breeding_tenant(&user)?;
    s.study_store
        .get(owner, i.study_id)
        .await
        .map_err(breeding_status)?;
    let target_tenant = i.tenant_id;
    let granted_by = uuid::Uuid::parse_str(&user.subject).ok();
    match s
        .study_access_store
        .grant(target_tenant, granted_by, i)
        .await
    {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/core/study-access")]
async fn list_study_access(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> std::result::Result<Json<Vec<StudyTenantAccess>>, axum::http::StatusCode> {
    let tenant_id = match user.tenant_id {
        Some(t) => t,
        None => return Err(axum::http::StatusCode::FORBIDDEN),
    };
    match s.study_access_store.list_by_tenant(tenant_id).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(delete, path = "/core/study-access/{study_id}")]
async fn revoke_study_access(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Path((target_tenant, study_id)): Path<(Uuid, Uuid)>,
) -> std::result::Result<Json<serde_json::Value>, axum::http::StatusCode> {
    if !user.is_admin {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    let owner = breeding_tenant(&user)?;
    s.study_store
        .get(owner, study_id)
        .await
        .map_err(breeding_status)?;
    match s.study_access_store.revoke(target_tenant, study_id).await {
        Ok(()) => Ok(Json(serde_json::json!({"status":"ok"}))),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

#[utoipa::path(get, path = "/core/studies", responses((status = 200, body = Vec<Study>)))]
async fn list_studies(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Study>>, StatusCode> {
    let tenant_id = breeding_tenant(&user)?;
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    s.study_store
        .list_paginated(tenant_id, limit, offset)
        .await
        .map(Json)
        .map_err(breeding_status)
}
// trial handlers
#[utoipa::path(post, path = "/core/trials", request_body = RegisterTrial, responses((status = 200, body = Trial)))]
async fn create_trial(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Json(i): Json<RegisterTrial>,
) -> Result<Json<Trial>, HttpError> {
    let tenant_id = breeding_tenant(&user)?;
    let program = match i.details.program_id {
        Some(id) => Some(s.program_store.get(tenant_id, id).await.map_err(
            |error| match error {
                ContractError::NotFound => breeding_write_error(ContractError::Invalid(
                    "Program not found in your organization".into(),
                )),
                other => breeding_write_error(other),
            },
        )?),
        None => None,
    };
    if let Some(study_id) = i.study_id {
        let study = s
            .study_store
            .get(tenant_id, study_id)
            .await
            .map_err(|error| match error {
                ContractError::NotFound => breeding_write_error(ContractError::Invalid(
                    "Study not found in your organization".into(),
                )),
                other => breeding_write_error(other),
            })?;
        if let Some(program) = &program
            && study.program_id != Some(program.id)
        {
            return Err(breeding_write_error(ContractError::Invalid(
                "The study must belong to the selected program".into(),
            )));
        }
    }
    let mut trial = s
        .trial_store
        .register(tenant_id, i)
        .await
        .map_err(breeding_write_error)?;
    trial.program_name = program.map(|program| program.name);
    Ok(Json(trial))
}
#[utoipa::path(get, path = "/core/trials/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = Trial), (status = 404)))]
async fn get_trial(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Trial>, StatusCode> {
    let tenant_id = breeding_tenant(&user)?;
    s.trial_store
        .get(tenant_id, id)
        .await
        .map(Json)
        .map_err(breeding_status)
}
#[utoipa::path(get, path = "/core/trials", responses((status = 200, body = Vec<Trial>)))]
async fn list_trials(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Trial>>, StatusCode> {
    let tenant_id = breeding_tenant(&user)?;
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    s.trial_store
        .list_paginated(tenant_id, limit, offset)
        .await
        .map(Json)
        .map_err(breeding_status)
}
#[utoipa::path(put, path = "/core/trials/{id}", params(("id" = Uuid, Path)), request_body = UpdateTrial, responses((status = 200, body = Trial), (status = 404)))]
async fn update_trial(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<Uuid>,
    Json(i): Json<UpdateTrial>,
) -> std::result::Result<Json<Trial>, StatusCode> {
    let tenant_id = breeding_tenant(&user)?;
    if let Some(study_id) = i.study_id {
        s.study_store
            .get(tenant_id, study_id)
            .await
            .map_err(|error| match error {
                ContractError::NotFound => StatusCode::BAD_REQUEST,
                other => breeding_status(other),
            })?;
    }
    s.trial_store
        .update(tenant_id, id, i)
        .await
        .map(Json)
        .map_err(breeding_status)
}
#[utoipa::path(patch, path = "/core/trials/{id}", params(("id" = Uuid, Path)), request_body = RegisterTrial, responses((status = 200, body = Trial), (status = 404)))]
async fn edit_trial(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<Uuid>,
    Json(input): Json<RegisterTrial>,
) -> Result<Json<Trial>, HttpError> {
    let tenant = breeding_tenant(&user)?;
    let trial = s
        .trial_store
        .get(tenant, id)
        .await
        .map_err(breeding_write_error)?;
    if let Some(program) = input.details.program_id {
        s.program_store
            .get(tenant, program)
            .await
            .map_err(|error| reference_error(error, "Program not found in your organization"))?;
        if let Some(study) = trial.study_id {
            let study = s
                .study_store
                .get(tenant, study)
                .await
                .map_err(breeding_write_error)?;
            if study.program_id != Some(program) {
                return Err(breeding_write_error(ContractError::Invalid(
                    "The study must belong to the selected program".into(),
                )));
            }
        }
    }
    s.trial_store
        .edit_details(tenant, id, input)
        .await
        .map(Json)
        .map_err(breeding_write_error)
}

#[utoipa::path(delete, path = "/core/trials/{id}", params(("id" = Uuid, Path)), responses((status = 204), (status = 404)))]
async fn delete_trial(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> std::result::Result<StatusCode, StatusCode> {
    let tenant_id = breeding_tenant(&user)?;
    s.trial_store
        .delete(tenant_id, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(breeding_status)
}

// location handlers
#[utoipa::path(post, path = "/core/locations", request_body = RegisterLocation, responses((status = 200, body = Location)))]
async fn create_location(
    State(s): State<AppState>,
    Json(i): Json<RegisterLocation>,
) -> std::result::Result<Json<Location>, axum::http::StatusCode> {
    match s.location_store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/core/locations/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = Location), (status = 404)))]
async fn get_location(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Location>, axum::http::StatusCode> {
    match s.location_store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/core/locations", responses((status = 200, body = Vec<Location>)))]
async fn list_locations(
    State(s): State<AppState>,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Location>>, axum::http::StatusCode> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.location_store.list_paginated(limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
// person handlers
#[utoipa::path(post, path = "/core/people", request_body = RegisterPerson, responses((status = 200, body = Person)))]
async fn create_person(
    State(s): State<AppState>,
    Json(i): Json<RegisterPerson>,
) -> std::result::Result<Json<Person>, axum::http::StatusCode> {
    match s.person_store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/core/people/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = Person), (status = 404)))]
async fn get_person(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Person>, axum::http::StatusCode> {
    match s.person_store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/core/people", responses((status = 200, body = Vec<Person>)))]
async fn list_people(
    State(s): State<AppState>,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Person>>, axum::http::StatusCode> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.person_store.list_paginated(limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

// season handlers
#[utoipa::path(post, path = "/core/seasons", request_body = RegisterSeason, responses((status = 200, body = Season)))]
async fn create_season(
    State(s): State<AppState>,
    Json(i): Json<RegisterSeason>,
) -> std::result::Result<Json<Season>, axum::http::StatusCode> {
    match s.season_store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/core/seasons/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = Season), (status = 404)))]
async fn get_season(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Season>, axum::http::StatusCode> {
    match s.season_store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/core/seasons", responses((status = 200, body = Vec<Season>)))]
async fn list_seasons(
    State(s): State<AppState>,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Season>>, axum::http::StatusCode> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.season_store.list_paginated(limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
// list handlers
#[utoipa::path(post, path = "/core/lists", request_body = RegisterBList, responses((status = 200, body = BList)))]
async fn create_list(
    State(s): State<AppState>,
    Json(i): Json<RegisterBList>,
) -> std::result::Result<Json<BList>, axum::http::StatusCode> {
    match s.list_store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/core/lists/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = BList), (status = 404)))]
async fn get_list(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<BList>, axum::http::StatusCode> {
    match s.list_store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/core/lists", responses((status = 200, body = Vec<BList>)))]
async fn list_lists(
    State(s): State<AppState>,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<BList>>, axum::http::StatusCode> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.list_store.list_paginated(limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

// common crop name handlers
#[utoipa::path(post, path = "/core/common-crop-names", request_body = RegisterCommonCropName, responses((status = 200, body = CommonCropName)))]
async fn create_cropname(
    State(s): State<AppState>,
    Json(i): Json<RegisterCommonCropName>,
) -> std::result::Result<Json<CommonCropName>, axum::http::StatusCode> {
    match s.crop_name_store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/core/common-crop-names/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = CommonCropName), (status = 404)))]
async fn get_cropname(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<CommonCropName>, axum::http::StatusCode> {
    match s.crop_name_store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/core/common-crop-names", responses((status = 200, body = Vec<CommonCropName>)))]
async fn list_cropnames(
    State(s): State<AppState>,
) -> std::result::Result<Json<Vec<CommonCropName>>, axum::http::StatusCode> {
    match s.crop_name_store.list().await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

async fn server_info() -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({
        "softwareName": "aum-backend",
        "serverVersion": "0.1.0",
        "apiVersion": "2.1"
    }))
}

#[derive(utoipa::OpenApi)]
#[openapi(
    paths(
        create_program,
        update_program,
        get_program,
        list_programs,
        create_study,
        get_study,
        list_studies,
        create_trial,
        get_trial,
        list_trials,
        update_trial,
        edit_trial,
        delete_trial,
        create_location,
        get_location,
        list_locations,
        create_person,
        get_person,
        list_people,
        create_season,
        get_season,
        list_seasons,
        create_list,
        get_list,
        list_lists,
        create_cropname,
        get_cropname,
        list_cropnames
    ),
    components(schemas(
        Program,
        RegisterProgram,
        Study,
        RegisterStudy,
        Trial,
        RegisterTrial,
        Location,
        RegisterLocation,
        Person,
        RegisterPerson,
        Season,
        RegisterSeason,
        BList,
        RegisterBList,
        CommonCropName,
        RegisterCommonCropName
    ))
)]
/// ApiDoc.
pub struct ApiDoc;
