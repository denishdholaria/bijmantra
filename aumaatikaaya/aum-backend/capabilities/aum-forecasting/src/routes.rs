use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use uuid::Uuid;

use crate::AppState;
use crate::Forecast;
use crate::RegisterForecast;

#[derive(serde::Deserialize)]
struct PaginationParams {
    limit: Option<usize>,
    offset: Option<usize>,
}

/// Returns REST API routes for forecasting entities.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/forecasts", post(create).get(list))
        .route(
            "/forecasts/{id}",
            get(get_one).put(update).delete(delete_one),
        )
        // Frontend-facing alias
        .route("/weather/forecasts", post(create).get(list))
        .route(
            "/weather/forecasts/{id}",
            get(get_one).put(update).delete(delete_one),
        )
        .with_state(state)
}
#[utoipa::path(post, path = "/forecasts", request_body = RegisterForecast, responses((status = 200, body = Forecast)))]
async fn create(
    State(s): State<AppState>,
    Json(i): Json<RegisterForecast>,
) -> std::result::Result<Json<Forecast>, axum::http::StatusCode> {
    match s.store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/forecasts/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = Forecast), (status = 404)))]
async fn get_one(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Forecast>, axum::http::StatusCode> {
    match s.store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/forecasts", responses((status = 200, body = Vec<Forecast>)))]
async fn list(
    State(s): State<AppState>,
    axum::extract::Query(p): axum::extract::Query<PaginationParams>,
) -> std::result::Result<Json<Vec<Forecast>>, axum::http::StatusCode> {
    let limit = p.limit.unwrap_or(50).min(200);
    let offset = p.offset.unwrap_or(0);
    match s.store.list_paginated(limit, offset).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(put, path = "/forecasts/{id}", params(("id" = Uuid, Path)), request_body = RegisterForecast, responses((status = 200, body = Forecast), (status = 404)))]
async fn update(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(i): Json<RegisterForecast>,
) -> std::result::Result<Json<Forecast>, axum::http::StatusCode> {
    match s.store.update(id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(delete, path = "/forecasts/{id}", params(("id" = Uuid, Path)), responses((status = 204), (status = 404)))]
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
    components(schemas(Forecast, RegisterForecast))
)]
/// API documentation for forecasting endpoints.
pub struct ApiDoc;
