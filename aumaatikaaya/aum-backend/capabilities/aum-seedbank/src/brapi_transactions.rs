use std::{collections::BTreeSet, sync::Arc};

use aum_contracts::{
    ContractError, SeedLotReadAudit, SeedLotReadSurface, SeedLotStore,
    brapi::{Metadata, metadata},
};
use aum_gateway::{AuthenticatedUser, HttpError};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State, rejection::JsonRejection},
    http::{HeaderMap, Method, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, value::RawValue};
use uuid::Uuid;

use crate::{
    PgSeedBankStore,
    lot_movement::{
        Movement, MovementState, Unit, authorized, checked_text, display_quantity, http_error,
        validate_movement_lots,
    },
    movement_store::{LedgerTransaction, database_error},
    read_receipts,
};

const COLLECTION: &str = "/brapi/v2/seedlots/transactions";
const PER_LOT: &str = "/brapi/v2/seedlots/{seedLotDbId}/transactions";
const BATCH_LIMIT: usize = 25;

/// Read calls advertised when the PostgreSQL lot transaction profile is enabled.
pub fn transaction_read_profile(enabled: bool) -> &'static [&'static str] {
    if enabled { &[COLLECTION, PER_LOT] } else { &[] }
}

/// Batch write calls advertised when the seed lot transaction write profile is enabled.
pub fn transaction_write_profile(enabled: bool) -> &'static [&'static str] {
    if enabled { &[COLLECTION] } else { &[] }
}

/// BrAPI views and optional batch submission for committed transfers between seed lots.
pub fn transaction_routes(
    store: Arc<PgSeedBankStore>,
    lots: Arc<dyn SeedLotStore>,
    writes: bool,
) -> Router {
    let collection = get(collection);
    Router::new()
        .route(
            COLLECTION,
            if writes {
                collection.post(submit)
            } else {
                collection
            },
        )
        .route(PER_LOT, get(for_lot))
        .layer(DefaultBodyLimit::max(32 * 1024))
        .with_state(MovementState { store, lots })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TransferInput {
    from_seed_lot_db_id: Uuid,
    to_seed_lot_db_id: Uuid,
    amount: Box<RawValue>,
    units: Unit,
    transaction_description: String,
    additional_info: TransferVaults,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TransferVaults {
    from_vault_db_id: Uuid,
    to_vault_db_id: Uuid,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TransactionQuery {
    seed_lot_db_id: Option<Uuid>,
    transaction_db_id: Option<Uuid>,
    page: Option<u32>,
    page_size: Option<u32>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
enum Direction {
    To,
    From,
    #[default]
    Both,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LotQuery {
    seed_lot_db_id: Option<Uuid>,
    transaction_db_id: Option<Uuid>,
    transaction_direction: Option<Direction>,
    page: Option<u32>,
    page_size: Option<u32>,
}

#[derive(Serialize)]
struct TransactionPage {
    metadata: Metadata,
    result: TransactionResults,
}

#[derive(Serialize)]
struct TransactionResults {
    data: Vec<SeedLotTransaction>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SeedLotTransaction {
    transaction_db_id: Uuid,
    from_seed_lot_db_id: Uuid,
    to_seed_lot_db_id: Uuid,
    amount: Box<RawValue>,
    units: String,
    transaction_timestamp: String,
}

impl SeedLotTransaction {
    fn project(
        transaction_db_id: Uuid,
        from_seed_lot_db_id: Uuid,
        to_seed_lot_db_id: Uuid,
        quantity: String,
        units: String,
        transaction_timestamp: String,
    ) -> Result<Self, HttpError> {
        let amount = RawValue::from_string(quantity)
            .map_err(|error| http_error(ContractError::Internal(error.to_string())))?;
        Ok(Self {
            transaction_db_id,
            from_seed_lot_db_id,
            to_seed_lot_db_id,
            amount,
            units,
            transaction_timestamp,
        })
    }
}

fn tenant(user: &AuthenticatedUser) -> Result<Uuid, HttpError> {
    authorized(user, "germplasm:accession:read")?;
    authorized(user, "seedbank:movement:read")
}

async fn submit(
    State(state): State<MovementState>,
    user: AuthenticatedUser,
    headers: HeaderMap,
    body: Result<Json<Vec<TransferInput>>, JsonRejection>,
) -> Result<impl IntoResponse, HttpError> {
    let tenant = tenant(&user)?;
    authorized(&user, "seedbank:movement:write")?;
    let mut keys = headers.get_all("idempotency-key").iter();
    let key = keys
        .next()
        .and_then(|value| value.to_str().ok())
        .and_then(|value| Uuid::parse_str(value).ok())
        .filter(|id| !id.is_nil() && keys.next().is_none())
        .ok_or_else(|| {
            write_error(ContractError::Invalid(
                "Idempotency-Key must be one non-nil UUID".into(),
            ))
        })?;
    let Json(body) = body.map_err(|rejection| {
        if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
            return StatusCode::PAYLOAD_TOO_LARGE.into();
        }
        write_error(ContractError::Invalid(
            "Submit a transfer array with both lots and vaults, a numeric amount, units and a description".into(),
        ))
    })?;
    if !(1..=BATCH_LIMIT).contains(&body.len()) {
        return Err(write_error(ContractError::Invalid(format!(
            "Submit 1 to {BATCH_LIMIT} lot transfers",
        ))));
    }
    let mut items = Vec::with_capacity(body.len());
    for row in body {
        let from = row.from_seed_lot_db_id;
        let to = row.to_seed_lot_db_id;
        let (unit, precision) = row.units.scaling();
        let scaled = scale_number(row.amount.get(), precision).ok_or_else(|| {
            write_error(ContractError::Invalid(
                "Provide a positive whole seed count or exact mass within the supported range"
                    .into(),
            ))
        })?;
        let reason = checked_text(&row.transaction_description)
            .ok_or_else(|| write_error(ContractError::Invalid("Enter a movement reason".into())))?;
        validate_movement_lots(state.lots.as_ref(), tenant, from, Some(to))
            .await
            .map_err(write_error)?;
        items.push((
            from,
            Movement {
                id: Uuid::now_v7(),
                kind: "lot_transfer",
                scaled,
                unit,
                reason,
                from_vault_id: Some(row.additional_info.from_vault_db_id),
                to_vault_id: Some(row.additional_info.to_vault_db_id),
                to_lot_id: Some(to),
                stocktake_reference: None,
                stocktake_date: None,
            },
        ));
    }
    let receipts = state
        .store
        .record_transfer_batch(tenant, key, items, &user)
        .await
        .map_err(write_error)?;
    let data: Vec<_> = receipts
        .into_iter()
        .map(|receipt| {
            let destination = receipt.to_lot_id.ok_or_else(|| {
                write_error(ContractError::Internal(
                    "Transfer has no destination".into(),
                ))
            })?;
            SeedLotTransaction::project(
                receipt.id,
                receipt.lot_id,
                destination,
                receipt.quantity,
                receipt.unit,
                receipt.recorded_at_utc,
            )
        })
        .collect::<Result<_, _>>()?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(TransactionPage {
            metadata: metadata(data.len(), 0, data.len()),
            result: TransactionResults { data },
        }),
    ))
}

// Keep JSON number parsing exact, including scientific notation used by JSON clients.
fn scale_number(number: &str, places: u32) -> Option<i64> {
    if number.len() > 64 {
        return None;
    }
    let (mantissa, exponent) = match number.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, exponent.parse::<i32>().ok()?),
        None => (number, 0),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    if whole.is_empty()
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let digits = format!("{whole}{fraction}");
    let digits = digits.trim_start_matches('0');
    let coefficient = digits.trim_end_matches('0');
    let zeroes = (digits.len() - coefficient.len()) as i32;
    let shift = exponent.checked_add(places as i32 - fraction.len() as i32 + zeroes)?;
    let multiplier = 10_i64.checked_pow(u32::try_from(shift).ok()?)?;
    coefficient.parse::<i64>().ok()?.checked_mul(multiplier)
}

fn write_error(error: ContractError) -> HttpError {
    let (status, message) = match error {
        ContractError::Invalid(message) => (StatusCode::BAD_REQUEST, message),
        ContractError::Conflict(message) => (StatusCode::CONFLICT, message),
        ContractError::NotFound => (
            StatusCode::NOT_FOUND,
            "Seed lot or vault unavailable".into(),
        ),
        ContractError::Internal(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Seed lot transfer failed".into(),
        ),
    };
    HttpError::new((
        status,
        Json(json!({
            "metadata": {"status": [{"messageType": "ERROR", "message": message}]},
            "result": null
        })),
    ))
}

async fn collection(
    State(state): State<MovementState>,
    user: AuthenticatedUser,
    method: Method,
    Query(query): Query<TransactionQuery>,
) -> Result<impl IntoResponse, HttpError> {
    let (page, receipt) = read_page(
        &state.store,
        tenant(&user)?,
        query,
        Direction::Both,
        read_receipts::for_get(method, &user, SeedLotReadSurface::BrApiTransactions),
    )
    .await?;
    Ok(read_receipts::response(Json(page), receipt))
}

async fn for_lot(
    State(state): State<MovementState>,
    user: AuthenticatedUser,
    method: Method,
    Path(lot): Path<Uuid>,
    Query(query): Query<LotQuery>,
) -> Result<impl IntoResponse, HttpError> {
    let tenant = tenant(&user)?;
    if query.seed_lot_db_id.is_some_and(|id| id != lot) {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    state.lots.get(tenant, lot).await.map_err(http_error)?;
    let (page, receipt) = read_page(
        &state.store,
        tenant,
        TransactionQuery {
            seed_lot_db_id: Some(lot),
            transaction_db_id: query.transaction_db_id,
            page: query.page,
            page_size: query.page_size,
        },
        query.transaction_direction.unwrap_or_default(),
        read_receipts::for_get(method, &user, SeedLotReadSurface::BrApiLotTransactions),
    )
    .await?;
    Ok(read_receipts::response(Json(page), receipt))
}

async fn read_page(
    store: &PgSeedBankStore,
    tenant: Uuid,
    query: TransactionQuery,
    direction: Direction,
    audit: Option<SeedLotReadAudit<'_>>,
) -> Result<(TransactionPage, Option<Uuid>), HttpError> {
    let page = query.page.unwrap_or(0);
    let size = query.page_size.unwrap_or(50);
    if !(1..=1000).contains(&size) {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    let include_from = !matches!(direction, Direction::To);
    let include_to = !matches!(direction, Direction::From);
    let mut tx = store
        .movement_tx(
            tenant,
            LedgerTransaction::Read {
                audited: audit.is_some(),
            },
        )
        .await
        .map_err(http_error)?;
    macro_rules! filters {
        () => {
            " FROM seedbank_lot_movements
              WHERE tenant_id=$1 AND kind='lot_transfer' AND ($2::uuid IS NULL OR id=$2)
                AND ($3::uuid IS NULL OR ($4 AND lot_id=$3) OR ($5 AND to_lot_id=$3))"
        };
    }
    let total: i64 = sqlx::query_scalar(concat!("SELECT count(*)", filters!()))
        .bind(tenant)
        .bind(query.transaction_db_id)
        .bind(query.seed_lot_db_id)
        .bind(include_from)
        .bind(include_to)
        .fetch_one(&mut *tx)
        .await
        .map_err(database_error)
        .map_err(http_error)?;
    let rows: Vec<(Uuid, Uuid, Uuid, i64, String, String)> = sqlx::query_as(concat!(
        r#"SELECT id, lot_id, to_lot_id, quantity_scaled, unit,
           to_char(recorded_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"')"#,
        filters!(),
        " ORDER BY recorded_at DESC,id DESC LIMIT $6 OFFSET $7",
    ))
    .bind(tenant)
    .bind(query.transaction_db_id)
    .bind(query.seed_lot_db_id)
    .bind(include_from)
    .bind(include_to)
    .bind(i64::from(size))
    .bind(i64::from(size) * i64::from(page))
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)
    .map_err(http_error)?;
    let data = rows
        .into_iter()
        .map(|(id, from, to, scaled, units, timestamp)| {
            SeedLotTransaction::project(
                id,
                from,
                to,
                display_quantity(i128::from(scaled), &units),
                units,
                timestamp,
            )
        })
        .collect::<Result<Vec<_>, HttpError>>()?;
    let receipt_id = if let Some(audit) = audit.filter(|_| !data.is_empty()) {
        let lots: BTreeSet<_> = data
            .iter()
            .flat_map(|movement| [movement.from_seed_lot_db_id, movement.to_seed_lot_db_id])
            .collect();
        let lots: Vec<_> = lots.into_iter().collect();
        let movements: Vec<_> = data
            .iter()
            .map(|movement| movement.transaction_db_id)
            .collect();
        Some(
            read_receipts::record(&mut tx, tenant, audit, &lots, &movements)
                .await
                .map_err(http_error)?,
        )
    } else {
        None
    };
    tx.commit()
        .await
        .map_err(database_error)
        .map_err(http_error)?;
    Ok((
        TransactionPage {
            metadata: metadata(total as usize, page as usize, size as usize),
            result: TransactionResults { data },
        },
        receipt_id,
    ))
}
