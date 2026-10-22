//! Instance identity carried as configuration (S8-K01 / S17).
//!
//! Two instances of the same cell type share one binary. This snapshot is what
//! makes them different: shard, tenants, writer flag, epoch, and lease.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::identity::{CapabilityId, CellTypeId, InstanceId, ShardId, TenantId};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestContext {
    pub tenant_id: TenantId,
    pub actor_id: crate::identity::ActorId,
    pub capability_id: CapabilityId,
    pub permission: String,
    pub data_scopes: BTreeSet<String>,
    pub epoch: u64,
    pub now_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Activation {
    pub cell_type_id: CellTypeId,
    pub instance_id: InstanceId,
    pub shard_id: ShardId,
    pub owned_capabilities: BTreeSet<CapabilityId>,
    pub tenant_home: BTreeMap<TenantId, ShardId>,
    pub writer: bool,
    pub epoch: u64,
    pub lease_expires_at: u64,
    pub autonomy_deadline: u64,
    pub control_plane_reachable: bool,
    pub authority_ambiguous: bool,
}

impl Activation {
    pub fn owns(&self, capability: &CapabilityId) -> bool {
        self.owned_capabilities.contains(capability)
    }

    pub fn home_shard(&self, tenant: &TenantId) -> Option<&ShardId> {
        self.tenant_home.get(tenant)
    }
}
