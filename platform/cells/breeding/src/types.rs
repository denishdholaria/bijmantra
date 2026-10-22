//! Breeding record cell — Phase 12e fifth admission.
//!
//! ## Purpose
//! Own crossing projects, planned crosses, crosses, and selection decisions
//! for one tenant home-shard. Every accepted registration writes one record
//! row and one local-first audit row, atomically.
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
//! Project refs are existence-gated in-tenant (same cell); parent, subject,
//! trial, and planned-cross-execution refs are stored opaque and never
//! resolved here — cross-cell reads are forbidden in the critical write
//! path. Execution of a planned cross is evidenced by a later Cross record
//! naming it, never by a status transition (the registry has no updates).
//!
//! ## Non-responsibilities
//! Genomic scores, design compute, DH/speed-breeding advancement records,
//! pedigree relationship mathematics (A / A^-1 construction lives in the
//! compute cell), tree computation, dates beyond the crossing year,
//! person identity, BrAPI-shaped bundle tables, HTTP, broker transport, and
//! event publication. Those belong in other cells or later slices.
//! Domain parentage facts — progeny registration and pedigree lineage
//! resolution over owned cross records — ARE owned here (see `lineage`);
//! only the numerical science is elsewhere.
//!
//! ## Invariants
//! - Each kind carries a curator-assigned code, unique per tenant per kind,
//!   enforced by the database, not by caller habit.
//! - Replay of an identical key returns the existing record and adds no
//!   audit row.
//! - A reused key with a different payload is `IdempotencyConflict`.
//! - A reused code with a different payload is `InvalidInput` (identity
//!   collision, never a silent overwrite).
//! - In-tenant refs (project; planned-cross execution link) must exist at
//!   registration; the registry is append-only, so the checks cannot go
//!   stale by deletion.
//! - The cell does not write unless the kernel gate admits the request.
//! - The store resolves idempotency and writes record + audit in one
//!   transaction; `MemoryStore` mirrors that atomic shape only for isolated
//!   tests.

use std::fmt;

use bij_kernel::{Denial, IdempotencyKey, TenantId};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const BREEDING_CAPABILITY: &str = "breeding.records";
pub const BREEDING_WRITE_PERMISSION: &str = "breeding.records.write";
pub const BREEDING_READ_PERMISSION: &str = "breeding.records.read";

/// Cell-owned write contract version. Bumped only by an accepted decision
/// with a migration; readers must not assume it.
pub const BREEDING_SCHEMA: &str = "breeding-record-1";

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

fn parse_year(value: Option<i64>) -> Result<Option<i64>, Denial> {
    match value {
        None => Ok(None),
        Some(year) if (1900..=2100).contains(&year) => Ok(Some(year)),
        Some(_) => Err(Denial::InvalidInput),
    }
}

/// Selection decision vocabulary. Already the prototype's nursery
/// vocabulary (advance/reject/hold/release); the cell adopts it, it does
/// not invent a competing one.
pub const SELECTION_DECISIONS: &[&str] = &["advance", "reject", "hold", "release"];

fn parse_decision(value: impl AsRef<str>) -> Result<String, Denial> {
    let trimmed = value.as_ref().trim();
    if SELECTION_DECISIONS.contains(&trimmed) {
        Ok(trimmed.to_owned())
    } else {
        Err(Denial::InvalidInput)
    }
}

/// Register-crossing-project command. All strings arrive raw and are
/// validated here, at the cell boundary of the domain — never in SQL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRegister {
    pub public_id: PublicId,
    pub code: RecordCode,
    pub name: String,
    pub description: Option<String>,
    pub crossing_year: Option<i64>,
    pub idempotency_key: IdempotencyKey,
}

impl ProjectRegister {
    pub fn parse(
        public_id: PublicId,
        code: impl AsRef<str>,
        name: impl AsRef<str>,
        description: Option<String>,
        crossing_year: Option<i64>,
        idempotency_key: IdempotencyKey,
    ) -> Result<Self, Denial> {
        Ok(Self {
            public_id,
            code: RecordCode::parse(code)?,
            name: parse_name(name, 256)?,
            description: parse_optional_text(description, 1000)?,
            crossing_year: parse_year(crossing_year)?,
            idempotency_key,
        })
    }
}

/// Register-planned-cross command. Parents are public ids of other cells'
/// records: accepted as opaque UUIDs here, never resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedCrossRegister {
    pub public_id: PublicId,
    pub code: RecordCode,
    pub name: String,
    pub project_ref: PublicId,
    pub female_parent: PublicId,
    pub male_parent: PublicId,
    pub crossing_method: Option<String>,
    pub idempotency_key: IdempotencyKey,
}

impl PlannedCrossRegister {
    #[allow(clippy::too_many_arguments)]
    pub fn parse(
        public_id: PublicId,
        code: impl AsRef<str>,
        name: impl AsRef<str>,
        project_ref: PublicId,
        female_parent: impl AsRef<str>,
        male_parent: impl AsRef<str>,
        crossing_method: Option<String>,
        idempotency_key: IdempotencyKey,
    ) -> Result<Self, Denial> {
        Ok(Self {
            public_id,
            code: RecordCode::parse(code)?,
            name: parse_name(name, 256)?,
            project_ref,
            female_parent: PublicId::parse(female_parent.as_ref().trim())
                .map_err(|_| Denial::InvalidInput)?,
            male_parent: PublicId::parse(male_parent.as_ref().trim())
                .map_err(|_| Denial::InvalidInput)?,
            crossing_method: parse_optional_text(crossing_method, 64)?,
            idempotency_key,
        })
    }
}

/// Register-cross command. The planned-cross link is optional: a cross made
/// without a prior plan is still a first-class record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrossRegister {
    pub public_id: PublicId,
    pub code: RecordCode,
    pub name: String,
    pub project_ref: PublicId,
    pub planned_cross_ref: Option<PublicId>,
    pub female_parent: PublicId,
    pub male_parent: PublicId,
    pub cross_type: Option<String>,
    pub generation: Option<String>,
    pub idempotency_key: IdempotencyKey,
}

impl CrossRegister {
    #[allow(clippy::too_many_arguments)]
    pub fn parse(
        public_id: PublicId,
        code: impl AsRef<str>,
        name: impl AsRef<str>,
        project_ref: PublicId,
        planned_cross_ref: Option<String>,
        female_parent: impl AsRef<str>,
        male_parent: impl AsRef<str>,
        cross_type: Option<String>,
        generation: Option<String>,
        idempotency_key: IdempotencyKey,
    ) -> Result<Self, Denial> {
        let planned = match planned_cross_ref {
            None => None,
            Some(raw) => {
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(PublicId::parse(trimmed).map_err(|_| Denial::InvalidInput)?)
                }
            }
        };
        Ok(Self {
            public_id,
            code: RecordCode::parse(code)?,
            name: parse_name(name, 256)?,
            project_ref,
            planned_cross_ref: planned,
            female_parent: PublicId::parse(female_parent.as_ref().trim())
                .map_err(|_| Denial::InvalidInput)?,
            male_parent: PublicId::parse(male_parent.as_ref().trim())
                .map_err(|_| Denial::InvalidInput)?,
            cross_type: parse_optional_text(cross_type, 64)?,
            generation: parse_optional_text(generation, 32)?,
            idempotency_key,
        })
    }
}

/// Register-selection-decision command. The subject and trial refs are
/// public ids of other cells' records: stored opaque, never resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionRegister {
    pub public_id: PublicId,
    pub code: RecordCode,
    pub name: String,
    pub subject_ref: PublicId,
    pub decision: String,
    pub trial_ref: Option<PublicId>,
    pub notes: Option<String>,
    pub idempotency_key: IdempotencyKey,
}

impl SelectionRegister {
    #[allow(clippy::too_many_arguments)]
    pub fn parse(
        public_id: PublicId,
        code: impl AsRef<str>,
        name: impl AsRef<str>,
        subject_ref: impl AsRef<str>,
        decision: impl AsRef<str>,
        trial_ref: Option<String>,
        notes: Option<String>,
        idempotency_key: IdempotencyKey,
    ) -> Result<Self, Denial> {
        let trial = match trial_ref {
            None => None,
            Some(raw) => {
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(PublicId::parse(trimmed).map_err(|_| Denial::InvalidInput)?)
                }
            }
        };
        Ok(Self {
            public_id,
            code: RecordCode::parse(code)?,
            name: parse_name(name, 256)?,
            subject_ref: PublicId::parse(subject_ref.as_ref().trim())
                .map_err(|_| Denial::InvalidInput)?,
            decision: parse_decision(decision)?,
            trial_ref: trial,
            notes: parse_optional_text(notes, 1000)?,
            idempotency_key,
        })
    }
}

/// One crossing-project row owned by this cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectEntry {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub code: RecordCode,
    pub name: String,
    pub description: Option<String>,
    pub crossing_year: Option<i64>,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub schema_version: String,
}

/// One planned-cross row owned by this cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedCrossEntry {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub code: RecordCode,
    pub name: String,
    pub project_ref: PublicId,
    pub female_parent: PublicId,
    pub male_parent: PublicId,
    pub crossing_method: Option<String>,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub schema_version: String,
}

/// One cross row owned by this cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossEntry {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub code: RecordCode,
    pub name: String,
    pub project_ref: PublicId,
    pub planned_cross_ref: Option<PublicId>,
    pub female_parent: PublicId,
    pub male_parent: PublicId,
    pub cross_type: Option<String>,
    pub generation: Option<String>,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub schema_version: String,
}

/// One selection-decision row owned by this cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectionEntry {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub code: RecordCode,
    pub name: String,
    pub subject_ref: PublicId,
    pub decision: String,
    pub trial_ref: Option<PublicId>,
    pub notes: Option<String>,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub schema_version: String,
}

/// Register-progeny command. One row states one domain fact: the
/// individual named by `individual_ref` was produced by the actual cross
/// named by `cross_ref`.
///
/// - `cross_ref` must name an in-tenant `breeding_cross` row (actual
///   cross). Planned crosses live in another table and cannot satisfy
///   the reference, so a planned mating is never parentage evidence.
/// - `individual_ref` is a public id owned by another cell (typically a
///   germplasm accession): accepted as an opaque UUID here, never
///   resolved — same invariant as parents, subjects, and trials.
/// - One offspring names exactly one producing cross: the store holds a
///   per-tenant uniqueness fence on `individual_ref`, so a second claim
///   on the same offspring is an identity collision, never a merge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgenyRegister {
    pub public_id: PublicId,
    pub code: RecordCode,
    pub name: String,
    pub cross_ref: PublicId,
    pub individual_ref: PublicId,
    pub idempotency_key: IdempotencyKey,
}

impl ProgenyRegister {
    pub fn parse(
        public_id: PublicId,
        code: impl AsRef<str>,
        name: impl AsRef<str>,
        cross_ref: PublicId,
        individual_ref: impl AsRef<str>,
        idempotency_key: IdempotencyKey,
    ) -> Result<Self, Denial> {
        Ok(Self {
            public_id,
            code: RecordCode::parse(code)?,
            name: parse_name(name, 256)?,
            cross_ref,
            individual_ref: PublicId::parse(individual_ref.as_ref().trim())
                .map_err(|_| Denial::InvalidInput)?,
            idempotency_key,
        })
    }
}

/// One progeny row owned by this cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgenyEntry {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub code: RecordCode,
    pub name: String,
    pub cross_ref: PublicId,
    pub individual_ref: PublicId,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub schema_version: String,
}

/// Local-first audit row. Audit of other cells' data stays in those cells;
/// this table records only this cell's own registrations, with the entity
/// kind carried in the action string (`breeding.<kind>.registered`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditRow {
    pub tenant_id: TenantId,
    pub actor_id: String,
    pub action: String,
    pub public_id: PublicId,
    pub local_append: bool,
}

/// Write-contract actions owned by this cell, one per entity kind.
pub const PROJECT_REGISTERED_ACTION: &str = "breeding.project.registered";
pub const PLANNED_CROSS_REGISTERED_ACTION: &str = "breeding.planned_cross.registered";
pub const CROSS_REGISTERED_ACTION: &str = "breeding.cross.registered";
pub const SELECTION_REGISTERED_ACTION: &str = "breeding.selection.registered";
pub const PROGENY_REGISTERED_ACTION: &str = "breeding.progeny.registered";

/// Text search over code or name prefixes, shared by all four list queries.
/// Selections additionally carry an exact opaque `subject_ref` match; the
/// other kinds ignore it. The subject is stored opaque and never resolved —
/// the predicate compares the stored string only, regardless of which cell
/// owns the cited record.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecordFilter {
    pub search: Option<String>,
    pub subject_ref: Option<String>,
}

/// Cross list filter: prefix search plus an exact project-code filter. The
/// project filter resolves the project in-tenant (same cell); planned-cross
/// filtering is not offered because execution links are evidence, not
/// taxonomy.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CrossFilter {
    pub search: Option<String>,
    pub project_code: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_code_rejects_empty_and_unsafe_chars() {
        assert!(RecordCode::parse("IR8xPETA").is_ok());
        assert!(RecordCode::parse("C-1").is_ok());
        assert!(RecordCode::parse("").is_err());
        assert!(RecordCode::parse("  ").is_err());
        assert!(RecordCode::parse("a/b").is_err());
        assert!(RecordCode::parse("a;b").is_err());
    }

    #[test]
    fn decision_restricted_to_vocabulary() {
        assert_eq!(parse_decision("advance").unwrap(), "advance");
        assert_eq!(parse_decision("release").unwrap(), "release");
        assert!(parse_decision("promote").is_err());
        assert!(parse_decision("").is_err());
    }

    #[test]
    fn year_is_bounded() {
        assert_eq!(parse_year(None).unwrap(), None);
        assert_eq!(parse_year(Some(2024)).unwrap(), Some(2024));
        assert!(parse_year(Some(1899)).is_err());
        assert!(parse_year(Some(2101)).is_err());
    }

    #[test]
    fn parent_refs_must_be_uuids() {
        let planned = PlannedCrossRegister::parse(
            PublicId::new_uuid7(),
            "PC-1",
            "IR8 x Peta",
            PublicId::new_uuid7(),
            "not-a-uuid",
            "also-not-a-uuid",
            None,
            IdempotencyKey::parse("register-types-01").unwrap(),
        );
        assert!(planned.is_err());
        let blank = PlannedCrossRegister::parse(
            PublicId::new_uuid7(),
            "PC-1",
            "IR8 x Peta",
            PublicId::new_uuid7(),
            "   ",
            "01999999-0000-7000-8000-000000000001",
            None,
            IdempotencyKey::parse("register-types-02").unwrap(),
        );
        assert!(blank.is_err());
    }
}
