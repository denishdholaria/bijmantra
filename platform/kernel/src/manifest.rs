//! Versioned activation and placement manifests (S15/S16 contract).
//!
//! Manifests are the only carrier of instance identity: two instances of the
//! same cell type run one binary and differ only by the validated manifest.
//! Validation is fail-closed — an unknown version, an empty identity field,
//! or an inconsistent authority tuple is a `Denial`, never a guess.
//!
//! `ActivationManifest` binds an instance to its cell type, shard, owned
//! capabilities, and tenant home map. `PlacementManifest` records shard
//! authority: the owning instance, the authority epoch, the lease expiry,
//! the autonomy window, and the last-known-good digest for rollback.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::denial::Denial;
use crate::identity::{CapabilityId, CellTypeId, InstanceId, ShardId, TenantId};

pub const ACTIVATION_MANIFEST_VERSION: u64 = 1;
pub const PLACEMENT_MANIFEST_VERSION: u64 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivationManifest {
    pub manifest_version: u64,
    pub cell_type_id: CellTypeId,
    pub instance_id: InstanceId,
    pub shard_id: ShardId,
    pub owned_capabilities: BTreeSet<CapabilityId>,
    pub tenant_home: BTreeMap<TenantId, ShardId>,
    pub writer: bool,
    pub epoch: u64,
}

impl ActivationManifest {
    /// Fail-closed validation: version must be the one this kernel speaks,
    /// identity fields must be non-empty, and epoch must be non-zero.
    pub fn validate(&self) -> Result<(), Denial> {
        if self.manifest_version != ACTIVATION_MANIFEST_VERSION {
            return Err(Denial::InvalidInput);
        }
        if self.cell_type_id.as_str().is_empty()
            || self.instance_id.as_str().is_empty()
            || self.shard_id.as_str().is_empty()
        {
            return Err(Denial::InvalidInput);
        }
        if self.epoch == 0 {
            return Err(Denial::InvalidInput);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacementManifest {
    pub manifest_version: u64,
    pub shard_id: ShardId,
    pub owner_instance: InstanceId,
    pub epoch: u64,
    pub lease_expires_at: u64,
    pub autonomy_window_secs: u64,
    pub last_known_good: Option<String>,
}

impl PlacementManifest {
    /// Fail-closed validation: known version, a named shard owner, a
    /// non-zero epoch, and a lease expiry after the epoch's origin.
    pub fn validate(&self) -> Result<(), Denial> {
        if self.manifest_version != PLACEMENT_MANIFEST_VERSION {
            return Err(Denial::InvalidInput);
        }
        if self.shard_id.as_str().is_empty() || self.owner_instance.as_str().is_empty() {
            return Err(Denial::InvalidInput);
        }
        if self.epoch == 0 {
            return Err(Denial::InvalidInput);
        }
        if self.lease_expires_at == 0 {
            return Err(Denial::InvalidInput);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;

    fn manifest() -> ActivationManifest {
        ActivationManifest {
            manifest_version: ACTIVATION_MANIFEST_VERSION,
            cell_type_id: CellTypeId::parse("cell_type.seedlot_transactional").unwrap(),
            instance_id: InstanceId::parse("instance.seedlot.0").unwrap(),
            shard_id: ShardId::parse("shard.00").unwrap(),
            owned_capabilities: BTreeSet::from([CapabilityId::parse(
                "seedops_commercialization.seed_lot_traceability",
            )
            .unwrap()]),
            tenant_home: BTreeMap::from([(
                TenantId::parse("tenant.00").unwrap(),
                ShardId::parse("shard.00").unwrap(),
            )]),
            writer: true,
            epoch: 1,
        }
    }

    #[test]
    fn unknown_manifest_version_fails_closed() {
        let mut manifest = manifest();
        manifest.manifest_version = 999;
        assert_eq!(manifest.validate(), Err(Denial::InvalidInput));
    }

    #[test]
    fn zero_epoch_fails_closed() {
        let mut manifest = manifest();
        manifest.epoch = 0;
        assert_eq!(manifest.validate(), Err(Denial::InvalidInput));
    }

    #[test]
    fn empty_identity_fails_closed() {
        // Deserialization bypasses the newtype parse, so validation must
        // itself reject an empty identity field.
        let manifest: ActivationManifest = serde_json::from_str(
            r#"{
                "manifest_version": 1,
                "cell_type_id": "cell_type.seedlot_transactional",
                "instance_id": "",
                "shard_id": "shard.00",
                "owned_capabilities": ["seedops_commercialization.seed_lot_traceability"],
                "tenant_home": {"tenant.00": "shard.00"},
                "writer": true,
                "epoch": 1
            }"#,
        )
        .unwrap();
        assert_eq!(manifest.validate(), Err(Denial::InvalidInput));
    }

    #[test]
    fn valid_manifest_is_accepted() {
        assert_eq!(manifest().validate(), Ok(()));
    }

    #[test]
    fn placement_manifest_requires_owner_epoch_and_lease() {
        let valid = PlacementManifest {
            manifest_version: PLACEMENT_MANIFEST_VERSION,
            shard_id: ShardId::parse("shard.00").unwrap(),
            owner_instance: InstanceId::parse("instance.seedlot.0").unwrap(),
            epoch: 1,
            lease_expires_at: 100,
            autonomy_window_secs: 30,
            last_known_good: None,
        };
        assert_eq!(valid.validate(), Ok(()));

        let no_owner: PlacementManifest = serde_json::from_str(
            r#"{
                "manifest_version": 1,
                "shard_id": "shard.00",
                "owner_instance": "",
                "epoch": 1,
                "lease_expires_at": 100,
                "autonomy_window_secs": 30,
                "last_known_good": null
            }"#,
        )
        .unwrap();
        assert_eq!(no_owner.validate(), Err(Denial::InvalidInput));

        let no_lease = PlacementManifest {
            lease_expires_at: 0,
            ..valid
        };
        assert_eq!(no_lease.validate(), Err(Denial::InvalidInput));
    }
}
