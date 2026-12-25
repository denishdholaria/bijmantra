use std::sync::Arc;

use aum_contracts::{ContractError, SeedLotReadSurface, SeedLotStore};
use aum_gateway::{AuthenticatedUser, HttpError};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{Method, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::{PgSeedBankStore, read_receipts};

#[derive(Clone)]
pub(crate) struct MovementState {
    pub(crate) store: Arc<PgSeedBankStore>,
    pub(crate) lots: Arc<dyn SeedLotStore>,
}

/// Mount the PostgreSQL-backed ledger for organization-owned seed lots.
pub fn movement_routes(store: Arc<PgSeedBankStore>, lots: Arc<dyn SeedLotStore>) -> Router {
    Router::new()
        .route(
            "/seed-bank/seed-lots/{lot}/movements",
            get(history).post(record),
        )
        .layer(DefaultBodyLimit::max(8 * 1024))
        .with_state(MovementState { store, lots })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HistoryPage {
    offset: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum MovementKind {
    Opening,
    Receipt,
    Issue,
    Transfer,
    LotTransfer,
    Correction,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Unit {
    Seed,
    G,
    Kg,
}

impl Unit {
    pub(crate) fn scaling(self) -> (&'static str, u32) {
        match self {
            Self::Seed => ("seed", 0),
            Self::G => ("g", 6),
            Self::Kg => ("g", 9),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MovementInput {
    request_id: Uuid,
    kind: MovementKind,
    quantity: String,
    unit: Unit,
    reason: String,
    from_vault_id: Option<Uuid>,
    to_vault_id: Option<Uuid>,
    to_lot_id: Option<Uuid>,
    stocktake_reference: Option<String>,
    stocktake_date: Option<String>,
}

pub(crate) struct Movement {
    pub(crate) id: Uuid,
    pub(crate) kind: &'static str,
    pub(crate) scaled: i64,
    pub(crate) unit: &'static str,
    pub(crate) reason: String,
    pub(crate) from_vault_id: Option<Uuid>,
    pub(crate) to_vault_id: Option<Uuid>,
    pub(crate) to_lot_id: Option<Uuid>,
    pub(crate) stocktake_reference: Option<String>,
    pub(crate) stocktake_date: Option<String>,
}

impl TryFrom<MovementInput> for Movement {
    type Error = ContractError;

    fn try_from(input: MovementInput) -> Result<Self, Self::Error> {
        let from = input.from_vault_id;
        let to = input.to_vault_id;
        let (kind, valid_vaults) = match input.kind {
            MovementKind::Opening => ("opening", from.is_none() && to.is_some()),
            MovementKind::Receipt => ("receipt", from.is_none() && to.is_some()),
            MovementKind::Issue => ("issue", from.is_some() && to.is_none()),
            MovementKind::Transfer => ("transfer", from.is_some() && to.is_some() && from != to),
            MovementKind::LotTransfer => ("lot_transfer", from.is_some() && to.is_some()),
            MovementKind::Correction => ("correction", from.is_some() ^ to.is_some()),
        };
        if input.request_id.is_nil() || !valid_vaults {
            return Err(invalid(
                "Provide a request ID and the vaults for this movement",
            ));
        }
        if (kind == "lot_transfer") != input.to_lot_id.is_some() {
            return Err(invalid("Provide a destination lot only for a lot transfer"));
        }
        let reason =
            checked_text(&input.reason).ok_or_else(|| invalid("Enter a movement reason"))?;
        let stocktake_reference = input.stocktake_reference.as_deref().and_then(checked_text);
        let stocktake_date = input.stocktake_date;
        if kind == "opening" {
            if stocktake_reference.is_none()
                || stocktake_date.as_deref().is_none_or(|date| {
                    date.len() != 10
                        || date.bytes().enumerate().any(|(index, byte)| {
                            if index == 4 || index == 7 {
                                byte != b'-'
                            } else {
                                !byte.is_ascii_digit()
                            }
                        })
                })
            {
                return Err(invalid(
                    "Provide a stocktake reference and an ISO date (YYYY-MM-DD)",
                ));
            }
        } else if input.stocktake_reference.is_some() || stocktake_date.is_some() {
            return Err(invalid("Stocktake details belong to the opening movement"));
        }
        let (unit, decimal_places) = input.unit.scaling();
        let scaled = scale(&input.quantity, decimal_places)
            .filter(|value| *value > 0 || kind == "opening")
            .ok_or_else(|| {
                invalid(
                    "Use a whole seed count or an exact decimal mass within the supported range",
                )
            })?;
        Ok(Self {
            id: input.request_id,
            kind,
            scaled,
            unit,
            reason,
            from_vault_id: from,
            to_vault_id: to,
            to_lot_id: input.to_lot_id,
            stocktake_reference,
            stocktake_date,
        })
    }
}

pub(crate) fn checked_text(input: &str) -> Option<String> {
    let text = input.trim();
    ((1..=240).contains(&text.chars().count()) && !text.chars().any(char::is_control))
        .then(|| text.to_owned())
}

fn scale(input: &str, places: u32) -> Option<i64> {
    let (whole, fraction) = match input.split_once('.') {
        Some((whole, fraction)) if !fraction.is_empty() => (whole, fraction),
        Some(_) => return None,
        None => (input, ""),
    };
    if whole.is_empty()
        || input.len() > 32
        || fraction.len() > places as usize
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let base = whole.parse::<i64>().ok()?.checked_mul(10_i64.pow(places))?;
    let part = if fraction.is_empty() {
        0
    } else {
        fraction
            .parse::<i64>()
            .ok()?
            .checked_mul(10_i64.pow(places - fraction.len() as u32))?
    };
    base.checked_add(part)
}

pub(crate) fn display_quantity(scaled: i128, unit: &str) -> String {
    if unit == "seed" || scaled % 1_000_000 == 0 {
        return (if unit == "seed" {
            scaled
        } else {
            scaled / 1_000_000
        })
        .to_string();
    }
    format!("{}.{:06}", scaled / 1_000_000, scaled % 1_000_000)
        .trim_end_matches('0')
        .to_owned()
}

#[derive(Serialize)]
pub(crate) struct MovementActor {
    pub(crate) issuer: String,
    pub(crate) subject: String,
}

#[derive(Serialize)]
pub(crate) struct MovementReceipt {
    pub(crate) id: Uuid,
    pub(crate) lot_id: Uuid,
    pub(crate) kind: String,
    pub(crate) quantity: String,
    pub(crate) unit: String,
    pub(crate) from_vault_id: Option<Uuid>,
    pub(crate) to_vault_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) to_lot_id: Option<Uuid>,
    pub(crate) reason: String,
    pub(crate) stocktake_reference: Option<String>,
    pub(crate) stocktake_date: Option<String>,
    pub(crate) actor: MovementActor,
    pub(crate) recorded_at_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) brapi_batch_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) brapi_batch_index: Option<i32>,
    #[serde(skip)]
    pub(crate) recorded_at_utc: String,
}

#[derive(Serialize)]
pub(crate) struct VaultBalance {
    pub(crate) vault_id: Uuid,
    pub(crate) vault_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) vault_location: Option<String>,
    pub(crate) quantity: String,
}

fn invalid(message: &str) -> ContractError {
    ContractError::Invalid(message.to_owned())
}

pub(crate) fn http_error(error: ContractError) -> HttpError {
    let (status, message) = match error {
        ContractError::NotFound => (
            StatusCode::NOT_FOUND,
            "Seed lot or vault unavailable".into(),
        ),
        ContractError::Invalid(message) => (StatusCode::BAD_REQUEST, message),
        ContractError::Conflict(message) => (StatusCode::CONFLICT, message),
        ContractError::Internal(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Seed lot movement operation failed".into(),
        ),
    };
    HttpError::new((status, Json(json!({ "message": message }))))
}

pub(crate) fn authorized(user: &AuthenticatedUser, permission: &str) -> Result<Uuid, HttpError> {
    user.tenant_id
        .filter(|_| user.permissions.iter().any(|grant| grant == permission))
        .ok_or_else(|| StatusCode::FORBIDDEN.into())
}

async fn history(
    State(state): State<MovementState>,
    user: AuthenticatedUser,
    method: Method,
    Path(id): Path<Uuid>,
    Query(page): Query<HistoryPage>,
) -> Result<impl IntoResponse, HttpError> {
    let tenant = authorized(&user, "seedbank:movement:read")?;
    let lot = state.lots.get(tenant, id).await.map_err(http_error)?;
    let (ledger, receipt) = state
        .store
        .movement_history(
            tenant,
            lot,
            page.offset.unwrap_or_default(),
            read_receipts::for_get(method, &user, SeedLotReadSurface::NativeHistory),
        )
        .await
        .map_err(http_error)?;
    Ok(read_receipts::response(Json(ledger), receipt))
}

async fn record(
    State(state): State<MovementState>,
    user: AuthenticatedUser,
    Path(id): Path<Uuid>,
    Json(input): Json<MovementInput>,
) -> Result<impl IntoResponse, HttpError> {
    let tenant = authorized(&user, "seedbank:movement:write")?;
    let input = Movement::try_from(input).map_err(http_error)?;
    validate_movement_lots(state.lots.as_ref(), tenant, id, input.to_lot_id)
        .await
        .map_err(http_error)?;
    let receipt = state
        .store
        .record_movement(tenant, id, input, &user)
        .await
        .map_err(http_error)?;
    Ok((
        StatusCode::CREATED,
        [(header::CACHE_CONTROL, "no-store")],
        Json(receipt),
    ))
}

pub(crate) async fn validate_movement_lots(
    lots: &dyn SeedLotStore,
    tenant: Uuid,
    source: Uuid,
    destination: Option<Uuid>,
) -> Result<(), ContractError> {
    let lot = lots.get(tenant, source).await?;
    if lot.accession_id.is_none() {
        return Err(invalid(
            "An accession must be linked before recording stock movements",
        ));
    }
    if let Some(destination) = destination {
        if destination == source {
            return Err(invalid("Choose a different destination lot"));
        }
        let destination = lots.get(tenant, destination).await?;
        if destination.accession_id != lot.accession_id {
            return Err(ContractError::Conflict(
                "Both lots must belong to the same accession".into(),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantities_preserve_whole_seed_counts_and_exact_mass_conversion() {
        assert_eq!(scale("100", 0), Some(100));
        assert_eq!(scale("1.5", 0), None);
        assert_eq!(scale("1.234567", 6), Some(1_234_567));
        assert_eq!(scale("0.001234567", 9), Some(1_234_567));
        assert_eq!(scale("0.0000001", 6), None);
        assert_eq!(scale("1e3", 6), None);
        assert_eq!(scale("9223372036854775808", 0), None);
        assert_eq!(display_quantity(1_234_567, "g"), "1.234567");
        assert_eq!(display_quantity(1_234_500, "g"), "1.2345");
        assert_eq!(display_quantity(75, "seed"), "75");
    }
}
