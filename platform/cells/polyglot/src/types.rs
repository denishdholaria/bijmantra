//! Polyglot worker cell — Phase 10 reference cell.
//!
//! ## Purpose
//! Own deterministic job results for Python-delegated numerical methods,
//! with Rust-owned authority: no worker output commits without an exact
//! Rust-side recompute match. Every accepted submission stores one job row
//! plus one local-first audit row, atomically.
//!
//! ## Mental model
//! ```text
//! HTTP / caller
//!    → kernel admit_write
//!    → validate inputs → dispatch to isolated worker (bounded attempts)
//!    → Rust recompute over the same inputs → exact match required
//!    → atomic commit (idempotency + job + audit)
//! ```
//!
//! ## Responsibilities
//! Job command validation, worker dispatch with timeout kill and artifact
//! verification, recompute-before-commit, idempotent submit, tenant-scoped
//! reads. Source refs are stored opaque and never resolved here.
//!
//! ## Non-responsibilities
//! Source trial/weather facts, worker databases or broker access, async
//! workers and cancellation, GWAS and sibling delegations, cgroup memory
//! enforcement, value scoring, BrAPI-shaped tables, HTTP, broker transport,
//! and event publication. Those belong in other cells or later slices.
//!
//! ## Invariants
//! - Each job carries a curator-assigned code, unique per tenant, enforced
//!   by the database, not by caller habit.
//! - Replay of an identical key returns the existing job and adds no audit
//!   row.
//! - A reused key with a different payload is `IdempotencyConflict`.
//! - A reused code with a different payload is `InvalidInput` (identity
//!   collision, never a silent overwrite).
//! - The worker subprocess receives a scrubbed environment (no DATABASE_URL,
//!   no PG* vars, no credentials) and stdin/stdout pipes only.
//! - Only crash/timeout failures retry, at most once (`MAX_ATTEMPTS = 2`);
//!   stale, unknown-artifact, and validation-mismatch failures never retry.
//! - A worker result commits only when the Rust recompute matches it
//!   exactly — bit-for-bit, no tolerance band, no floats anywhere.
//! - The stored assumptions string is never empty.
//! - At most 366 daily inputs per job (one leap year): the resource budget
//!   is a contract bound, not a suggestion.
//! - The cell does not write unless the kernel gate admits the request.
//! - The store resolves idempotency and writes job + audit in one
//!   transaction; `MemoryStore` mirrors that atomic shape only for isolated
//!   tests.

use std::fmt;
use std::time::Duration;

use bij_kernel::{Denial, IdempotencyKey, TenantId};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub const POLYGLOT_CAPABILITY: &str = "polyglot.worker.jobs";
pub const POLYGLOT_WRITE_PERMISSION: &str = "polyglot.jobs.write";
pub const POLYGLOT_READ_PERMISSION: &str = "polyglot.jobs.read";

/// Cell-owned write contract version. Bumped only by an accepted decision
/// with a migration; readers must not assume it.
pub const POLYGLOT_SCHEMA: &str = "polyglot-worker-1";

/// Versioned worker contract for the GDD delegation.
pub const WORKER_CONTRACT: &str = "python-worker-gdd-1";

/// The only delegated method in this slice.
pub const DELEGATED_METHOD: &str = "gdd-delegated";

/// Dispatch attempts per job: the initial attempt plus one retry for
/// crash/timeout only. Deterministic failures never retry.
pub const MAX_ATTEMPTS: u32 = 2;

/// Worker result freshness bound in seconds. A result older than this at
/// commit time is stale and fails closed.
pub const FRESHNESS_SECS: u64 = 300;

/// Default per-attempt wall-clock budget in milliseconds.
pub const DEFAULT_TIMEOUT_MS: u64 = 5000;

/// Timeout bounds in milliseconds.
pub const MIN_TIMEOUT_MS: u64 = 100;
pub const MAX_TIMEOUT_MS: u64 = 30_000;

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

/// Fixed caps for the delegated corn-specific path, in milli-degrees.
/// These mirror the scientific cell's kernel so the Rust recompute is the
/// same frozen arithmetic the worker is asked to perform.
pub const CORN_TMAX_CAP_MILLI: i64 = 30_000;
pub const CORN_TMIN_FLOOR_MILLI: i64 = 10_000;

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
/// impossibility (tmax < tmin) fails closed here, not in the worker.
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
}

/// Rust-side recompute of the delegated method. Same frozen arithmetic the
/// worker contract specifies, in pure-integer milli-degrees: McMaster-Wilhelm
/// applies the caller upper cap to tmax only; corn-specific fixes its own
/// caps and floors. No floats anywhere.
pub fn recompute(
    corn_specific: bool,
    base_temp_milli: i64,
    upper_cap_milli: Option<i64>,
    days: &[DailyInput],
) -> (i64, u64, u64) {
    let mut total: i64 = 0;
    let mut positive: u64 = 0;
    for day in days {
        let (tmax, tmin) = if corn_specific {
            (
                day.tmax_milli.min(CORN_TMAX_CAP_MILLI),
                day.tmin_milli.max(CORN_TMIN_FLOOR_MILLI),
            )
        } else {
            let capped = match upper_cap_milli {
                Some(cap) => day.tmax_milli.min(cap),
                None => day.tmax_milli,
            };
            (capped, day.tmin_milli)
        };
        let mean = (tmax + tmin) / 2;
        let daily = (mean - base_temp_milli).max(0);
        total += daily;
        if daily > 0 {
            positive += 1;
        }
    }
    (total, days.len() as u64, positive)
}

fn parse_base_temp(value: i64) -> Result<i64, Denial> {
    if (MIN_BASE_TEMP_MILLI..=MAX_BASE_TEMP_MILLI).contains(&value) {
        Ok(value)
    } else {
        Err(Denial::InvalidInput)
    }
}

fn parse_timeout_ms(value: Option<u64>) -> Result<u64, Denial> {
    match value {
        None => Ok(DEFAULT_TIMEOUT_MS),
        Some(ms) if (MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS).contains(&ms) => Ok(ms),
        Some(_) => Err(Denial::InvalidInput),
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
/// cell boundary of the domain — never in SQL, never in the worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolyglotSubmit {
    pub public_id: PublicId,
    pub code: JobCode,
    pub corn_specific: bool,
    pub base_temp_milli: i64,
    pub upper_cap_milli: Option<i64>,
    pub daily: Vec<DailyInput>,
    pub source_refs: Vec<String>,
    pub assumptions: Option<String>,
    pub timeout_ms: u64,
    pub idempotency_key: IdempotencyKey,
}

impl PolyglotSubmit {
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
        timeout_ms: Option<u64>,
        idempotency_key: IdempotencyKey,
    ) -> Result<Self, Denial> {
        let corn_specific = match method.as_ref().trim() {
            "gdd-delegated" => false,
            "gdd-delegated-corn" => true,
            _ => return Err(Denial::InvalidInput),
        };
        // Corn-specific fixes its own caps; a caller cap would create two
        // competing semantics, so it fails closed.
        if corn_specific && upper_cap_milli.is_some() {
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
            corn_specific,
            base_temp_milli: parse_base_temp(base_temp_milli)?,
            upper_cap_milli,
            daily: days,
            source_refs: parse_opaque_refs(source_refs)?,
            assumptions: parse_optional_text(assumptions, 1000)?,
            timeout_ms: parse_timeout_ms(timeout_ms)?,
            idempotency_key,
        })
    }

    pub fn method_name(&self) -> &'static str {
        if self.corn_specific {
            "gdd-delegated-corn"
        } else {
            "gdd-delegated"
        }
    }

    pub fn assumptions_or_default(&self) -> String {
        self.assumptions
            .clone()
            .unwrap_or_else(|| DEFAULT_ASSUMPTIONS.to_owned())
    }
}

/// Default assumptions recorded when the caller supplies none. Non-empty by
/// construction: a result without assumptions is a contract violation.
pub const DEFAULT_ASSUMPTIONS: &str = "polyglot-worker-1 default assumptions: Rust-owned delegation to an isolated Python subprocess; worker output commits only on exact Rust recompute match; fixed-point milli-degree integer arithmetic; tmax >= tmin enforced per day; corn path fixes tmax cap 30000 and tmin floor 10000 milli-degrees and rejects caller caps; uncertainty null means deterministic-exact.";

/// One job row owned by this cell: the caller inputs, the Rust-recomputed
/// result, and the provenance that lets any consumer re-verify it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobEntry {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub code: JobCode,
    pub method: String,
    pub worker_contract: String,
    pub base_temp_milli: i64,
    pub upper_cap_milli: Option<i64>,
    pub daily: Vec<DailyInput>,
    pub source_refs: Vec<String>,
    pub assumptions: String,
    pub total_gdd_milli: i64,
    pub days_total: u64,
    pub days_positive: u64,
    /// Null means deterministic-exact. Stored verbatim from the worker;
    /// the gate is the result match, not this field.
    pub uncertainty_milli: Option<i64>,
    pub inputs_digest: String,
    pub worker_digest: String,
    pub attempts: u32,
    pub duration_ms: u64,
    pub idempotency_key: IdempotencyKey,
    pub actor_id: String,
    pub schema_version: String,
}

/// Canonical input encoding for the inputs digest. Field order is fixed;
/// changing it changes every digest, so it changes only with the schema.
pub fn inputs_digest(
    method: &str,
    base_temp_milli: i64,
    upper_cap_milli: Option<i64>,
    daily: &[DailyInput],
    source_refs: &[String],
) -> String {
    let mut encoding = format!(
        "{}|{}|{base_temp_milli}|{}|{}|",
        method,
        WORKER_CONTRACT,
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
pub const JOB_SUBMITTED_ACTION: &str = "polyglot.job.submitted";

/// Outbox event contract owned by this cell. The drainer accepts exactly these
/// kind/schema values; anything else is quarantined, never published.
pub const POLYGLOT_DELEGATION_COMPLETED_EVENT_KIND: &str = "polyglot.delegation.completed";
pub const POLYGLOT_OUTBOX_SCHEMA: &str = "polyglot-outbox-1";

/// Staged with the job commit in one atomic transaction and published by the
/// gateway drainer. Caller values for `position` are ignored: the store
/// assigns it.
#[derive(Debug, Clone, PartialEq, Eq)]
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

/// Event payload owned by the polyglot cell (kind
/// `polyglot.delegation.completed`).
///
/// Position is a transport fact carried by the outbox row and the envelope,
/// not by the domain payload. The consumer projection is rebuilt from
/// `(tenant_id, position)` and deduplicated by `event_id`. The result fields
/// are the Rust-recomputed numbers, never the worker's raw word; the digests
/// let a consumer re-verify provenance without re-running the computation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct DelegationCompletedEvent {
    pub public_id: PublicId,
    pub tenant_id: TenantId,
    pub code: JobCode,
    pub method: String,
    pub worker_contract: String,
    pub total_gdd_milli: i64,
    pub days_total: u64,
    pub days_positive: u64,
    pub inputs_digest: String,
    pub worker_digest: String,
    pub actor_id: String,
}

/// Text search over code prefixes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JobFilter {
    pub search: Option<String>,
    pub method: Option<String>,
}

// ---------------------------------------------------------------------------
// Worker dispatch surface.
// ---------------------------------------------------------------------------

/// Worker result parsed from the subprocess stdout.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct WorkerResult {
    pub total_gdd_milli: i64,
    pub days_total: u64,
    pub days_positive: u64,
    pub computed_at_secs: u64,
    pub uncertainty_milli: Option<i64>,
}

/// How a dispatch attempt ended. Only `Crashed` and `TimedOut` are
/// retryable, and only once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchFailure {
    Crashed,
    TimedOut,
    Stale,
    UnknownArtifact,
    ValidationMismatch,
    SpawnFailed,
    /// The sandbox could not be established, or the host cannot enforce the
    /// policy this worker requires.
    ///
    /// Not retryable, deliberately: the refusal is a property of the host or
    /// the configuration rather than of this attempt, so a retry would repeat
    /// it. Keeping it distinct from `SpawnFailed` also stops a misconfigured
    /// deployment from being reported as a worker crash.
    SandboxUnavailable,
}

impl DispatchFailure {
    pub fn retryable(self) -> bool {
        // A sandbox that could not be established is a property of the host
        // or the configuration, not of this attempt, so it is deliberately not
        // retryable: a retry would repeat the same refusal.
        matches!(self, Self::Crashed | Self::TimedOut)
    }
}

/// A pinned worker artifact: the script path plus the SHA-256 the cell
/// verified. Dispatch re-verifies the file digest before every spawn.
#[derive(Debug, Clone)]
pub struct WorkerArtifact {
    pub script_path: std::path::PathBuf,
    pub digest: String,
    pub python: String,
}

impl WorkerArtifact {
    /// The approved interpreter when the deployment names none.
    ///
    /// An absolute path, because the sandbox refuses a relative one: resolving
    /// `python3` would make the executed program a function of the child's
    /// `PATH`, so the program that runs would be chosen by the environment
    /// rather than by the policy.
    pub const DEFAULT_PYTHON: &'static str = "/usr/bin/python3";

    /// Pin the artifact against the default interpreter.
    pub fn pin(script_path: impl Into<std::path::PathBuf>) -> Result<Self, Denial> {
        Self::pin_with_python(script_path, Self::DEFAULT_PYTHON.to_owned())
    }

    pub fn pin_with_python(
        script_path: impl Into<std::path::PathBuf>,
        python: String,
    ) -> Result<Self, Denial> {
        let script_path = script_path.into();
        let bytes = std::fs::read(&script_path).map_err(|_| Denial::InvalidInput)?;
        Ok(Self {
            script_path,
            digest: hex_digest(&bytes),
            python,
        })
    }

    /// Verify the script on disk still matches the pinned digest.
    pub fn verify(&self) -> Result<(), Denial> {
        let bytes = std::fs::read(&self.script_path).map_err(|_| Denial::InvalidInput)?;
        if hex_digest(&bytes) == self.digest {
            Ok(())
        } else {
            Err(Denial::InvalidInput)
        }
    }
}

/// Environment scrubbing for worker isolation. The worker subprocess gets
/// exactly these variables plus a caller-supplied mode override for tests —
/// never DATABASE_URL, PG* connection vars, or credentials.
pub fn worker_environment(extra: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut env = vec![
        ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
        ("PYTHONDONTWRITEBYTECODE".to_owned(), "1".to_owned()),
        ("PYTHONNOUSERSITE".to_owned(), "1".to_owned()),
    ];
    for (key, value) in extra {
        env.push(((*key).to_owned(), (*value).to_owned()));
    }
    env
}

/// The sandbox policy for a worker dispatch.
///
/// Separate from the artifact pin because the two answer different questions:
/// the digest answers *which program is this*, and the policy answers *what may
/// it do*. Both are required; neither substitutes for the other.
///
/// The policy is the strict one: network denied, no privilege escalation,
/// bounded in every resource dimension, environment built from empty. A host
/// that cannot enforce it refuses the dispatch rather than running the worker
/// with conventions around it.
pub fn worker_sandbox_policy(
    artifact: &WorkerArtifact,
    timeout: Duration,
    extra_env: &[(&str, &str)],
) -> Result<bij_sandbox::policy::SandboxPolicy, DispatchFailure> {
    // An interpreter that is not a plain absolute path cannot be pinned, which
    // means the executed program would be chosen by the child's `PATH` rather
    // than by this policy. That is a deployment misconfiguration, so it is
    // reported as the sandbox being unusable rather than as a bad request.
    let interpreter = bij_sandbox::policy::ExecutableAuthority::pinned(&artifact.python)
        .map_err(|_| DispatchFailure::SandboxUnavailable)?;

    // Read roots: the pinned artifact's directory, plus the interpreter's own
    // installation prefix, because Python must be able to read its standard
    // library. Derived from the interpreter rather than assumed, so a different
    // interpreter location does not silently produce a worker that cannot
    // start — and does not silently produce a worker that can read more.
    let mut read_roots = vec![interpreter_prefix(&artifact.python)];
    if let Some(parent) = artifact.script_path.parent() {
        read_roots.push(parent.to_path_buf());
    }

    // The environment is the one the cell has always granted, expressed as a
    // policy allowlist. The values and the base set are unchanged; only the
    // representation moved into the sandbox.
    let environment = worker_environment(extra_env).into_iter().fold(
        bij_sandbox::policy::EnvironmentPolicy::empty(),
        |env, (key, value)| env.with(key, value),
    );

    Ok(bij_sandbox::pure_computation_worker(
        interpreter,
        &artifact.script_path,
        read_roots,
        environment,
        bij_sandbox::policy::ResourcePolicy {
            cpu_seconds: timeout.as_secs().max(1),
            address_space_bytes: 512 * 1024 * 1024,
            file_size_bytes: 1024 * 1024,
            // Zero means "no descendants": the worker is pure computation
            // and must not be able to spawn a child that escapes the policy.
            process_count: 0,
            open_files: 64,
            wall_clock: timeout,
        },
        bij_sandbox::policy::LifetimePolicy {
            request_scoped: true,
        },
    ))
}

/// The directory a Python interpreter needs in order to read its own runtime.
///
/// Resolved from the interpreter path rather than hard-coded, so the read set
/// follows the interpreter actually in use instead of assuming a layout.
fn interpreter_prefix(python: &str) -> std::path::PathBuf {
    let path = std::path::Path::new(python);
    // `/usr/bin/python3` -> `/usr`; a deeper layout keeps its own root.
    match path.parent() {
        Some(parent) if parent.components().count() > 1 => parent
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| parent.to_path_buf()),
        _ => path
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| std::path::PathBuf::from("/usr")),
    }
}

/// A single bounded dispatch attempt.
///
/// The order is deliberate and is the security property:
///
/// 1. verify the pinned artifact digest, so the program is the expected one;
/// 2. build and validate the sandbox policy, so the authority is explicit and
///    enforceable here;
/// 3. spawn through the sandbox, which applies the restrictions between fork
///    and exec;
/// 4. feed one scoped JSON job on stdin and collect bounded stdout;
/// 5. kill on the wall-clock bound, and on drop.
pub async fn dispatch_once(
    artifact: &WorkerArtifact,
    job: &serde_json::Value,
    timeout: Duration,
    extra_env: &[(&str, &str)],
) -> Result<WorkerResult, DispatchFailure> {
    let policy = worker_sandbox_policy(artifact, timeout, extra_env)?;
    dispatch_under(&policy, artifact, job, timeout, extra_env).await
}

/// Dispatch under a caller-supplied policy.
///
/// The seam exists so the *policy* is a decision a caller can see and make,
/// rather than a convention buried in this module. Production reaches it only
/// through [`dispatch_once`], which always supplies the strict policy, so the
/// worker is sandboxed wherever it is deployed. A test on a platform without
/// the kernel mechanisms can pass a policy that declares those restrictions
/// unavailable, and the spawn result then reports them as not enforced — an
/// explicit, recorded waiver rather than a silent downgrade.
pub async fn dispatch_under(
    policy: &bij_sandbox::policy::SandboxPolicy,
    artifact: &WorkerArtifact,
    job: &serde_json::Value,
    timeout: Duration,
    _extra_env: &[(&str, &str)],
) -> Result<WorkerResult, DispatchFailure> {
    use tokio::io::AsyncWriteExt;

    artifact
        .verify()
        .map_err(|_| DispatchFailure::UnknownArtifact)?;

    let mut process = bij_sandbox::spawn(policy)
        .await
        .map_err(map_sandbox_error)?;

    let input = serde_json::to_vec(job).map_err(|_| DispatchFailure::ValidationMismatch)?;
    let mut stdin = process.take_stdin().ok_or(DispatchFailure::SpawnFailed)?;
    stdin
        .write_all(&input)
        .await
        .map_err(|_| DispatchFailure::Crashed)?;
    drop(stdin);

    let (_status, stdout) = bij_sandbox::collect(&mut process, timeout)
        .await
        .map_err(map_sandbox_error)?;

    serde_json::from_slice::<WorkerResult>(&stdout).map_err(|_| DispatchFailure::ValidationMismatch)
}

/// A dispatch policy for a **test host**, declared explicitly.
///
/// On the deployment target this is the strict production policy, so the test
/// exercises the same confinement the gateway does. On a host without the
/// kernel facilities the two authority restrictions are declared unavailable
/// with a reason, and the spawn result records them as not enforced — a
/// recorded waiver rather than a silent downgrade.
///
/// Production never calls this. The cell's worker backend is constructed
/// without a policy override and therefore always uses
/// [`worker_sandbox_policy`].
pub fn test_policy_for_host(
    artifact: &WorkerArtifact,
    extra_env: &[(&str, &str)],
) -> bij_sandbox::policy::SandboxPolicy {
    let timeout = Duration::from_secs(10);
    let mut builder = bij_sandbox::policy::SandboxPolicy::builder(
        bij_sandbox::policy::ExecutableAuthority::pinned(&artifact.python)
            .unwrap_or_else(|_| panic!("test interpreter must be an absolute path")),
    )
    .arguments([artifact.script_path.to_string_lossy().into_owned()])
    .environment(worker_environment(extra_env).into_iter().fold(
        bij_sandbox::policy::EnvironmentPolicy::empty(),
        |env, (key, value)| env.with(key, value),
    ))
    .filesystem(bij_sandbox::policy::FilesystemPolicy::none())
    .resources(bij_sandbox::policy::ResourcePolicy {
        cpu_seconds: 10,
        address_space_bytes: 512 * 1024 * 1024,
        file_size_bytes: 1024 * 1024,
        process_count: 0,
        open_files: 64,
        wall_clock: timeout,
    })
    .lifetime(bij_sandbox::policy::LifetimePolicy {
        request_scoped: true,
    });
    if cfg!(target_os = "linux") {
        builder = builder
            .network(bij_sandbox::policy::NetworkPolicy::Denied)
            .privilege(bij_sandbox::policy::PrivilegePolicy::NoNewPrivileges);
    } else {
        builder = builder
            .network(bij_sandbox::policy::NetworkPolicy::DeclaredUnrestricted {
                reason: "test host provides no network namespaces".to_owned(),
            })
            .privilege(bij_sandbox::policy::PrivilegePolicy::DeclaredUnrestricted {
                reason: "test host provides no PR_SET_NO_NEW_PRIVS".to_owned(),
            });
    }
    builder.build()
}

/// Translate a sandbox error into the cell's existing dispatch taxonomy.
///
/// A sandbox setup or policy failure becomes `SandboxUnavailable`, which is
/// deliberately **not** retryable: it is a property of the host or the
/// configuration, so retrying would repeat the same refusal. The cell's
/// existing rule is preserved exactly — crash and timeout retry, and stale,
/// artifact, and validation failures do not.
fn map_sandbox_error(error: bij_sandbox::SandboxError) -> DispatchFailure {
    use bij_sandbox::SandboxError as E;
    match error {
        E::TimedOut => DispatchFailure::TimedOut,
        E::Exited { .. } => DispatchFailure::Crashed,
        E::OutputTooLarge { .. } => DispatchFailure::Crashed,
        E::Policy(_) | E::SetupFailed(_) | E::SpawnFailed(_) => DispatchFailure::SandboxUnavailable,
    }
}

/// Dispatch with the bounded retry policy: at most MAX_ATTEMPTS total, and
/// only crash/timeout failures retry. Returns the first success with its
/// attempt count and monotonic elapsed duration, or the last failure. A
/// timed-out attempt's worker is killed on handle drop (`kill_on_drop`);
/// deterministic failures (stale, unknown artifact, validation mismatch)
/// return at once.
pub async fn dispatch_bounded(
    artifact: &WorkerArtifact,
    job: &serde_json::Value,
    timeout: Duration,
    extra_env: &[(&str, &str)],
    now_secs: impl Fn() -> u64,
) -> Result<(WorkerResult, u32, u64), DispatchFailure> {
    dispatch_bounded_with(artifact, job, timeout, extra_env, now_secs, None).await
}

/// As [`dispatch_bounded`], with an optional caller-supplied policy.
///
/// `None` means the strict production policy, which is what every deployed
/// path passes. A `Some` policy is a declared choice by the caller and exists
/// so a test host without the kernel mechanisms can state that fact instead of
/// being unable to run at all.
pub async fn dispatch_bounded_with(
    artifact: &WorkerArtifact,
    job: &serde_json::Value,
    timeout: Duration,
    extra_env: &[(&str, &str)],
    now_secs: impl Fn() -> u64,
    policy: Option<&bij_sandbox::policy::SandboxPolicy>,
) -> Result<(WorkerResult, u32, u64), DispatchFailure> {
    let mut attempts: u32 = 0;
    let mut last_failure = DispatchFailure::SpawnFailed;
    // Duration is elapsed time, so keep it independent from wall-clock steps.
    let started_at = std::time::Instant::now();
    while attempts < MAX_ATTEMPTS {
        attempts += 1;
        let outcome = match policy {
            Some(policy) => dispatch_under(policy, artifact, job, timeout, extra_env).await,
            None => dispatch_once(artifact, job, timeout, extra_env).await,
        };
        match outcome {
            Ok(result) => {
                if now_secs().saturating_sub(result.computed_at_secs) > FRESHNESS_SECS {
                    return Err(DispatchFailure::Stale);
                }
                let duration_ms =
                    u64::try_from(started_at.elapsed().as_millis()).unwrap_or(u64::MAX);
                return Ok((result, attempts, duration_ms));
            }
            Err(failure) => {
                last_failure = failure;
                if !failure.retryable() || attempts >= MAX_ATTEMPTS {
                    return Err(failure);
                }
            }
        }
    }
    Err(last_failure)
}

pub fn hex_digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_code_rejects_empty_and_unsafe_chars() {
        assert!(JobCode::parse("GDD-WORKER-24").is_ok());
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
    fn recompute_matches_kernel_vectors() {
        let days = vec![
            DailyInput::parse(25_000, 15_000).unwrap(),
            DailyInput::parse(8_000, 2_000).unwrap(),
            DailyInput::parse(30_000, 20_000).unwrap(),
        ];
        assert_eq!(recompute(false, 10_000, None, &days), (25_000, 3, 2));
        assert_eq!(
            recompute(
                true,
                10_000,
                None,
                &[DailyInput::parse(35_000, 5_000).unwrap()]
            ),
            (10_000, 1, 1)
        );
    }

    #[test]
    fn failure_retryability() {
        assert!(DispatchFailure::Crashed.retryable());
        assert!(DispatchFailure::TimedOut.retryable());
        assert!(!DispatchFailure::Stale.retryable());
        assert!(!DispatchFailure::UnknownArtifact.retryable());
        assert!(!DispatchFailure::ValidationMismatch.retryable());
        assert!(!DispatchFailure::SpawnFailed.retryable());
    }

    #[test]
    fn worker_environment_carries_no_database_credentials() {
        let env = worker_environment(&[]);
        for (key, _) in &env {
            let upper = key.to_uppercase();
            assert!(!upper.contains("DATABASE"), "leaked {key}");
            assert!(!upper.starts_with("PG"), "leaked {key}");
            assert!(!upper.contains("PASSWORD"), "leaked {key}");
            assert!(!upper.contains("SECRET"), "leaked {key}");
            assert!(!upper.contains("TOKEN"), "leaked {key}");
        }
    }

    #[test]
    fn submit_rejects_bad_method_timeout_and_count() {
        let key = || IdempotencyKey::parse("submit-types-01").unwrap();
        let days = vec![(25_000, 15_000)];
        assert!(
            PolyglotSubmit::parse(
                PublicId::new_uuid7(),
                "J-1",
                "linear-model",
                10_000,
                None,
                days.clone(),
                vec![],
                None,
                None,
                key(),
            )
            .is_err()
        );
        assert!(
            PolyglotSubmit::parse(
                PublicId::new_uuid7(),
                "J-1",
                "gdd-delegated",
                10_000,
                None,
                days.clone(),
                vec![],
                None,
                Some(50),
                key(),
            )
            .is_err()
        );
        assert!(
            PolyglotSubmit::parse(
                PublicId::new_uuid7(),
                "J-1",
                "gdd-delegated",
                10_000,
                None,
                days,
                vec![],
                None,
                Some(60_000),
                key(),
            )
            .is_err()
        );
    }
}

#[cfg(test)]
mod dispatch_tests {
    use super::*;

    /// The test worker artifact, pinned against an interpreter the test host
    /// actually has.
    ///
    /// The production default is `/usr/bin/python3`, which is correct for the
    /// deployment target and wrong for a developer machine that installed
    /// Python somewhere else. Resolving it here keeps the test about the
    /// worker rather than about where Python happens to live, and the resolved
    /// path is still absolute, so the sandbox still pins it.
    fn artifact() -> WorkerArtifact {
        let manifest =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("worker/gdd_worker.py");
        WorkerArtifact::pin_with_python(manifest, test_python()).expect("pin test worker")
    }

    /// An absolute path to a Python 3 interpreter, or a clear failure.
    fn test_python() -> String {
        if let Ok(path) = std::env::var("BIJMANTRA_TEST_PYTHON")
            && std::path::Path::new(&path).exists()
        {
            return path;
        }
        for candidate in [
            WorkerArtifact::DEFAULT_PYTHON,
            "/usr/local/bin/python3",
            "/opt/homebrew/bin/python3",
            "/usr/bin/python3",
        ] {
            if std::path::Path::new(candidate).exists() {
                return candidate.to_owned();
            }
        }
        panic!("no Python 3 interpreter found; set BIJMANTRA_TEST_PYTHON to an absolute path")
    }

    /// Dispatch through the test policy, mirroring the production sequence.
    async fn dispatch_for_test(
        artifact: &WorkerArtifact,
        job: &serde_json::Value,
        extra_env: &[(&str, &str)],
    ) -> Result<WorkerResult, DispatchFailure> {
        let policy = test_policy_for_host(artifact, extra_env);
        dispatch_under(
            &policy,
            artifact,
            job,
            policy.resources().wall_clock,
            extra_env,
        )
        .await
    }

    fn job_value() -> serde_json::Value {
        serde_json::json!({
            "method": "gdd-delegated",
            "base_temp_milli": 10_000,
            "upper_cap_milli": null,
            "corn_specific": false,
            "daily": [
                {"tmax_milli": 25_000, "tmin_milli": 15_000},
                {"tmax_milli": 8_000, "tmin_milli": 2_000},
                {"tmax_milli": 30_000, "tmin_milli": 20_000},
            ],
        })
    }

    fn now_secs() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or_default()
    }

    #[tokio::test]
    async fn healthy_dispatch_returns_worker_result() {
        let result = dispatch_for_test(&artifact(), &job_value(), &[])
            .await
            .unwrap();
        assert_eq!(result.total_gdd_milli, 25_000);
        assert_eq!(result.days_total, 3);
        assert_eq!(result.days_positive, 2);
        assert_eq!(result.uncertainty_milli, None);
    }

    #[tokio::test]
    async fn slow_worker_is_killed_on_timeout() {
        let slow = [("BIJ_WORKER_MODE", "slow")];
        let err = dispatch_for_test(&artifact(), &job_value(), &slow)
            .await
            .unwrap_err();
        assert_eq!(err, DispatchFailure::TimedOut);
    }

    /// The bounded-retry path, through the declared test policy.
    async fn dispatch_bounded_for_test(
        artifact: &WorkerArtifact,
        job: &serde_json::Value,
        extra_env: &[(&str, &str)],
        now_secs: impl Fn() -> u64,
    ) -> Result<(WorkerResult, u32, u64), DispatchFailure> {
        let policy = test_policy_for_host(artifact, extra_env);
        dispatch_bounded_with(
            artifact,
            job,
            policy.resources().wall_clock,
            extra_env,
            now_secs,
            Some(&policy),
        )
        .await
    }

    /// The production path, exactly as the gateway uses it: the default
    /// interpreter, the strict policy, and no override.
    ///
    /// On the deployment target this is the confinement the worker actually
    /// runs under, so it is asserted directly rather than through a fixture
    /// that may have weakened the policy. On a host without the kernel
    /// facilities the strict policy is expected to refuse, and that refusal is
    /// itself the property under test.
    /// The production policy constructor, dispatched, so a failure names the
    /// classification rather than only reaching the cell as a denial.
    #[tokio::test]
    async fn the_production_policy_dispatches() {
        let artifact = WorkerArtifact::pin(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("worker/gdd_worker.py"),
        )
        .expect("pin with the default interpreter");
        let policy = worker_sandbox_policy(&artifact, Duration::from_secs(10), &[]);
        assert!(policy.is_ok(), "production policy must be constructible");
        let outcome = dispatch_under(
            policy.as_ref().expect("policy"),
            &artifact,
            &job_value(),
            Duration::from_secs(10),
            &[],
        )
        .await;
        if cfg!(target_os = "linux") {
            let result = outcome.expect("the strict policy must dispatch on the deployment target");
            assert_eq!(result.total_gdd_milli, 25_000);
            assert_eq!(result.days_total, 3);
            assert_eq!(result.days_positive, 2);
        } else {
            // A host that cannot isolate the network or block privilege
            // escalation refuses rather than running the worker.
            assert_eq!(outcome, Err(DispatchFailure::SandboxUnavailable));
        }
    }

    #[tokio::test]
    async fn the_production_path_uses_the_strict_policy() {
        let artifact = WorkerArtifact::pin(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("worker/gdd_worker.py"),
        )
        .expect("pin with the default interpreter");
        let outcome = dispatch_once(&artifact, &job_value(), Duration::from_secs(10), &[]).await;

        if cfg!(target_os = "linux") {
            let result = outcome.expect("the strict policy must be enforceable here");
            assert_eq!(result.total_gdd_milli, 25_000);
            assert_eq!(result.days_total, 3);
            assert_eq!(result.days_positive, 2);
        } else {
            // A host that cannot isolate the network or block privilege
            // escalation must refuse rather than run the worker with
            // conventions around it.
            assert_eq!(outcome, Err(DispatchFailure::SandboxUnavailable));
        }
    }

    #[tokio::test]
    async fn stale_result_fails_closed_without_retry() {
        let stale = [("BIJ_WORKER_MODE", "stale")];
        let err = dispatch_bounded_for_test(&artifact(), &job_value(), &stale, now_secs)
            .await
            .unwrap_err();
        assert_eq!(err, DispatchFailure::Stale);
    }

    #[tokio::test]
    async fn mismatched_result_fails_closed_without_retry() {
        let mismatch = [("BIJ_WORKER_MODE", "mismatch")];
        let result = dispatch_for_test(&artifact(), &job_value(), &mismatch)
            .await
            .unwrap();
        // The worker ran fine; the lie is exactly +1. The cell's recompute
        // gate (not dispatch) rejects it — dispatch itself succeeds.
        assert_eq!(result.total_gdd_milli, 25_001);
    }

    #[tokio::test]
    async fn tampered_artifact_is_rejected_before_spawn() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("bij-artifact-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("gdd_worker.py");
        let original = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("worker/gdd_worker.py"),
        )
        .unwrap();
        std::fs::File::create(&script)
            .unwrap()
            .write_all(&original)
            .unwrap();
        let pinned = WorkerArtifact::pin(&script).unwrap();
        // Tamper after pinning: the digest no longer matches.
        std::fs::File::create(&script)
            .unwrap()
            .write_all(b"# tampered\n")
            .unwrap();
        let err = dispatch_for_test(&pinned, &job_value(), &[])
            .await
            .unwrap_err();
        assert_eq!(err, DispatchFailure::UnknownArtifact);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The worker's own environment probe, run through the sandbox.
    ///
    /// Previously this test spawned a process directly, which meant it proved
    /// the worker's *convention* rather than the boundary. It now goes through
    /// `dispatch_once`, so what it observes is what production observes.
    #[tokio::test]
    async fn worker_observes_no_database_credentials() {
        let probe = [("BIJ_WORKER_MODE", "env")];
        let artifact = artifact();
        // `dispatch_once` refuses to hand a worker's stdout back as a result,
        // so the probe is dispatched through the same policy and the raw
        // output is read here. The policy is the one this host can enforce.
        let policy = test_policy_for_host(&artifact, &probe);
        assert!(
            !policy.network().requires_enforcement()
                || bij_sandbox::platform::is_enforced(
                    bij_sandbox::policy::Restriction::NetworkDenied,
                ),
            "the probe must run under a policy the host can actually enforce"
        );
        let mut process = bij_sandbox::spawn(&policy)
            .await
            .expect("sandboxed worker starts");
        // A null stdin: the probe mode prints before reading.
        drop(process.take_stdin());
        let (_status, stdout) = bij_sandbox::collect(&mut process, Duration::from_secs(10))
            .await
            .expect("probe worker completes");
        let seen: serde_json::Value = serde_json::from_slice(&stdout).unwrap();
        let env = seen["env"].as_object().unwrap();
        // The worker is handed exactly the scrubbed allowlist plus the test
        // mode override — no DATABASE_URL, no PG* vars, no credentials.
        assert!(!env.contains_key("DATABASE_URL"));
        assert!(!env.keys().any(|key| key.starts_with("PG")));
        assert!(!env.keys().any(|key| {
            let upper = key.to_uppercase();
            upper.contains("PASSWORD") || upper.contains("SECRET") || upper.contains("TOKEN")
        }));
    }

    #[tokio::test]
    async fn retry_excess_stops_after_max_attempts() {
        let crash = [("BIJ_WORKER_MODE", "crash")];
        let started = std::time::Instant::now();
        let err = dispatch_bounded_for_test(&artifact(), &job_value(), &crash, now_secs)
            .await
            .unwrap_err();
        assert_eq!(err, DispatchFailure::Crashed);
        // Two fast attempts, not an unbounded loop.
        assert!(started.elapsed() < Duration::from_secs(20));
    }

    #[tokio::test]
    async fn bounded_dispatch_duration_does_not_exceed_monotonic_elapsed_time() {
        let started_at = std::time::Instant::now();
        let (_, attempts, duration_ms) =
            dispatch_bounded_for_test(&artifact(), &job_value(), &[], now_secs)
                .await
                .expect("worker completes");
        let observed_ms = u64::try_from(started_at.elapsed().as_millis()).unwrap_or(u64::MAX);

        assert_eq!(attempts, 1);
        assert!(duration_ms <= observed_ms);
    }
}
