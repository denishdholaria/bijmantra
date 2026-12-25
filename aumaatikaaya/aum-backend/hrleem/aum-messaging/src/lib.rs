//! Messaging capability: outbox stub.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]

/// Re-exports of messaging domain contracts.
pub mod interface;

/// An outbox message awaiting delivery.
pub struct OutboxMessage {
    /// Message topic.
    pub topic: String,
    /// Message payload.
    pub payload: String,
}

/// Enqueue a new outbox message.
pub fn enqueue(topic: &str, payload: &str) -> OutboxMessage {
    OutboxMessage {
        topic: topic.to_string(),
        payload: payload.to_string(),
    }
}
