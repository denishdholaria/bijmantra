use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use uuid::Uuid;

use crate::AppState;
use crate::DataConsent;
use crate::DataPackage;
use crate::Record;
use crate::RegisterConsent;
use crate::RegisterRecord;

/// Returns REST API routes for data entities.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/records", post(create).get(list))
        .route("/records/{id}", get(get_one))
        .route("/data/consents", post(grant_consent).get(list_consents))
        .route("/data/export", get(export_data))
        .route("/data/import", post(import_data))
        .with_state(state)
}
#[utoipa::path(post, path = "/records", request_body = RegisterRecord, responses((status = 200, body = Record), (status = 404)))]
async fn create(
    State(s): State<AppState>,
    Json(i): Json<RegisterRecord>,
) -> std::result::Result<Json<Record>, axum::http::StatusCode> {
    match s.store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/records/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = Record), (status = 404)))]
async fn get_one(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<Record>, axum::http::StatusCode> {
    match s.store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/records", responses((status = 200, body = Vec<Record>)))]
async fn list(
    State(s): State<AppState>,
) -> std::result::Result<Json<Vec<Record>>, axum::http::StatusCode> {
    match s.store.list().await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

async fn grant_consent(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterConsent>,
) -> std::result::Result<Json<DataConsent>, axum::http::StatusCode> {
    let tenant_id = user.tenant_id.ok_or(axum::http::StatusCode::FORBIDDEN)?;
    match s.consents.grant(tenant_id, i).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::Invalid(_)) => Err(axum::http::StatusCode::BAD_REQUEST),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
async fn list_consents(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> std::result::Result<Json<Vec<DataConsent>>, axum::http::StatusCode> {
    let tenant_id = user.tenant_id.ok_or(axum::http::StatusCode::FORBIDDEN)?;
    s.consents
        .list(tenant_id)
        .await
        .map(Json)
        .map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)
}
async fn export_data(
    State(s): State<AppState>,
) -> std::result::Result<Json<DataPackage>, axum::http::StatusCode> {
    let records = s
        .store
        .list()
        .await
        .map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)?;
    let exported_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)?
        .as_secs();
    Ok(Json(DataPackage {
        records,
        exported_at,
    }))
}
async fn import_data(
    State(s): State<AppState>,
    Json(pkg): Json<DataPackage>,
) -> std::result::Result<Json<usize>, axum::http::StatusCode> {
    let mut count = 0usize;
    for r in pkg.records {
        match s.store.register(RegisterRecord { name: r.name }).await {
            Ok(_) => count += 1,
            Err(aum_contracts::ContractError::Invalid(_)) => {
                return Err(axum::http::StatusCode::BAD_REQUEST);
            }
            Err(_) => return Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
        }
    }
    Ok(Json(count))
}

#[derive(utoipa::OpenApi)]
#[openapi(paths(create, list, get_one))]
/// API documentation for data endpoints.
pub struct ApiDoc;
