//! Trial/study cell — Phase 12c third admission.
//!
//! ## Purpose
//! Own program, location, season, trial, and study records for one tenant
//! home-shard. Every accepted registration writes one record row and one
//! local-first audit row, atomically.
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
//! Trial/program/location/season refs on studies (and program refs on
//! trials) are stored opaque and never resolved here.
//!
//! ## Non-responsibilities
//! Observation values, analysis results, coordinates and layout positions,
//! dates, person identity, BrAPI-shaped bundle tables, HTTP, broker
//! transport, and event publication. Those belong in other cells or later
//! slices.
//!
//! ## Invariants
//! - Each kind carries a curator-assigned code, unique per tenant per kind,
//!   enforced by the database, not by caller habit.
//! - Replay of an identical key returns the existing record and adds no
//!   audit row.
//! - A reused key with a different payload is `IdempotencyConflict`.
//! - A reused code with a different payload is `InvalidInput` (identity
//!   collision, never a silent overwrite).
//! - A trial's program ref and a study's trial/location/season refs must
//!   exist in-tenant at registration; the registry is append-only, so the
//!   checks cannot go stale by deletion.
//! - A trial spans locations and seasons through its studies; there are no
//!   trial-level location/season columns.
//! - The cell does not write unless the kernel gate admits the request.
//! - The store resolves idempotency and writes record + audit in one
//!   transaction; `MemoryStore` mirrors that atomic shape only for isolated
//!   tests.

use std::fmt;

use bij_kernel::{Denial, IdempotencyKey, TenantId};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const TRIAL_CAPABILITY: &str = "trial.study.records";
pub const TRIAL_WRITE_PERMISSION: &str = "trial.records.write";
pub const TRIAL_READ_PERMISSION: &str = "trial.records.read";

/// Cell-owned write contract version. Bumped only by an accepted decision
/// with a migration; readers must not assume it.
pub const TRIAL_SCHEMA: &str = "trial-study-1";

/// Bound for opaque layout refs per study. Refs are links, not data;
/// the cap keeps the payload bounded at the boundary.
pub const MAX_LAYOUT_REFS: usize = 16;

/// Curator-assigned record identity (per kind). Unique per tenant per kind.
/// Bounded charset so the value is safe in URLs, logs, and adapters.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TrialCode(String);

impl TrialCode {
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

impl fmt::Display for TrialCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Cell-issued public identity. UUIDv7 only, like the seedlot, germplasm,
/// and ontology cells: same rule, independent type, no cross-cell import.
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

fn parse_opaque_refs(value: Vec<String>) -> Result<Vec<String>, Denial> {
    let refs: Vec<String> = value
        .into_iter()
        .map(|raw| {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.len() > 128 {
                return Err(Denial::InvalidInput);
            }
            Ok(trimmed.to_owned())
        })
        .collect::<Result<_, Denial>>()?;
    if refs.len() > MAX_LAYOUT_REFS {
        return Err(Denial::InvalidInput);
    }
    Ok(refs)
}

/// ISO 3166-1 alpha-3 country code.
fn parse_country_code(value: impl AsRef<str>) -> Result<String, Denial> {
    let trimmed = value.as_ref().trim();
    if trimmed.len() == 3 && trimmed.bytes().all(|byte| byte.is_ascii_uppercase()) {
        Ok(trimmed.to_owned())
    } else {
        Err(Denial::InvalidInput)
    }
}

/// Growing-season year.
fn parse_year(value: Option<i64>) -> Result<Option<i64>, Denial> {
    match value {
        None => Ok(None),
        Some(year) if (1900..=2100).contains(&year) => Ok(Some(year)),
        Some(_) => Err(Denial::InvalidInput),
    }
}

/// Register-program command. All strings arrive raw and are validated here,
/// at the cell boundary of the domain — never in SQL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramRegister {
    pub public_id: PublicId,
    pub code: TrialCode,
    pub name: String,
    pub objective: Option<String>,
    pub lead_person: Option<String>,
    pub idempotency_key: IdempotencyKey,
}

impl ProgramRegister {
    pub fn parse(
        public_id: PublicId,
        code: impl AsRef<str>,
        name: impl AsRef<str>,
        objective: Option<String>,
        lead_person: Option<String>,
        idempotency_key: IdempotencyKey,
    ) -> Result<Self, Denial> {
        Ok(Self {
            public_id,
            code: TrialCode::parse(code)?,
            name: parse_name(name, 256)?,
            objective: parse_optional_text(objective, 1000)?,
            lead_person: parse_optional_text(lead_person, 128)?,
            idempotency_key,
        })
    }
}

/// Register-location command. Coordinates are deferred to the layout slice;
/// a location here is a named place with an optional type and country.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocationRegister {
    pub public_id: PublicId,
    pub code: TrialCode,
    pub name: String,
    pub location_type: Option<String>,
    pub country_code: Option<String>,
    pub idempotency_key: IdempotencyKey,
}

impl LocationRegister {
    pub fn parse(
        public_id: PublicId,
        code: impl AsRef<str>,
        name: impl AsRef<str>,
        location_type: Option<String>,
        country_code: Option<String>,
        idempotency_key: IdempotencyKey,
    ) -> Result<Self, Denial> {
        Ok(Self {
            public_id,
            code: TrialCode::parse(code)?,
            name: parse_name(name, 256)?,
            location_type: parse_optional_text(location_type, 64)?,
            country_code: match country_code {
                None => None,
                Some(raw) => Some(parse_country_code(raw)?),
            },
            idempotency_key,
        })
    }
}

/// Register-season command. Temporal identity lives here, not in start/end
/// dates (deferred).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeasonRegister {
    pub public_id: PublicId,
    pub code: TrialCode,
    pub name: String,
    pub year: Option<i64>,
    pub idempotency_key: IdempotencyKey,
}

impl SeasonRegister {
    pub fn parse(
        public_id: PublicId,
        code: impl AsRef<str>,
        name: impl AsRef<str>,
        year: Option<i64>,
        idempotency_key: IdempotencyKey,
    ) -> Result<Self, Denial> {
        Ok(Self {
            public_id,
            code: TrialCode::parse(code)?,
            name: parse_name(name, 256)?,
            year: parse_year(year)?,
            idempotency_key,
        })
    }
}

/// Register-trial command. The program ref must exist in-tenant; the trial
/// spans locations and seasons through its studies, so it carries neither.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrialRegister {
    pub public_id: PublicId,
    pub code: TrialCode,
    pub name: String,
    pub program_id: PublicId,
    pub description: Option<String>,
    pub idempotency_key: IdempotencyKey,
}

impl TrialRegister {
    pub fn parse(
        public_id: PublicId,
        code: impl AsRef<str>,
        name: impl AsRef<str>,
        program_id: PublicId,
        description: Option<String>,
        idempotency_key: IdempotencyKey,
    ) -> Result<Self, Denial> {
        Ok(Self {
            public_id,
            code: TrialCode::parse(code)?,
            name: parse_name(name, 256)?,
            program_id,
            description: parse_optional_text(description, 1000)?,
            idempotency_key,
        })
    }
}

/// Register-study command. Trial, location, and season refs must exist
/// in-tenant; all are stored opaque — existence-gated, never joined.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudyRegister {
    pub public_id: PublicId,
    pub code: TrialCode,
    pub name: String,
    pub trial_id: PublicId,
    pub location_id: PublicId,
    pub season_id: PublicId,
    pub study_type: Option<String>,
    pub description: Option<String>,
    pub layout_refs: Vec<String>,
    pub idempotency_key: IdempotencyKey,
}

impl StudyRegister {
    #[allow(clippy::too_many_arguments)]
    pub fn parse(
        public_id: PublicId,
        code: impl AsRef<str>,
        name: impl AsRef<str>,
        trial_id: PublicId,
        location_id: PublicId,
        season_id: PublicId,
        study_type: Option<String>,
        description: Option<String>,
        layout_refs: Vec<String>,
        idempotency_key: IdempotencyKey,
    ) -> Result<Self, Denial> {
        Ok(Self {
            public_id,
            code: TrialCode::parse(code)?,
            name: parse_name(name, 256)?,
            trial_id,
            location_id,
            season_id,
            study_type: parse_optional_text(study_type, 64)?,
            description: parse_optional_text(description, 1000)?,
            layout_refs: parse_opaque_refs(layout_refs)?,
            idempotency_key,
        })
    }
}

/// One program row owned by this cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgramEntry {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub code: TrialCode,
    pub name: String,
    pub objective: Option<String>,
    pub lead_person: Option<String>,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub schema_version: String,
}

/// One location row owned by this cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocationEntry {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub code: TrialCode,
    pub name: String,
    pub location_type: Option<String>,
    pub country_code: Option<String>,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub schema_version: String,
}

/// One season row owned by this cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeasonEntry {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub code: TrialCode,
    pub name: String,
    pub year: Option<i64>,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub schema_version: String,
}

/// One trial row owned by this cell. The program ref is a public id stored
/// opaque; the program identity behind it lives in its own table, never
/// joined here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrialEntry {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub code: TrialCode,
    pub name: String,
    pub program_id: PublicId,
    pub description: Option<String>,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub schema_version: String,
}

/// One study row owned by this cell. Component refs are public ids stored
/// opaque; the identities behind them live in their own tables, never joined
/// here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudyEntry {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub code: TrialCode,
    pub name: String,
    pub trial_id: PublicId,
    pub location_id: PublicId,
    pub season_id: PublicId,
    pub study_type: Option<String>,
    pub description: Option<String>,
    pub layout_refs: Vec<String>,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub schema_version: String,
}

/// Local-first audit row. Audit of other cells' data stays in those cells;
/// this table records only this cell's own registrations, with the entity
/// kind carried in the action string (`trial.<kind>.registered`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditRow {
    pub tenant_id: TenantId,
    pub actor_id: String,
    pub action: String,
    pub public_id: PublicId,
    pub local_append: bool,
}

/// Write-contract actions owned by this cell, one per entity kind.
pub const PROGRAM_REGISTERED_ACTION: &str = "trial.program.registered";
pub const LOCATION_REGISTERED_ACTION: &str = "trial.location.registered";
pub const SEASON_REGISTERED_ACTION: &str = "trial.season.registered";
pub const TRIAL_REGISTERED_ACTION: &str = "trial.trial.registered";
pub const STUDY_REGISTERED_ACTION: &str = "trial.study.registered";

/// Text search over code or name prefixes, shared by all five list queries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecordFilter {
    pub search: Option<String>,
}

/// Study list filter: prefix search plus an exact trial-code filter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StudyFilter {
    pub search: Option<String>,
    pub trial_code: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trial_code_rejects_empty_and_unsafe_chars() {
        assert!(TrialCode::parse("RABI-2024").is_ok());
        assert!(TrialCode::parse("T1").is_ok());
        assert!(TrialCode::parse("").is_err());
        assert!(TrialCode::parse("  ").is_err());
        assert!(TrialCode::parse("a/b").is_err());
        assert!(TrialCode::parse("a;b").is_err());
    }

    #[test]
    fn country_code_is_iso3_uppercase() {
        assert_eq!(parse_country_code("IND").unwrap(), "IND");
        assert!(parse_country_code("IN").is_err());
        assert!(parse_country_code("ind").is_err());
        assert!(parse_country_code("INDD").is_err());
    }

    #[test]
    fn year_is_bounded() {
        assert_eq!(parse_year(None).unwrap(), None);
        assert_eq!(parse_year(Some(2024)).unwrap(), Some(2024));
        assert!(parse_year(Some(1899)).is_err());
        assert!(parse_year(Some(2101)).is_err());
    }

    #[test]
    fn layout_refs_capped() {
        let refs: Vec<String> = (0..=MAX_LAYOUT_REFS).map(|i| format!("L{i}")).collect();
        assert!(
            StudyRegister::parse(
                PublicId::new_uuid7(),
                "S-1",
                "Study one",
                PublicId::new_uuid7(),
                PublicId::new_uuid7(),
                PublicId::new_uuid7(),
                None,
                None,
                refs,
                IdempotencyKey::parse("register-types-01").unwrap(),
            )
            .is_err()
        );
    }
}
