use aum_contracts::{Result, SEED_LOT_READ_RECEIPT_HEADER, SeedLotReadAudit, SeedLotReadSurface};
use aum_gateway::AuthenticatedUser;
use axum::{
    http::{HeaderValue, Method, header},
    response::{IntoResponse, Response},
};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::movement_store::database_error;

pub(crate) fn for_get(
    method: Method,
    actor: &AuthenticatedUser,
    surface: SeedLotReadSurface,
) -> Option<SeedLotReadAudit<'_>> {
    (method == Method::GET).then_some(SeedLotReadAudit {
        issuer: &actor.issuer,
        subject: &actor.subject,
        surface,
    })
}

pub(crate) async fn record(
    tx: &mut Transaction<'_, Postgres>,
    tenant: Uuid,
    audit: SeedLotReadAudit<'_>,
    lots: &[Uuid],
    movements: &[Uuid],
) -> Result<Uuid> {
    let id = Uuid::now_v7();
    let source = match audit.surface {
        SeedLotReadSurface::NativeHistory => "native_history",
        SeedLotReadSurface::BrApiTransactions => "brapi_transactions",
        SeedLotReadSurface::BrApiLotTransactions => "brapi_lot_transactions",
        SeedLotReadSurface::BrApiStockList => "brapi_stock_list",
        SeedLotReadSurface::BrApiStockDetail => "brapi_stock_detail",
    };
    sqlx::query(
        "INSERT INTO seedbank_lot_reads
         (tenant_id,id,source,lot_ids,movement_ids,actor_issuer,actor_subject)
         VALUES ($1,$2,$3,$4,$5,$6,$7)",
    )
    .bind(tenant)
    .bind(id)
    .bind(source)
    .bind(lots)
    .bind(movements)
    .bind(audit.issuer)
    .bind(audit.subject)
    .execute(&mut **tx)
    .await
    .map_err(database_error)?;
    Ok(id)
}

pub(crate) fn response(body: impl IntoResponse, receipt: Option<Uuid>) -> Response {
    let mut response = ([(header::CACHE_CONTROL, "no-store")], body).into_response();
    if let Some(id) = receipt {
        response.headers_mut().insert(
            SEED_LOT_READ_RECEIPT_HEADER,
            HeaderValue::from_str(&id.to_string()).expect("UUID is a valid response header"),
        );
    }
    response
}
