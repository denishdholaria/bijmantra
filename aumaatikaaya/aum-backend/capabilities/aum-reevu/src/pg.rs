use crate::private::{Owner, database_error};
/// Install owner policies after all REEVU tables have been created.
pub async fn migrate_private_storage(pool: &PgPool) -> Result<()> {
    sqlx::raw_sql(include_str!("../migrations/002_private_agent_data.sql"))
        .execute(pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
    Ok(())
}

use async_trait::async_trait;
use aum_contracts::{
    ContractError, Conversation, ConversationStore, Message, MessageStore, RegisterConversation,
    RegisterMessage, Result,
};
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed store.
pub struct PgConversationStore {
    owner: Option<Owner>,
    pool: PgPool,
}
impl PgConversationStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool, owner: None }
    }
    pub(crate) fn owned(mut self, owner: &Owner) -> Self {
        self.owner = Some(owner.clone());
        self
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        let sql = r#"CREATE TABLE IF NOT EXISTS conversations (id UUID PRIMARY KEY, title TEXT);
CREATE TABLE IF NOT EXISTS messages (id UUID PRIMARY KEY, conversation_id UUID NOT NULL, role TEXT NOT NULL, content TEXT NOT NULL);"#;
        sqlx::raw_sql(sql)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl ConversationStore for PgConversationStore {
    async fn create(&self, input: RegisterConversation) -> Result<Conversation> {
        let id = Uuid::now_v7();
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "conversations")
            .await?;
        sqlx::query("INSERT INTO conversations (id, title) VALUES ($1, $2)")
            .bind(id)
            .bind(&input.title)
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit().await.map_err(database_error)?;
        Ok(Conversation {
            id,
            title: input.title,
        })
    }
    async fn get(&self, id: Uuid) -> Result<Conversation> {
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "conversations")
            .await?;
        let row: Option<(Uuid, Option<String>)> =
            sqlx::query_as("SELECT id, title FROM conversations WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit().await.map_err(database_error)?;
        match row {
            Some((id, title)) => Ok(Conversation { id, title }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Conversation>> {
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "conversations")
            .await?;
        let rows: Vec<(Uuid, Option<String>)> =
            sqlx::query_as("SELECT id, title FROM conversations")
                .fetch_all(&mut *tx)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit().await.map_err(database_error)?;
        Ok(rows
            .into_iter()
            .map(|(id, title)| Conversation { id, title })
            .collect())
    }

    async fn update(&self, id: Uuid, input: RegisterConversation) -> Result<Conversation> {
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "conversations")
            .await?;
        let res = sqlx::query("UPDATE conversations SET title = $2 WHERE id = $1")
            .bind(id)
            .bind(&input.title)
            .execute(&mut *tx)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit().await.map_err(database_error)?;
        if res.rows_affected() == 0 {
            return Err(ContractError::NotFound);
        }
        Ok(Conversation {
            id,
            title: input.title,
        })
    }
}

/// PostgreSQL-backed store.
pub struct PgMessageStore {
    owner: Option<Owner>,
    pool: PgPool,
}
impl PgMessageStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool, owner: None }
    }
    pub(crate) fn owned(mut self, owner: &Owner) -> Self {
        self.owner = Some(owner.clone());
        self
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        let sql = r#"CREATE TABLE IF NOT EXISTS conversation_read_state (conversation_id UUID PRIMARY KEY, last_read_message_id UUID);"#;
        sqlx::raw_sql(sql)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl MessageStore for PgMessageStore {
    async fn append(&self, input: RegisterMessage) -> Result<Message> {
        let id = Uuid::now_v7();
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "messages")
            .await?;
        sqlx::query(
            "INSERT INTO messages (id, conversation_id, role, content) VALUES ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(input.conversation_id)
        .bind(&input.role)
        .bind(&input.content)
        .execute(&mut *tx)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit().await.map_err(database_error)?;
        Ok(Message {
            id,
            conversation_id: input.conversation_id,
            role: input.role,
            content: input.content,
        })
    }
    async fn list(&self, conversation_id: Uuid) -> Result<Vec<Message>> {
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "messages")
            .await?;
        let rows: Vec<(Uuid, Uuid, String, String)> = sqlx::query_as(
            "SELECT id, conversation_id, role, content FROM messages WHERE conversation_id = $1",
        )
        .bind(conversation_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit().await.map_err(database_error)?;
        Ok(rows
            .into_iter()
            .map(|(id, conversation_id, role, content)| Message {
                id,
                conversation_id,
                role,
                content,
            })
            .collect())
    }

    async fn list_page(
        &self,
        conversation_id: Uuid,
        cursor: Option<Uuid>,
        limit: usize,
    ) -> Result<Vec<Message>> {
        let limit = if limit == 0 { 100 } else { limit as i64 };
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "messages")
            .await?;
        let rows: Vec<(Uuid, Uuid, String, String)> = if let Some(cursor) = cursor {
            sqlx::query_as("SELECT id, conversation_id, role, content FROM messages WHERE conversation_id = $1 AND id > $2 ORDER BY id LIMIT $3")
                .bind(conversation_id).bind(cursor).bind(limit).fetch_all(&mut *tx).await
        } else {
            sqlx::query_as("SELECT id, conversation_id, role, content FROM messages WHERE conversation_id = $1 ORDER BY id LIMIT $2")
                .bind(conversation_id).bind(limit).fetch_all(&mut *tx).await
        }.map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit().await.map_err(database_error)?;
        Ok(rows
            .into_iter()
            .map(|(id, conversation_id, role, content)| Message {
                id,
                conversation_id,
                role,
                content,
            })
            .collect())
    }

    async fn read_state(&self, conversation_id: Uuid) -> Result<aum_contracts::MessageReadState> {
        let messages = self.list(conversation_id).await?;
        let mut sorted = messages.clone();
        sorted.sort_by_key(|m| m.id);
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "conversation_read_state")
            .await?;
        let last_read: Option<Uuid> = sqlx::query_scalar(
            "SELECT last_read_message_id FROM conversation_read_state WHERE conversation_id = $1",
        )
        .bind(conversation_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?
        .flatten();
        tx.commit().await.map_err(database_error)?;
        let first_unread = sorted.iter().find(|m| Some(m.id) > last_read).map(|m| m.id);
        let unread_count = sorted.iter().filter(|m| Some(m.id) > last_read).count();
        Ok(aum_contracts::MessageReadState {
            conversation_id,
            last_read_message_id: last_read,
            first_unread_message_id: first_unread,
            unread_count,
        })
    }

    async fn mark_read(&self, conversation_id: Uuid) -> Result<aum_contracts::MessageReadState> {
        let messages = self.list(conversation_id).await?;
        let last = messages.iter().map(|m| m.id).max();
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "conversation_read_state")
            .await?;
        sqlx::query("INSERT INTO conversation_read_state (conversation_id, last_read_message_id) VALUES ($1, $2) ON CONFLICT (conversation_id) DO UPDATE SET last_read_message_id = EXCLUDED.last_read_message_id")
            .bind(conversation_id).bind(last).execute(&mut *tx).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit().await.map_err(database_error)?;
        self.read_state(conversation_id).await
    }

    async fn mark_unread(&self, conversation_id: Uuid) -> Result<aum_contracts::MessageReadState> {
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "conversation_read_state")
            .await?;
        sqlx::query("INSERT INTO conversation_read_state (conversation_id, last_read_message_id) VALUES ($1, NULL) ON CONFLICT (conversation_id) DO UPDATE SET last_read_message_id = NULL")
            .bind(conversation_id).execute(&mut *tx).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        tx.commit().await.map_err(database_error)?;
        self.read_state(conversation_id).await
    }
}

/// PostgreSQL-backed store.
pub struct PgCaseFileStore {
    owner: Option<Owner>,
    pool: sqlx::PgPool,
}
impl PgCaseFileStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool, owner: None }
    }
    pub(crate) fn owned(mut self, owner: &Owner) -> Self {
        self.owner = Some(owner.clone());
        self
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> crate::Result<()> {
        let sql = r#"CREATE TABLE IF NOT EXISTS case_files (id UUID PRIMARY KEY, title TEXT NOT NULL, conversation_id UUID);"#;
        sqlx::query(sql)
            .execute(&self.pool)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait::async_trait]
impl crate::CaseFileStore for PgCaseFileStore {
    async fn create(&self, input: crate::RegisterCaseFile) -> crate::Result<crate::CaseFile> {
        if input.title.trim().is_empty() {
            return Err(crate::ContractError::Invalid("title required".into()));
        }
        let id = uuid::Uuid::now_v7();
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "case_files")
            .await?;
        sqlx::query("INSERT INTO case_files (id, title, conversation_id) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(&input.title)
            .bind(input.conversation_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit().await.map_err(database_error)?;
        Ok(crate::CaseFile {
            id,
            title: input.title,
            conversation_id: input.conversation_id,
        })
    }
    async fn get(&self, id: uuid::Uuid) -> crate::Result<crate::CaseFile> {
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "case_files")
            .await?;
        let row: Option<(uuid::Uuid, String, Option<uuid::Uuid>)> =
            sqlx::query_as("SELECT id, title, conversation_id FROM case_files WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit().await.map_err(database_error)?;
        match row {
            Some((id, title, conversation_id)) => Ok(crate::CaseFile {
                id,
                title,
                conversation_id,
            }),
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::CaseFile>> {
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "case_files")
            .await?;
        let rows: Vec<(uuid::Uuid, String, Option<uuid::Uuid>)> =
            sqlx::query_as("SELECT id, title, conversation_id FROM case_files")
                .fetch_all(&mut *tx)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit().await.map_err(database_error)?;
        Ok(rows
            .into_iter()
            .map(|(id, title, conversation_id)| crate::CaseFile {
                id,
                title,
                conversation_id,
            })
            .collect())
    }
}

/// PostgreSQL-backed store.
pub struct PgRunEventStore {
    owner: Option<Owner>,
    pool: sqlx::PgPool,
}
impl PgRunEventStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool, owner: None }
    }
    pub(crate) fn owned(mut self, owner: &Owner) -> Self {
        self.owner = Some(owner.clone());
        self
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> crate::Result<()> {
        let sql = r#"CREATE TABLE IF NOT EXISTS run_events (id UUID PRIMARY KEY, case_id UUID, event_type TEXT NOT NULL, payload TEXT);"#;
        sqlx::query(sql)
            .execute(&self.pool)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait::async_trait]
impl crate::RunEventStore for PgRunEventStore {
    async fn append(&self, input: crate::RegisterRunEvent) -> crate::Result<crate::RunEvent> {
        if input.event_type.trim().is_empty() {
            return Err(crate::ContractError::Invalid("event_type required".into()));
        }
        let id = uuid::Uuid::now_v7();
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "run_events")
            .await?;
        sqlx::query(
            "INSERT INTO run_events (id, case_id, event_type, payload) VALUES ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(input.case_id)
        .bind(&input.event_type)
        .bind(&input.payload)
        .execute(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit().await.map_err(database_error)?;
        Ok(crate::RunEvent {
            id,
            case_id: input.case_id,
            event_type: input.event_type,
            payload: input.payload,
        })
    }
    async fn list(&self, case_id: Option<uuid::Uuid>) -> crate::Result<Vec<crate::RunEvent>> {
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "run_events")
            .await?;
        let rows: Vec<(uuid::Uuid, Option<uuid::Uuid>, String, Option<String>)> =
            if let Some(cid) = case_id {
                sqlx::query_as(
                    "SELECT id, case_id, event_type, payload FROM run_events WHERE case_id = $1",
                )
                .bind(cid)
                .fetch_all(&mut *tx)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?
            } else {
                sqlx::query_as("SELECT id, case_id, event_type, payload FROM run_events")
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(|e| crate::ContractError::Internal(e.to_string()))?
            };
        tx.commit().await.map_err(database_error)?;
        Ok(rows
            .into_iter()
            .map(|(id, case_id, event_type, payload)| crate::RunEvent {
                id,
                case_id,
                event_type,
                payload,
            })
            .collect())
    }

    async fn list_page(
        &self,
        case_id: Option<uuid::Uuid>,
        cursor: Option<uuid::Uuid>,
        limit: usize,
    ) -> crate::Result<Vec<crate::RunEvent>> {
        let limit = if limit == 0 { 100 } else { limit as i64 };
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "run_events")
            .await?;
        let rows: Vec<(uuid::Uuid, Option<uuid::Uuid>, String, Option<String>)> = if let Some(cid) = case_id {
            if let Some(cursor) = cursor {
                sqlx::query_as("SELECT id, case_id, event_type, payload FROM run_events WHERE case_id = $1 AND id > $2 ORDER BY id LIMIT $3")
                    .bind(cid).bind(cursor).bind(limit).fetch_all(&mut *tx).await
            } else {
                sqlx::query_as("SELECT id, case_id, event_type, payload FROM run_events WHERE case_id = $1 ORDER BY id LIMIT $2")
                    .bind(cid).bind(limit).fetch_all(&mut *tx).await
            }
        } else if let Some(cursor) = cursor {
            sqlx::query_as("SELECT id, case_id, event_type, payload FROM run_events WHERE id > $1 ORDER BY id LIMIT $2")
                .bind(cursor).bind(limit).fetch_all(&mut *tx).await
        } else {
            sqlx::query_as("SELECT id, case_id, event_type, payload FROM run_events ORDER BY id LIMIT $1")
                .bind(limit).fetch_all(&mut *tx).await
        }.map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit().await.map_err(database_error)?;
        Ok(rows
            .into_iter()
            .map(|(id, case_id, event_type, payload)| crate::RunEvent {
                id,
                case_id,
                event_type,
                payload,
            })
            .collect())
    }
}

/// PostgreSQL-backed store.
pub struct PgTodoStore {
    owner: Option<Owner>,
    pool: sqlx::PgPool,
}
impl PgTodoStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool, owner: None }
    }
    pub(crate) fn owned(mut self, owner: &Owner) -> Self {
        self.owner = Some(owner.clone());
        self
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> crate::Result<()> {
        let sql = r#"CREATE TABLE IF NOT EXISTS todos (id UUID PRIMARY KEY, title TEXT NOT NULL, status TEXT NOT NULL, requires_approval BOOLEAN NOT NULL DEFAULT FALSE);"#;
        sqlx::query(sql)
            .execute(&self.pool)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait::async_trait]
impl crate::todos::TodoStore for PgTodoStore {
    async fn register(
        &self,
        input: crate::todos::RegisterTodo,
    ) -> crate::Result<crate::todos::Todo> {
        let id = uuid::Uuid::now_v7();
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "todos")
            .await?;
        sqlx::query(
            "INSERT INTO todos (id, title, status, requires_approval) VALUES ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(&input.title)
        .bind("Pending")
        .bind(bool::from(input.requires_approval))
        .execute(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit().await.map_err(database_error)?;
        Ok(crate::todos::Todo {
            id,
            title: input.title,
            status: crate::todos::TodoStatus::Pending,
            requires_approval: input.requires_approval,
        })
    }
    async fn get(&self, id: uuid::Uuid) -> crate::Result<crate::todos::Todo> {
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "todos")
            .await?;
        let row: Option<(uuid::Uuid, String, String, bool)> =
            sqlx::query_as("SELECT id, title, status, requires_approval FROM todos WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit().await.map_err(database_error)?;
        match row {
            Some((id, title, status, requires_approval)) => Ok(crate::todos::Todo {
                id,
                title,
                status: parse_status(&status),
                requires_approval: crate::todos::ApprovalRequirement::from(requires_approval),
            }),
            None => Err(crate::ContractError::NotFound),
        }
    }
    async fn list(&self) -> crate::Result<Vec<crate::todos::Todo>> {
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "todos")
            .await?;
        let rows: Vec<(uuid::Uuid, String, String, bool)> =
            sqlx::query_as("SELECT id, title, status, requires_approval FROM todos")
                .fetch_all(&mut *tx)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit().await.map_err(database_error)?;
        Ok(rows
            .into_iter()
            .map(
                |(id, title, status, requires_approval)| crate::todos::Todo {
                    id,
                    title,
                    status: parse_status(&status),
                    requires_approval: crate::todos::ApprovalRequirement::from(requires_approval),
                },
            )
            .collect())
    }
    async fn start(&self, id: uuid::Uuid) -> crate::Result<bool> {
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "todos")
            .await?;
        let res = sqlx::query(
            "UPDATE todos SET status = 'InProgress' WHERE id = $1 AND status = 'Pending'",
        )
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit().await.map_err(database_error)?;
        Ok(res.rows_affected() > 0)
    }
    async fn approve(&self, id: uuid::Uuid) -> crate::Result<bool> {
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "todos")
            .await?;
        let res = sqlx::query(
            "UPDATE todos SET status = 'InProgress' WHERE id = $1 AND status = 'AwaitingApproval'",
        )
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit().await.map_err(database_error)?;
        Ok(res.rows_affected() > 0)
    }
    async fn complete(&self, id: uuid::Uuid) -> crate::Result<bool> {
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "todos")
            .await?;
        let res =
            sqlx::query("UPDATE todos SET status = 'Done' WHERE id = $1 AND status = 'InProgress'")
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit().await.map_err(database_error)?;
        Ok(res.rows_affected() > 0)
    }
}

fn parse_status(s: &str) -> crate::todos::TodoStatus {
    match s {
        "InProgress" => crate::todos::TodoStatus::InProgress,
        "AwaitingApproval" => crate::todos::TodoStatus::AwaitingApproval,
        "Done" => crate::todos::TodoStatus::Done,
        "Rejected" => crate::todos::TodoStatus::Rejected,
        _ => crate::todos::TodoStatus::Pending,
    }
}

/// PostgreSQL-backed store.
pub struct PgFeedbackStore {
    owner: Option<Owner>,
    pool: sqlx::PgPool,
}
impl PgFeedbackStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool, owner: None }
    }
    pub(crate) fn owned(mut self, owner: &Owner) -> Self {
        self.owner = Some(owner.clone());
        self
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> crate::Result<()> {
        let sql = r#"CREATE TABLE IF NOT EXISTS reevu_feedback (id UUID PRIMARY KEY, message TEXT NOT NULL, rating INTEGER NOT NULL, comment TEXT);"#;
        sqlx::query(sql)
            .execute(&self.pool)
            .await
            .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait::async_trait]
impl crate::feedback::FeedbackStore for PgFeedbackStore {
    async fn submit(
        &self,
        input: crate::feedback::RegisterFeedback,
    ) -> crate::Result<crate::feedback::FeedbackEntry> {
        if input.rating < 1 || input.rating > 5 {
            return Err(crate::ContractError::Invalid(
                "rating must be between 1 and 5".into(),
            ));
        }
        let entry = crate::feedback::FeedbackEntry {
            id: uuid::Uuid::now_v7(),
            message: input.message,
            rating: input.rating,
            comment: input.comment,
        };
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "reevu_feedback")
            .await?;
        sqlx::query(
            "INSERT INTO reevu_feedback (id, message, rating, comment) VALUES ($1, $2, $3, $4)",
        )
        .bind(entry.id)
        .bind(&entry.message)
        .bind(entry.rating)
        .bind(&entry.comment)
        .execute(&mut *tx)
        .await
        .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit().await.map_err(database_error)?;
        Ok(entry)
    }
    async fn list(&self) -> crate::Result<Vec<crate::feedback::FeedbackEntry>> {
        let mut tx = self
            .owner
            .as_ref()
            .ok_or(ContractError::NotFound)?
            .transaction(&self.pool, "reevu_feedback")
            .await?;
        let rows: Vec<(uuid::Uuid, String, i32, Option<String>)> =
            sqlx::query_as("SELECT id, message, rating, comment FROM reevu_feedback")
                .fetch_all(&mut *tx)
                .await
                .map_err(|e| crate::ContractError::Internal(e.to_string()))?;
        tx.commit().await.map_err(database_error)?;
        Ok(rows
            .into_iter()
            .map(
                |(id, message, rating, comment)| crate::feedback::FeedbackEntry {
                    id,
                    message,
                    rating,
                    comment,
                },
            )
            .collect())
    }
}
