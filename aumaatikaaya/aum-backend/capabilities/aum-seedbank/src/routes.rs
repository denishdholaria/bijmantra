use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use uuid::Uuid;

use crate::AppState;
use crate::Exchange;
use crate::InventoryItem;
use crate::RegisterExchange;
use crate::RegisterInventory;
use crate::RegisterVault;
use crate::{Vault, VaultRegistration};
use aum_contracts::ContractError;
use aum_gateway::{AuthenticatedUser, HttpError};
use axum::http::StatusCode;

/// Returns REST API routes for seed bank entities.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/seed-bank/vaults", get(list_vaults).post(create_vault))
        .route("/seed-bank/vaults/", get(list_vaults).post(create_vault))
        .route("/seed-bank/vaults/{id}", get(get_vault))
        .route(
            "/seed-bank/exchanges",
            get(list_exchanges).post(create_exchange),
        )
        .route(
            "/seed-bank/exchanges/",
            get(list_exchanges).post(create_exchange),
        )
        .route(
            "/seed-bank/inventory",
            get(list_inventory).post(create_inventory),
        )
        .route(
            "/seed-bank/inventory/",
            get(list_inventory).post(create_inventory),
        )
        .route("/seed-bank/stats", get(stats))
        .with_state(state)
}

fn tenant_id(user: &aum_gateway::AuthenticatedUser) -> Result<Uuid, axum::http::StatusCode> {
    user.tenant_id.ok_or(axum::http::StatusCode::FORBIDDEN)
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct VaultInput {
    name: String,
    location: Option<String>,
    capacity: Option<i32>,
    request_id: Option<Uuid>,
    reason: Option<String>,
}

fn vault_error(error: ContractError) -> HttpError {
    let (status, message) = match error {
        ContractError::Invalid(message) => (StatusCode::BAD_REQUEST, message),
        ContractError::Conflict(message) => (StatusCode::CONFLICT, message),
        ContractError::NotFound => return StatusCode::NOT_FOUND.into(),
        ContractError::Internal(_) => return StatusCode::INTERNAL_SERVER_ERROR.into(),
    };
    HttpError::new((status, Json(serde_json::json!({"message":message}))))
}

async fn create_vault(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Json(input): Json<VaultInput>,
) -> Result<Json<Vault>, HttpError> {
    let tenant = crate::lot_movement::authorized(&user, "seedbank:movement:write")?;
    // Legacy callers may supply a bare name. Keyed requests must identify
    // the site and why this storage position was created.
    if input.request_id.is_some() && (input.location.is_none() || input.reason.is_none()) {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    let vault = RegisterVault {
        name: input.name,
        location: input.location,
        capacity: input.capacity,
    };
    let registration = VaultRegistration {
        request_id: input.request_id.unwrap_or_else(Uuid::now_v7),
        reason: input.reason,
        issuer: user.issuer,
        subject: user.subject,
    };
    s.store
        .register_attributed_vault(tenant, vault, registration)
        .await
        .map(Json)
        .map_err(vault_error)
}

fn visible_vault(user: &AuthenticatedUser, mut vault: Vault) -> Vault {
    if !user
        .permissions
        .iter()
        .any(|p| p == "seedbank:movement:read")
    {
        vault.registration = None;
    }
    vault
}

async fn list_vaults(
    State(s): State<AppState>,
    user: AuthenticatedUser,
) -> Result<Json<Vec<Vault>>, HttpError> {
    let vaults = s
        .store
        .list_vaults(tenant_id(&user)?)
        .await
        .map_err(vault_error)?;
    Ok(Json(
        vaults
            .into_iter()
            .map(|v| visible_vault(&user, v))
            .collect(),
    ))
}

async fn get_vault(
    State(s): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Vault>, HttpError> {
    let vault = s
        .store
        .get_vault(tenant_id(&user)?, id)
        .await
        .map_err(vault_error)?;
    Ok(Json(visible_vault(&user, vault)))
}

async fn create_exchange(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterExchange>,
) -> std::result::Result<Json<Exchange>, axum::http::StatusCode> {
    let tid = tenant_id(&user)?;
    s.store
        .register_exchange(tid, i)
        .await
        .map(Json)
        .map_err(|_| axum::http::StatusCode::BAD_REQUEST)
}
async fn list_exchanges(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> std::result::Result<Json<Vec<Exchange>>, axum::http::StatusCode> {
    let tid = tenant_id(&user)?;
    Ok(Json(s.store.list_exchanges(tid).await.unwrap_or_default()))
}
async fn create_inventory(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
    Json(i): Json<RegisterInventory>,
) -> std::result::Result<Json<InventoryItem>, axum::http::StatusCode> {
    let tid = tenant_id(&user)?;
    s.store
        .register_inventory(tid, i)
        .await
        .map(Json)
        .map_err(|_| axum::http::StatusCode::BAD_REQUEST)
}
async fn list_inventory(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> std::result::Result<Json<Vec<InventoryItem>>, axum::http::StatusCode> {
    let tid = tenant_id(&user)?;
    Ok(Json(s.store.list_inventory(tid).await.unwrap_or_default()))
}
async fn stats(
    State(s): State<AppState>,
    user: aum_gateway::AuthenticatedUser,
) -> std::result::Result<Json<serde_json::Value>, axum::http::StatusCode> {
    let tid = tenant_id(&user)?;
    s.store
        .stats(tid)
        .await
        .map(Json)
        .map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)
}
