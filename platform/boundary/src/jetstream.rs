//! Durable exchange adapter (NATS JetStream).
//!
//! JetStream is exchange infrastructure, not event authority. The cell owns
//! the outbox row and the produced event contract; this adapter only carries
//! acknowledged envelopes to the broker and reports the broker's sequence.
//!
//! Publication is idempotent by `event_id`: every publish sets the
//! `Nats-Msg-Id` header, so JetStream's deduplication window returns the same
//! sequence for a retried message instead of a second copy.

use bij_kernel::Denial;
use serde::{Deserialize, Serialize};

/// Broker receipt for one acknowledged publish.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishReceipt {
    pub seq: u64,
}

/// Publish boundary so the drainer can run against a fake in tests.
pub trait JetStreamPublisher: Send + Sync {
    /// Publish `payload` to `subject`, deduplicated by `message_id`. Returns
    /// the broker acknowledgment (sequence). Fails closed with `Denial`.
    fn publish(
        &self,
        subject: &str,
        message_id: &str,
        payload: Vec<u8>,
    ) -> impl std::future::Future<Output = Result<PublishReceipt, Denial>> + Send;
}

/// Live NATS JetStream publisher. Creates the stream on first connect so the
/// instance is self-provisioning for development and acceptance.
pub struct NatsJetStream {
    context: async_nats::jetstream::Context,
    prefix: String,
}

impl NatsJetStream {
    /// Connect, then create (or reuse) the stream covering `prefix.>`.
    pub async fn connect(url: &str, stream_name: &str, prefix: &str) -> Result<Self, Denial> {
        let client = async_nats::connect(url)
            .await
            .map_err(|_| Denial::Storage)?;
        let context = async_nats::jetstream::new(client);
        let config = async_nats::jetstream::stream::Config {
            name: stream_name.to_owned(),
            subjects: vec![format!("{prefix}.>")],
            storage: async_nats::jetstream::stream::StorageType::File,
            ..Default::default()
        };
        match context.get_stream(stream_name).await {
            Ok(_) => {}
            Err(_) => {
                context
                    .create_stream(config)
                    .await
                    .map_err(|_| Denial::Storage)?;
            }
        }
        Ok(Self {
            context,
            prefix: prefix.to_owned(),
        })
    }
}

impl JetStreamPublisher for NatsJetStream {
    async fn publish(
        &self,
        subject: &str,
        message_id: &str,
        payload: Vec<u8>,
    ) -> Result<PublishReceipt, Denial> {
        let message = async_nats::jetstream::message::PublishMessage::build()
            .payload(payload.into())
            .message_id(message_id);
        let full_subject = format!("{}.{}", self.prefix, subject);
        let ack = self
            .context
            .send_publish(full_subject, message)
            .await
            .map_err(|_| Denial::Storage)?
            .await
            .map_err(|_| Denial::Storage)?;
        Ok(PublishReceipt { seq: ack.sequence })
    }
}

/// One message on the wire: the transport envelope plus the cell-owned payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireEvent {
    pub envelope: bij_kernel::EventEnvelope,
    pub payload: serde_json::Value,
}
