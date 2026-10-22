//! Placement control plane (in-process slice).
//!
//! ## Purpose
//! Own placement authority for one cell instance: lease issuance and renewal,
//! authority epochs, one-writer shard transfer, last-known-good rollback, and
//! the bounded autonomy window during control-plane loss. It produces the
//! [`bij_kernel::Activation`] snapshot the admission gate enforces.
//!
//! ## Ownership
//! The control plane owns placement metadata only. It never owns capability
//! data: no ledger rows, no audit rows, no outbox payload truth, no scientific
//! results. Losing the control plane must not create a writer, leak a tenant,
//! or immediately stop a healthy data plane.
//!
//! ## Invariants
//! - At any instant, at most one instance holds `writer == true` per shard.
//! - A transfer advances the epoch and passes through a zero-writer gap
//!   between the old writer stepping down and the new writer stepping up.
//! - Rollback restores the last-known-good authority; without a last-known-good
//!   snapshot, rollback fails closed instead of guessing.
//! - Time is caller-supplied: every decision takes `now` explicitly, so tests
//!   drive the clock and production passes a real one.
//!
//! ## Non-responsibilities
//! Routing tables for the whole fabric, cross-cell policy content, and the
//! placement store's durability engine (the memory store is the contract
//! carrier; a PostgreSQL adapter is deferred until restart-survivable
//! multi-instance placement is built).

use std::collections::BTreeSet;

use bij_kernel::{Activation, ActivationManifest, Denial, InstanceId, PlacementManifest, ShardId};
use sha2::{Digest, Sha256};

pub mod registry;
pub mod registry_pg;

/// Provisional lease and autonomy values (S16 simulation defaults).
/// `requires_decision`: remeasure before product acceptance.
pub const DEFAULT_LEASE_SECS: u64 = 10;
pub const DEFAULT_AUTONOMY_WINDOW_SECS: u64 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeasePolicy {
    pub lease_secs: u64,
    pub autonomy_window_secs: u64,
}

impl Default for LeasePolicy {
    fn default() -> Self {
        Self {
            lease_secs: DEFAULT_LEASE_SECS,
            autonomy_window_secs: DEFAULT_AUTONOMY_WINDOW_SECS,
        }
    }
}

/// The mutable placement authority this instance currently holds.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PlacementState {
    pub epoch: u64,
    pub writer: bool,
    pub lease_expires_at: u64,
    pub autonomy_deadline: u64,
    pub control_plane_reachable: bool,
    pub authority_ambiguous: bool,
}

/// Persistence boundary for placement authority. Implementations store state
/// and last-known-good snapshots; they never store capability data.
pub trait PlacementStore {
    fn save_state(&self, state: &PlacementState) -> Result<(), Denial>;
    fn load_state(&self) -> Result<Option<PlacementState>, Denial>;
    fn save_last_known_good(&self, state: &PlacementState) -> Result<(), Denial>;
    fn load_last_known_good(&self) -> Result<Option<PlacementState>, Denial>;
}

/// In-memory contract carrier. Not a production adapter; mirrors the trait so
/// the control plane is testable without infrastructure.
#[derive(Debug, Default)]
pub struct MemoryPlacementStore {
    state: std::sync::Mutex<Option<PlacementState>>,
    last_known_good: std::sync::Mutex<Option<PlacementState>>,
}

impl PlacementStore for MemoryPlacementStore {
    fn save_state(&self, state: &PlacementState) -> Result<(), Denial> {
        *self.state.lock().unwrap() = Some(state.clone());
        Ok(())
    }

    fn load_state(&self) -> Result<Option<PlacementState>, Denial> {
        Ok(self.state.lock().unwrap().clone())
    }

    fn save_last_known_good(&self, state: &PlacementState) -> Result<(), Denial> {
        *self.last_known_good.lock().unwrap() = Some(state.clone());
        Ok(())
    }

    fn load_last_known_good(&self) -> Result<Option<PlacementState>, Denial> {
        Ok(self.last_known_good.lock().unwrap().clone())
    }
}

pub struct ControlPlane<S: PlacementStore = MemoryPlacementStore> {
    base: ActivationManifest,
    policy: LeasePolicy,
    state: PlacementState,
    store: S,
}

impl ControlPlane<MemoryPlacementStore> {
    /// In-memory control plane for this instance's validated manifest.
    pub fn in_memory(base: ActivationManifest) -> Result<Self, Denial> {
        Self::new(
            base,
            LeasePolicy::default(),
            MemoryPlacementStore::default(),
        )
    }
}

impl<S: PlacementStore> ControlPlane<S> {
    /// Validate the manifest, then own placement authority starting from it.
    /// The initial state is persisted and recorded as last-known-good.
    pub fn new(base: ActivationManifest, policy: LeasePolicy, store: S) -> Result<Self, Denial> {
        base.validate()?;
        let state = PlacementState {
            epoch: base.epoch,
            writer: base.writer,
            lease_expires_at: 0,
            autonomy_deadline: 0,
            control_plane_reachable: true,
            authority_ambiguous: false,
        };
        store.save_state(&state)?;
        store.save_last_known_good(&state)?;
        Ok(Self {
            base,
            policy,
            state,
            store,
        })
    }

    pub fn state(&self) -> &PlacementState {
        &self.state
    }

    pub fn policy(&self) -> LeasePolicy {
        self.policy
    }

    pub fn instance_id(&self) -> &InstanceId {
        &self.base.instance_id
    }

    pub fn shard_id(&self) -> &ShardId {
        &self.base.shard_id
    }

    /// Issue or renew the lease. The autonomy deadline extends with it, so a
    /// reachable control plane keeps the write path open without special
    /// handling.
    pub fn renew_lease(&mut self, now: u64) -> Result<(), Denial> {
        self.state.lease_expires_at = now + self.policy.lease_secs;
        self.state.autonomy_deadline =
            self.state.lease_expires_at + self.policy.autonomy_window_secs;
        self.state.control_plane_reachable = true;
        self.store.save_state(&self.state)
    }

    /// Mark the control plane unreachable (or reachable again). Writes keep
    /// working until the autonomy deadline; beyond it they fail closed.
    pub fn set_reachable(&mut self, reachable: bool) -> Result<(), Denial> {
        self.state.control_plane_reachable = reachable;
        self.store.save_state(&self.state)
    }

    /// Step down as the shard writer in preparation for a transfer. The epoch
    /// advances immediately, so this instance can never write with the old
    /// authority, and the shard passes through a zero-writer gap.
    pub fn step_down(&mut self, now: u64) -> Result<(), Denial> {
        if !self.state.writer {
            return Ok(());
        }
        self.state.writer = false;
        self.state.epoch += 1;
        self.state.lease_expires_at = now + self.policy.lease_secs;
        self.state.autonomy_deadline =
            self.state.lease_expires_at + self.policy.autonomy_window_secs;
        self.store.save_state(&self.state)
    }

    /// Accept write authority for the shard at `epoch`. Fails closed when the
    /// epoch is not strictly newer than the last authority this instance held,
    /// or when the authority is ambiguous — a writer is never guessed into
    /// existence.
    pub fn accept_writer(&mut self, epoch: u64, now: u64) -> Result<(), Denial> {
        if self.state.authority_ambiguous {
            return Err(Denial::AmbiguousAuthority);
        }
        if epoch <= self.state.epoch {
            return Err(Denial::EpochStale);
        }
        if self.state.writer {
            return Err(Denial::AmbiguousAuthority);
        }
        self.state.epoch = epoch;
        self.state.writer = true;
        self.state.lease_expires_at = now + self.policy.lease_secs;
        self.state.autonomy_deadline =
            self.state.lease_expires_at + self.policy.autonomy_window_secs;
        self.store.save_state(&self.state)?;
        // Authority just changed hands: the new state is the rollback target.
        self.store.save_last_known_good(&self.state)
    }

    /// Refuse further writes while the transfer is being verified.
    pub fn mark_ambiguous(&mut self) -> Result<(), Denial> {
        self.state.authority_ambiguous = true;
        self.state.writer = false;
        self.store.save_state(&self.state)
    }

    /// Restore the last-known-good authority. Without one, fail closed —
    /// rollback never fabricates authority.
    pub fn rollback(&mut self, now: u64) -> Result<(), Denial> {
        let lkg = self.store.load_last_known_good()?;
        let Some(mut lkg) = lkg else {
            return Err(Denial::InvalidInput);
        };
        lkg.lease_expires_at = now + self.policy.lease_secs;
        lkg.autonomy_deadline = lkg.lease_expires_at + self.policy.autonomy_window_secs;
        lkg.control_plane_reachable = true;
        self.state = lkg;
        self.store.save_state(&self.state)
    }

    /// The activation snapshot the data plane feeds to the admission gate.
    /// Identity comes from the validated manifest; authority comes from the
    /// live placement state (absolute timestamps, so no clock is needed here).
    pub fn activation_snapshot(&self) -> Activation {
        Activation {
            cell_type_id: self.base.cell_type_id.clone(),
            instance_id: self.base.instance_id.clone(),
            shard_id: self.base.shard_id.clone(),
            owned_capabilities: self.base.owned_capabilities.clone(),
            tenant_home: self.base.tenant_home.clone(),
            writer: self.state.writer,
            epoch: self.state.epoch,
            lease_expires_at: self.state.lease_expires_at,
            autonomy_deadline: self.state.autonomy_deadline,
            control_plane_reachable: self.state.control_plane_reachable,
            authority_ambiguous: self.state.authority_ambiguous,
        }
    }

    /// Current placement manifest view of this shard, used by transfer
    /// coordination and by tests to prove one-writer transitions.
    pub fn placement_manifest(&self) -> PlacementManifest {
        PlacementManifest {
            manifest_version: bij_kernel::PLACEMENT_MANIFEST_VERSION,
            shard_id: self.base.shard_id.clone(),
            owner_instance: self.base.instance_id.clone(),
            epoch: self.state.epoch,
            lease_expires_at: self.state.lease_expires_at,
            autonomy_window_secs: self.policy.autonomy_window_secs,
            last_known_good: self.last_known_good_digest().ok(),
        }
    }

    fn last_known_good_digest(&self) -> Result<String, Denial> {
        let Some(lkg) = self.store.load_last_known_good()? else {
            return Err(Denial::InvalidInput);
        };
        let bytes = serde_json::to_vec(&lkg).map_err(|_| Denial::Storage)?;
        let digest: String = Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        Ok(digest)
    }
}

/// Deterministic one-writer assertion over a set of instances' states.
pub fn writer_count(states: &[&PlacementState]) -> usize {
    states.iter().filter(|state| state.writer).count()
}

/// Capability ids a valid seedlot placement must own, for gateway tests.
pub fn seedlot_owned_capabilities() -> BTreeSet<bij_kernel::CapabilityId> {
    BTreeSet::from([bij_kernel::CapabilityId::parse(
        "seedops_commercialization.seed_lot_traceability",
    )
    .expect("seedlot capability")])
}
