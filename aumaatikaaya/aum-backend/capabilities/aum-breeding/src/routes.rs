use aum_contracts::{Cross, RegisterCross};
use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use uuid::Uuid;

use crate::AppState;

#[derive(serde::Deserialize)]
struct PaginationParams {
    limit: Option<usize>,
    offset: Option<usize>,
}

/// Returns REST API routes for breeding entities.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/breeding/crosses", post(create).get(list))
        .route(
            "/breeding/crosses/{id}",
            get(get_one).put(update).delete(delete_one),
        )
        .with_state(state)
}
#[utoipa::path(post, path = "/breeding/crosses", request_body = RegisterCross, responses((status = 200, body = Cross)))]
async fn create(
    State(s): State<AppState>,
    Json(i): Json<RegisterCross>,
) -> std::result::Result<Json<Cross>, axum::http::StatusCode> {
    match s.store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/breeding/crosses/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = Cross), (status = 404)))]
async fn get_one(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Cross>, axum::http::StatusCode> {
    match s.store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/breeding/crosses", responses((status = 200, body = Vec<Cross>)))]
async fn list(
    State(s): State<AppState>,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Cross>>, axum::http::StatusCode> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.store.list_paginated(limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(put, path = "/breeding/crosses/{id}", params(("id" = Uuid, Path)), request_body = RegisterCross, responses((status = 200, body = Cross), (status = 404)))]
async fn update(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(i): Json<RegisterCross>,
) -> std::result::Result<Json<Cross>, axum::http::StatusCode> {
    match s.store.update(id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(delete, path = "/breeding/crosses/{id}", params(("id" = Uuid, Path)), responses((status = 204), (status = 404)))]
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

#[derive(utoipa::OpenApi)]
#[openapi(
    paths(create, get_one, list, update, delete_one),
    components(schemas(Cross, RegisterCross))
)]
/// API documentation for breeding endpoints.
pub struct ApiDoc;
