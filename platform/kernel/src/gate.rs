//! Admission gate for reads and writes.
//!
//! Order is deliberate: cheap structural denials first, then time-bounded
//! control-plane denials. A later check must not override an earlier denial.

use crate::activation::{Activation, RequestContext};
use crate::denial::Denial;

pub fn admit_write(activation: &Activation, request: &RequestContext) -> Result<(), Denial> {
    admit_shared(activation, request)?;
    if activation.authority_ambiguous {
        return Err(Denial::AmbiguousAuthority);
    }
    if !activation.writer {
        return Err(Denial::NotWriter);
    }
    if request.epoch != activation.epoch {
        return Err(Denial::EpochStale);
    }
    if request.now_secs >= activation.lease_expires_at {
        return Err(Denial::LeaseExpired);
    }
    if !activation.control_plane_reachable && request.now_secs >= activation.autonomy_deadline {
        return Err(Denial::AutonomyWindowExpired);
    }
    Ok(())
}

pub fn admit_read(activation: &Activation, request: &RequestContext) -> Result<(), Denial> {
    admit_shared(activation, request)
}

fn admit_shared(activation: &Activation, request: &RequestContext) -> Result<(), Denial> {
    if !activation.owns(&request.capability_id) {
        return Err(Denial::CapabilityNotOwned);
    }
    match activation.home_shard(&request.tenant_id) {
        None => Err(Denial::TenantScope),
        Some(home) if home != &activation.shard_id => Err(Denial::ShardMismatch),
        Some(_) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::time::Duration;

    use super::*;
    use crate::clock::{Clock, TestClock};
    use crate::identity::{ActorId, CapabilityId, CellTypeId, InstanceId, ShardId, TenantId};

    fn fixture() -> (Activation, RequestContext) {
        let tenant = TenantId::parse("tenant.00").unwrap();
        let shard = ShardId::parse("shard.00").unwrap();
        let capability =
            CapabilityId::parse("seedops_commercialization.seed_lot_traceability").unwrap();
        let activation = Activation {
            cell_type_id: CellTypeId::parse("cell_type.seedlot_transactional").unwrap(),
            instance_id: InstanceId::parse("instance.seedlot.0").unwrap(),
            shard_id: shard.clone(),
            owned_capabilities: BTreeSet::from([capability.clone()]),
            tenant_home: BTreeMap::from([(tenant.clone(), shard)]),
            writer: true,
            epoch: 1,
            lease_expires_at: 100,
            autonomy_deadline: 90,
            control_plane_reachable: true,
            authority_ambiguous: false,
        };
        let request = RequestContext {
            tenant_id: tenant,
            actor_id: ActorId::parse("actor.1").unwrap(),
            capability_id: capability,
            permission: "seedops.seed_lots.adjust".into(),
            data_scopes: BTreeSet::from(["organization".into(), "lot".into()]),
            epoch: 1,
            now_secs: 10,
        };
        (activation, request)
    }

    #[test]
    fn healthy_writer_is_admitted() {
        let (activation, request) = fixture();
        assert!(admit_write(&activation, &request).is_ok());
    }

    #[test]
    fn non_writer_denied() {
        let (mut activation, request) = fixture();
        activation.writer = false;
        assert_eq!(admit_write(&activation, &request), Err(Denial::NotWriter));
    }

    #[test]
    fn stale_epoch_denied() {
        let (activation, mut request) = fixture();
        request.epoch = 0;
        assert_eq!(admit_write(&activation, &request), Err(Denial::EpochStale));
    }

    #[test]
    fn expired_lease_denied() {
        let (activation, mut request) = fixture();
        request.now_secs = 100;
        assert_eq!(
            admit_write(&activation, &request),
            Err(Denial::LeaseExpired)
        );
    }

    #[test]
    fn beyond_autonomy_window_denied_when_control_plane_lost() {
        let (mut activation, mut request) = fixture();
        activation.control_plane_reachable = false;
        request.now_secs = 90;
        assert_eq!(
            admit_write(&activation, &request),
            Err(Denial::AutonomyWindowExpired)
        );
    }

    /// The behaviour the clock seam exists for: a lease that is valid now
    /// becomes expired because time passed, with no sleeping and no dependency
    /// on the host clock.
    #[test]
    fn lease_expires_when_the_injected_clock_advances() {
        let (activation, mut request) = fixture();
        let clock = TestClock::new(request.now_secs);

        request.now_secs = clock.now_secs();
        assert!(admit_write(&activation, &request).is_ok());

        clock.advance(Duration::from_secs(1));
        request.now_secs = clock.now_secs();
        assert!(admit_write(&activation, &request).is_ok());

        // Land exactly on the expiry instant, not past it.
        clock.advance_to(activation.lease_expires_at);
        request.now_secs = clock.now_secs();
        assert_eq!(
            admit_write(&activation, &request),
            Err(Denial::LeaseExpired)
        );

        // Time is not reversible: the lease cannot become valid again.
        clock.advance_secs(1);
        request.now_secs = clock.now_secs();
        assert_eq!(
            admit_write(&activation, &request),
            Err(Denial::LeaseExpired)
        );
    }

    /// The autonomy window: writes continue after the lease would have lapsed
    /// only while the control plane is unreachable, and close at the deadline.
    #[test]
    fn autonomy_window_closes_when_the_injected_clock_advances() {
        let (mut activation, mut request) = fixture();
        activation.control_plane_reachable = false;
        let clock = TestClock::new(request.now_secs);

        request.now_secs = clock.now_secs();
        assert!(admit_write(&activation, &request).is_ok());

        clock.advance_to(activation.autonomy_deadline - 1);
        request.now_secs = clock.now_secs();
        assert!(admit_write(&activation, &request).is_ok());

        clock.advance_to(activation.autonomy_deadline);
        request.now_secs = clock.now_secs();
        assert_eq!(
            admit_write(&activation, &request),
            Err(Denial::AutonomyWindowExpired)
        );
    }

    /// The exact comparison operators, pinned on both sides of each boundary.
    /// `>=` means the instant itself is already expired; one second earlier is
    /// still valid. These are the conditions Phase E must not alter.
    #[test]
    fn expiry_boundaries_are_inclusive_at_the_instant() {
        let (activation, mut request) = fixture();

        request.now_secs = activation.lease_expires_at - 1;
        assert!(admit_write(&activation, &request).is_ok());

        request.now_secs = activation.lease_expires_at;
        assert_eq!(
            admit_write(&activation, &request),
            Err(Denial::LeaseExpired)
        );

        let (mut activation, mut request) = fixture();
        activation.control_plane_reachable = false;

        request.now_secs = activation.autonomy_deadline - 1;
        assert!(admit_write(&activation, &request).is_ok());

        request.now_secs = activation.autonomy_deadline;
        assert_eq!(
            admit_write(&activation, &request),
            Err(Denial::AutonomyWindowExpired)
        );
    }

    /// A read is gated on ownership and shard only. Time must not appear in
    /// read admission, so advancing the clock can never change its outcome.
    #[test]
    fn clock_advancement_never_affects_read_admission() {
        let (activation, mut request) = fixture();
        let clock = TestClock::new(request.now_secs);

        clock.advance_to(u64::MAX);
        request.now_secs = clock.now_secs();
        assert_eq!(admit_read(&activation, &request), Ok(()));
    }

    #[test]
    fn within_autonomy_window_write_survives_control_plane_loss() {
        let (mut activation, mut request) = fixture();
        activation.control_plane_reachable = false;
        request.now_secs = 89;
        assert!(admit_write(&activation, &request).is_ok());
    }

    #[test]
    fn foreign_tenant_denied() {
        let (activation, mut request) = fixture();
        request.tenant_id = TenantId::parse("tenant.99").unwrap();
        assert_eq!(admit_write(&activation, &request), Err(Denial::TenantScope));
    }

    #[test]
    fn unowned_capability_denied() {
        let (activation, mut request) = fixture();
        request.capability_id =
            CapabilityId::parse("science.reference_cell.thermal_time_gdd").unwrap();
        assert_eq!(
            admit_write(&activation, &request),
            Err(Denial::CapabilityNotOwned)
        );
    }
}
