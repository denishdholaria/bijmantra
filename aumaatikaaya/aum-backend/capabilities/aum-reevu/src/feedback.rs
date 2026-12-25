#![allow(missing_docs)]
use async_trait::async_trait;
use aum_contracts::{ContractError, Result};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FeedbackEntry {
    pub id: Uuid,
    pub message: String,
    pub rating: i32,
    pub comment: Option<String>,
}

#[derive(Deserialize)]
pub struct RegisterFeedback {
    pub message: String,
    pub rating: i32,
    pub comment: Option<String>,
}

#[async_trait]
pub trait FeedbackStore: Send + Sync {
    async fn submit(&self, input: RegisterFeedback) -> Result<FeedbackEntry>;
    async fn list(&self) -> Result<Vec<FeedbackEntry>>;
}

#[derive(Clone, Default)]
pub struct InMemoryFeedbackStore {
    inner: Arc<Mutex<Vec<FeedbackEntry>>>,
}

impl InMemoryFeedbackStore {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl FeedbackStore for InMemoryFeedbackStore {
    async fn submit(&self, input: RegisterFeedback) -> Result<FeedbackEntry> {
        if input.rating < 1 || input.rating > 5 {
            return Err(ContractError::Invalid(
                "rating must be between 1 and 5".into(),
            ));
        }
        let entry = FeedbackEntry {
            id: Uuid::now_v7(),
            message: input.message,
            rating: input.rating,
            comment: input.comment,
        };
        self.inner.lock().unwrap().push(entry.clone());
        Ok(entry)
    }

    async fn list(&self) -> Result<Vec<FeedbackEntry>> {
        Ok(self.inner.lock().unwrap().clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn submits_and_lists_feedback() {
        let store = InMemoryFeedbackStore::new();
        let entry = store
            .submit(RegisterFeedback {
                message: "hi".into(),
                rating: 5,
                comment: None,
            })
            .await
            .unwrap();
        assert_eq!(store.list().await.unwrap().len(), 1);
        assert_eq!(entry.rating, 5);
    }
}
