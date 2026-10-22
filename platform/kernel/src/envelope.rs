//! Source-local event envelope (S15).
//!
//! `position` is the producing instance's ordinal. There is no global sequence
//! field: adding one would reintroduce the ordering assumption S15/S23 rejected.

use serde::{Deserialize, Serialize};

use crate::identity::InstanceId;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventEnvelope {
    pub event_id: String,
    pub kind: String,
    pub schema_version: String,
    pub source_instance: InstanceId,
    pub payload_digest: String,
    pub position: u64,
}

impl EventEnvelope {
    pub fn new(
        event_id: impl Into<String>,
        kind: impl Into<String>,
        schema_version: impl Into<String>,
        source_instance: InstanceId,
        payload_digest: impl Into<String>,
        position: u64,
    ) -> Self {
        Self {
            event_id: event_id.into(),
            kind: kind.into(),
            schema_version: schema_version.into(),
            source_instance,
            payload_digest: payload_digest.into(),
            position,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::InstanceId;

    #[test]
    fn envelope_has_no_global_sequence_field() {
        let env = EventEnvelope::new(
            "event.1",
            "seed_lot.adjusted",
            "seedlot-outbox-1",
            InstanceId::parse("instance.seedlot.0").unwrap(),
            "abc",
            0,
        );
        let json = serde_json::to_string(&env).unwrap();
        assert!(!json.contains("global_sequence"));
        assert!(json.contains("position"));
    }
}
