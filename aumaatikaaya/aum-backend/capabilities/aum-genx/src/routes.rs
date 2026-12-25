use aum_contracts::{Job, Model, Provenance, RegisterJob, RegisterModel, RegisterProvenance};
use axum::extract::{Path, State};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use uuid::Uuid;

use crate::AppState;

/// Returns REST API routes for genx entities.
pub fn routes(state: AppState) -> Router {
    let analysis_routes = crate::analysis::routes(state.analysis_run_store.clone());
    Router::new()
        .route("/genx/jobs", post(create_job).get(list_jobs))
        .route("/genx/jobs/{id}", get(get_job))
        .route("/genx/jobs/{id}/status", put(update_status))
        .route("/genx/models", post(create_model).get(list_models))
        .route("/genx/models/{id}", get(get_model))
        .route("/genx/provenance", post(create_prov).get(list_prov))
        .route("/genx/provenance/{id}", get(get_prov))
        .with_state(state)
        .merge(analysis_routes)
}

// job handlers
#[utoipa::path(post, path = "/genx/jobs", request_body = RegisterJob, responses((status = 200, body = Job), (status = 404)))]
async fn create_job(
    State(s): State<AppState>,
    Json(i): Json<RegisterJob>,
) -> std::result::Result<Json<Job>, axum::http::StatusCode> {
    match s.job_store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/genx/jobs/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = Job), (status = 404)))]
async fn get_job(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Job>, axum::http::StatusCode> {
    match s.job_store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[derive(serde::Deserialize)]
struct UpdateJobStatus {
    status: String,
}
async fn update_status(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(i): Json<UpdateJobStatus>,
) -> std::result::Result<Json<Job>, axum::http::StatusCode> {
    match s.job_store.update_status(id, i.status).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/genx/jobs", responses((status = 200, body = Model), (status = 404)))]
async fn list_jobs(
    State(s): State<AppState>,
) -> std::result::Result<Json<Vec<Job>>, axum::http::StatusCode> {
    match s.job_store.list().await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
// model handlers
#[utoipa::path(post, path = "/genx/models", request_body = RegisterModel, responses((status = 200, body = Model), (status = 404)))]
async fn create_model(
    State(s): State<AppState>,
    Json(i): Json<RegisterModel>,
) -> std::result::Result<Json<Model>, axum::http::StatusCode> {
    match s.model_store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/genx/models/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = Model), (status = 404)))]
async fn get_model(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Model>, axum::http::StatusCode> {
    match s.model_store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genx/models", responses((status = 200, body = Provenance), (status = 404)))]
async fn list_models(
    State(s): State<AppState>,
) -> std::result::Result<Json<Vec<Model>>, axum::http::StatusCode> {
    match s.model_store.list().await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

// provenance handlers
#[utoipa::path(post, path = "/genx/provenance", request_body = RegisterProvenance, responses((status = 200, body = Provenance), (status = 404)))]
async fn create_prov(
    State(s): State<AppState>,
    Json(i): Json<RegisterProvenance>,
) -> std::result::Result<Json<Provenance>, axum::http::StatusCode> {
    match s.provenance_store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/genx/provenance/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = Provenance), (status = 404)))]
async fn get_prov(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Provenance>, axum::http::StatusCode> {
    match s.provenance_store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/genx/provenance")]
async fn list_prov(
    State(s): State<AppState>,
) -> std::result::Result<Json<Vec<Provenance>>, axum::http::StatusCode> {
    match s.provenance_store.list().await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

#[derive(utoipa::OpenApi)]
#[openapi(paths(
    create_job,
    list_jobs,
    get_job,
    create_model,
    list_models,
    get_model,
    create_prov,
    list_prov,
    get_prov
))]
/// API documentation for genx endpoints.
pub struct ApiDoc;
