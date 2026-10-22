//! Phenotype observation cell — Phase 12d fourth admission.
//!
//! ## Purpose
//! Own observation units and observation values for one tenant home-shard.
//! Every accepted registration writes one record row and one local-first
//! audit row, atomically.
//!
//! ## Mental model
//! ```text
//! HTTP / caller
//!    → kernel admit_write
//!    → atomic commit (idempotency + record + audit)
//! ```
//!
//! ## Responsibilities
//! Record command validation, idempotent register, tenant-scoped reads.
//! The observation's unit ref is existence-gated in-tenant (same cell);
//! variable, germplasm, and study refs are stored opaque and never resolved
//! here — cross-cell reads are forbidden in the critical write path.
//!
//! ## Non-responsibilities
//! Variable definitions, value interpretation and scores, trial facts,
//! samples, images, resolved germplasm/study/variable records, BrAPI-shaped
//! bundle tables, HTTP, broker transport, and event publication. Those belong
//! in other cells or later slices.
//!
//! ## Invariants
//! - Each kind carries a curator-assigned code, unique per tenant per kind,
//!   enforced by the database, not by caller habit.
//! - Replay of an identical key returns the existing record and adds no
//!   audit row.
//! - A reused key with a different payload is `IdempotencyConflict`.
//! - A reused code with a different payload is `InvalidInput` (identity
//!   collision, never a silent overwrite).
//! - An observation's unit ref must exist in-tenant at registration; the
//!   registry is append-only, so the check cannot go stale by deletion.
//! - The recorded value is one opaque string, never parsed; the recorded
//!   timestamp is preserved byte-identical after RFC3339 validation.
//! - The cell does not write unless the kernel gate admits the request.
//! - The store resolves idempotency and writes record + audit in one
//!   transaction; `MemoryStore` mirrors that atomic shape only for isolated
//!   tests.

use std::fmt;

use bij_kernel::{Denial, IdempotencyKey, TenantId};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const PHENOTYPE_CAPABILITY: &str = "phenotype.observation.values";
pub const PHENOTYPE_WRITE_PERMISSION: &str = "phenotype.observations.write";
pub const PHENOTYPE_READ_PERMISSION: &str = "phenotype.observations.read";

/// Cell-owned write contract version. Bumped only by an accepted decision
/// with a migration; readers must not assume it.
pub const PHENOTYPE_SCHEMA: &str = "phenotype-observation-1";

/// Bound for the recorded value string. A value is one recorded datum, not
/// a document; the cap keeps the payload bounded at the boundary.
pub const MAX_VALUE_LEN: usize = 1000;

/// Curator-assigned record identity (per kind). Unique per tenant per kind.
/// Bounded charset so the value is safe in URLs, logs, and adapters.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RecordCode(String);

impl RecordCode {
    pub fn parse(value: impl AsRef<str>) -> Result<Self, Denial> {
        let trimmed = value.as_ref().trim();
        let valid_len = (1..=128).contains(&trimmed.len());
        let valid_chars = trimmed
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'));
        if valid_len && valid_chars {
            Ok(Self(trimmed.to_owned()))
        } else {
            Err(Denial::InvalidInput)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RecordCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Cell-issued public identity. UUIDv7 only, like the other cells: same
/// rule, independent type, no cross-cell import.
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

fn parse_name(value: impl AsRef<str>, max_len: usize) -> Result<String, Denial> {
    let trimmed = value.as_ref().trim();
    if trimmed.is_empty() || trimmed.len() > max_len {
        Err(Denial::InvalidInput)
    } else {
        Ok(trimmed.to_owned())
    }
}

fn parse_optional_text(value: Option<String>, max_len: usize) -> Result<Option<String>, Denial> {
    match value {
        None => Ok(None),
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.len() > max_len {
                return Err(Denial::InvalidInput);
            }
            Ok(Some(trimmed.to_owned()))
        }
    }
}

/// The recorded value: one opaque string. The cell stores it and returns it
/// byte-identical; parsing it into a number, category, or score is compute
/// business, never cell business.
fn parse_value(value: impl AsRef<str>) -> Result<String, Denial> {
    let trimmed = value.as_ref().trim();
    if trimmed.is_empty() || trimmed.len() > MAX_VALUE_LEN {
        Err(Denial::InvalidInput)
    } else {
        Ok(trimmed.to_owned())
    }
}

/// Observation timestamp: strict RFC3339, preserved byte-identical after
/// validation. The cell proves the string is a real timestamp without
/// normalizing it away.
fn parse_observed_at(value: Option<String>) -> Result<Option<String>, Denial> {
    match value {
        None => Ok(None),
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.len() > 64 {
                return Err(Denial::InvalidInput);
            }
            time::OffsetDateTime::parse(trimmed, &time::format_description::well_known::Rfc3339)
                .map_err(|_| Denial::InvalidInput)?;
            Ok(Some(trimmed.to_owned()))
        }
    }
}

/// Register-observation-unit command. Germplasm and study refs are public ids
/// of other cells' records: accepted as opaque strings here, never resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitRegister {
    pub public_id: PublicId,
    pub code: RecordCode,
    pub name: String,
    pub level: Option<String>,
    pub germplasm_ref: Option<PublicId>,
    pub study_ref: Option<PublicId>,
    pub idempotency_key: IdempotencyKey,
}

impl UnitRegister {
    pub fn parse(
        public_id: PublicId,
        code: impl AsRef<str>,
        name: impl AsRef<str>,
        level: Option<String>,
        germplasm_ref: Option<String>,
        study_ref: Option<String>,
        idempotency_key: IdempotencyKey,
    ) -> Result<Self, Denial> {
        let parse_ref = |raw: String| {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Err(Denial::InvalidInput);
            }
            PublicId::parse(trimmed)
        };
        Ok(Self {
            public_id,
            code: RecordCode::parse(code)?,
            name: parse_name(name, 256)?,
            level: parse_optional_text(level, 64)?,
            germplasm_ref: match germplasm_ref {
                None => None,
                Some(raw) => Some(parse_ref(raw)?),
            },
            study_ref: match study_ref {
                None => None,
                Some(raw) => Some(parse_ref(raw)?),
            },
            idempotency_key,
        })
    }
}

/// Register-observation command. The variable ref is an ontology variable's
/// public id, stored opaque; the unit ref is an in-tenant unit gated at
/// registration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservationRegister {
    pub public_id: PublicId,
    pub code: RecordCode,
    pub variable_ref: PublicId,
    pub unit_ref: PublicId,
    pub value: String,
    pub observed_at: Option<String>,
    pub idempotency_key: IdempotencyKey,
}

impl ObservationRegister {
    #[allow(clippy::too_many_arguments)]
    pub fn parse(
        public_id: PublicId,
        code: impl AsRef<str>,
        variable_ref: impl AsRef<str>,
        unit_ref: impl AsRef<str>,
        value: impl AsRef<str>,
        observed_at: Option<String>,
        idempotency_key: IdempotencyKey,
    ) -> Result<Self, Denial> {
        Ok(Self {
            public_id,
            code: RecordCode::parse(code)?,
            variable_ref: PublicId::parse(variable_ref.as_ref().trim())
                .map_err(|_| Denial::InvalidInput)?,
            unit_ref: PublicId::parse(unit_ref.as_ref().trim())
                .map_err(|_| Denial::InvalidInput)?,
            value: parse_value(value)?,
            observed_at: parse_observed_at(observed_at)?,
            idempotency_key,
        })
    }
}

/// One observation-unit row owned by this cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitEntry {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub code: RecordCode,
    pub name: String,
    pub level: Option<String>,
    pub germplasm_ref: Option<PublicId>,
    pub study_ref: Option<PublicId>,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub schema_version: String,
}

/// One observation row owned by this cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservationEntry {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub code: RecordCode,
    pub variable_ref: PublicId,
    pub unit_ref: PublicId,
    pub value: String,
    pub observed_at: Option<String>,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub schema_version: String,
}

/// Local-first audit row. Audit of other cells' data stays in those cells;
/// this table records only this cell's own registrations, with the entity
/// kind carried in the action string (`phenotype.<kind>.registered`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditRow {
    pub tenant_id: TenantId,
    pub actor_id: String,
    pub action: String,
    pub public_id: PublicId,
    pub local_append: bool,
}

/// Write-contract actions owned by this cell, one per entity kind.
pub const UNIT_REGISTERED_ACTION: &str = "phenotype.unit.registered";
pub const OBSERVATION_REGISTERED_ACTION: &str = "phenotype.observation.registered";

/// Text search over code or name prefixes, shared by both list queries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecordFilter {
    pub search: Option<String>,
    /// Exact study-ref match on the stored opaque ref; never resolved.
    /// Units without a study ref never match a present filter.
    pub study_ref: Option<String>,
}

/// Observation list filter: prefix search plus exact unit and variable
/// filters. Unit filtering resolves the unit code in-tenant; the variable
/// filter matches the stored opaque ref directly.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObservationFilter {
    pub search: Option<String>,
    pub unit_code: Option<String>,
    pub variable_ref: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_code_rejects_empty_and_unsafe_chars() {
        assert!(RecordCode::parse("PLOT-001").is_ok());
        assert!(RecordCode::parse("OBS:1").is_ok());
        assert!(RecordCode::parse("").is_err());
        assert!(RecordCode::parse("  ").is_err());
        assert!(RecordCode::parse("a/b").is_err());
        assert!(RecordCode::parse("a;b").is_err());
    }

    #[test]
    fn value_is_bounded_and_nonempty_but_never_parsed() {
        assert_eq!(parse_value("12.5").unwrap(), "12.5");
        assert_eq!(parse_value("tall").unwrap(), "tall");
        assert!(parse_value("").is_err());
        assert!(parse_value("   ").is_err());
        assert!(parse_value("x".repeat(MAX_VALUE_LEN + 1)).is_err());
    }

    #[test]
    fn observed_at_requires_strict_rfc3339() {
        assert_eq!(
            parse_observed_at(Some("2024-06-15T08:30:00Z".into())).unwrap(),
            Some("2024-06-15T08:30:00Z".into())
        );
        assert_eq!(
            parse_observed_at(Some("2024-06-15T08:30:00+05:30".into())).unwrap(),
            Some("2024-06-15T08:30:00+05:30".into())
        );
        assert_eq!(parse_observed_at(None).unwrap(), None);
        assert!(parse_observed_at(Some("2024-06-15".into())).is_err());
        assert!(parse_observed_at(Some("15-06-2024".into())).is_err());
        assert!(parse_observed_at(Some("tomorrow".into())).is_err());
    }

    #[test]
    fn ref_parsing_rejects_blanks_and_non_uuids() {
        let unit = UnitRegister::parse(
            PublicId::new_uuid7(),
            "U-1",
            "Plot 1",
            None,
            Some("not-a-uuid".into()),
            None,
            IdempotencyKey::parse("register-types-01").unwrap(),
        );
        assert!(unit.is_err());
        let blank = UnitRegister::parse(
            PublicId::new_uuid7(),
            "U-1",
            "Plot 1",
            None,
            Some("   ".into()),
            None,
            IdempotencyKey::parse("register-types-02").unwrap(),
        );
        assert!(blank.is_err());
    }
}
