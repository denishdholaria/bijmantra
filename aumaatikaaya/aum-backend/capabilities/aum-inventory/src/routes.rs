use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use uuid::Uuid;

use crate::AppState;
use crate::Item;
use crate::RegisterItem;

#[derive(serde::Deserialize)]
#[allow(unused, dead_code, missing_docs)]
pub struct PaginationParams {
    #[serde(default = "crate::default_status")]
    status: String,
    limit: Option<usize>,
    offset: Option<usize>,
}

/// Returns REST API routes for inventory entities.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/items", post(create).get(list))
        .route("/items/{id}", get(get_one).put(update).delete(delete_one))
        .with_state(state)
}
#[utoipa::path(post, path = "/items", request_body = RegisterItem, responses((status = 200, body = Item)))]
async fn create(
    State(s): State<AppState>,
    Json(i): Json<RegisterItem>,
) -> std::result::Result<Json<Item>, axum::http::StatusCode> {
    match s.store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/items/{id}", params(("id" = Uuid, Path, description = "Item id")), responses((status = 200, body = Item), (status = 404)))]
async fn get_one(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Item>, axum::http::StatusCode> {
    match s.store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/items", responses((status = 200, body = Vec<Item>)))]
async fn list(
    State(s): State<AppState>,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Item>>, axum::http::StatusCode> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.store.list_paginated(limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(put, path = "/items/{id}", params(("id" = Uuid, Path, description = "Item id")), request_body = RegisterItem, responses((status = 200, body = Item), (status = 404)))]
async fn update(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(i): Json<RegisterItem>,
) -> std::result::Result<Json<Item>, axum::http::StatusCode> {
    match s.store.update(id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(delete, path = "/items/{id}", params(("id" = Uuid, Path, description = "Item id")), responses((status = 204), (status = 404)))]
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
    components(schemas(Item, RegisterItem))
)]
/// API documentation for inventory endpoints.
pub struct ApiDoc;
