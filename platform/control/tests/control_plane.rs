//! Deterministic control-plane behavior tests: lease lifecycle, autonomy
//! window, one-writer transfer, rollback, and fail-closed authority.

use std::collections::{BTreeMap, BTreeSet};

use bij_control::{ControlPlane, LeasePolicy, MemoryPlacementStore, PlacementStore, writer_count};
use bij_kernel::{
    ActivationManifest, CapabilityId, CellTypeId, Denial, InstanceId, ShardId, TenantId,
};

fn manifest(instance: &str, epoch: u64, writer: bool) -> ActivationManifest {
    ActivationManifest {
        manifest_version: bij_kernel::ACTIVATION_MANIFEST_VERSION,
        cell_type_id: CellTypeId::parse("cell_type.seedlot_transactional").unwrap(),
        instance_id: InstanceId::parse(instance).unwrap(),
        shard_id: ShardId::parse("shard.00").unwrap(),
        owned_capabilities: BTreeSet::from([CapabilityId::parse(
            "seedops_commercialization.seed_lot_traceability",
        )
        .unwrap()]),
        tenant_home: BTreeMap::from([(
            TenantId::parse("tenant.00").unwrap(),
            ShardId::parse("shard.00").unwrap(),
        )]),
        writer,
        epoch,
    }
}

#[test]
fn lease_renewal_extends_autonomy_deadline() {
    let mut control = ControlPlane::new(
        manifest("instance.a", 1, true),
        LeasePolicy::default(),
        MemoryPlacementStore::default(),
    )
    .unwrap();
    control.renew_lease(100).unwrap();
    assert_eq!(control.state().lease_expires_at, 110);
    assert_eq!(control.state().autonomy_deadline, 140);

    // Renewal at a later time moves both forward.
    control.renew_lease(200).unwrap();
    assert_eq!(control.state().lease_expires_at, 210);
    assert_eq!(control.state().autonomy_deadline, 240);
}

#[test]
fn activation_snapshot_carries_live_authority_over_validated_identity() {
    let mut control = ControlPlane::new(
        manifest("instance.a", 1, true),
        LeasePolicy::default(),
        MemoryPlacementStore::default(),
    )
    .unwrap();
    control.renew_lease(100).unwrap();

    let snapshot = control.activation_snapshot();
    assert_eq!(
        snapshot.instance_id,
        InstanceId::parse("instance.a").unwrap()
    );
    assert_eq!(snapshot.shard_id, ShardId::parse("shard.00").unwrap());
    assert!(snapshot.writer);
    assert_eq!(snapshot.epoch, 1);
    assert_eq!(snapshot.lease_expires_at, 110);
    assert!(!snapshot.authority_ambiguous);
}

#[test]
fn transfer_holds_one_writer_through_a_zero_writer_gap() {
    let mut old = ControlPlane::new(
        manifest("instance.a", 1, true),
        LeasePolicy::default(),
        MemoryPlacementStore::default(),
    )
    .unwrap();
    let mut new = ControlPlane::new(
        manifest("instance.b", 1, false),
        LeasePolicy::default(),
        MemoryPlacementStore::default(),
    )
    .unwrap();
    old.renew_lease(100).unwrap();

    // Exactly one writer before the transfer.
    assert_eq!(writer_count(&[old.state(), new.state()]), 1);

    // Old writer steps down: epoch advances, zero writers in the gap.
    old.step_down(105).unwrap();
    assert!(!old.state().writer);
    assert_eq!(old.state().epoch, 2);
    assert_eq!(writer_count(&[old.state(), new.state()]), 0);

    // A stale write from the old instance is denied by the gate.
    let snapshot = old.activation_snapshot();
    assert!(!snapshot.writer);

    // The new instance accepts the authority at the advanced epoch.
    new.accept_writer(2, 106).unwrap();
    assert!(new.state().writer);
    assert_eq!(new.state().epoch, 2);
    assert_eq!(writer_count(&[old.state(), new.state()]), 1);
}

#[test]
fn new_writer_cannot_accept_stale_or_equal_epoch() {
    let mut new = ControlPlane::new(
        manifest("instance.b", 1, false),
        LeasePolicy::default(),
        MemoryPlacementStore::default(),
    )
    .unwrap();
    assert_eq!(new.accept_writer(1, 100), Err(Denial::EpochStale));
    assert_eq!(new.accept_writer(0, 100), Err(Denial::EpochStale));
    assert!(!new.state().writer);
}

#[test]
fn ambiguous_authority_cannot_become_writer() {
    let mut new = ControlPlane::new(
        manifest("instance.b", 1, false),
        LeasePolicy::default(),
        MemoryPlacementStore::default(),
    )
    .unwrap();
    new.mark_ambiguous().unwrap();
    assert_eq!(new.accept_writer(2, 100), Err(Denial::AmbiguousAuthority));
}

#[test]
fn rollback_restores_last_known_good_authority() {
    let mut old = ControlPlane::new(
        manifest("instance.a", 1, true),
        LeasePolicy::default(),
        MemoryPlacementStore::default(),
    )
    .unwrap();
    old.renew_lease(100).unwrap();
    // LKG at construction: writer=true epoch=1.

    // A failed transfer left this instance without authority.
    old.step_down(105).unwrap();
    assert!(!old.state().writer);

    old.rollback(110).unwrap();
    assert!(old.state().writer);
    assert_eq!(old.state().epoch, 1);
    assert_eq!(old.state().lease_expires_at, 120);
    assert_eq!(old.state().autonomy_deadline, 150);
}

#[test]
fn rollback_without_last_known_good_fails_closed() {
    struct EmptyStore(MemoryPlacementStore);
    impl PlacementStore for EmptyStore {
        fn save_state(&self, state: &bij_control::PlacementState) -> Result<(), Denial> {
            self.0.save_state(state)
        }
        fn load_state(&self) -> Result<Option<bij_control::PlacementState>, Denial> {
            self.0.load_state()
        }
        fn save_last_known_good(&self, _state: &bij_control::PlacementState) -> Result<(), Denial> {
            // Deliberately lose the snapshot.
            Ok(())
        }
        fn load_last_known_good(&self) -> Result<Option<bij_control::PlacementState>, Denial> {
            Ok(None)
        }
    }

    let mut control = ControlPlane::new(
        manifest("instance.a", 1, true),
        LeasePolicy::default(),
        EmptyStore(MemoryPlacementStore::default()),
    )
    .unwrap();
    assert_eq!(control.rollback(100), Err(Denial::InvalidInput));
}

#[test]
fn beyond_autonomy_window_fails_closed_via_snapshot() {
    let mut control = ControlPlane::new(
        manifest("instance.a", 1, true),
        LeasePolicy::default(),
        MemoryPlacementStore::default(),
    )
    .unwrap();
    control.renew_lease(100).unwrap();
    control.set_reachable(false).unwrap();

    // Inside the window: the snapshot still admits writes.
    let snapshot = control.activation_snapshot();
    assert!(snapshot.writer);
    assert!(!snapshot.control_plane_reachable);

    // Beyond the deadline (lease 110 + autonomy 30): the gate will deny.
    let expired = control.activation_snapshot();
    assert!(expired.writer);
    assert!(bij_kernel::admit_write(&expired, &request(expired.epoch, 141)).is_err());
}

fn request(epoch: u64, now_secs: u64) -> bij_kernel::RequestContext {
    bij_kernel::RequestContext {
        tenant_id: TenantId::parse("tenant.00").unwrap(),
        actor_id: bij_kernel::ActorId::parse("actor.1").unwrap(),
        capability_id: CapabilityId::parse("seedops_commercialization.seed_lot_traceability")
            .unwrap(),
        permission: "seedops.seed_lots.adjust".into(),
        data_scopes: BTreeSet::from(["organization".into(), "lot".into()]),
        epoch,
        now_secs,
    }
}

/// The end-to-end lease lifecycle, driven by an injected clock rather than
/// literal timestamps.
///
/// The control plane takes `now` as a parameter and the kernel gate takes
/// `now_secs` on the request; a `TestClock` is the single thing that decides
/// what "now" means across both. This is the production shape — a runtime
/// supplies time from a clock — exercised without waiting for a real lease to
/// lapse. A wall-clock version of this test would need to sleep past the
/// expiry and would still be flaky under load.
#[test]
fn lease_lifecycle_is_deterministic_under_an_injected_clock() {
    use std::time::Duration;

    use bij_kernel::{Clock, TestClock};

    let policy = LeasePolicy::default();
    let clock = TestClock::new(1_700_000_000);

    let mut control = ControlPlane::new(
        manifest("instance.a", 1, true),
        policy,
        MemoryPlacementStore::default(),
    )
    .unwrap();
    control.renew_lease(clock.now_secs()).unwrap();

    let admitted = |control: &ControlPlane<MemoryPlacementStore>| {
        let snapshot = control.activation_snapshot();
        let now = clock.now_secs();
        bij_kernel::admit_write(&snapshot, &request(snapshot.epoch, now))
    };

    // A freshly renewed lease admits.
    assert!(admitted(&control).is_ok(), "fresh lease must admit");

    // Still valid one second before expiry, expired exactly at expiry.
    let snapshot = control.activation_snapshot();
    clock.advance_to(snapshot.lease_expires_at - 1);
    assert!(
        admitted(&control).is_ok(),
        "one second before expiry must admit"
    );

    clock.advance_to(snapshot.lease_expires_at);
    assert_eq!(admitted(&control), Err(Denial::LeaseExpired));

    // Renewal from the same clock reopens the write path, which is what the
    // gateway's renewer loop does in production.
    control.renew_lease(clock.now_secs()).unwrap();
    assert!(admitted(&control).is_ok(), "renewed lease must admit");

    // Losing the control plane after the lease lapses fails closed. The denial
    // is `LeaseExpired`, not `AutonomyWindowExpired`, and that ordering is
    // asserted deliberately — see `autonomy_deadline_never_precedes_the_lease`
    // for why the autonomy branch is not the one that fires here.
    let snapshot = control.activation_snapshot();
    control.set_reachable(false).unwrap();
    assert!(snapshot.autonomy_deadline > snapshot.lease_expires_at);
    clock.advance_to(snapshot.autonomy_deadline - 1);
    assert_eq!(admitted(&control), Err(Denial::LeaseExpired));

    clock.advance_to(snapshot.autonomy_deadline);
    assert_eq!(admitted(&control), Err(Denial::LeaseExpired));

    // Reconnecting does not resurrect the expired window: reachability only
    // matters once a new lease is issued.
    control.set_reachable(true).unwrap();
    clock.advance(Duration::from_secs(1));
    assert!(admitted(&control).is_err());
}

/// Records the ordering the gate actually implements, and the consequence.
///
/// `renew_lease` and `step_down` both compute
/// `autonomy_deadline = lease_expires_at + autonomy_window_secs`, and
/// `autonomy_window_secs` is a `u64`, so an activation the control plane
/// produces always satisfies `autonomy_deadline >= lease_expires_at`.
///
/// `admit_write` tests the lease first and returns `LeaseExpired` when
/// `now_secs >= lease_expires_at`. The autonomy branch is only reached when
/// `now_secs < lease_expires_at`, which — given the inequality above — implies
/// `now_secs < autonomy_deadline`, so the autonomy denial cannot fire.
///
/// `AutonomyWindowExpired` is therefore reachable only for an `Activation`
/// built outside this control plane with `autonomy_deadline <=
/// lease_expires_at` (as `bij_kernel::gate`'s own unit fixture does). This test
/// pins the observed behaviour rather than the intended narrative: Phase E
/// changes where time comes from, not which denial wins.
#[test]
fn autonomy_deadline_never_precedes_the_lease() {
    let policy = LeasePolicy::default();
    assert!(policy.autonomy_window_secs > 0);

    for now in [0_u64, 1, 1_700_000_000] {
        let mut control = ControlPlane::new(
            manifest("instance.a", 1, true),
            policy,
            MemoryPlacementStore::default(),
        )
        .unwrap();
        control.renew_lease(now).unwrap();
        control.set_reachable(false).unwrap();
        let snapshot = control.activation_snapshot();
        assert!(snapshot.autonomy_deadline > snapshot.lease_expires_at);
    }
}
