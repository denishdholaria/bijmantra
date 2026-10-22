//! Development-only identity fixtures.
//!
//! ## Purpose
//!
//! Nine boundaries each carried a `dev_activation()` and a
//! `dev_instance_id()`. The bodies were identical except for three strings the
//! owning cell already exports. This module builds them from those strings so
//! the fixture has one definition.
//!
//! ## Security boundary — read this before reusing
//!
//! Everything here is a *fixture*, and the values are deliberately
//! permissive: writer `true`, epoch `1`, and a lease far in the future. It is
//! not authority and must never be treated as authority.
//!
//! The important structural property is that a fixture can only be *narrowed*
//! by the caller, never widened by accident: [`dev_activation`] takes exactly
//! three cell-owned strings and derives everything else internally, so there is
//! no parameter through which a caller could assert an extra capability, a
//! second tenant, or a longer lease by accident.
//!
//! Placement authority is real authority and comes from the control plane via
//! `ActivationManifest`, never from this module. A boundary that needs genuine
//! placement must take its [`Activation`] from
//! `bij_control::ControlPlane::activation_snapshot()`.
//!
//! ## What this module deliberately does not own
//!
//! Not activation *validation*. The kernel manifest validator and the control
//! plane own that. This module produces an unvalidated fixture for tests and
//! for the explicitly enabled in-memory development path.

use std::collections::{BTreeMap, BTreeSet};

use bij_kernel::{
    ACTIVATION_MANIFEST_VERSION, Activation, ActivationManifest, CapabilityId, CellTypeId, InstanceId,
    ShardId, TenantId,
};

/// Tenant the development fixtures are provisioned for.
///
/// This is a fixture tenant, not a default. A boundary that serves real
/// tenants must source its tenant from a verified identity.
const DEV_TENANT: &str = "tenant.00";

/// Shard the development fixture places the tenant on.
const DEV_SHARD: &str = "shard.00";

/// Fixture lease horizon: effectively never expires during a process lifetime.
///
/// Chosen so a fixture never trips the kernel gate on its own. This is why a
/// fixture must not be mistaken for authority.
const DEV_LEASE_HORIZON: u64 = u64::MAX / 2;

/// Build the fixture instance identifier for a cell.
pub fn dev_instance_id(cell: &str) -> InstanceId {
    InstanceId::parse(format!("instance.{cell}.0")).expect("fixture instance id is well formed")
}

/// Build the development activation for a cell.
///
/// `cell_type_id` and `capability` come from the owning cell so the boundary
/// cannot drift from the cell's own constants. `instance` is normally
/// [`dev_instance_id`] for the same cell.
///
/// # Panics
///
/// If the cell exports a malformed type or capability identifier, this panics
/// at construction. That is a programming error in the cell's constants, not a
/// request-time condition, and it is the same failure the previous per-gateway
/// copies had.
pub fn dev_activation(cell_type_id: &str, instance: InstanceId, capability: &str) -> Activation {
    let tenant = TenantId::parse(DEV_TENANT).expect("fixture tenant");
    let shard = ShardId::parse(DEV_SHARD).expect("fixture shard");
    let capability_id = CapabilityId::parse(capability).expect("fixture capability");
    Activation {
        cell_type_id: CellTypeId::parse(cell_type_id).expect("fixture cell type"),
        instance_id: instance,
        shard_id: shard.clone(),
        owned_capabilities: BTreeSet::from([capability_id]),
        tenant_home: BTreeMap::from([(tenant, shard)]),
        writer: true,
        epoch: 1,
        lease_expires_at: DEV_LEASE_HORIZON,
        autonomy_deadline: DEV_LEASE_HORIZON,
        control_plane_reachable: true,
        authority_ambiguous: false,
    }
}

/// Environment variable that declares extra tenants the development placement
/// serves, comma separated, all homed on the development shard.
///
/// Values are operator configuration read once at boot, never anything a
/// request can assert. They are additive only: every listed tenant is homed on
/// the fixture shard, no other shard, tenant, or capability can be introduced,
/// and the fixture tenant is always kept. When the variable is absent the
/// result is exactly [`dev_activation`].
pub const DEV_PLACEMENT_TENANTS_ENV: &str = "BIJMANTRA_DEV_PLACEMENT_TENANTS";

/// The tenant-to-shard map a development placement serves: the fixture tenant
/// plus any tenant an operator declared in [`DEV_PLACEMENT_TENANTS_ENV`].
///
/// Every entry is homed on [`DEV_SHARD`]. Configuration can therefore only add
/// tenants, never move one to another shard or introduce any other authority.
pub fn dev_tenant_home() -> BTreeMap<TenantId, ShardId> {
    let shard = ShardId::parse(DEV_SHARD).expect("fixture shard");
    let mut home = BTreeMap::from([(TenantId::parse(DEV_TENANT).expect("fixture tenant"), shard.clone())]);

    let declared = std::env::var(DEV_PLACEMENT_TENANTS_ENV).unwrap_or_default();
    if declared.trim().is_empty() {
        return home;
    }

    for raw in declared.split(',') {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let tenant = TenantId::parse(trimmed)
            .unwrap_or_else(|_| panic!("{DEV_PLACEMENT_TENANTS_ENV} contains an invalid tenant id"));
        home.insert(tenant, shard.clone());
    }
    home
}

/// Development activation that also serves the tenants an operator declared.
///
/// # Panics
///
/// If a declared tenant is malformed, or if the resulting manifest fails kernel
/// validation. Both are operator configuration errors that must stop the process
/// rather than silently serve a narrower placement than declared.
pub fn configured_dev_activation(
    cell_type_id: &str,
    instance: InstanceId,
    capability: &str,
) -> Activation {
    let tenant_home = dev_tenant_home();
    let activation = Activation {
        cell_type_id: CellTypeId::parse(cell_type_id).expect("fixture cell type"),
        instance_id: instance,
        shard_id: ShardId::parse(DEV_SHARD).expect("fixture shard"),
        owned_capabilities: BTreeSet::from([CapabilityId::parse(capability).expect("fixture capability")]),
        tenant_home: tenant_home.clone(),
        writer: true,
        epoch: 1,
        lease_expires_at: DEV_LEASE_HORIZON,
        autonomy_deadline: DEV_LEASE_HORIZON,
        control_plane_reachable: true,
        authority_ambiguous: false,
    };

    // The same validator the control plane uses, so a configured development
    // placement cannot produce an activation the kernel would refuse.
    let manifest = ActivationManifest {
        manifest_version: ACTIVATION_MANIFEST_VERSION,
        cell_type_id: activation.cell_type_id.clone(),
        instance_id: activation.instance_id.clone(),
        shard_id: activation.shard_id.clone(),
        owned_capabilities: activation.owned_capabilities.clone(),
        tenant_home,
        writer: activation.writer,
        epoch: activation.epoch,
    };
    manifest
        .validate()
        .expect("configured development placement must satisfy the kernel manifest contract");

    activation
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_id_is_derived_from_the_cell_name() {
        let id = dev_instance_id("germplasm");
        assert_eq!(id.as_str(), "instance.germplasm.0");
    }

    #[test]
    fn activation_carries_the_supplied_cell_facts() {
        let activation = dev_activation(
            "cell_type.example",
            dev_instance_id("example"),
            "cap.example",
        );
        assert_eq!(activation.cell_type_id.as_str(), "cell_type.example");
        assert_eq!(activation.instance_id.as_str(), "instance.example.0");
        assert_eq!(activation.shard_id.as_str(), DEV_SHARD);
        let owned: Vec<_> = activation
            .owned_capabilities
            .iter()
            .map(|c| c.as_str())
            .collect();
        assert_eq!(owned, vec!["cap.example"]);
    }

    #[test]
    fn activation_owns_exactly_one_capability_and_one_tenant() {
        // The fixture grants one capability to one tenant home. A test that
        // needs a second capability must build its own Activation, so that
        // widening authority is always a visible act.
        let activation = dev_activation(
            "cell_type.example",
            dev_instance_id("example"),
            "cap.example",
        );
        assert_eq!(activation.owned_capabilities.len(), 1);
        assert_eq!(activation.tenant_home.len(), 1);
        assert_eq!(
            activation.tenant_home[&TenantId::parse(DEV_TENANT).unwrap()].as_str(),
            DEV_SHARD
        );
    }

    #[test]
    fn activation_passes_the_kernel_admission_gate() {
        // A fixture that could not be admitted would make every test that uses
        // it fail at the gate rather than at the behaviour under test.
        let activation = dev_activation(
            "cell_type.example",
            dev_instance_id("example"),
            "cap.example",
        );
        let context = bij_kernel::RequestContext {
            tenant_id: TenantId::parse(DEV_TENANT).unwrap(),
            actor_id: bij_kernel::ActorId::parse("actor.test").unwrap(),
            capability_id: CapabilityId::parse("cap.example").unwrap(),
            permission: "example.read".into(),
            data_scopes: BTreeSet::from(["organization".into()]),
            epoch: 1,
            now_secs: 0,
        };
        assert!(bij_kernel::admit_read(&activation, &context).is_ok());
    }

    #[test]
    fn fixture_lease_does_not_expire_in_a_process_lifetime() {
        let activation = dev_activation(
            "cell_type.example",
            dev_instance_id("example"),
            "cap.example",
        );
        assert_eq!(activation.lease_expires_at, DEV_LEASE_HORIZON);
        assert!(activation.lease_expires_at > u64::MAX / 3);
    }

    #[test]
    #[should_panic(expected = "fixture capability")]
    fn blank_capability_panics_at_construction() {
        // The kernel newtypes fail closed only on empty or whitespace values,
        // so that is exactly what a fixture can trip over. A non-empty string
        // of any shape is accepted here and refused later by the gate, which
        // is the intended division of labour.
        dev_activation("cell_type.example", dev_instance_id("example"), "   ");
    }

    // --- configured development placement -------------------------------

    /// Runs a body with `BIJMANTRA_DEV_PLACEMENT_TENANTS` set.
    ///
    /// The process environment is process-global, so these are serialised
    /// against every other test that reads it.
    fn with_declared_tenants<T>(declared: Option<&str>, body: impl FnOnce() -> T) -> T {
        use std::sync::{Mutex, MutexGuard, OnceLock};
        static ENV_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        let guard: MutexGuard<()> = ENV_LOCK.get_or_init(|| Mutex::new(())).lock().unwrap();

        let previous = std::env::var(DEV_PLACEMENT_TENANTS_ENV).ok();
        // SAFETY: the lock serialises every test that touches this variable.
        unsafe {
            match declared {
                Some(value) => std::env::set_var(DEV_PLACEMENT_TENANTS_ENV, value),
                None => std::env::remove_var(DEV_PLACEMENT_TENANTS_ENV),
            }
        }
        let outcome = body();
        unsafe {
            match previous {
                Some(value) => std::env::set_var(DEV_PLACEMENT_TENANTS_ENV, value),
                None => std::env::remove_var(DEV_PLACEMENT_TENANTS_ENV),
            }
        }
        drop(guard);
        outcome
    }

    #[test]
    fn absent_configuration_matches_the_pure_fixture() {
        with_declared_tenants(None, || {
            let activation = configured_dev_activation(
                "cell_type.example",
                dev_instance_id("example"),
                "cap.example",
            );
            assert_eq!(activation.tenant_home, dev_activation(
                "cell_type.example",
                dev_instance_id("example"),
                "cap.example",
            ).tenant_home);
        });
    }

    #[test]
    fn declared_tenants_are_homed_on_the_development_shard() {
        with_declared_tenants(Some("org-11, org-12"), || {
            let activation = configured_dev_activation(
                "cell_type.example",
                dev_instance_id("example"),
                "cap.example",
            );
            let shard = ShardId::parse(DEV_SHARD).unwrap();
            assert_eq!(
                activation.tenant_home[&TenantId::parse("org-11").unwrap()],
                shard
            );
            assert_eq!(
                activation.tenant_home[&TenantId::parse("org-12").unwrap()],
                shard
            );
        });
    }

    #[test]
    fn configuration_cannot_drop_the_fixture_tenant_or_widen_authority() {
        with_declared_tenants(Some("org-11"), || {
            let activation = configured_dev_activation(
                "cell_type.example",
                dev_instance_id("example"),
                "cap.example",
            );
            // The fixture tenant survives: adding tenants is additive.
            assert!(activation.tenant_home.contains_key(&TenantId::parse(DEV_TENANT).unwrap()));
            // No other authority was introduced by configuration.
            assert_eq!(activation.owned_capabilities.len(), 1);
            assert_eq!(activation.shard_id.as_str(), DEV_SHARD);
            assert!(activation.writer);
            assert!(!activation.authority_ambiguous);
        });
    }

    #[test]
    fn blank_entries_are_ignored_rather_than_failing() {
        with_declared_tenants(Some(" org-11 , , org-13 ,"), || {
            let activation = configured_dev_activation(
                "cell_type.example",
                dev_instance_id("example"),
                "cap.example",
            );
            assert_eq!(activation.tenant_home.len(), 3); // fixture + two declared
        });
    }
}
