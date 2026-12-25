use std::sync::Arc;

use aum_contracts::{
    SEED_LOT_READ_RECEIPT_HEADER, SeedLotBalanceReader, SeedLotReadAudit, SeedLotReadSurface,
    VerifiedSeedLotBalance, VerifiedSeedLotBalances,
    brapi::{Metadata, metadata},
};
use aum_gateway::{AuthenticatedUser, HttpError};
use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Extension, Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json, value::RawValue};
use uuid::Uuid;

use super::{accession_read_tenant, germplasm_read_error};
use crate::AppState;
use crate::pg::{SeedLotCatalogFilter, SeedLotIdentity};

const LIST: &str = "/brapi/v2/seedlots";
const DETAIL: &str = "/brapi/v2/seedlots/{seedLotDbId}";

/// Verified PostgreSQL seed lot identity reads.
pub const SEED_LOT_READS: &[&str] = &[LIST, DETAIL];

pub(super) fn routes(balances: Option<Arc<dyn SeedLotBalanceReader>>) -> Router<AppState> {
    Router::new()
        .route(LIST, get(list))
        .route(DETAIL, get(detail))
        .layer(Extension(balances))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Filters {
    seed_lot_db_id: Option<Uuid>,
    germplasm_db_id: Option<Uuid>,
    germplasm_name: Option<String>,
    page: Option<usize>,
    page_size: Option<usize>,
}

#[derive(Serialize)]
struct LotResponse<T> {
    metadata: Metadata,
    result: T,
}

#[derive(Serialize)]
struct LotPage {
    data: Vec<LotProjection>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LotProjection {
    seed_lot_db_id: Uuid,
    seed_lot_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    content_mixture: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    amount: Option<Box<RawValue>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    units: Option<String>,
}

fn project(
    lot: SeedLotIdentity,
    balance: Option<VerifiedSeedLotBalance>,
) -> Result<LotProjection, HttpError> {
    let (amount, units) = match balance {
        Some(balance) => (
            Some(RawValue::from_string(balance.quantity).map_err(|_| {
                error(StatusCode::INTERNAL_SERVER_ERROR, "Invalid ledger quantity")
            })?),
            Some(balance.unit),
        ),
        None => (None, None),
    };
    Ok(LotProjection {
        seed_lot_db_id: lot.id,
        seed_lot_name: lot.name,
        content_mixture: lot.accession.map(|(id, name)| {
            json!([{"germplasmDbId": id, "germplasmName": name, "mixturePercentage": 100}])
        }),
        amount,
        units,
    })
}

async fn visible_balances(
    reader: Option<Arc<dyn SeedLotBalanceReader>>,
    user: &AuthenticatedUser,
    tenant: Uuid,
    lots: &[SeedLotIdentity],
    method: Method,
    surface: SeedLotReadSurface,
) -> Result<VerifiedSeedLotBalances, HttpError> {
    if let Some(reader) = reader
        && user
            .permissions
            .iter()
            .any(|grant| grant == "seedbank:movement:read")
    {
        let ids: Vec<_> = lots.iter().map(|lot| lot.id).collect();
        let audit = (method == Method::GET).then_some(SeedLotReadAudit {
            issuer: &user.issuer,
            subject: &user.subject,
            surface,
        });
        return reader
            .verified_balances(tenant, &ids, audit)
            .await
            .map_err(|error| germplasm_read_error(error).into());
    }
    Ok(VerifiedSeedLotBalances::default())
}

fn stock_response(body: impl IntoResponse, receipt: Option<Uuid>) -> Response {
    let mut response = ([(header::CACHE_CONTROL, "no-store")], body).into_response();
    if let Some(id) = receipt {
        response.headers_mut().insert(
            SEED_LOT_READ_RECEIPT_HEADER,
            HeaderValue::from_str(&id.to_string()).expect("UUID is a valid response header"),
        );
    }
    response
}

fn error(status: StatusCode, message: &str) -> HttpError {
    HttpError::new((
        status,
        Json(json!({
            "metadata": {"status": [{"messageType": "ERROR", "message": message}]},
            "result": null
        })),
    ))
}

async fn list(
    State(state): State<AppState>,
    Extension(reader): Extension<Option<Arc<dyn SeedLotBalanceReader>>>,
    user: AuthenticatedUser,
    method: Method,
    query: Result<Query<Filters>, QueryRejection>,
) -> Result<impl IntoResponse, HttpError> {
    let tenant = accession_read_tenant(&user)
        .ok_or_else(|| error(StatusCode::FORBIDDEN, "Accession read permission required"))?;
    let Query(query) = query.map_err(|_| {
        error(
            StatusCode::BAD_REQUEST,
            "Supported parameters are seedLotDbId, germplasmDbId, germplasmName, page and pageSize",
        )
    })?;
    let size = query.page_size.unwrap_or(1000);
    if !(1..=1000).contains(&size) {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "pageSize must be between 1 and 1000",
        ));
    }
    let page = query.page.unwrap_or(0);
    let offset = page
        .checked_mul(size)
        .and_then(|offset| i64::try_from(offset).ok())
        .ok_or_else(|| error(StatusCode::BAD_REQUEST, "Page is out of range"))?;
    let store = state
        .seedlot_catalog
        .as_ref()
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (items, total) = store
        .catalog_page(
            tenant,
            SeedLotCatalogFilter {
                id: query.seed_lot_db_id,
                accession_id: query.germplasm_db_id,
                accession_name: query.germplasm_name,
            },
            size as i64,
            offset,
        )
        .await
        .map_err(germplasm_read_error)?;
    let VerifiedSeedLotBalances {
        mut balances,
        receipt_id,
    } = visible_balances(
        reader,
        &user,
        tenant,
        &items,
        method,
        SeedLotReadSurface::BrApiStockList,
    )
    .await?;
    let data = items
        .into_iter()
        .map(|lot| {
            let balance = balances.remove(&lot.id);
            project(lot, balance)
        })
        .collect::<Result<_, _>>()?;
    Ok(stock_response(
        Json(LotResponse {
            metadata: metadata(total, page, size),
            result: LotPage { data },
        }),
        receipt_id,
    ))
}

async fn detail(
    State(state): State<AppState>,
    Extension(reader): Extension<Option<Arc<dyn SeedLotBalanceReader>>>,
    user: AuthenticatedUser,
    method: Method,
    path: Result<Path<Uuid>, PathRejection>,
) -> Result<impl IntoResponse, HttpError> {
    let tenant = accession_read_tenant(&user)
        .ok_or_else(|| error(StatusCode::FORBIDDEN, "Accession read permission required"))?;
    let Path(id) = path.map_err(|_| error(StatusCode::BAD_REQUEST, "Invalid seedLotDbId"))?;
    let store = state
        .seedlot_catalog
        .as_ref()
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (items, total) = store
        .catalog_page(
            tenant,
            SeedLotCatalogFilter {
                id: Some(id),
                ..Default::default()
            },
            1,
            0,
        )
        .await
        .map_err(germplasm_read_error)?;
    let item = items
        .into_iter()
        .next()
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "Seed lot not found"))?;
    let VerifiedSeedLotBalances {
        mut balances,
        receipt_id,
    } = visible_balances(
        reader,
        &user,
        tenant,
        std::slice::from_ref(&item),
        method,
        SeedLotReadSurface::BrApiStockDetail,
    )
    .await?;
    Ok(stock_response(
        Json(LotResponse {
            metadata: metadata(total, 0, 1),
            result: project(item, balances.remove(&id))?,
        }),
        receipt_id,
    ))
}
