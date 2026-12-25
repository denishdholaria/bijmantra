use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use uuid::Uuid;

use crate::AppState;
use crate::BackupMetadata;
use crate::DataDictionaryField;
use crate::RegisterUser;
use crate::SystemSetting;
use crate::User;
use crate::Workflow;
use crate::inbox;

/// Returns REST routes for admin entities.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/users", post(create).get(list))
        .route("/users/{id}", get(get_one))
        .route(
            "/system-settings",
            get(admin_settings).post(admin_settings_create),
        )
        .route(
            "/notifications",
            get(inbox::list).post(inbox::create).patch(inbox::update),
        )
        .route("/platform/capabilities/me", get(access_context))
        .route(
            "/workflows",
            get(admin_workflows).post(admin_workflows_create),
        )
        .route("/backup", get(admin_backup).post(admin_backup_create))
        .route(
            "/data-dictionary/fields",
            get(admin_data_dictionary).post(admin_data_dictionary_create),
        )
        .with_state(state)
}
#[utoipa::path(post, path = "/users", request_body = RegisterUser, responses((status = 200, body = User), (status = 404)))]
async fn create(
    State(s): State<AppState>,
    Json(i): Json<RegisterUser>,
) -> std::result::Result<Json<User>, axum::http::StatusCode> {
    match s.store.register(i).await {
        Ok(x) => Ok(Json(x)),
        Err(_) => Err(axum::http::StatusCode::BAD_REQUEST),
    }
}
#[utoipa::path(get, path = "/users/{id}", params(("id" = Uuid, Path)), responses((status = 200, body = User), (status = 404)))]
async fn get_one(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<User>, axum::http::StatusCode> {
    match s.store.get(id).await {
        Ok(x) => Ok(Json(x)),
        Err(aum_contracts::ContractError::NotFound) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
#[utoipa::path(get, path = "/users", responses((status = 200, body = Vec<User>)))]
async fn list(
    State(s): State<AppState>,
) -> std::result::Result<Json<Vec<User>>, axum::http::StatusCode> {
    match s.store.list().await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}

#[derive(serde::Deserialize, utoipa::ToSchema)]
/// Permission check request.
pub struct PermissionCheckRequest {
    /// Permission name.
    pub permission: String,
}
#[derive(serde::Serialize, utoipa::ToSchema)]
/// Permission check response.
pub struct PermissionCheckResponse {
    /// Whether allowed.
    pub allowed: bool,
}

/// Returns permission routes.
pub fn permission_routes() -> Router {
    Router::new().route("/admin/permissions/check", post(check_permission))
}
#[utoipa::path(post, path = "/admin/permissions/check", request_body = PermissionCheckRequest, responses((status = 200, body = PermissionCheckResponse)))]
async fn check_permission(
    Json(req): Json<PermissionCheckRequest>,
) -> Json<PermissionCheckResponse> {
    let allowed = !req.permission.is_empty();
    Json(PermissionCheckResponse { allowed })
}

async fn admin_settings(State(s): State<AppState>) -> Json<Vec<SystemSetting>> {
    Json(s.system_settings.list().await.unwrap_or_default())
}
async fn admin_settings_create(
    State(s): State<AppState>,
    Json(p): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    let key = p
        .get("key")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let value = p
        .get("value")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    match s.system_settings.set(key, value).await {
        Ok(x) => Json(serde_json::to_value(x).unwrap_or_default()),
        Err(_) => Json(serde_json::json!({})),
    }
}
async fn admin_workflows(State(s): State<AppState>) -> Json<Vec<Workflow>> {
    Json(s.workflows.list().await.unwrap_or_default())
}
async fn admin_workflows_create(
    State(s): State<AppState>,
    Json(p): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    let name = p
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let status = p
        .get("status")
        .and_then(|v| v.as_str())
        .unwrap_or("draft")
        .to_string();
    match s.workflows.create(name, status).await {
        Ok(x) => Json(serde_json::to_value(x).unwrap_or_default()),
        Err(_) => Json(serde_json::json!({})),
    }
}
async fn admin_backup(State(s): State<AppState>) -> Json<Vec<BackupMetadata>> {
    Json(s.backups.list().await.unwrap_or_default())
}
async fn admin_backup_create(
    State(s): State<AppState>,
    Json(p): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    let filename = p
        .get("filename")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let size_bytes = p.get("size_bytes").and_then(|v| v.as_i64()).unwrap_or(0);
    let status = p
        .get("status")
        .and_then(|v| v.as_str())
        .unwrap_or("completed")
        .to_string();
    match s.backups.create(filename, size_bytes, status).await {
        Ok(x) => Json(serde_json::to_value(x).unwrap_or_default()),
        Err(_) => Json(serde_json::json!({})),
    }
}
async fn admin_data_dictionary(State(s): State<AppState>) -> Json<Vec<DataDictionaryField>> {
    Json(s.data_dictionary.list().await.unwrap_or_default())
}
async fn admin_data_dictionary_create(
    State(s): State<AppState>,
    Json(p): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    let table_name = p
        .get("table_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let column_name = p
        .get("column_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let data_type = p
        .get("data_type")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let description = p
        .get("description")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    match s
        .data_dictionary
        .create(table_name, column_name, data_type, description)
        .await
    {
        Ok(x) => Json(serde_json::to_value(x).unwrap_or_default()),
        Err(_) => Json(serde_json::json!({})),
    }
}

#[derive(utoipa::OpenApi)]
#[openapi(
    paths(create, get_one, list, check_permission),
    components(schemas(User, RegisterUser, PermissionCheckRequest, PermissionCheckResponse))
)]
/// OpenAPI documentation for admin routes.
pub struct ApiDoc;

// Installation and data-scope grants have no backing registry in this runtime.
// Never manufacture them from the user's action permissions.
async fn access_context(
    m: Option<axum::Extension<crate::ResolvedMembership>>,
) -> Result<Json<serde_json::Value>, axum::http::StatusCode> {
    let axum::Extension(m) = m.ok_or(axum::http::StatusCode::FORBIDDEN)?;
    let roles = if m.is_admin { vec!["admin"] } else { vec![] };
    Ok(Json(serde_json::json!({
        "user_id":m.user_id,"organization_id":m.organization_id,
        "current_organization":{"id":m.organization_id},"granted_permissions":m.permissions,
        "roles":roles,"installed_capability_ids":[],"enabled_capability_ids":[],
        "data_scopes":[],"capability_decisions":[]
    })))
}
