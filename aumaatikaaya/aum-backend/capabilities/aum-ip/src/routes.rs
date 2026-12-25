use axum::extract::{Path, State};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use uuid::Uuid;

use crate::AppState;
use crate::License;
use crate::RegisterLicense;

#[derive(serde::Deserialize)]
struct PaginationParams {
    limit: Option<usize>,
    offset: Option<usize>,
}

/// Returns REST API routes for IP entities.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/licensing/licenses", post(create).get(list))
        .route("/licensing/licenses/{id}", get(get_one))
        .route("/licensing/licenses/{id}/activate", post(activate))
        .route("/licensing/licenses/{id}/terminate", put(terminate))
        .route("/licensing/licenses/{id}/revoke", put(revoke))
        .route("/licensing/licenses/{id}", delete(delete_one))
        .route("/licensing/protection-types", get(protection_types))
        .route("/licensing/license-types", get(license_types))
        .route("/licensing/statistics", get(statistics))
        .route(
            "/licensing/varieties",
            get(varieties_list).post(variety_create),
        )
        .route("/licensing/varieties/{id}", get(variety_get))
        .route(
            "/licensing/varieties/{id}/royalties",
            get(variety_royalties),
        )
        .route(
            "/licensing/protections",
            get(protections_list).post(protection_create),
        )
        .route("/licensing/protections/{id}", get(protection_get))
        .route("/licensing/protections/{id}/grant", post(protection_grant))
        .with_state(state)
}
#[utoipa::path(post, path = "/licensing/licenses", request_body = RegisterLicense, responses((status = 200, body = License), (status = 404)))]
async fn create(
    State(s): State<AppState>,
    Json(i): Json<RegisterLicense>,
) -> std::result::Result<Json<License>, axum::http::StatusCode> {
    match s.store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/licensing/licenses/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = License), (status = 404)))]
async fn get_one(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<License>, axum::http::StatusCode> {
    match s.store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/licensing/licenses", responses((status = 200, body = License), (status = 404)))]
async fn list(
    State(s): State<AppState>,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<License>>, axum::http::StatusCode> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.store.list_paginated(limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(post, path = "/licensing/licenses/{id}/activate", params(("id" = Uuid, Path)), responses((status = 200, body = License), (status = 404)))]
async fn activate(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<License>, axum::http::StatusCode> {
    match s.store.activate(id).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(put, path = "/licensing/licenses/{id}/terminate", params(("id" = Uuid, Path)), responses((status = 200, body = License), (status = 404)))]
async fn terminate(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> std::result::Result<Json<License>, axum::http::StatusCode> {
    let reason = q.get("reason").cloned().unwrap_or_default();
    match s.store.terminate(id, reason).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
async fn revoke(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> std::result::Result<Json<License>, axum::http::StatusCode> {
    let reason = q.get("reason").cloned().unwrap_or_default();
    match s.store.revoke(id, reason).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
async fn delete_one(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<axum::http::StatusCode, axum::http::StatusCode> {
    match s.store.delete(id).await {
        Ok(()) => Ok(axum::http::StatusCode::NO_CONTENT),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
async fn protection_types() -> Json<Vec<&'static str>> {
    Json(vec!["plant_variety_protection", "patent"])
}
async fn license_types() -> Json<Vec<&'static str>> {
    Json(vec!["exclusive", "non_exclusive"])
}
async fn statistics() -> Json<serde_json::Value> {
    Json(serde_json::json!({"total_licenses": 0}))
}
async fn varieties_list() -> Json<serde_json::Value> {
    Json(serde_json::json!({"varieties": [], "total": 0}))
}
async fn variety_create(Json(_payload): Json<serde_json::Value>) -> Json<serde_json::Value> {
    Json(serde_json::json!({"status": "created"}))
}
async fn variety_get(Path(id): Path<String>) -> Json<serde_json::Value> {
    Json(serde_json::json!({"id": id}))
}
async fn variety_royalties(Path(id): Path<String>) -> Json<serde_json::Value> {
    Json(serde_json::json!({"variety_id": id, "royalties": []}))
}
async fn protections_list() -> Json<serde_json::Value> {
    Json(serde_json::json!({"protections": [], "total": 0}))
}
async fn protection_create(Json(_payload): Json<serde_json::Value>) -> Json<serde_json::Value> {
    Json(serde_json::json!({"status": "created"}))
}
async fn protection_get(Path(id): Path<String>) -> Json<serde_json::Value> {
    Json(serde_json::json!({"id": id}))
}
async fn protection_grant(
    Path(id): Path<String>,
    Json(_payload): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    Json(serde_json::json!({"id": id, "status": "granted"}))
}

#[derive(utoipa::OpenApi)]
#[openapi(paths(create, list, get_one, activate, terminate))]
/// API documentation for IP endpoints.
pub struct ApiDoc;
