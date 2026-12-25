use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use uuid::Uuid;

use crate::AppState;
use crate::Field;
use crate::FieldEvent;
use crate::RegisterField;
use crate::RegisterFieldEvent;

#[derive(serde::Deserialize)]
struct PaginationParams {
    limit: Option<usize>,
    offset: Option<usize>,
}

/// Returns REST API routes for field entities.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/fields", post(create).get(list))
        .route("/fields/{id}", get(get_one).put(update).delete(delete_one))
        .route("/fields/{id}/events", post(create_event).get(list_events))
        // Frontend-facing alias
        .route("/field-map/fields", get(list).post(create))
        .route("/field-map/fields/{id}", get(get_one))
        .route("/field-map/fields/{id}/plots", get(field_plots))
        .route(
            "/field-map/fields/{id}/plots/generate",
            post(field_plots_generate),
        )
        .route("/field-map/summary", get(field_summary))
        .with_state(state)
}
#[utoipa::path(post, path = "/fields", request_body = RegisterField, responses((status = 200, body = Field)))]
async fn create(
    State(s): State<AppState>,
    Json(i): Json<RegisterField>,
) -> std::result::Result<Json<Field>, axum::http::StatusCode> {
    match s.store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/fields/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = Field), (status = 404)))]
async fn get_one(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Field>, axum::http::StatusCode> {
    match s.store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/fields", responses((status = 200, body = Vec<Field>)))]
async fn list(
    State(s): State<AppState>,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Field>>, axum::http::StatusCode> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.store.list_paginated(limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(put, path = "/fields/{id}", params(("id" = Uuid, Path)), request_body = RegisterField, responses((status = 200, body = Field), (status = 404)))]
async fn update(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(i): Json<RegisterField>,
) -> std::result::Result<Json<Field>, axum::http::StatusCode> {
    match s.store.update(id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(delete, path = "/fields/{id}", params(("id" = Uuid, Path)), responses((status = 204), (status = 404)))]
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

async fn field_plots(Path(_id): Path<Uuid>) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "data": [] }))
}
async fn field_plots_generate(
    Path(_id): Path<Uuid>,
    Json(_p): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "data": [] }))
}
async fn field_summary() -> Json<serde_json::Value> {
    Json(serde_json::json!({}))
}

#[derive(utoipa::OpenApi)]
#[openapi(
    paths(create, get_one, list, update, delete_one),
    components(schemas(Field, RegisterField))
)]
/// API documentation for field endpoints.
pub struct ApiDoc;

async fn create_event(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(i): Json<RegisterFieldEvent>,
) -> std::result::Result<Json<FieldEvent>, axum::http::StatusCode> {
    match s.event_store.record(id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(aum_contracts::ContractError::Conflict(_)) => Err(axum::http::StatusCode::CONFLICT),
        Err(aum_contracts::ContractError::Internal(_)) => {
            Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}
async fn list_events(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Vec<FieldEvent>>, axum::http::StatusCode> {
    s.event_store
        .list(id)
        .await
        .map(Json)
        .map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)
}
