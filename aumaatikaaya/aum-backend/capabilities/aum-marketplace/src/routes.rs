use axum::extract::{Path, State};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use uuid::Uuid;

use crate::AppState;
use crate::Order;
use crate::RegisterOrder;

/// Returns REST API routes for marketplace entities.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/orders", post(create).get(list))
        .route("/orders/{id}", get(get_one))
        .route("/orders/{id}/status", put(update_status))
        .route("/orders/{id}/cancel", post(cancel))
        .route("/orders/{id}/refund", post(refund))
        .with_state(state)
}
#[utoipa::path(post, path = "/orders", request_body = RegisterOrder, responses((status = 200, body = Order), (status = 404)))]
async fn create(
    State(s): State<AppState>,
    Json(i): Json<RegisterOrder>,
) -> std::result::Result<Json<Order>, axum::http::StatusCode> {
    match s.store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/orders/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = Order), (status = 404)))]
async fn get_one(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Order>, axum::http::StatusCode> {
    match s.store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/orders", responses((status = 200, body = Vec<Order>)))]
async fn list(
    State(s): State<AppState>,
) -> std::result::Result<Json<Vec<Order>>, axum::http::StatusCode> {
    match s.store.list().await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(put, path = "/orders/{id}/status", params(("id" = Uuid, Path)), responses((status = 200, body = Order), (status = 404)))]
async fn update_status(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(b): Json<serde_json::Value>,
) -> std::result::Result<Json<Order>, axum::http::StatusCode> {
    let status = b
        .get("status")
        .and_then(|v| v.as_str())
        .unwrap_or("pending")
        .to_string();
    match s.store.update_status(id, status).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(post, path = "/orders/{id}/cancel", params(("id" = Uuid, Path)), responses((status = 200, body = Order), (status = 404)))]
async fn cancel(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Order>, axum::http::StatusCode> {
    match s.store.cancel(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(post, path = "/orders/{id}/refund", params(("id" = Uuid, Path)), responses((status = 200, body = Order), (status = 404)))]
async fn refund(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Order>, axum::http::StatusCode> {
    match s.store.refund(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}

#[derive(utoipa::OpenApi)]
#[openapi(paths(create, list, get_one, update_status, cancel, refund))]
/// API documentation for marketplace endpoints.
pub struct ApiDoc;
