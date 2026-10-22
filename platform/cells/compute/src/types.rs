//! Scientific-compute cell — Phase 9 first capability (thermal-time GDD).
//!
//! ## Purpose
//! Own deterministic job results with provenance and explicit uncertainty
//! for one tenant home-shard. Every accepted submission runs the versioned
//! pure-integer kernel at registration and stores one job row plus one
//! local-first audit row, atomically.
//!
//! ## Mental model
//! ```text
//! HTTP / caller
//!    → kernel admit_write
//!    → validate inputs → run pure kernel → atomic commit (idempotency + job + audit)
//! ```
//!
//! ## Responsibilities
//! Job command validation, deterministic compute, idempotent submit,
//! tenant-scoped reads. Source refs are stored opaque and never resolved
//! here.
//!
//! ## Non-responsibilities
//! Source trial/weather facts, worker databases, async workers and
//! cancellation, GWAS and sibling methods, value scoring, BrAPI-shaped
//! tables, HTTP, broker transport, and event publication. Those belong in
//! other cells or later slices.
//!
//! ## Invariants
//! - Each job carries a curator-assigned code, unique per tenant, enforced
//!   by the database, not by caller habit.
//! - Replay of an identical key returns the existing job and adds no audit
//!   row.
//! - A reused key with a different payload is `IdempotencyConflict`.
//! - A reused code with a different payload is `InvalidInput` (identity
//!   collision, never a silent overwrite).
//! - The stored result always equals a fresh kernel run over the stored
//!   inputs — bit-for-bit, no tolerance band, no floats anywhere.
//! - The stored assumptions string is never empty.
//! - At most 366 daily inputs per job (one leap year): the resource budget
//!   is a contract bound, not a suggestion.
//! - The cell does not write unless the kernel gate admits the request.
//! - The store resolves idempotency and writes job + audit in one
//!   transaction; `MemoryStore` mirrors that atomic shape only for isolated
//!   tests.

use std::fmt;

use bij_kernel::{Denial, IdempotencyKey, TenantId};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::kernel::{DEFAULT_ASSUMPTIONS, GddDay, GddMethod, KERNEL_VERSION};

pub const COMPUTE_CAPABILITY: &str = "science.compute.jobs";
pub const COMPUTE_WRITE_PERMISSION: &str = "science.compute.write";
pub const COMPUTE_READ_PERMISSION: &str = "science.compute.read";

/// Cell-owned write contract version. Bumped only by an accepted decision
/// with a migration; readers must not assume it.
pub const COMPUTE_SCHEMA: &str = "scientific-compute-1";

/// Resource budget: at most one leap year of daily inputs per job.
pub const MAX_DAILY_INPUTS: usize = 366;

/// Bound for opaque source-fact refs per job. Refs are links, not data;
/// the cap keeps the payload bounded at the boundary.
pub const MAX_SOURCE_REFS: usize = 16;

/// Bounds for validated milli-degree inputs.
pub const MIN_TEMP_MILLI: i64 = -100_000;
pub const MAX_TEMP_MILLI: i64 = 100_000;
pub const MIN_BASE_TEMP_MILLI: i64 = -50_000;
pub const MAX_BASE_TEMP_MILLI: i64 = 50_000;

/// Curator-assigned job identity. Unique per tenant. Bounded charset so the
/// value is safe in URLs, logs, and adapters.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct JobCode(String);

impl JobCode {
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

impl fmt::Display for JobCode {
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

/// One validated day: milli-degree integers with tmax ≥ tmin. Physical
/// impossibility (tmax < tmin) fails closed here, not in the kernel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyInput {
    pub tmax_milli: i64,
    pub tmin_milli: i64,
}

impl DailyInput {
    pub fn parse(tmax_milli: i64, tmin_milli: i64) -> Result<Self, Denial> {
        if !(MIN_TEMP_MILLI..=MAX_TEMP_MILLI).contains(&tmax_milli)
            || !(MIN_TEMP_MILLI..=MAX_TEMP_MILLI).contains(&tmin_milli)
            || tmax_milli < tmin_milli
        {
            return Err(Denial::InvalidInput);
        }
        Ok(Self {
            tmax_milli,
            tmin_milli,
        })
    }

    pub(crate) fn as_gdd_day(self) -> GddDay {
        GddDay {
            tmax_milli: self.tmax_milli,
            tmin_milli: self.tmin_milli,
        }
    }
}

fn parse_base_temp(value: i64) -> Result<i64, Denial> {
    if (MIN_BASE_TEMP_MILLI..=MAX_BASE_TEMP_MILLI).contains(&value) {
        Ok(value)
    } else {
        Err(Denial::InvalidInput)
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
            PublicId::parse(trimmed)?;
            Ok(trimmed.to_owned())
        })
        .collect::<Result<_, Denial>>()?;
    if refs.len() > MAX_SOURCE_REFS {
        return Err(Denial::InvalidInput);
    }
    Ok(refs)
}

/// Submit-job command. All inputs arrive raw and are validated here, at the
/// cell boundary of the domain — never in SQL. The kernel runs at
/// registration, not later: a stored job always carries its computed result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComputeSubmit {
    pub public_id: PublicId,
    pub code: JobCode,
    pub method: GddMethod,
    pub base_temp_milli: i64,
    pub upper_cap_milli: Option<i64>,
    pub daily: Vec<DailyInput>,
    pub source_refs: Vec<String>,
    pub assumptions: Option<String>,
    pub idempotency_key: IdempotencyKey,
}

impl ComputeSubmit {
    #[allow(clippy::too_many_arguments)]
    pub fn parse(
        public_id: PublicId,
        code: impl AsRef<str>,
        method: impl AsRef<str>,
        base_temp_milli: i64,
        upper_cap_milli: Option<i64>,
        daily: Vec<(i64, i64)>,
        source_refs: Vec<String>,
        assumptions: Option<String>,
        idempotency_key: IdempotencyKey,
    ) -> Result<Self, Denial> {
        let method = GddMethod::parse(method.as_ref()).ok_or(Denial::InvalidInput)?;
        // Corn-specific fixes its own caps; a caller cap would create two
        // competing semantics, so it fails closed.
        if method == GddMethod::CornSpecific && upper_cap_milli.is_some() {
            return Err(Denial::InvalidInput);
        }
        if daily.is_empty() || daily.len() > MAX_DAILY_INPUTS {
            return Err(Denial::InvalidInput);
        }
        let days: Vec<DailyInput> = daily
            .into_iter()
            .map(|(tmax, tmin)| DailyInput::parse(tmax, tmin))
            .collect::<Result<_, Denial>>()?;
        if let Some(cap) = upper_cap_milli
            && !(MIN_TEMP_MILLI..=MAX_TEMP_MILLI).contains(&cap)
        {
            return Err(Denial::InvalidInput);
        }
        Ok(Self {
            public_id,
            code: JobCode::parse(code)?,
            method,
            base_temp_milli: parse_base_temp(base_temp_milli)?,
            upper_cap_milli,
            daily: days,
            source_refs: parse_opaque_refs(source_refs)?,
            assumptions: parse_optional_text(assumptions, 1000)?,
            idempotency_key,
        })
    }

    pub fn assumptions_or_default(&self) -> String {
        self.assumptions
            .clone()
            .unwrap_or_else(|| DEFAULT_ASSUMPTIONS.to_owned())
    }
}

/// One job row owned by this cell: inputs, the kernel-computed result, and
/// the provenance that lets any consumer recompute it exactly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobEntry {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub code: JobCode,
    pub method: String,
    pub kernel_version: String,
    pub base_temp_milli: i64,
    pub upper_cap_milli: Option<i64>,
    pub daily: Vec<DailyInput>,
    pub source_refs: Vec<String>,
    pub assumptions: String,
    pub total_gdd_milli: i64,
    pub days_total: u64,
    pub days_positive: u64,
    /// Null means deterministic-exact: the integer kernel models no
    /// measurement error. A numeric value would carry modeled uncertainty
    /// (no method produces one in this slice).
    pub uncertainty_milli: Option<i64>,
    pub inputs_digest: String,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub schema_version: String,
}

/// Canonical input encoding for the inputs digest. Field order is fixed;
/// changing it changes every digest, so it changes only with the schema.
pub fn inputs_digest(
    method: GddMethod,
    base_temp_milli: i64,
    upper_cap_milli: Option<i64>,
    daily: &[DailyInput],
    source_refs: &[String],
) -> String {
    let mut encoding = format!(
        "{}|{KERNEL_VERSION}|{base_temp_milli}|{}|{}|",
        method.as_str(),
        upper_cap_milli
            .map(|cap| cap.to_string())
            .unwrap_or_default(),
        daily.len()
    );
    for day in daily {
        encoding.push_str(&format!("{},{};", day.tmax_milli, day.tmin_milli));
    }
    encoding.push('|');
    encoding.push_str(&source_refs.join(","));
    let digest: String = Sha256::digest(encoding.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    digest
}

/// Local-first audit row. Audit of other cells' data stays in those cells;
/// this table records only this cell's own submissions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditRow {
    pub tenant_id: TenantId,
    pub actor_id: String,
    pub action: String,
    pub public_id: PublicId,
    pub local_append: bool,
}

/// Write contract owned by this cell.
pub const JOB_SUBMITTED_ACTION: &str = "science.job.submitted";

/// Write contract for the scientific method family (second table, same
/// audit table — the kind rides in the action string).
pub const SCIENTIFIC_JOB_SUBMITTED_ACTION: &str = "science.scientific_job.submitted";

/// Text search over code prefixes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JobFilter {
    pub search: Option<String>,
    pub method: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_code_rejects_empty_and_unsafe_chars() {
        assert!(JobCode::parse("GDD-KHARIF-24").is_ok());
        assert!(JobCode::parse("J1").is_ok());
        assert!(JobCode::parse("").is_err());
        assert!(JobCode::parse("  ").is_err());
        assert!(JobCode::parse("a/b").is_err());
        assert!(JobCode::parse("a;b").is_err());
    }

    #[test]
    fn daily_input_rejects_inversions_and_out_of_range() {
        assert!(DailyInput::parse(25_000, 15_000).is_ok());
        assert!(DailyInput::parse(15_000, 25_000).is_err());
        assert!(DailyInput::parse(150_000, 15_000).is_err());
        assert!(DailyInput::parse(25_000, -150_000).is_err());
    }

    #[test]
    fn base_temp_bounded() {
        assert!(parse_base_temp(10_000).is_ok());
        assert!(parse_base_temp(-50_000).is_ok());
        assert!(parse_base_temp(50_001).is_err());
    }

    #[test]
    fn corn_specific_rejects_caller_cap() {
        let submit = ComputeSubmit::parse(
            PublicId::new_uuid7(),
            "J-1",
            "corn-specific",
            10_000,
            Some(28_000),
            vec![(25_000, 15_000)],
            vec![],
            None,
            IdempotencyKey::parse("submit-types-01").unwrap(),
        );
        assert!(submit.is_err());
    }

    #[test]
    fn daily_count_capped_at_one_leap_year() {
        let days: Vec<(i64, i64)> = (0..=MAX_DAILY_INPUTS).map(|_| (20_000, 10_000)).collect();
        let submit = ComputeSubmit::parse(
            PublicId::new_uuid7(),
            "J-1",
            "mcmaster-wilhelm",
            10_000,
            None,
            days,
            vec![],
            None,
            IdempotencyKey::parse("submit-types-02").unwrap(),
        );
        assert!(submit.is_err());
        let empty = ComputeSubmit::parse(
            PublicId::new_uuid7(),
            "J-1",
            "mcmaster-wilhelm",
            10_000,
            None,
            vec![],
            vec![],
            None,
            IdempotencyKey::parse("submit-types-03").unwrap(),
        );
        assert!(empty.is_err());
    }

    #[test]
    fn source_refs_must_be_uuids_and_capped() {
        let good = "01999999-0000-7000-8000-000000000001".to_owned();
        assert_eq!(parse_opaque_refs(vec![good.clone()]).unwrap(), vec![good]);
        assert!(parse_opaque_refs(vec!["not-a-uuid".into()]).is_err());
        let many: Vec<String> = (0..=MAX_SOURCE_REFS)
            .map(|_| "01999999-0000-7000-8000-000000000001".to_owned())
            .collect();
        assert!(parse_opaque_refs(many).is_err());
    }

    #[test]
    fn inputs_digest_stable_and_sensitive() {
        let days = vec![
            DailyInput::parse(25_000, 15_000).unwrap(),
            DailyInput::parse(30_000, 20_000).unwrap(),
        ];
        let first = inputs_digest(GddMethod::McMasterWilhelm, 10_000, None, &days, &[]);
        let second = inputs_digest(GddMethod::McMasterWilhelm, 10_000, None, &days, &[]);
        assert_eq!(first, second);
        assert_eq!(first.len(), 64);
        let changed = inputs_digest(GddMethod::McMasterWilhelm, 10_000, None, &days[..1], &[]);
        assert_ne!(first, changed);
    }
}
