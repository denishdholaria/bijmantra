//! Durable outbox drainer for the seedlot cell.
//!
//! Reads committed outbox rows, publishes each as an acknowledged JetStream
//! message, and marks a row drained only after the broker acknowledgment.
//! Rows the cell contract does not accept (unsupported kind/schema, empty or
//! poison payload) are quarantined without blocking healthy rows.
//!
//! Publication retries are idempotent by `event_id` (Nats-Msg-Id dedup), so a
//! crash between broker ack and mark-drained cannot produce a duplicate domain
//! effect on the consumer side.
//!
//! Backlog: local writes keep committing while the broker is down, but once
//! undrained rows exceed `max_backlog` the drainer raises a shared gate that
//! makes the write path fail closed until the backlog drains.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bij_cell_seedlot::{
    OutboxDrain, OutboxRow, SEEDLOT_ADJUSTED_EVENT_KIND, SEEDLOT_OUTBOX_SCHEMA,
};
use bij_kernel::{Denial, EventEnvelope, InstanceId};
use sha2::{Digest, Sha256};

use crate::jetstream::{JetStreamPublisher, WireEvent};

#[derive(Debug, Clone)]
pub struct OutboxDrainerConfig {
    pub instance_id: InstanceId,
    pub batch_size: u64,
    pub max_backlog: u64,
}

/// Result of one drain pass.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DrainReport {
    pub published: u64,
    pub quarantined: u64,
}

pub struct OutboxDrainer<D, P> {
    store: D,
    publisher: P,
    config: OutboxDrainerConfig,
    backpressure: Arc<AtomicBool>,
}

impl<D: OutboxDrain, P: JetStreamPublisher> OutboxDrainer<D, P> {
    pub fn new(
        store: D,
        publisher: P,
        config: OutboxDrainerConfig,
        backpressure: Arc<AtomicBool>,
    ) -> Self {
        Self {
            store,
            publisher,
            config,
            backpressure,
        }
    }

    /// Shared fail-closed gate. The write path reads it; the drainer sets it
    /// when the backlog bound is exceeded.
    pub fn backpressure_gate(&self) -> Arc<AtomicBool> {
        self.backpressure.clone()
    }

    /// One drain pass. Fails closed with [`Denial::BacklogExceeded`] (and
    /// raises the gate) when undrained rows exceed `max_backlog`; otherwise
    /// clears the gate and publishes in bounded batches.
    pub async fn drain_once(&self) -> Result<DrainReport, Denial> {
        let backlog = self.store.undrained_count().await?;
        if backlog > self.config.max_backlog {
            self.backpressure.store(true, Ordering::SeqCst);
            return Err(Denial::BacklogExceeded);
        }
        self.backpressure.store(false, Ordering::SeqCst);

        let mut report = DrainReport::default();
        loop {
            let rows = self.store.undrained(self.config.batch_size).await?;
            if rows.is_empty() {
                break;
            }
            for row in rows {
                match build_wire(&self.config.instance_id, &row) {
                    Ok(wire) => {
                        let bytes = serde_json::to_vec(&wire).map_err(|_| Denial::Storage)?;
                        let message_id = wire.envelope.event_id.clone();
                        let subject = wire.envelope.kind.clone();
                        self.publisher.publish(&subject, &message_id, bytes).await?;
                        self.store.mark_drained(&[row.id]).await?;
                        report.published += 1;
                    }
                    Err(reason) => {
                        self.store.quarantine(row.id, &reason).await?;
                        report.quarantined += 1;
                    }
                }
            }
        }
        Ok(report)
    }
}

/// Build the transport envelope + payload for one outbox row, or return the
/// quarantine reason. `event_id` is derived deterministically from
/// `(instance, tenant, position + 1)` so a retried row always reuses the same
/// id and JetStream dedup cannot double-deliver it.
fn build_wire(instance: &InstanceId, row: &OutboxRow) -> Result<WireEvent, String> {
    if row.kind != SEEDLOT_ADJUSTED_EVENT_KIND {
        return Err(format!("unsupported kind: {}", row.kind));
    }
    if row.schema_version != SEEDLOT_OUTBOX_SCHEMA {
        return Err(format!(
            "unsupported schema_version: {}",
            row.schema_version
        ));
    }
    let empty = row
        .payload
        .as_object()
        .map(|object| object.is_empty())
        .unwrap_or(false);
    if row.payload.is_null() || empty {
        return Err("empty payload".into());
    }

    let payload_bytes = serde_json::to_vec(&row.payload).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    hasher.update(&payload_bytes);
    let digest: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();

    let event_id = format!("event.{}.{}.{}", instance, row.tenant_id, row.position + 1);
    Ok(WireEvent {
        envelope: EventEnvelope::new(
            event_id,
            row.kind.clone(),
            row.schema_version.clone(),
            instance.clone(),
            digest,
            row.position,
        ),
        payload: row.payload.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use std::sync::{Arc, Mutex};

    use bij_cell_seedlot::{MemoryOutboxDrain, PublicId};
    use bij_kernel::TenantId;

    use crate::jetstream::PublishReceipt;

    type PublishCall = (String, String, Vec<u8>);

    #[derive(Clone, Default)]
    struct FakePublisher {
        calls: Arc<Mutex<Vec<PublishCall>>>,
        fail: Arc<AtomicBool>,
    }

    impl FakePublisher {
        fn call_count(&self) -> usize {
            self.calls.lock().unwrap().len()
        }
    }

    impl JetStreamPublisher for FakePublisher {
        async fn publish(
            &self,
            subject: &str,
            message_id: &str,
            payload: Vec<u8>,
        ) -> Result<PublishReceipt, Denial> {
            if self.fail.load(Ordering::SeqCst) {
                return Err(Denial::Storage);
            }
            self.calls
                .lock()
                .unwrap()
                .push((subject.to_owned(), message_id.to_owned(), payload));
            Ok(PublishReceipt {
                seq: self.call_count() as u64,
            })
        }
    }

    fn healthy_row(position: u64) -> OutboxRow {
        OutboxRow {
            id: 0,
            tenant_id: TenantId::parse("tenant.00").unwrap(),
            public_id: PublicId::new_uuid7(),
            kind: SEEDLOT_ADJUSTED_EVENT_KIND.to_owned(),
            schema_version: SEEDLOT_OUTBOX_SCHEMA.to_owned(),
            position,
            payload: serde_json::json!({
                "public_id": PublicId::new_uuid7().as_uuid().to_string(),
                "tenant_id": "tenant.00",
                "lot_id": "lot.0001",
                "quantity_scaled": 100,
                "unit": "kg",
                "adjustment_type": "damaged",
                "actor_id": "actor.00",
                "reason": "broken bag",
            }),
        }
    }

    fn instance() -> InstanceId {
        InstanceId::parse("instance.seedlot.0").unwrap()
    }

    fn drainer() -> (
        OutboxDrainer<MemoryOutboxDrain, FakePublisher>,
        Arc<AtomicBool>,
    ) {
        let gate = Arc::new(AtomicBool::new(false));
        let drainer = OutboxDrainer::new(
            MemoryOutboxDrain::default(),
            FakePublisher::default(),
            OutboxDrainerConfig {
                instance_id: instance(),
                batch_size: 100,
                max_backlog: 10,
            },
            gate.clone(),
        );
        (drainer, gate)
    }

    #[tokio::test]
    async fn happy_path_publishes_and_marks_drained() {
        let (drainer, gate) = drainer();
        drainer.store.push(healthy_row(0));
        drainer.store.push(healthy_row(1));

        let report = drainer.drain_once().await.unwrap();
        assert_eq!(
            report,
            DrainReport {
                published: 2,
                quarantined: 0
            }
        );
        assert_eq!(drainer.store.undrained_count().await.unwrap(), 0);
        assert!(!gate.load(Ordering::SeqCst));

        let calls = drainer.publisher.calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].0, SEEDLOT_ADJUSTED_EVENT_KIND);
        assert_eq!(calls[0].1, "event.instance.seedlot.0.tenant.00.1");
        assert_eq!(calls[1].1, "event.instance.seedlot.0.tenant.00.2");
        let wire: WireEvent = serde_json::from_slice(&calls[0].2).unwrap();
        assert_eq!(wire.envelope.position, 0);
        assert_eq!(wire.envelope.source_instance, instance());
        assert_eq!(wire.envelope.kind, SEEDLOT_ADJUSTED_EVENT_KIND);
        assert_eq!(wire.payload["quantity_scaled"], 100);
    }

    #[tokio::test]
    async fn unsupported_and_empty_rows_are_quarantined_not_published() {
        let (drainer, _gate) = drainer();
        drainer.store.push(OutboxRow {
            kind: "someone.else.event".to_owned(),
            ..healthy_row(0)
        });
        drainer.store.push(OutboxRow {
            schema_version: "wrong-schema".to_owned(),
            ..healthy_row(1)
        });
        drainer.store.push(OutboxRow {
            payload: serde_json::Value::Null,
            ..healthy_row(2)
        });
        drainer.store.push(OutboxRow {
            payload: serde_json::json!({}),
            ..healthy_row(3)
        });
        drainer.store.push(healthy_row(4));

        let report = drainer.drain_once().await.unwrap();
        assert_eq!(
            report,
            DrainReport {
                published: 1,
                quarantined: 4,
            }
        );
        assert_eq!(drainer.store.undrained_count().await.unwrap(), 0);
        assert_eq!(drainer.publisher.call_count(), 1);
    }

    #[tokio::test]
    async fn publish_failure_leaves_rows_undrained() {
        let (drainer, _gate) = drainer();
        drainer.store.push(healthy_row(0));
        drainer.publisher.fail.store(true, Ordering::SeqCst);

        let err = drainer.drain_once().await.unwrap_err();
        assert_eq!(err, Denial::Storage);
        assert_eq!(drainer.store.undrained_count().await.unwrap(), 1);
        assert_eq!(drainer.publisher.call_count(), 0);
    }

    #[tokio::test]
    async fn retry_after_failure_reuses_same_event_id() {
        let (drainer, _gate) = drainer();
        drainer.store.push(healthy_row(0));

        drainer.publisher.fail.store(true, Ordering::SeqCst);
        drainer.drain_once().await.unwrap_err();

        drainer.publisher.fail.store(false, Ordering::SeqCst);
        drainer.drain_once().await.unwrap();

        let calls = drainer.publisher.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].1, "event.instance.seedlot.0.tenant.00.1");
    }

    #[tokio::test]
    async fn backlog_sets_fail_closed_gate_and_recovers() {
        let (drainer, gate) = drainer();
        for position in 0..12 {
            drainer.store.push(healthy_row(position));
        }

        let err = drainer.drain_once().await.unwrap_err();
        assert_eq!(err, Denial::BacklogExceeded);
        assert!(gate.load(Ordering::SeqCst));
        assert_eq!(drainer.publisher.call_count(), 0);

        for _ in 0..3 {
            let drained = drainer.store.undrained(1).await.unwrap();
            drainer.store.mark_drained(&[drained[0].id]).await.unwrap();
        }
        drainer.drain_once().await.unwrap();
        assert!(!gate.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn batches_respect_bound_and_continue() {
        let (_drainer, _gate) = drainer();
        let small = OutboxDrainer::new(
            MemoryOutboxDrain::default(),
            FakePublisher::default(),
            OutboxDrainerConfig {
                instance_id: instance(),
                batch_size: 2,
                max_backlog: 100,
            },
            Arc::new(AtomicBool::new(false)),
        );
        for position in 0..5 {
            small.store.push(healthy_row(position));
        }
        let report = small.drain_once().await.unwrap();
        assert_eq!(report.published, 5);
        assert_eq!(small.store.undrained_count().await.unwrap(), 0);
    }

    #[test]
    fn event_id_is_deterministic_and_collision_safe_across_tenants() {
        let a = OutboxRow {
            tenant_id: TenantId::parse("tenant.00").unwrap(),
            position: 0,
            ..healthy_row(0)
        };
        let b = OutboxRow {
            tenant_id: TenantId::parse("tenant.01").unwrap(),
            position: 0,
            ..healthy_row(0)
        };
        let wire_a = build_wire(&instance(), &a).unwrap();
        let wire_b = build_wire(&instance(), &b).unwrap();
        assert_ne!(wire_a.envelope.event_id, wire_b.envelope.event_id);
        assert_eq!(
            wire_a.envelope.event_id,
            "event.instance.seedlot.0.tenant.00.1"
        );
        assert_ne!(wire_a.envelope.payload_digest, "");
    }
}
