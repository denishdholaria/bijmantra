//! Ontology vocabulary cell — Phase 12b second admission.
//!
//! ## Purpose
//! Own trait, scale, method, and variable definitions for one tenant
//! home-shard. Every accepted registration writes one definition row and one
//! local-first audit row, atomically.
//!
//! ## Mental model
//! ```text
//! HTTP / caller
//!    → kernel admit_write
//!    → atomic commit (idempotency + definition + audit)
//! ```
//!
//! ## Responsibilities
//! Definition command validation, idempotent register, tenant-scoped reads.
//! Ontology refs (CO terms) and variable component refs are stored opaque
//! and never resolved here.
//!
//! ## Non-responsibilities
//! Observation values, trial facts, resolved ontology imports, BrAPI-shaped
//! bundle tables, HTTP, broker transport, and event publication. Those belong
//! in other cells or later slices.
//!
//! ## Invariants
//! - Each kind carries a curator-assigned code, unique per tenant per kind,
//!   enforced by the database, not by caller habit.
//! - Replay of an identical key returns the existing definition and adds no
//!   audit row.
//! - A reused key with a different payload is `IdempotencyConflict`.
//! - A reused code with a different payload is `InvalidInput` (identity
//!   collision, never a silent overwrite).
//! - A variable's trait/method/scale refs must exist in-tenant at
//!   registration; the registry is append-only, so the check cannot go stale
//!   by deletion.
//! - The cell does not write unless the kernel gate admits the request.
//! - The store resolves idempotency and writes definition + audit in one
//!   transaction; `MemoryStore` mirrors that atomic shape only for isolated
//!   tests.

use std::fmt;

use bij_kernel::{Denial, IdempotencyKey, TenantId};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const ONTOLOGY_CAPABILITY: &str = "ontology.vocabulary.terms";
pub const ONTOLOGY_WRITE_PERMISSION: &str = "ontology.terms.write";
pub const ONTOLOGY_READ_PERMISSION: &str = "ontology.terms.read";

/// Cell-owned write contract version. Bumped only by an accepted decision
/// with a migration; readers must not assume it.
pub const ONTOLOGY_SCHEMA: &str = "ontology-vocabulary-1";

/// Bound for opaque ontology refs per trait. Refs are links, not data;
/// the cap keeps the payload bounded at the boundary.
pub const MAX_ONTOLOGY_REFS: usize = 16;

/// Bound for scale valid values. A scale is a definition, not a dataset;
/// the cap keeps it bounded at the boundary.
pub const MAX_VALID_VALUES: usize = 64;

/// Curator-assigned definition identity (per kind). Unique per tenant per
/// kind. Bounded charset so the value is safe in URLs, logs, and adapters.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TermCode(String);

impl TermCode {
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

impl fmt::Display for TermCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Cell-issued public identity. UUIDv7 only, like the seedlot and germplasm
/// cells: same rule, independent type, no cross-cell import.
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
    if refs.len() > MAX_ONTOLOGY_REFS {
        return Err(Denial::InvalidInput);
    }
    Ok(refs)
}

/// Scale datatype vocabulary (CO-aligned names, cell-owned enum).
pub const SCALE_DATATYPES: &[&str] = &[
    "numeric", "nominal", "ordinal", "text", "date", "duration", "code",
];

fn parse_datatype(value: impl AsRef<str>) -> Result<String, Denial> {
    let trimmed = value.as_ref().trim();
    if SCALE_DATATYPES.contains(&trimmed) {
        Ok(trimmed.to_owned())
    } else {
        Err(Denial::InvalidInput)
    }
}

fn parse_decimal_places(value: Option<i64>) -> Result<Option<i64>, Denial> {
    match value {
        None => Ok(None),
        Some(places) if (0..=6).contains(&places) => Ok(Some(places)),
        Some(_) => Err(Denial::InvalidInput),
    }
}

fn parse_valid_values(value: Option<Vec<String>>) -> Result<Vec<String>, Denial> {
    match value {
        None => Ok(Vec::new()),
        Some(values) => {
            if values.len() > MAX_VALID_VALUES {
                return Err(Denial::InvalidInput);
            }
            values
                .into_iter()
                .map(|raw| {
                    let trimmed = raw.trim();
                    if trimmed.is_empty() || trimmed.len() > 64 {
                        return Err(Denial::InvalidInput);
                    }
                    Ok(trimmed.to_owned())
                })
                .collect()
        }
    }
}

/// Variable lifecycle status. Registration defaults to `active`; the cell
/// never invents a status the caller did not choose.
pub const VARIABLE_STATUSES: &[&str] = &["draft", "active", "deprecated"];

fn parse_variable_status(value: Option<String>) -> Result<String, Denial> {
    match value {
        None => Ok("active".to_owned()),
        Some(raw) => {
            let trimmed = raw.trim();
            if VARIABLE_STATUSES.contains(&trimmed) {
                Ok(trimmed.to_owned())
            } else {
                Err(Denial::InvalidInput)
            }
        }
    }
}

/// Register-trait command. All strings arrive raw and are validated here, at
/// the cell boundary of the domain — never in SQL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraitRegister {
    pub public_id: PublicId,
    pub code: TermCode,
    pub name: String,
    pub trait_class: String,
    pub description: Option<String>,
    pub ontology_refs: Vec<String>,
    pub idempotency_key: IdempotencyKey,
}

impl TraitRegister {
    pub fn parse(
        public_id: PublicId,
        code: impl AsRef<str>,
        name: impl AsRef<str>,
        trait_class: impl AsRef<str>,
        description: Option<String>,
        ontology_refs: Vec<String>,
        idempotency_key: IdempotencyKey,
    ) -> Result<Self, Denial> {
        Ok(Self {
            public_id,
            code: TermCode::parse(code)?,
            name: parse_name(name, 256)?,
            trait_class: parse_name(trait_class, 128)?,
            description: parse_optional_text(description, 1000)?,
            ontology_refs: parse_opaque_refs(ontology_refs)?,
            idempotency_key,
        })
    }
}

/// Register-scale command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScaleRegister {
    pub public_id: PublicId,
    pub code: TermCode,
    pub name: String,
    pub datatype: String,
    pub decimal_places: Option<i64>,
    pub valid_values: Vec<String>,
    pub unit: Option<String>,
    pub idempotency_key: IdempotencyKey,
}

impl ScaleRegister {
    #[allow(clippy::too_many_arguments)]
    pub fn parse(
        public_id: PublicId,
        code: impl AsRef<str>,
        name: impl AsRef<str>,
        datatype: impl AsRef<str>,
        decimal_places: Option<i64>,
        valid_values: Option<Vec<String>>,
        unit: Option<String>,
        idempotency_key: IdempotencyKey,
    ) -> Result<Self, Denial> {
        Ok(Self {
            public_id,
            code: TermCode::parse(code)?,
            name: parse_name(name, 256)?,
            datatype: parse_datatype(datatype)?,
            decimal_places: parse_decimal_places(decimal_places)?,
            valid_values: parse_valid_values(valid_values)?,
            unit: parse_optional_text(unit, 32)?,
            idempotency_key,
        })
    }
}

/// Register-method command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MethodRegister {
    pub public_id: PublicId,
    pub code: TermCode,
    pub name: String,
    pub method_class: String,
    pub description: Option<String>,
    pub formula: Option<String>,
    pub idempotency_key: IdempotencyKey,
}

impl MethodRegister {
    #[allow(clippy::too_many_arguments)]
    pub fn parse(
        public_id: PublicId,
        code: impl AsRef<str>,
        name: impl AsRef<str>,
        method_class: impl AsRef<str>,
        description: Option<String>,
        formula: Option<String>,
        idempotency_key: IdempotencyKey,
    ) -> Result<Self, Denial> {
        Ok(Self {
            public_id,
            code: TermCode::parse(code)?,
            name: parse_name(name, 256)?,
            method_class: parse_name(method_class, 128)?,
            description: parse_optional_text(description, 1000)?,
            formula: parse_optional_text(formula, 1000)?,
            idempotency_key,
        })
    }
}

/// Register-variable command. Component refs are public ids of in-tenant
/// trait, method, and scale rows; the cell checks existence, then stores the
/// ids opaque — no joins, no cascade, no resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariableRegister {
    pub public_id: PublicId,
    pub code: TermCode,
    pub name: String,
    pub trait_id: PublicId,
    pub method_id: PublicId,
    pub scale_id: PublicId,
    pub growth_stage: Option<String>,
    pub status: String,
    pub idempotency_key: IdempotencyKey,
}

impl VariableRegister {
    #[allow(clippy::too_many_arguments)]
    pub fn parse(
        public_id: PublicId,
        code: impl AsRef<str>,
        name: impl AsRef<str>,
        trait_id: PublicId,
        method_id: PublicId,
        scale_id: PublicId,
        growth_stage: Option<String>,
        status: Option<String>,
        idempotency_key: IdempotencyKey,
    ) -> Result<Self, Denial> {
        Ok(Self {
            public_id,
            code: TermCode::parse(code)?,
            name: parse_name(name, 256)?,
            trait_id,
            method_id,
            scale_id,
            growth_stage: parse_optional_text(growth_stage, 128)?,
            status: parse_variable_status(status)?,
            idempotency_key,
        })
    }
}

/// One trait row owned by this cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraitEntry {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub code: TermCode,
    pub name: String,
    pub trait_class: String,
    pub description: Option<String>,
    pub ontology_refs: Vec<String>,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub schema_version: String,
}

/// One scale row owned by this cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScaleEntry {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub code: TermCode,
    pub name: String,
    pub datatype: String,
    pub decimal_places: Option<i64>,
    pub valid_values: Vec<String>,
    pub unit: Option<String>,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub schema_version: String,
}

/// One method row owned by this cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MethodEntry {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub code: TermCode,
    pub name: String,
    pub method_class: String,
    pub description: Option<String>,
    pub formula: Option<String>,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub schema_version: String,
}

/// One variable row owned by this cell. Component refs are public ids stored
/// opaque; the trait/method/scale identities behind them live in their own
/// tables, never joined here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VariableEntry {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub code: TermCode,
    pub name: String,
    pub trait_id: PublicId,
    pub method_id: PublicId,
    pub scale_id: PublicId,
    pub growth_stage: Option<String>,
    pub status: String,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub schema_version: String,
}

/// Local-first audit row. Audit of other cells' data stays in those cells;
/// this table records only this cell's own registrations, with the entity
/// kind carried in the action string
/// (`ontology.<kind>.registered`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditRow {
    pub tenant_id: TenantId,
    pub actor_id: String,
    pub action: String,
    pub public_id: PublicId,
    pub local_append: bool,
}

/// Write-contract actions owned by this cell, one per entity kind.
pub const TRAIT_REGISTERED_ACTION: &str = "ontology.trait.registered";
pub const SCALE_REGISTERED_ACTION: &str = "ontology.scale.registered";
pub const METHOD_REGISTERED_ACTION: &str = "ontology.method.registered";
pub const VARIABLE_REGISTERED_ACTION: &str = "ontology.variable.registered";

/// Text search over code or name prefixes, shared by all four list queries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TermFilter {
    pub search: Option<String>,
}

/// Variable list filter: prefix search plus an exact trait-code filter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VariableFilter {
    pub search: Option<String>,
    pub trait_code: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn term_code_rejects_empty_and_unsafe_chars() {
        assert!(TermCode::parse("PH").is_ok());
        assert!(TermCode::parse("CO_334:000001").is_ok());
        assert!(TermCode::parse("").is_err());
        assert!(TermCode::parse("  ").is_err());
        assert!(TermCode::parse("a/b").is_err());
        assert!(TermCode::parse("a;b").is_err());
    }

    #[test]
    fn datatype_restricted_to_vocabulary() {
        assert_eq!(parse_datatype("numeric").unwrap(), "numeric");
        assert_eq!(parse_datatype("code").unwrap(), "code");
        assert!(parse_datatype("float").is_err());
        assert!(parse_datatype("").is_err());
    }

    #[test]
    fn decimal_places_bounded() {
        assert_eq!(parse_decimal_places(None).unwrap(), None);
        assert_eq!(parse_decimal_places(Some(2)).unwrap(), Some(2));
        assert!(parse_decimal_places(Some(7)).is_err());
        assert!(parse_decimal_places(Some(-1)).is_err());
    }

    #[test]
    fn valid_values_capped_and_trimmed() {
        let ok: Vec<String> = (0..MAX_VALID_VALUES).map(|i| format!("v{i}")).collect();
        assert_eq!(
            parse_valid_values(Some(ok)).unwrap().len(),
            MAX_VALID_VALUES
        );
        let too_many: Vec<String> = (0..=MAX_VALID_VALUES).map(|i| format!("v{i}")).collect();
        assert!(parse_valid_values(Some(too_many)).is_err());
        assert!(parse_valid_values(Some(vec!["  ".into()])).is_err());
    }

    #[test]
    fn variable_status_defaults_to_active() {
        assert_eq!(parse_variable_status(None).unwrap(), "active");
        assert_eq!(
            parse_variable_status(Some("draft".into())).unwrap(),
            "draft"
        );
        assert!(parse_variable_status(Some("archived".into())).is_err());
    }

    #[test]
    fn ontology_refs_capped() {
        let refs: Vec<String> = (0..=MAX_ONTOLOGY_REFS)
            .map(|i| format!("CO_1:{i}"))
            .collect();
        assert!(
            TraitRegister::parse(
                PublicId::new_uuid7(),
                "T-1",
                "Plant height",
                "Morphological",
                None,
                refs,
                IdempotencyKey::parse("register-types-01").unwrap(),
            )
            .is_err()
        );
    }
}
