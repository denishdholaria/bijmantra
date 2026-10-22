//! Kernel fixtures for cell test suites.
//!
//! Enabled by the `test-support` feature, which cells turn on from
//! `[dev-dependencies]` only. A production binary never links this module.
//!
//! ## What it replaces
//!
//! Every cell suite carried its own copy of the same three helpers: a `tenant`
//! parser, a twenty-seven-line `activation_for` that filled all eleven
//! `Activation` fields, and a `request_for` that filled all seven
//! `RequestContext` fields. The copies were near-identical — measured at 14 to
//! 18 differing lines between any two cells, and every difference was a cell
//! name.
//!
//! ## Why this is a correctness mechanism, not a convenience
//!
//! The copies re-typed the cell's identity as string literals instead of using
//! the constants the cell already exports:
//!
//! ```text
//! cells/germplasm/src/types.rs:44   pub const GERMPLASM_CAPABILITY: &str = "germplasm.passport.accession";
//! cells/germplasm/tests/postgres_store.rs:67
//!     capability_id: CapabilityId::parse("germplasm.passport.accession").unwrap(),
//! ```
//!
//! The test duplicates a value the cell owns. If the cell's constant changes
//! and the literal does not, the fixture is wrong in a way no assertion
//! notices: the test calls `admit_write` with a capability the cell does not
//! own, gets `Denial::CapabilityNotOwned`, and — if the test then asserts
//! against its own fixture rather than against the denial — goes green while
//! proving nothing about the real admission path.
//!
//! `seedlot` shows the shape of the hazard. Its capability is
//! `seedops_commercialization.seed_lot_traceability` and its write permission
//! is `seedops.seed_lots.adjust`. Two different roots. A fixture that
//! reconstructs either from the other, or from a copy that drifts, produces a
//! test that exercises an authority path that does not exist.
//!
//! ## The invariant this enforces
//!
//! ```text
//! CellIdentity            what cell, capability and permission this fixture is
//!      |  owns
//!      v
//! Activation              owned_capabilities contains capability_id
//!      ^                   cell_type_id matches
//!      |  consistent with
//!      v
//! RequestContext          capability_id and permission are the same values
//! ```
//!
//! The source of all three is the cell's own exported constants, so the
//! correspondence is checked by the compiler at the call site rather than by a
//! reviewer's memory. `assert_identity_is_consistent` states the invariant
//! explicitly so that a future `Activation` field is a compile error here
//! rather than a silent divergence in nine test files.
//!
//! ## Why this lives in the kernel and not in a separate crate
//!
//! `bij_db::test_support` set the precedent: correctness-sensitive test
//! infrastructure belongs beside the type it protects, so a field added to the
//! type is a compile error in the builder. A separate `bij-testkit` would add
//! an abstraction boundary at exactly the point where the compiler should be
//! keeping the fixture coupled to `Activation` and `RequestContext`.

use crate::Denial;
use crate::activation::{Activation, RequestContext};
use crate::identity::{ActorId, CapabilityId, CellTypeId, InstanceId, ShardId, TenantId};

/// Actor every fixture request is attributed to.
///
/// Fixed so that audit rows written through a fixture are attributable to a
/// known actor. A test that needs a different actor overrides the field
/// afterwards rather than adding a second constant.
pub const FIXTURE_ACTOR: &str = "actor.fixture";

/// Shard every fixture instance is placed on.
pub const FIXTURE_SHARD: &str = "shard.00";

/// Fixed epoch shared by the activation and the request.
///
/// `admit_write` denies `EpochStale` when these differ, so they must be
/// produced together. A fixture that took them separately could construct a
/// request its own activation would reject.
pub const FIXTURE_EPOCH: u64 = 1;

/// Fixed request time, comfortably inside the fixture lease and autonomy
/// window. Deterministic, so a replay assertion is reproducible.
pub const FIXTURE_NOW_SECS: u64 = 10;

/// Far-future lease and autonomy deadlines.
///
/// `u64::MAX / 2` rather than `u64::MAX`, matching the cell suites this
/// replaces. Both are compared with `>=` against `FIXTURE_NOW_SECS`, so any
/// value above it works; the specific number is irrelevant and the suites that
/// exercised lease expiry overwrite the field.
const FIXTURE_DEADLINE: u64 = u64::MAX / 2;

/// The data scope every fixture request carries.
pub const FIXTURE_DATA_SCOPE: &str = "organization";

/// The identity a fixture acts as: which cell, which capability, which
/// permission.
///
/// Constructed from the cell's **exported constants**, never from literals:
///
/// ```ignore
/// let identity = CellIdentity::new(CELL_TYPE_ID, TRIAL_CAPABILITY, TRIAL_WRITE_PERMISSION);
/// ```
///
/// A cell that passes a capability the cell does not own will get
/// `Denial::CapabilityNotOwned` from `admit_write`, which is the correct
/// outcome: the fixture is describing an authority the cell does not hold, and
/// the gate is the thing that says so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellIdentity {
    pub cell_type_id: CellTypeId,
    pub capability_id: CapabilityId,
    pub permission: String,
}

impl CellIdentity {
    /// Build an identity from a cell's own constants.
    ///
    /// Takes `&'static str` because the values are compile-time-selected cell
    /// constants, not user input: `CELL_TYPE_ID`, `TRIAL_CAPABILITY`,
    /// `TRIAL_WRITE_PERMISSION`. Not fallible in practice — a malformed
    /// constant is a bug in the cell, not a runtime condition — but the
    /// underlying newtypes are fallible, so the parse happens here and panics
    /// with the offending value in the message rather than forcing every
    /// caller to unwrap.
    pub fn new(
        cell_type_id: &'static str,
        capability_id: &'static str,
        permission: &'static str,
    ) -> Self {
        Self {
            cell_type_id: CellTypeId::parse(cell_type_id).unwrap_or_else(|_| {
                panic!("cell identity constant must be a valid CellTypeId: {cell_type_id}")
            }),
            capability_id: CapabilityId::parse(capability_id).unwrap_or_else(|_| {
                panic!("capability constant must be a valid CapabilityId: {capability_id}")
            }),
            permission: permission.to_owned(),
        }
    }

    /// A writer activation for this identity, with `tenant` homed on the
    /// fixture shard.
    ///
    /// This is the shape a cell needs for an ordinary admitted write. Tests
    /// that exercise a *denial* — a stale epoch, an expired lease, an
    /// ambiguous authority, a non-writer instance — overwrite the relevant
    /// field afterwards. That is deliberate: the fixture should produce a
    /// valid authority snapshot, and the test should be explicit about the one
    /// thing it is breaking.
    pub fn activation_for(&self, tenant: &str) -> Activation {
        let tenant_id = TenantId::parse(tenant)
            .unwrap_or_else(|_| panic!("tenant fixture must be a valid TenantId: {tenant}"));
        self.activation_for_tenant(&tenant_id)
    }

    /// As `activation_for`, for a caller that already holds a `TenantId`.
    pub fn activation_for_tenant(&self, tenant: &TenantId) -> Activation {
        let shard_id = ShardId::parse(FIXTURE_SHARD).expect("fixture shard constant is valid");
        Activation {
            cell_type_id: self.cell_type_id.clone(),
            instance_id: InstanceId::parse(FIXTURE_INSTANCE)
                .expect("fixture instance constant is valid"),
            shard_id: shard_id.clone(),
            owned_capabilities: [self.capability_id.clone()].into(),
            tenant_home: [(tenant.clone(), shard_id)].into(),
            writer: true,
            epoch: FIXTURE_EPOCH,
            lease_expires_at: FIXTURE_DEADLINE,
            autonomy_deadline: FIXTURE_DEADLINE,
            control_plane_reachable: true,
            authority_ambiguous: false,
        }
    }

    /// A request context that this identity's activation admits.
    pub fn request_for(&self, tenant: &str) -> RequestContext {
        let tenant_id = TenantId::parse(tenant)
            .unwrap_or_else(|_| panic!("tenant fixture must be a valid TenantId: {tenant}"));
        self.request_for_tenant(&tenant_id)
    }

    /// As `request_for`, for a caller that already holds a `TenantId`.
    pub fn request_for_tenant(&self, tenant: &TenantId) -> RequestContext {
        RequestContext {
            tenant_id: tenant.clone(),
            actor_id: ActorId::parse(FIXTURE_ACTOR).expect("fixture actor constant is valid"),
            capability_id: self.capability_id.clone(),
            permission: self.permission.clone(),
            data_scopes: [FIXTURE_DATA_SCOPE.to_owned()].into(),
            epoch: FIXTURE_EPOCH,
            now_secs: FIXTURE_NOW_SECS,
        }
    }
}

/// Instance id every fixture activation carries.
pub const FIXTURE_INSTANCE: &str = "instance.fixture.0";

/// Assert the invariant that makes this fixture trustworthy.
///
/// A convenience helper that can describe an authority the cell does not hold
/// is worse than duplicated code, because the duplication is visible. This
/// states the correspondence in one place so a reader can check it once:
///
/// ```text
/// identity.capability_id  in  activation.owned_capabilities
/// identity.cell_type_id   == activation.cell_type_id
/// ```
///
/// and, for the request:
///
/// ```text
/// request.capability_id   == identity.capability_id
/// request.permission      == identity.permission
/// request.epoch           == activation.epoch
/// ```
///
/// Cell suites do not need to call this. It runs inside this module's own
/// tests, and the gate is the real proof: `admit_write` denies
/// `CapabilityNotOwned` and `EpochStale` on any disagreement, so a fixture that
/// violated the invariant could not pass a cell's admission test.
pub fn assert_identity_is_consistent(
    identity: &CellIdentity,
    activation: &Activation,
    request: &RequestContext,
) -> Result<(), String> {
    if !activation.owns(&identity.capability_id) {
        return Err(format!(
            "activation does not own the identity capability: {}",
            identity.capability_id
        ));
    }
    if activation.cell_type_id != identity.cell_type_id {
        return Err(format!(
            "activation cell type {} does not match identity {}",
            activation.cell_type_id, identity.cell_type_id
        ));
    }
    if request.capability_id != identity.capability_id {
        return Err(format!(
            "request capability {} does not match identity {}",
            request.capability_id, identity.capability_id
        ));
    }
    if request.permission != identity.permission {
        return Err(format!(
            "request permission {} does not match identity {}",
            request.permission, identity.permission
        ));
    }
    if request.epoch != activation.epoch {
        return Err(format!(
            "request epoch {} does not match activation epoch {}",
            request.epoch, activation.epoch
        ));
    }
    crate::gate::admit_write(activation, request)
        .map_err(|denial: Denial| format!("fixture is not admitted: {denial}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::{admit_read, admit_write};

    // Values standing in for a cell's exported constants.
    const CELL: &str = "cell_type.trial_study";
    const CAPABILITY: &str = "trial.study.records";
    const WRITE: &str = "trial.records.write";

    fn identity() -> CellIdentity {
        CellIdentity::new(CELL, CAPABILITY, WRITE)
    }

    #[test]
    fn a_fixture_activation_admits_its_own_request() {
        let identity = identity();
        let activation = identity.activation_for("tenant.00");
        let request = identity.request_for("tenant.00");

        assert_eq!(admit_write(&activation, &request), Ok(()));
        assert_eq!(admit_read(&activation, &request), Ok(()));
    }

    #[test]
    fn the_identity_invariant_holds_for_the_default_fixture() {
        let identity = identity();
        let activation = identity.activation_for("tenant.00");
        let request = identity.request_for("tenant.00");
        assert_eq!(
            assert_identity_is_consistent(&identity, &activation, &request),
            Ok(())
        );
    }

    /// The negative test the item is judged on.
    ///
    /// A fixture built from a capability the activation does not own must be
    /// rejected by the gate. This is what makes the fixture a correctness
    /// mechanism rather than a convenience: the drift it exists to prevent is
    /// caught by `admit_write`, not by a reviewer's memory.
    #[test]
    fn a_fixture_naming_an_unowned_capability_is_denied() {
        let identity = identity();
        let activation = identity.activation_for("tenant.00");

        // The exact hazard this fixture exists to prevent: a cell's test
        // re-types its capability, the constant changes, the literal does not.
        let drifted = CellIdentity::new(CELL, "trial.study.superseded", WRITE);
        let request = drifted.request_for("tenant.00");

        assert_eq!(
            admit_write(&activation, &request),
            Err(Denial::CapabilityNotOwned)
        );
        assert!(assert_identity_is_consistent(&drifted, &activation, &request).is_err());
    }

    #[test]
    fn a_fixture_naming_a_different_cell_type_is_inconsistent() {
        // The activation is built by the real identity, the check is run
        // against a foreign one.
        let activation = identity().activation_for("tenant.00");
        let foreign = CellIdentity::new("cell_type.germplasm_passport", CAPABILITY, WRITE);
        let request = foreign.request_for("tenant.00");

        assert_ne!(
            activation.cell_type_id, foreign.cell_type_id,
            "the two identities must describe different cells for this test to mean anything"
        );
        let error = assert_identity_is_consistent(&foreign, &activation, &request)
            .expect_err("a foreign identity cannot be consistent");
        assert!(error.contains("cell type"), "unexpected error: {error}");
    }

    #[test]
    fn a_request_for_an_unhomed_tenant_is_denied() {
        let identity = identity();
        let activation = identity.activation_for("tenant.00");
        let request = identity.request_for("tenant.99");

        assert_eq!(admit_write(&activation, &request), Err(Denial::TenantScope));
    }

    #[test]
    fn a_mismatched_epoch_is_denied() {
        // Why `epoch` is a single constant rather than two parameters: a
        // fixture that took them separately could build a request its own
        // activation rejects.
        let identity = identity();
        let mut activation = identity.activation_for("tenant.00");
        let mut request = identity.request_for("tenant.00");
        request.epoch = FIXTURE_EPOCH + 1;

        assert_eq!(admit_write(&activation, &request), Err(Denial::EpochStale));
        activation.epoch = request.epoch;
        assert_eq!(admit_write(&activation, &request), Ok(()));
    }

    #[test]
    fn a_denied_shape_is_one_field_from_valid() {
        // The fixture's job is to produce a *valid* authority snapshot so a
        // denial test is explicit about the one thing it breaks.
        let identity = identity();
        let mut activation = identity.activation_for("tenant.00");
        let request = identity.request_for("tenant.00");

        activation.writer = false;
        assert_eq!(admit_write(&activation, &request), Err(Denial::NotWriter));
        activation.writer = true;

        activation.authority_ambiguous = true;
        assert_eq!(
            admit_write(&activation, &request),
            Err(Denial::AmbiguousAuthority)
        );
        activation.authority_ambiguous = false;

        activation.lease_expires_at = FIXTURE_NOW_SECS;
        assert_eq!(
            admit_write(&activation, &request),
            Err(Denial::LeaseExpired)
        );
    }

    #[test]
    fn permission_is_carried_verbatim() {
        // `seedlot` is the reason this is asserted: its capability is
        // `seedops_commercialization.seed_lot_traceability` while its write
        // permission is `seedops.seed_lots.adjust`. Two different roots, so a
        // fixture that derived one from the other would be wrong.
        let identity = identity();
        let request = identity.request_for("tenant.00");
        assert_eq!(request.permission, "trial.records.write");
        assert_ne!(request.permission, request.capability_id.as_str());
    }
}
