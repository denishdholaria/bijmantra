//! Fail-closed denial taxonomy shared by kernel, cells, and the HTTP wall.
//!
//! Codes match the S18 transactional receipt so a later adapter cannot invent
//! a softer name for the same refusal.

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Error)]
#[serde(rename_all = "snake_case")]
pub enum Denial {
    #[error("unauthorized")]
    Unauthorized,
    #[error("tenant_scope")]
    TenantScope,
    #[error("not_writer")]
    NotWriter,
    #[error("shard_mismatch")]
    ShardMismatch,
    #[error("capability_not_owned_by_cell")]
    CapabilityNotOwned,
    #[error("idempotency_conflict")]
    IdempotencyConflict,
    #[error("epoch_stale")]
    EpochStale,
    #[error("ambiguous_authority")]
    AmbiguousAuthority,
    #[error("lease_expired")]
    LeaseExpired,
    #[error("autonomy_window_expired")]
    AutonomyWindowExpired,
    #[error("control_plane_unreachable")]
    ControlPlaneUnreachable,
    #[error("storage_unavailable")]
    Storage,
    #[error("event_backlog_exceeded")]
    BacklogExceeded,
    #[error("invalid_input")]
    InvalidInput,
}

impl Denial {
    pub fn code(self) -> &'static str {
        match self {
            Self::Unauthorized => "unauthorized",
            Self::TenantScope => "tenant_scope",
            Self::NotWriter => "not_writer",
            Self::ShardMismatch => "shard_mismatch",
            Self::CapabilityNotOwned => "capability_not_owned_by_cell",
            Self::IdempotencyConflict => "idempotency_conflict",
            Self::EpochStale => "epoch_stale",
            Self::AmbiguousAuthority => "ambiguous_authority",
            Self::LeaseExpired => "lease_expired",
            Self::AutonomyWindowExpired => "autonomy_window_expired",
            Self::ControlPlaneUnreachable => "control_plane_unreachable",
            Self::Storage => "storage_unavailable",
            Self::BacklogExceeded => "event_backlog_exceeded",
            Self::InvalidInput => "invalid_input",
        }
    }
}
