use std::fmt;
use std::str::FromStr;

use bij_kernel::{Denial, IdempotencyKey, TenantId};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const SEEDLOT_CAPABILITY: &str = "seedops_commercialization.seed_lot_traceability";
pub const SEEDLOT_WRITE_PERMISSION: &str = "seedops.seed_lots.adjust";
pub const SEEDLOT_READ_PERMISSION: &str = "seedops.seed_lots.read";
pub const QUANTITY_SCALE: i64 = 1_000_000;

/// Outbox event contract owned by this cell. The drainer accepts exactly these
/// values and quarantines anything else.
pub const SEEDLOT_ADJUSTED_EVENT_KIND: &str = "seed_lot.adjusted";
pub const SEEDLOT_OUTBOX_SCHEMA: &str = "s18-outbox-1";

/// Opaque seed-lot reference. Existential-by-ledger (ADR-005): a lot exists
/// operationally when referenced by an accepted ledger event. There is no
/// lot registry, creation command, or enumeration — the absence is the
/// architecture, not missing work. Never resolve this against another cell's
/// tables; cross-cell references stay opaque by law.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LotId(String);

impl LotId {
    pub fn parse(value: impl AsRef<str>) -> Result<Self, Denial> {
        let trimmed = value.as_ref().trim();
        if trimmed.is_empty() {
            Err(Denial::InvalidInput)
        } else {
            Ok(Self(trimmed.to_owned()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "Uuid", into = "Uuid")]
pub struct PublicId(Uuid);

impl PublicId {
    pub fn new_uuid7() -> Self {
        Self(Uuid::now_v7())
    }

    pub fn parse(value: &str) -> Result<Self, Denial> {
        let uuid = Uuid::parse_str(value).map_err(|_| Denial::InvalidInput)?;
        Self(uuid).require_uuid7()
    }

    pub fn require_uuid7(self) -> Result<Self, Denial> {
        if self.0.as_bytes()[6] >> 4 == 0x7 {
            Ok(self)
        } else {
            Err(Denial::InvalidInput)
        }
    }

    pub fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl TryFrom<Uuid> for PublicId {
    type Error = Denial;

    fn try_from(value: Uuid) -> Result<Self, Self::Error> {
        Self(value).require_uuid7()
    }
}

impl From<PublicId> for Uuid {
    fn from(value: PublicId) -> Self {
        value.0
    }
}

impl fmt::Display for PublicId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdjustmentType {
    Increase,
    Decrease,
    Correction,
    Reservation,
    Release,
}

impl AdjustmentType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Increase => "increase",
            Self::Decrease => "decrease",
            Self::Correction => "correction",
            Self::Reservation => "reservation",
            Self::Release => "release",
        }
    }
}

impl FromStr for AdjustmentType {
    type Err = Denial;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim() {
            "increase" => Ok(Self::Increase),
            "decrease" => Ok(Self::Decrease),
            "correction" => Ok(Self::Correction),
            "reservation" => Ok(Self::Reservation),
            "release" => Ok(Self::Release),
            _ => Err(Denial::InvalidInput),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdjustmentUnit {
    #[serde(rename = "g")]
    Grams,
    #[serde(rename = "kg")]
    Kilograms,
    #[serde(rename = "seed")]
    Seed,
}

impl AdjustmentUnit {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Grams => "g",
            Self::Kilograms => "kg",
            Self::Seed => "seed",
        }
    }
}

impl FromStr for AdjustmentUnit {
    type Err = Denial;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim() {
            "g" => Ok(Self::Grams),
            "kg" => Ok(Self::Kilograms),
            "seed" => Ok(Self::Seed),
            _ => Err(Denial::InvalidInput),
        }
    }
}

/// Quantity is integer scaled by [`QUANTITY_SCALE`]. Zero is invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quantity(i64);

impl Quantity {
    pub fn from_scaled(value: i64) -> Result<Self, Denial> {
        if value == 0 {
            Err(Denial::InvalidInput)
        } else {
            Ok(Self(value))
        }
    }

    pub fn scaled(self) -> i64 {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeedlotAdjust {
    pub public_id: PublicId,
    pub lot_id: LotId,
    pub quantity: Quantity,
    pub unit: AdjustmentUnit,
    pub adjustment_type: AdjustmentType,
    pub idempotency_key: IdempotencyKey,
    pub reason: String,
}

impl SeedlotAdjust {
    pub fn fingerprint(&self) -> (&LotId, i64, AdjustmentType, AdjustmentUnit) {
        (
            &self.lot_id,
            self.quantity.scaled(),
            self.adjustment_type,
            self.unit,
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerEntry {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub lot_id: LotId,
    pub quantity: Quantity,
    pub unit: AdjustmentUnit,
    pub adjustment_type: AdjustmentType,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub reason: String,
    pub sequence: u64,
    pub schema_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditRow {
    pub tenant_id: TenantId,
    pub actor_id: String,
    pub action: String,
    pub public_id: PublicId,
    pub local_append: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutboxItem {
    pub tenant_id: TenantId,
    pub public_id: PublicId,
    pub kind: String,
    pub schema_version: String,
    pub position: u64,
    pub drained: bool,
    /// Serialized event payload committed with the write. The drainer builds
    /// the transport envelope from this row and publishes `envelope + payload`.
    pub payload: serde_json::Value,
}

/// Event payload owned by the seedlot cell (kind `seed_lot.adjusted`).
///
/// Sequence and position are transport facts carried by the outbox row and the
/// envelope, not by the domain payload. The consumer projection is rebuilt
/// from `(tenant_id, position)` and deduplicated by `event_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct SeedlotAdjustedEvent {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub lot_id: LotId,
    pub quantity_scaled: i64,
    pub unit: AdjustmentUnit,
    pub adjustment_type: AdjustmentType,
    pub actor_id: String,
    pub reason: String,
}
