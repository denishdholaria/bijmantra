//! Personal inbox. Both the recipient and organization come from resolved membership.
use crate::{AppState, ContractError, PgNotificationStore, ResolvedMembership, Result};
use async_trait::async_trait;
use axum::{Extension, Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use sqlx::{Postgres, Transaction};
use std::sync::Mutex;
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, sqlx::FromRow)]
/// A single recipient's notification.
pub struct Notification {
    /// Stable server identifier.
    pub id: Uuid,
    /// Short heading.
    pub title: String,
    /// Plain text body.
    pub message: String,
    /// Severity.
    #[serde(rename = "type")]
    pub level: String,
    /// Milliseconds since epoch.
    pub timestamp: i64,
    /// Whether this item has been marked as read.
    pub read: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
/// Clients can only send a message to themselves.
pub struct NewNotification {
    /// Heading.
    pub title: String,
    /// Body.
    pub message: String,
    /// Severity.
    #[serde(rename = "type", alias = "level")]
    pub level: String,
}

#[async_trait]
/// A bounded recipient-specific inbox.
pub trait NotificationStore: Send + Sync {
    /// Insert for this membership.
    async fn create(&self, m: &ResolvedMembership, input: NewNotification) -> Result<Notification>;
    /// Newest visible items first.
    async fn list(&self, m: &ResolvedMembership) -> Result<Vec<Notification>>;
    /// Mark visible IDs read or dismissed.
    async fn update(&self, m: &ResolvedMembership, ids: &[Uuid], dismiss: bool) -> Result<()>;
}

fn db(error: sqlx::Error) -> ContractError {
    ContractError::Internal(error.to_string())
}

async fn scoped<'a>(
    store: &'a PgNotificationStore,
    m: &ResolvedMembership,
) -> Result<Transaction<'a, Postgres>> {
    let mut tx = store.inbox_pool().begin().await.map_err(db)?;
    sqlx::query("SELECT set_config('app.current_tenant',$1,true),set_config('app.current_organization',$2,true),set_config('app.current_user_id',$3,true)")
      .bind(m.tenant_id.to_string()).bind(m.organization_id.to_string()).bind(m.user_id.to_string())
      .execute(&mut *tx).await.map_err(db)?;
    Ok(tx)
}

#[async_trait]
impl NotificationStore for PgNotificationStore {
    async fn create(&self, m: &ResolvedMembership, input: NewNotification) -> Result<Notification> {
        let mut tx = scoped(self, m).await?;
        let row=sqlx::query_as("INSERT INTO personal_notifications(id,tenant_id,organization_id,user_id,title,message,level)
          VALUES ($1,$2,$3,$4,$5,$6,$7) RETURNING id,title,message,level,
          floor(extract(epoch from created_at)*1000)::bigint AS timestamp,false AS read")
          .bind(Uuid::now_v7()).bind(m.tenant_id).bind(m.organization_id).bind(m.user_id)
          .bind(input.title).bind(input.message).bind(input.level)
          .fetch_one(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(row)
    }
    async fn list(&self, m: &ResolvedMembership) -> Result<Vec<Notification>> {
        let mut tx = scoped(self, m).await?;
        let rows=sqlx::query_as("SELECT id,title,message,level,floor(extract(epoch from created_at)*1000)::bigint AS timestamp,
          read_at IS NOT NULL AS read FROM personal_notifications WHERE tenant_id=$1 AND organization_id=$2 AND user_id=$3
          AND dismissed_at IS NULL ORDER BY created_at DESC,id DESC LIMIT 100")
          .bind(m.tenant_id).bind(m.organization_id).bind(m.user_id).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows)
    }
    async fn update(&self, m: &ResolvedMembership, ids: &[Uuid], dismiss: bool) -> Result<()> {
        let mut tx = scoped(self, m).await?;
        sqlx::query("UPDATE personal_notifications SET read_at=coalesce(read_at,now()),
          dismissed_at=CASE WHEN $5 THEN now() ELSE dismissed_at END
          WHERE tenant_id=$1 AND organization_id=$2 AND user_id=$3 AND id=ANY($4) AND dismissed_at IS NULL")
          .bind(m.tenant_id).bind(m.organization_id).bind(m.user_id).bind(ids).bind(dismiss)
          .execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)
    }
}

type Recipient = (Uuid, Uuid, Uuid);
fn recipient(m: &ResolvedMembership) -> Recipient {
    (m.tenant_id, m.organization_id, m.user_id)
}
/// Test adapter for the in-memory router.
#[derive(Default)]
pub struct InMemoryNotificationStore {
    rows: Mutex<Vec<(Recipient, Notification)>>,
}
impl InMemoryNotificationStore {
    /// Start empty.
    pub fn new() -> Self {
        Self::default()
    }
}
#[async_trait]
impl NotificationStore for InMemoryNotificationStore {
    async fn create(&self, m: &ResolvedMembership, input: NewNotification) -> Result<Notification> {
        let item = Notification {
            id: Uuid::now_v7(),
            title: input.title,
            message: input.message,
            level: input.level,
            timestamp: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as i64,
            read: false,
        };
        self.rows.lock().unwrap().push((recipient(m), item.clone()));
        Ok(item)
    }
    async fn list(&self, m: &ResolvedMembership) -> Result<Vec<Notification>> {
        Ok(self
            .rows
            .lock()
            .unwrap()
            .iter()
            .rev()
            .filter(|(who, _)| *who == recipient(m))
            .take(100)
            .map(|(_, n)| n.clone())
            .collect())
    }
    async fn update(&self, m: &ResolvedMembership, ids: &[Uuid], dismiss: bool) -> Result<()> {
        self.rows.lock().unwrap().retain_mut(|(who, n)| {
            if *who == recipient(m) && ids.contains(&n.id) {
                n.read = true;
                return !dismiss;
            }
            true
        });
        Ok(())
    }
}

pub(crate) type Membership = Option<Extension<ResolvedMembership>>;
pub(crate) fn member(m: Membership) -> std::result::Result<ResolvedMembership, StatusCode> {
    m.map(|Extension(value)| value).ok_or(StatusCode::FORBIDDEN)
}
pub(crate) async fn list(
    State(s): State<AppState>,
    m: Membership,
) -> std::result::Result<Json<Vec<Notification>>, StatusCode> {
    s.notifications
        .list(&member(m)?)
        .await
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}
pub(crate) async fn create(
    State(s): State<AppState>,
    m: Membership,
    Json(input): Json<NewNotification>,
) -> std::result::Result<Json<Notification>, StatusCode> {
    let m = member(m)?;
    if input.title.trim().is_empty()
        || input.title.chars().count() > 200
        || input.message.chars().count() > 4000
        || !matches!(
            input.level.as_str(),
            "info" | "success" | "warning" | "error"
        )
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    s.notifications
        .create(&m, input)
        .await
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Change {
    ids: Vec<Uuid>,
    dismiss: bool,
}
pub(crate) async fn update(
    State(s): State<AppState>,
    m: Membership,
    Json(change): Json<Change>,
) -> std::result::Result<Json<serde_json::Value>, StatusCode> {
    let m = member(m)?;
    if change.ids.is_empty() || change.ids.len() > 100 {
        return Err(StatusCode::BAD_REQUEST);
    }
    s.notifications
        .update(&m, &change.ids, change.dismiss)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(serde_json::json!({"ok":true})))
}
