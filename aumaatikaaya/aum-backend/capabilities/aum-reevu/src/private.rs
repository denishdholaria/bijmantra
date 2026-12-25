//! Separate private chat state from application records and server tool receipts.
use crate::*;
use aum_gateway::AuthenticatedUser;
use axum::{
    extract::{Request, State},
    http::StatusCode,
    middleware::Next,
    response::Response,
};
use sqlx::{PgPool, Postgres, Transaction};
use std::collections::HashMap;
use std::sync::Mutex;
use uuid::Uuid;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) struct Owner {
    pub tenant: Uuid,
    pub actor: String,
}

impl Owner {
    pub fn from_user(user: &AuthenticatedUser) -> Option<Self> {
        let tenant = user.tenant_id.filter(|id| !id.is_nil())?;
        if user.issuer.trim().is_empty() || user.subject.trim().is_empty() {
            return None;
        }
        Some(Self {
            tenant,
            actor: serde_json::json!([user.issuer, user.subject]).to_string(),
        })
    }

    pub async fn transaction(
        &self,
        pool: &PgPool,
        table: &str,
    ) -> Result<Transaction<'static, Postgres>> {
        let mut tx = pool.begin().await.map_err(database_error)?;
        let active: bool = sqlx::query_scalar(
            "SELECT row_security_active($3::text::regclass) FROM
             (SELECT set_config('app.current_tenant',$1,true),set_config('app.reevu_actor',$2,true)) AS scope"
        ).bind(self.tenant.to_string()).bind(&self.actor).bind(table)
            .fetch_one(&mut *tx).await.map_err(database_error)?;
        if !active {
            return Err(ContractError::Invalid(
                "REEVU requires a restricted role and active RLS".into(),
            ));
        }
        Ok(tx)
    }
}

pub(crate) fn database_error(_: sqlx::Error) -> ContractError {
    ContractError::Internal("REEVU private storage unavailable".into())
}

#[derive(Clone)]
pub(crate) struct PrivateStores {
    pub conversations: Arc<dyn ConversationStore>,
    pub messages: Arc<dyn MessageStore>,
    pub case_files: Arc<dyn CaseFileStore>,
    pub run_events: Arc<dyn RunEventStore>,
    pub todos: Arc<dyn todos::TodoStore>,
    pub feedback: Arc<dyn feedback::FeedbackStore>,
}

#[derive(Clone)]
pub(crate) enum Storage {
    Database(PgPool),
    Memory(Arc<Mutex<HashMap<Owner, PrivateStores>>>),
}

impl Storage {
    pub fn new(pool: Option<PgPool>) -> Self {
        match pool {
            Some(pool) => Self::Database(pool),
            None => Self::Memory(Default::default()),
        }
    }
}

pub(crate) async fn scope_request(
    State(storage): State<Storage>,
    user: AuthenticatedUser,
    mut request: Request,
    next: Next,
) -> std::result::Result<Response, StatusCode> {
    let owner = Owner::from_user(&user).ok_or(StatusCode::FORBIDDEN)?;
    let stores = match storage {
        Storage::Memory(map) => map
            .lock()
            .unwrap()
            .entry(owner)
            .or_insert_with(|| PrivateStores {
                conversations: Arc::new(InMemoryConversationStore::new()),
                messages: Arc::new(InMemoryMessageStore::new()),
                case_files: Arc::new(InMemoryCaseFileStore::new()),
                run_events: Arc::new(InMemoryRunEventStore::new()),
                todos: Arc::new(TodoManager::new()),
                feedback: Arc::new(feedback::InMemoryFeedbackStore::new()),
            })
            .clone(),
        Storage::Database(pool) => PrivateStores {
            conversations: Arc::new(PgConversationStore::new(pool.clone()).owned(&owner)),
            messages: Arc::new(PgMessageStore::new(pool.clone()).owned(&owner)),
            case_files: Arc::new(PgCaseFileStore::new(pool.clone()).owned(&owner)),
            run_events: Arc::new(PgRunEventStore::new(pool.clone()).owned(&owner)),
            todos: Arc::new(PgTodoStore::new(pool.clone()).owned(&owner)),
            feedback: Arc::new(PgFeedbackStore::new(pool).owned(&owner)),
        },
    };
    request.extensions_mut().insert(stores);
    Ok(next.run(request).await)
}
