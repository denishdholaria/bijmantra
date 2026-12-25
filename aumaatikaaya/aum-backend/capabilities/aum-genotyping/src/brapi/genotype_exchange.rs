use aum_contracts::{ContractError, brapi::metadata};
use aum_gateway::{AuthenticatedUser, HttpError};
use axum::Json;
use axum::extract::{Path, Query, State, rejection::QueryRejection};
use axum::http::StatusCode;
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use super::reference_catalog::{error, limits, requested_id};
use crate::{
    AppState, PgGenotypeExchange,
    genotype_exchange::access,
    pg::{AxisPage, MatrixFilter, RecordFilter},
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct VariantSetQuery {
    variant_set_db_id: Option<Uuid>,
    reference_set_db_id: Option<Uuid>,
    page: Option<usize>,
    page_size: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct MatrixQuery {
    variant_set_db_id: Uuid,
    variant_db_id: Option<Uuid>,
    call_set_db_id: Option<Uuid>,
    #[serde(rename = "dimensionCallSetPage")]
    call_set_page: Option<usize>,
    #[serde(rename = "dimensionCallSetPageSize")]
    call_set_size: Option<usize>,
    #[serde(rename = "dimensionVariantPage")]
    variant_page: Option<usize>,
    #[serde(rename = "dimensionVariantPageSize")]
    variant_size: Option<usize>,
    preview: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct RecordsQuery {
    variant_set_db_id: Option<Uuid>,
    variant_db_id: Option<Uuid>,
    call_set_db_id: Option<Uuid>,
    sample_db_id: Option<Uuid>,
    reference_db_id: Option<Uuid>,
    reference_set_db_id: Option<Uuid>,
    page: Option<usize>,
    page_size: Option<usize>,
}

#[derive(Clone, Copy)]
enum RecordKind {
    Variant,
    CallSet,
    Call,
}

async fn records(
    store: &PgGenotypeExchange,
    tenant: Uuid,
    kind: RecordKind,
    filter: RecordFilter,
    size: usize,
    offset: i64,
) -> Result<(usize, Vec<Value>), HttpError> {
    match kind {
        RecordKind::Variant => store.variants(tenant, filter, size as i64, offset).await,
        RecordKind::CallSet => store.call_sets(tenant, filter, size as i64, offset).await,
        RecordKind::Call => store.calls(tenant, filter, size as i64, offset).await,
    }
    .map_err(storage)
}

async fn list_records(
    state: AppState,
    user: AuthenticatedUser,
    kind: RecordKind,
    query: Result<Query<RecordsQuery>, QueryRejection>,
) -> Result<Json<Value>, HttpError> {
    let (tenant, store) = reader(&state, &user)?;
    let Query(query) =
        query.map_err(|_| error(StatusCode::BAD_REQUEST, "Invalid genotype filter or page"))?;
    let reference = query.reference_db_id.is_some() || query.reference_set_db_id.is_some();
    let supported = match kind {
        RecordKind::Variant => query.sample_db_id.is_none() && query.call_set_db_id.is_none(),
        RecordKind::CallSet => !reference && query.variant_db_id.is_none(),
        RecordKind::Call => !reference && query.sample_db_id.is_none(),
    };
    if !supported {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "Filter unavailable for this resource",
        ));
    }
    let (page, size, offset) = limits(query.page, query.page_size)?;
    let filter = RecordFilter {
        dataset: query.variant_set_db_id,
        variant: query.variant_db_id,
        call_set: query.call_set_db_id,
        sample: query.sample_db_id,
        reference: query.reference_db_id,
        reference_set: query.reference_set_db_id,
    };
    let (total, data) = records(store, tenant, kind, filter, size, offset).await?;
    Ok(Json(
        json!({"metadata":metadata(total,page,size),"result":{"data":data}}),
    ))
}

async fn record_detail(
    state: AppState,
    user: AuthenticatedUser,
    kind: RecordKind,
    filter: RecordFilter,
) -> Result<Json<Value>, HttpError> {
    let (tenant, store) = reader(&state, &user)?;
    let (_, data) = records(store, tenant, kind, filter, 1, 0).await?;
    let row = data
        .into_iter()
        .next()
        .ok_or_else(|| storage(ContractError::NotFound))?;
    Ok(Json(json!({"metadata":metadata(1,0,1),"result":row})))
}

pub(super) async fn list_variants(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    query: Result<Query<RecordsQuery>, QueryRejection>,
) -> Result<Json<Value>, HttpError> {
    list_records(state, user, RecordKind::Variant, query).await
}

pub(super) async fn variant(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<String>,
) -> Result<Json<Value>, HttpError> {
    record_detail(
        state,
        user,
        RecordKind::Variant,
        RecordFilter {
            variant: Some(requested_id(&id)?),
            ..Default::default()
        },
    )
    .await
}

pub(super) async fn list_call_sets(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    query: Result<Query<RecordsQuery>, QueryRejection>,
) -> Result<Json<Value>, HttpError> {
    list_records(state, user, RecordKind::CallSet, query).await
}

pub(super) async fn call_set(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<String>,
) -> Result<Json<Value>, HttpError> {
    record_detail(
        state,
        user,
        RecordKind::CallSet,
        RecordFilter {
            call_set: Some(requested_id(&id)?),
            ..Default::default()
        },
    )
    .await
}

pub(super) async fn list_calls(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    query: Result<Query<RecordsQuery>, QueryRejection>,
) -> Result<Json<Value>, HttpError> {
    list_records(state, user, RecordKind::Call, query).await
}

fn reader<'a>(
    state: &'a AppState,
    user: &AuthenticatedUser,
) -> Result<(Uuid, &'a PgGenotypeExchange), HttpError> {
    access(state, user, "genotyping.read")
        .map_err(|status| error(status, "Genotyping read access is required"))
}

fn storage(error_value: ContractError) -> HttpError {
    match error_value {
        ContractError::NotFound => error(StatusCode::NOT_FOUND, "Genotype dataset unavailable"),
        _ => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Genotype exchange failed",
        ),
    }
}

pub(super) async fn list_sets(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    query: Result<Query<VariantSetQuery>, QueryRejection>,
) -> Result<Json<Value>, HttpError> {
    let (tenant, store) = reader(&state, &user)?;
    let Query(query) = query.map_err(|_| {
        error(
            StatusCode::BAD_REQUEST,
            "Invalid variant set filter or page",
        )
    })?;
    let (page, size, offset) = limits(query.page, query.page_size)?;
    let (total, rows) = store
        .variant_sets(
            tenant,
            query.variant_set_db_id,
            query.reference_set_db_id,
            size as i64,
            offset,
        )
        .await
        .map_err(storage)?;
    Ok(Json(
        json!({"metadata":metadata(total,page,size),"result":{"data":rows}}),
    ))
}

pub(super) async fn get_set(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(id): Path<String>,
) -> Result<Json<Value>, HttpError> {
    let (tenant, store) = reader(&state, &user)?;
    let (_, rows) = store
        .variant_sets(tenant, Some(requested_id(&id)?), None, 1, 0)
        .await
        .map_err(storage)?;
    let row = rows
        .into_iter()
        .next()
        .ok_or_else(|| storage(ContractError::NotFound))?;
    Ok(Json(json!({"metadata":metadata(1,0,1),"result":row})))
}

fn axis(page: Option<usize>, size: Option<usize>) -> Result<AxisPage, HttpError> {
    let page = page.unwrap_or(0);
    let size = size.unwrap_or(25).clamp(1, 100);
    let offset = page
        .checked_mul(size)
        .and_then(|offset| i64::try_from(offset).ok())
        .ok_or_else(|| error(StatusCode::BAD_REQUEST, "Matrix axis page is out of range"))?;
    Ok(AxisPage { page, size, offset })
}

pub(super) async fn matrix(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    query: Result<Query<MatrixQuery>, QueryRejection>,
) -> Result<Json<Value>, HttpError> {
    let (tenant, store) = reader(&state, &user)?;
    let Query(query) = query.map_err(|_| {
        error(
            StatusCode::BAD_REQUEST,
            "Choose a variant set and valid matrix filters",
        )
    })?;
    let filters = MatrixFilter {
        dataset: query.variant_set_db_id,
        variant: query.variant_db_id,
        call_set: query.call_set_db_id,
        variants: axis(query.variant_page, query.variant_size)?,
        call_sets: axis(query.call_set_page, query.call_set_size)?,
        preview: query.preview.unwrap_or(false),
    };
    let result = store.matrix(tenant, filters).await.map_err(storage)?;
    Ok(Json(
        json!({"metadata":{"status":[],"datafiles":[]},"result":result}),
    ))
}
