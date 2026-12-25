use aum_contracts::{ContractError, brapi::metadata};
use aum_gateway::{AuthenticatedUser, HttpError};
use axum::Json;
use axum::extract::{Path, Query, State, rejection::QueryRejection};
use axum::http::StatusCode;
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{AppState, PgReferenceCatalog, pg::ReferenceFilter};

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct SetFilters {
    reference_set_db_id: Option<Uuid>,
    #[serde(rename = "assemblyPUI")]
    assembly_pui: Option<String>,
    page: Option<usize>,
    page_size: Option<usize>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct ReferenceFilters {
    reference_db_id: Option<Uuid>,
    reference_set_db_id: Option<Uuid>,
    min_length: Option<i64>,
    max_length: Option<i64>,
    page: Option<usize>,
    page_size: Option<usize>,
}

pub(super) fn access<'a>(
    state: &'a AppState,
    user: &AuthenticatedUser,
) -> Result<(Uuid, &'a PgReferenceCatalog), HttpError> {
    let tenant = user
        .tenant_id
        .filter(|_| user.permissions.iter().any(|p| p == "genotyping.read"))
        .ok_or_else(|| {
            error(
                StatusCode::FORBIDDEN,
                "An active organization with Genotyping read access is required",
            )
        })?;
    let store = state.reference_catalog.as_deref().ok_or_else(|| {
        error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Reference exchange requires PostgreSQL",
        )
    })?;
    Ok((tenant, store))
}

pub(super) fn error(code: StatusCode, message: &str) -> HttpError {
    HttpError::new((
        code,
        Json(json!({
            "metadata":{"status":[{"messageType":"ERROR","message":message}],"datafiles":[]},
            "result":null
        })),
    ))
}

pub(super) fn storage_error(problem: ContractError) -> HttpError {
    match problem {
        ContractError::Invalid(message) => error(StatusCode::BAD_REQUEST, &message),
        ContractError::NotFound => error(
            StatusCode::NOT_FOUND,
            "Reference catalog record unavailable",
        ),
        _ => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Reference catalog operation failed",
        ),
    }
}

pub(super) fn limits(
    page: Option<usize>,
    page_size: Option<usize>,
) -> Result<(usize, usize, i64), HttpError> {
    let page = page.unwrap_or(0);
    let size = page_size.unwrap_or(100).clamp(1, 1000);
    let offset = page
        .checked_mul(size)
        .and_then(|offset| i64::try_from(offset).ok())
        .ok_or_else(|| {
            error(
                StatusCode::BAD_REQUEST,
                "Reference catalog page is out of range",
            )
        })?;
    Ok((page, size, offset))
}

pub(super) async fn list_sets(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    query: Result<Query<SetFilters>, QueryRejection>,
) -> Result<Json<Value>, HttpError> {
    let (tenant, store) = access(&state, &user)?;
    let Query(filters) = query.map_err(|_| {
        error(
            StatusCode::BAD_REQUEST,
            "Invalid reference set filter or page",
        )
    })?;
    crate::validate_assembly_pui(filters.assembly_pui.as_deref()).map_err(storage_error)?;
    let (page, size, offset) = limits(filters.page, filters.page_size)?;
    let (total, rows) = store
        .sets(
            tenant,
            filters.reference_set_db_id,
            filters.assembly_pui.as_deref(),
            size as i64,
            offset,
        )
        .await
        .map_err(storage_error)?;
    Ok(Json(
        json!({"metadata":metadata(total,page,size),"result":{"data":rows}}),
    ))
}

pub(super) async fn list_references(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    query: Result<Query<ReferenceFilters>, QueryRejection>,
) -> Result<Json<Value>, HttpError> {
    let (tenant, store) = access(&state, &user)?;
    let Query(filters) =
        query.map_err(|_| error(StatusCode::BAD_REQUEST, "Invalid reference filter or page"))?;
    if filters.min_length.is_some_and(|value| value < 0)
        || filters.max_length.is_some_and(|value| value < 0)
        || filters
            .min_length
            .zip(filters.max_length)
            .is_some_and(|(min, max)| min > max)
    {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "Reference length bounds must be nonnegative and ordered",
        ));
    }
    let (page, size, offset) = limits(filters.page, filters.page_size)?;
    let filter = ReferenceFilter {
        id: filters.reference_db_id,
        set_id: filters.reference_set_db_id,
        min_length: filters.min_length,
        max_length: filters.max_length,
    };
    let (total, rows) = store
        .references(tenant, filter, size as i64, offset)
        .await
        .map_err(storage_error)?;
    Ok(Json(
        json!({"metadata":metadata(total,page,size),"result":{"data":rows}}),
    ))
}

pub(super) fn requested_id(id: &str) -> Result<Uuid, HttpError> {
    Uuid::parse_str(id).map_err(|_| {
        error(
            StatusCode::BAD_REQUEST,
            "Invalid reference catalog identifier",
        )
    })
}

pub(super) fn detail(rows: Vec<Value>) -> Result<Json<Value>, HttpError> {
    let row = rows
        .into_iter()
        .next()
        .ok_or_else(|| storage_error(ContractError::NotFound))?;
    Ok(Json(json!({"metadata":metadata(1,0,1),"result":row})))
}

pub(super) async fn reference_set(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<String>,
) -> Result<Json<Value>, HttpError> {
    let (tenant, store) = access(&state, &user)?;
    let (_, rows) = store
        .sets(tenant, Some(requested_id(&id)?), None, 1, 0)
        .await
        .map_err(storage_error)?;
    detail(rows)
}

pub(super) async fn reference(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<String>,
) -> Result<Json<Value>, HttpError> {
    let (tenant, store) = access(&state, &user)?;
    let filters = ReferenceFilter {
        id: Some(requested_id(&id)?),
        ..Default::default()
    };
    let (_, rows) = store
        .references(tenant, filters, 1, 0)
        .await
        .map_err(storage_error)?;
    detail(rows)
}
