use aum_contracts::{ContractError, brapi::metadata};
use aum_gateway::{AuthenticatedUser, HttpError};
use axum::Json;
use axum::extract::{Path, Query, State, rejection::QueryRejection};
use axum::http::StatusCode;
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use super::reference_catalog::{access, detail, error, limits, requested_id, storage_error};
use crate::{
    AppState,
    mapped_coordinates::{MapFilter, MapKind, MarkerFilter},
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct MapsQuery {
    map_db_id: Option<Uuid>,
    #[serde(rename = "mapPUI")]
    map_pui: Option<String>,
    #[serde(rename = "type")]
    kind: Option<MapKind>,
    common_crop_name: Option<String>,
    scientific_name: Option<String>,
    page: Option<usize>,
    page_size: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct GroupQuery {
    page: Option<usize>,
    page_size: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct MarkerQuery {
    map_db_id: Option<Uuid>,
    variant_db_id: Option<Uuid>,
    linkage_group_name: Option<String>,
    min_position: Option<i32>,
    max_position: Option<i32>,
    page: Option<usize>,
    page_size: Option<usize>,
}

pub(super) async fn list_maps(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    query: Result<Query<MapsQuery>, QueryRejection>,
) -> Result<Json<Value>, HttpError> {
    let (tenant, store) = access(&state, &user)?;
    let Query(query) =
        query.map_err(|_| error(StatusCode::BAD_REQUEST, "Invalid map filter or page"))?;
    crate::validate_assembly_pui(query.map_pui.as_deref()).map_err(storage_error)?;
    let (page, size, offset) = limits(query.page, query.page_size)?;
    let filter = MapFilter {
        id: query.map_db_id,
        pui: query.map_pui,
        kind: query.kind,
        crop: query.common_crop_name,
        species: query.scientific_name,
    };
    let (total, data) = store
        .mapped_catalog_page(tenant, filter, size as i64, offset)
        .await
        .map_err(storage_error)?;
    Ok(Json(
        json!({"metadata":metadata(total,page,size),"result":{"data":data}}),
    ))
}

pub(super) async fn map(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<String>,
) -> Result<Json<Value>, HttpError> {
    let (tenant, store) = access(&state, &user)?;
    let filter = MapFilter {
        id: Some(requested_id(&id)?),
        ..Default::default()
    };
    let (_, data) = store
        .mapped_catalog_page(tenant, filter, 1, 0)
        .await
        .map_err(storage_error)?;
    detail(data)
}

pub(super) async fn linkage_groups(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<String>,
    query: Result<Query<GroupQuery>, QueryRejection>,
) -> Result<Json<Value>, HttpError> {
    let (tenant, store) = access(&state, &user)?;
    let Query(query) =
        query.map_err(|_| error(StatusCode::BAD_REQUEST, "Invalid linkage group page"))?;
    let (page, size, offset) = limits(query.page, query.page_size)?;
    let (total, data) = store
        .mapped_linkage_groups(tenant, requested_id(&id)?, size as i64, offset)
        .await
        .map_err(storage_error)?;
    Ok(Json(
        json!({"metadata":metadata(total,page,size),"result":{"data":data}}),
    ))
}

pub(super) async fn markers(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    query: Result<Query<MarkerQuery>, QueryRejection>,
) -> Result<Json<Value>, HttpError> {
    let (tenant, store) = access(&state, &user)?;
    let Query(query) = query.map_err(|_| {
        error(
            StatusCode::BAD_REQUEST,
            "Invalid marker position filter or page",
        )
    })?;
    if query.min_position.is_some_and(|value| value < 0)
        || query.max_position.is_some_and(|value| value < 0)
        || query
            .min_position
            .zip(query.max_position)
            .is_some_and(|(min, max)| min > max)
    {
        return Err(storage_error(ContractError::Invalid(
            "Marker bounds must be nonnegative and ordered".into(),
        )));
    }
    let (page, size, offset) = limits(query.page, query.page_size)?;
    let filter = MarkerFilter {
        map: query.map_db_id,
        variant: query.variant_db_id,
        group: query.linkage_group_name,
        min: query.min_position,
        max: query.max_position,
    };
    let (total, data) = store
        .mapped_markers(tenant, filter, size as i64, offset)
        .await
        .map_err(storage_error)?;
    Ok(Json(
        json!({"metadata":metadata(total,page,size),"result":{"data":data}}),
    ))
}
