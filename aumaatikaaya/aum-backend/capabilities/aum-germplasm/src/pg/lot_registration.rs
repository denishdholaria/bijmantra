//! Physical identity only. Seed Bank establishes balances by stocktake.
use super::{PgSeedLotStore, passports};
use crate::AppState;
use aum_gateway::{AuthenticatedUser, HttpError};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Registration {
    request_id: Uuid,
    accession_id: Uuid,
    lot_number: String,
    reason: String,
}

#[derive(Serialize, sqlx::FromRow)]
pub(crate) struct Receipt {
    request_id: Uuid,
    lot_id: Uuid,
    accession_id: Uuid,
    lot_number: String,
    reason: String,
    actor_issuer: String,
    actor_subject: String,
    recorded_at_ms: i64,
}

fn access<'a>(
    state: &'a AppState,
    user: &AuthenticatedUser,
    permission: &str,
) -> Result<(Uuid, &'a PgSeedLotStore), HttpError> {
    let tenant = user
        .tenant_id
        .filter(|_| user.permissions.iter().any(|p| p == permission))
        .ok_or(StatusCode::FORBIDDEN)?;
    let store = state
        .seedlot_catalog
        .as_deref()
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    Ok((tenant, store))
}

fn failure(_: impl std::fmt::Debug) -> HttpError {
    StatusCode::INTERNAL_SERVER_ERROR.into()
}

fn conflict(message: &str) -> HttpError {
    HttpError::new((
        StatusCode::CONFLICT,
        Json(serde_json::json!({"message":message})),
    ))
}

async fn receipt(
    tx: &mut Transaction<'_, Postgres>,
    tenant: Uuid,
    request: Option<Uuid>,
    lot: Option<Uuid>,
) -> Result<Option<Receipt>, HttpError> {
    sqlx::query_as(
        "SELECT request_id, lot_id, accession_id, lot_number, reason, actor_issuer, actor_subject,
                (extract(epoch FROM recorded_at)*1000)::bigint AS recorded_at_ms
         FROM seed_lot_registrations WHERE tenant_id=$1 AND (request_id=$2 OR lot_id=$3)",
    )
    .bind(tenant)
    .bind(request)
    .bind(lot)
    .fetch_optional(&mut **tx)
    .await
    .map_err(failure)
}

pub(crate) async fn get(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(lot): Path<Uuid>,
) -> Result<Json<Option<Receipt>>, HttpError> {
    let (tenant, store) = access(&state, &user, "germplasm:accession:read")?;
    let mut tx = passports::transaction(&store.pool, tenant)
        .await
        .map_err(failure)?;
    sqlx::query("SELECT 1 FROM seed_lots WHERE tenant_id=$1 AND id=$2")
        .bind(tenant)
        .bind(lot)
        .fetch_optional(&mut *tx)
        .await
        .map_err(failure)?
        .ok_or(StatusCode::NOT_FOUND)?;
    let result = receipt(&mut tx, tenant, None, Some(lot)).await?;
    tx.commit().await.map_err(failure)?;
    Ok(Json(result))
}

pub(crate) async fn save(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Json(input): Json<Registration>,
) -> Result<(StatusCode, Json<Receipt>), HttpError> {
    let (tenant, store) = access(&state, &user, "germplasm:accession:write")?;
    if input.request_id.is_nil()
        || input.accession_id.is_nil()
        || [(&input.lot_number, 128), (&input.reason, 240)]
            .iter()
            .any(|(s, limit)| {
                s.is_empty()
                    || s.trim() != s.as_str()
                    || s.chars().count() > *limit
                    || s.chars().any(char::is_control)
            })
    {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    let mut tx = passports::transaction(&store.pool, tenant)
        .await
        .map_err(failure)?;
    // Serialize a retry even if the submitted accession or lot number changed.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1,0))")
        .bind(format!("lot-registration:{tenant}:{}", input.request_id))
        .execute(&mut *tx)
        .await
        .map_err(failure)?;
    if let Some(saved) = receipt(&mut tx, tenant, Some(input.request_id), None).await? {
        if saved.actor_issuer != user.issuer
            || saved.actor_subject != user.subject
            || saved.accession_id != input.accession_id
            || saved.lot_number != input.lot_number
            || saved.reason != input.reason
        {
            return Err(conflict("This registration request has already been used."));
        }
        tx.commit().await.map_err(failure)?;
        return Ok((StatusCode::CREATED, Json(saved)));
    }

    // Lock against retirement and concurrent registrations of this accession.
    let status: String = sqlx::query_scalar(
        "SELECT lifecycle_status FROM accessions
        WHERE tenant_id=$1 AND id=$2 FOR UPDATE",
    )
    .bind(tenant)
    .bind(input.accession_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(failure)?
    .ok_or(StatusCode::NOT_FOUND)?;
    if status != "active" {
        return Err(conflict("Select an active accession."));
    }
    if sqlx::query(
        "SELECT 1 FROM seed_lots WHERE tenant_id=$1 AND accession_id=$2 AND lot_number=$3",
    )
    .bind(tenant)
    .bind(input.accession_id)
    .bind(&input.lot_number)
    .fetch_optional(&mut *tx)
    .await
    .map_err(failure)?
    .is_some()
    {
        return Err(conflict(
            "This lot number is already registered for the accession.",
        ));
    }
    let lot = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO seed_lots (tenant_id,id,accession_id,lot_number,quantity)
        VALUES ($1,$2,$3,$4,0)",
    )
    .bind(tenant)
    .bind(lot)
    .bind(input.accession_id)
    .bind(&input.lot_number)
    .execute(&mut *tx)
    .await
    .map_err(failure)?;
    sqlx::query(
        "INSERT INTO seed_lot_registrations
        (tenant_id,request_id,lot_id,accession_id,lot_number,reason,actor_issuer,actor_subject)
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
    )
    .bind(tenant)
    .bind(input.request_id)
    .bind(lot)
    .bind(input.accession_id)
    .bind(input.lot_number)
    .bind(input.reason)
    .bind(user.issuer)
    .bind(user.subject)
    .execute(&mut *tx)
    .await
    .map_err(failure)?;
    let saved = receipt(&mut tx, tenant, Some(input.request_id), None)
        .await?
        .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
    tx.commit().await.map_err(failure)?;
    Ok((StatusCode::CREATED, Json(saved)))
}
