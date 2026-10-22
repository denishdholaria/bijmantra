//! Shared fabric kernel for every cell type.
//!
//! ## Purpose
//! Enforce the contracts that must be identical across cells: who is talking,
//! which cell instance they reached, whether that instance may write, and how
//! a denial is named. Product behavior does not live here.
//!
//! ## Mental model
//! ```text
//! clock  →  boundary / runtime  →  RequestContext.now_secs  →  admit_write
//! ```
//!
//! The kernel supplies the *meaning* of time and the admission gate evaluates
//! the facts it is given. The kernel never reads ambient process time while
//! admitting, so replaying a recorded request against the gate is
//! deterministic.
//!
//! ```text
//! request context + activation
//!         ↓
//!    admit_write / admit_read   (lease, epoch, tenant home, ownership)
//!         ↓
//!    owning cell crate          (ledger / compute / workers)
//! ```
//!
//! ## Responsibilities
//! Identity newtypes, request context, denial taxonomy, source-local event
//! envelope, activation snapshot, the admission gate, and the clock contract.
//!
//! ## Non-responsibilities
//! Capability data, SQL, HTTP, broker products, cell-specific commands, and
//! scheduling or timer management. This crate is not a registry of modules and
//! not operational data authority.
//!
//! ## Invariants
//! - Instance identity is configuration on the activation, never a build id.
//! - A write is admitted only when the instance is the current writer, the
//!   lease is valid, the epoch matches, the tenant is on this shard, and the
//!   capability is owned.
//! - Event envelopes carry a source-local `position` and no global sequence.

pub mod activation;
pub mod clock;
pub mod denial;
pub mod envelope;
pub mod gate;
pub mod identity;
pub mod manifest;
#[cfg(feature = "test-support")]
pub mod test_support;

pub use activation::{Activation, RequestContext};
pub use clock::{Clock, SystemClock, TestClock};
pub use denial::Denial;
pub use envelope::EventEnvelope;
pub use gate::{admit_read, admit_write};
pub use identity::{
    ActorId, CapabilityId, CellTypeId, IdempotencyKey, InstanceId, ShardId, TenantId,
};
pub use manifest::{
    ACTIVATION_MANIFEST_VERSION, ActivationManifest, PLACEMENT_MANIFEST_VERSION, PlacementManifest,
};
