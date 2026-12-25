#![allow(missing_docs)]
//! Lightweight task list with approval gates, adapted from Claude Code's
//! TodoManager. Used to track REEVU breeding-analysis steps.

use async_trait::async_trait;
use aum_contracts::{ContractError, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[non_exhaustive]
pub enum TodoStatus {
    Pending,
    InProgress,
    AwaitingApproval,
    Done,
    Rejected,
}

/// Whether a todo requires approval before completion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(from = "bool", into = "bool")]
#[non_exhaustive]
pub enum ApprovalRequirement {
    Required,
    #[default]
    NotRequired,
}

impl From<bool> for ApprovalRequirement {
    fn from(value: bool) -> Self {
        if value {
            ApprovalRequirement::Required
        } else {
            ApprovalRequirement::NotRequired
        }
    }
}

impl From<ApprovalRequirement> for bool {
    fn from(value: ApprovalRequirement) -> Self {
        matches!(value, ApprovalRequirement::Required)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Todo {
    pub id: uuid::Uuid,
    pub title: String,
    pub status: TodoStatus,
    pub requires_approval: ApprovalRequirement,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct RegisterTodo {
    pub title: String,
    #[serde(default)]
    pub requires_approval: ApprovalRequirement,
}

#[async_trait]
pub trait TodoStore: Send + Sync {
    async fn register(&self, input: RegisterTodo) -> Result<Todo>;
    async fn get(&self, id: uuid::Uuid) -> Result<Todo>;
    async fn list(&self) -> Result<Vec<Todo>>;
    async fn start(&self, id: uuid::Uuid) -> Result<bool>;
    async fn approve(&self, id: uuid::Uuid) -> Result<bool>;
    async fn complete(&self, id: uuid::Uuid) -> Result<bool>;
}

#[derive()]
pub struct TodoManager {
    todos: std::sync::Mutex<Vec<Todo>>,
}

impl Default for TodoManager {
    fn default() -> Self {
        Self {
            todos: std::sync::Mutex::new(Vec::new()),
        }
    }
}
impl TodoManager {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn add(
        &self,
        title: impl Into<String>,
        requires_approval: ApprovalRequirement,
    ) -> uuid::Uuid {
        let t = Todo {
            id: uuid::Uuid::now_v7(),
            title: title.into(),
            status: TodoStatus::Pending,
            requires_approval,
        };
        let id = t.id;
        self.todos.lock().unwrap().push(t);
        id
    }
    pub fn start(&self, id: uuid::Uuid) -> bool {
        if let Some(t) = self.todos.lock().unwrap().iter_mut().find(|t| t.id == id)
            && t.status == TodoStatus::Pending
        {
            t.status = TodoStatus::InProgress;
            return true;
        }
        false
    }
    pub fn request_approval(&self, id: uuid::Uuid) -> bool {
        if let Some(t) = self.todos.lock().unwrap().iter_mut().find(|t| t.id == id)
            && t.requires_approval == ApprovalRequirement::Required
            && t.status == TodoStatus::InProgress
        {
            t.status = TodoStatus::AwaitingApproval;
            return true;
        }
        false
    }
    pub fn approve(&self, id: uuid::Uuid) -> bool {
        if let Some(t) = self.todos.lock().unwrap().iter_mut().find(|t| t.id == id)
            && t.status == TodoStatus::AwaitingApproval
        {
            t.status = TodoStatus::InProgress;
            return true;
        }
        false
    }
    pub fn reject(&self, id: uuid::Uuid) -> bool {
        if let Some(t) = self.todos.lock().unwrap().iter_mut().find(|t| t.id == id)
            && t.status == TodoStatus::AwaitingApproval
        {
            t.status = TodoStatus::Rejected;
            return true;
        }
        false
    }
    pub fn complete(&self, id: uuid::Uuid) -> bool {
        if let Some(t) = self.todos.lock().unwrap().iter_mut().find(|t| t.id == id)
            && t.status == TodoStatus::InProgress
        {
            t.status = TodoStatus::Done;
            return true;
        }
        false
    }
    pub fn list(&self) -> Vec<Todo> {
        self.todos.lock().unwrap().clone()
    }
    pub fn all_done(&self) -> bool {
        let g = self.todos.lock().unwrap();
        !g.is_empty() && g.iter().all(|t| t.status == TodoStatus::Done)
    }
    pub fn has_pending_approval(&self) -> bool {
        self.todos
            .lock()
            .unwrap()
            .iter()
            .any(|t| t.status == TodoStatus::AwaitingApproval)
    }
}

#[async_trait]
impl TodoStore for TodoManager {
    async fn register(&self, input: RegisterTodo) -> Result<Todo> {
        let id = self.add(input.title, input.requires_approval);
        self.get(id).await
    }
    async fn get(&self, id: uuid::Uuid) -> Result<Todo> {
        self.todos
            .lock()
            .unwrap()
            .iter()
            .find(|t| t.id == id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    async fn list(&self) -> Result<Vec<Todo>> {
        Ok(self.todos.lock().unwrap().clone())
    }
    async fn start(&self, id: uuid::Uuid) -> Result<bool> {
        Ok(TodoManager::start(self, id))
    }
    async fn approve(&self, id: uuid::Uuid) -> Result<bool> {
        Ok(TodoManager::approve(self, id))
    }
    async fn complete(&self, id: uuid::Uuid) -> Result<bool> {
        Ok(TodoManager::complete(self, id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn basic_flow() {
        let m = TodoManager::new();
        let id = m.add("gather phenotype", ApprovalRequirement::Required);
        assert!(m.start(id));
        assert!(m.request_approval(id));
        assert!(m.has_pending_approval());
        assert!(m.approve(id));
        assert!(m.complete(id));
        assert!(m.all_done());
    }
    #[test]
    fn reject_blocks() {
        let m = TodoManager::new();
        let id = m.add("risky step", ApprovalRequirement::Required);
        m.start(id);
        m.request_approval(id);
        assert!(m.reject(id));
        assert!(!m.all_done());
    }
}
