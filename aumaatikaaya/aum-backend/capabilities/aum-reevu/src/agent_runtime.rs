#![allow(missing_docs)]
use async_trait::async_trait;
use aum_contracts::{ContractError, Result};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AgentId(pub String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeliveryReceipt {
    pub agent: AgentId,
    pub accepted: bool,
    pub queue_depth: usize,
}

#[async_trait]
pub trait AgentRuntime: Send + Sync {
    async fn spawn(&self, name: &str) -> Result<AgentId>;
    async fn send(&self, agent: &AgentId, message: &str) -> Result<DeliveryReceipt>;
    async fn receive(&self, agent: &AgentId) -> Result<Option<String>>;
    async fn list(&self) -> Result<Vec<AgentId>>;

    async fn broadcast(&self, message: &str) -> Result<Vec<DeliveryReceipt>>;
}

#[derive(Clone)]
pub struct InMemoryAgentRuntime {
    inboxes: Arc<Mutex<HashMap<String, Vec<String>>>>,
    agents: Arc<Mutex<Vec<String>>>,
    max_agents: usize,
    inbox_capacity: usize,
}

impl InMemoryAgentRuntime {
    pub fn new() -> Self {
        Self::with_limits(128, 1024)
    }

    pub fn with_limits(max_agents: usize, inbox_capacity: usize) -> Self {
        Self {
            inboxes: Arc::new(Mutex::new(HashMap::new())),
            agents: Arc::new(Mutex::new(Vec::new())),
            max_agents,
            inbox_capacity,
        }
    }
}

impl Default for InMemoryAgentRuntime {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl AgentRuntime for InMemoryAgentRuntime {
    async fn spawn(&self, name: &str) -> Result<AgentId> {
        if name.trim().is_empty() {
            return Err(ContractError::Invalid(
                "agent name must not be empty".into(),
            ));
        }
        let mut agents = self.agents.lock().unwrap();
        if agents.len() >= self.max_agents {
            return Err(ContractError::Conflict("agent limit reached".into()));
        }
        let id = AgentId(format!("{name}-{}", uuid::Uuid::now_v7()));
        agents.push(id.0.clone());
        self.inboxes
            .lock()
            .unwrap()
            .insert(id.0.clone(), Vec::new());
        Ok(id)
    }

    async fn send(&self, agent: &AgentId, message: &str) -> Result<DeliveryReceipt> {
        let mut inboxes = self.inboxes.lock().unwrap();
        let inbox = inboxes.get_mut(&agent.0).ok_or(ContractError::NotFound)?;
        if inbox.len() >= self.inbox_capacity {
            return Ok(DeliveryReceipt {
                agent: agent.clone(),
                accepted: false,
                queue_depth: inbox.len(),
            });
        }
        inbox.push(message.to_string());
        Ok(DeliveryReceipt {
            agent: agent.clone(),
            accepted: true,
            queue_depth: inbox.len(),
        })
    }

    async fn receive(&self, agent: &AgentId) -> Result<Option<String>> {
        let mut inboxes = self.inboxes.lock().unwrap();
        let inbox = inboxes.get_mut(&agent.0).ok_or(ContractError::NotFound)?;
        Ok(if inbox.is_empty() {
            None
        } else {
            Some(inbox.remove(0))
        })
    }

    async fn list(&self) -> Result<Vec<AgentId>> {
        Ok(self
            .agents
            .lock()
            .unwrap()
            .iter()
            .cloned()
            .map(AgentId)
            .collect())
    }

    async fn broadcast(&self, message: &str) -> Result<Vec<DeliveryReceipt>> {
        let agents = self.list().await?;
        let mut receipts = Vec::new();
        for agent in agents {
            receipts.push(self.send(&agent, message).await?);
        }
        Ok(receipts)
    }
}

#[cfg(test)]
mod agent_runtime_tests {
    use super::*;

    #[tokio::test]
    async fn spawns_sends_and_receives() {
        let runtime = InMemoryAgentRuntime::new();
        let agent = runtime.spawn("planner").await.unwrap();
        let receipt = runtime.send(&agent, "hello").await.unwrap();
        assert!(receipt.accepted);
        assert_eq!(runtime.receive(&agent).await.unwrap(), Some("hello".into()));
        assert_eq!(runtime.receive(&agent).await.unwrap(), None);
        assert_eq!(runtime.list().await.unwrap().len(), 1);
    }
}
