//! Administration capability: users, settings, notifications, workflows, backups, data dictionary, organizations, memberships.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
/// Re-exports of admin domain contracts.
pub mod interface;
/// PostgreSQL-backed store implementations.
pub mod pg;
/// REST API route handlers.
pub mod routes;
pub use pg::PgBackupStore;
pub use pg::PgDataDictionaryStore;
pub use pg::PgMembershipPermissionStore;
pub use pg::PgMembershipResolver;
pub use pg::PgMembershipStore;
pub use pg::PgNotificationStore;
pub use pg::PgOrganizationStore;
pub use pg::PgSystemSettingStore;
pub use pg::PgUserStore;
pub use pg::PgWorkflowStore;
pub use routes::*;

use async_trait::async_trait;
use aum_contracts::{ContractError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

/// Item.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct User {
    /// Field.
    pub id: Uuid,
    /// Field.
    pub email: String,
    /// Field.
    pub name: String,
    /// Field.
    pub password_hash: String,
    /// Field.
    pub is_active: bool,
    /// Field.
    pub is_superuser: bool,
    /// Field.
    pub external_issuer: Option<String>,
    /// Field.
    pub external_subject: Option<String>,
}

/// Item.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct RegisterUser {
    /// Field.
    pub email: String,
    /// Field.
    pub password: String,
    /// Field.
    pub name: String,
}

/// Item.
#[async_trait]
pub trait UserStore: Send + Sync {
    /// Method.
    async fn register(&self, input: RegisterUser) -> Result<User>;
    /// Method.
    async fn get(&self, id: Uuid) -> Result<User>;
    /// Method.
    async fn get_by_email(&self, email: &str) -> Result<User>;
    /// Method.
    async fn list(&self) -> Result<Vec<User>>;
    /// Method.
    async fn set_superuser(&self, id: Uuid, value: bool) -> Result<()>;
    /// Atomically promote the first platform administrator.
    async fn bootstrap_first_admin(&self, id: Uuid) -> Result<bool>;
}

/// Item.
#[derive(Clone)]
pub struct InMemoryUserStore {
    inner: Arc<Mutex<HashMap<Uuid, User>>>,
}
impl Default for InMemoryUserStore {
    /// Method.
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryUserStore {
    /// Method.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
#[async_trait]
impl UserStore for InMemoryUserStore {
    /// Method.
    async fn register(&self, input: RegisterUser) -> Result<User> {
        if input.email.trim().is_empty() {
            return Err(ContractError::Invalid("email required".into()));
        }
        if input.password.is_empty() {
            return Err(ContractError::Invalid("password required".into()));
        }
        use argon2::{Argon2, PasswordHasher};
        let argon2 = Argon2::default();
        let password_hash = argon2
            .hash_password(input.password.as_bytes())
            .map_err(|e| ContractError::Internal(e.to_string()))?
            .to_string();
        let x = User {
            id: Uuid::now_v7(),
            email: input.email,
            name: input.name,
            password_hash,
            is_active: true,
            is_superuser: false,
            external_issuer: None,
            external_subject: None,
        };
        self.inner.lock().unwrap().insert(x.id, x.clone());
        Ok(x)
    }
    /// Method.
    async fn get(&self, id: Uuid) -> Result<User> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    /// Method.
    async fn get_by_email(&self, email: &str) -> Result<User> {
        self.inner
            .lock()
            .unwrap()
            .values()
            .find(|u| u.email == email)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    /// Method.
    async fn list(&self) -> Result<Vec<User>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
    async fn set_superuser(&self, id: Uuid, value: bool) -> Result<()> {
        let mut g = self.inner.lock().unwrap();
        if let Some(u) = g.get_mut(&id) {
            u.is_superuser = value;
            Ok(())
        } else {
            Err(ContractError::NotFound)
        }
    }
    async fn bootstrap_first_admin(&self, id: Uuid) -> Result<bool> {
        let mut g = self.inner.lock().unwrap();
        if g.values().any(|u| u.is_superuser) {
            return Ok(false);
        }
        if let Some(u) = g.get_mut(&id) {
            if !u.is_active {
                return Err(ContractError::Invalid("inactive user".into()));
            }
            u.is_superuser = true;
            Ok(true)
        } else {
            Err(ContractError::NotFound)
        }
    }
}

// --- Admin domain stores (system settings, notifications, workflows, backups, data dictionary) ---

/// Item.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SystemSetting {
    /// Field.
    pub key: String,
    /// Field.
    pub value: String,
}

/// Item.
#[async_trait]
pub trait SystemSettingStore: Send + Sync {
    /// Method.
    async fn get(&self, key: &str) -> Result<Option<String>>;
    /// Method.
    async fn set(&self, key: String, value: String) -> Result<SystemSetting>;
    /// Method.
    async fn list(&self) -> Result<Vec<SystemSetting>>;
}

/// Item.
#[derive(Clone)]
pub struct InMemorySystemSettingStore {
    inner: Arc<Mutex<HashMap<String, String>>>,
}
impl InMemorySystemSettingStore {
    /// Method.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

impl Default for InMemorySystemSettingStore {
    /// Method.
    fn default() -> Self {
        Self::new()
    }
}
#[async_trait]
impl SystemSettingStore for InMemorySystemSettingStore {
    /// Method.
    async fn get(&self, key: &str) -> Result<Option<String>> {
        Ok(self.inner.lock().unwrap().get(key).cloned())
    }
    /// Method.
    async fn set(&self, key: String, value: String) -> Result<SystemSetting> {
        self.inner
            .lock()
            .unwrap()
            .insert(key.clone(), value.clone());
        Ok(SystemSetting { key, value })
    }
    /// Method.
    async fn list(&self) -> Result<Vec<SystemSetting>> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .iter()
            .map(|(k, v)| SystemSetting {
                key: k.clone(),
                value: v.clone(),
            })
            .collect())
    }
}

mod inbox;
pub use inbox::{InMemoryNotificationStore, NewNotification, Notification, NotificationStore};

/// Item.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Workflow {
    /// Field.
    pub id: Uuid,
    /// Field.
    pub name: String,
    /// Field.
    pub status: String,
}

/// Item.
#[async_trait]
pub trait WorkflowStore: Send + Sync {
    /// Method.
    async fn create(&self, name: String, status: String) -> Result<Workflow>;
    /// Method.
    async fn list(&self) -> Result<Vec<Workflow>>;
}

/// Item.
#[derive(Clone)]
pub struct InMemoryWorkflowStore {
    inner: Arc<Mutex<Vec<Workflow>>>,
}
impl InMemoryWorkflowStore {
    /// Method.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl Default for InMemoryWorkflowStore {
    /// Method.
    fn default() -> Self {
        Self::new()
    }
}
#[async_trait]
impl WorkflowStore for InMemoryWorkflowStore {
    /// Method.
    async fn create(&self, name: String, status: String) -> Result<Workflow> {
        let w = Workflow {
            id: Uuid::now_v7(),
            name,
            status,
        };
        self.inner.lock().unwrap().push(w.clone());
        Ok(w)
    }
    /// Method.
    async fn list(&self) -> Result<Vec<Workflow>> {
        Ok(self.inner.lock().unwrap().clone())
    }
}

/// Item.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct BackupMetadata {
    /// Field.
    pub id: Uuid,
    /// Field.
    pub filename: String,
    /// Field.
    pub size_bytes: i64,
    /// Field.
    pub status: String,
}

/// Item.
#[async_trait]
pub trait BackupStore: Send + Sync {
    /// Method.
    async fn create(
        &self,
        filename: String,
        size_bytes: i64,
        status: String,
    ) -> Result<BackupMetadata>;
    /// Method.
    async fn list(&self) -> Result<Vec<BackupMetadata>>;
}

/// Item.
#[derive(Clone)]
pub struct InMemoryBackupStore {
    inner: Arc<Mutex<Vec<BackupMetadata>>>,
}
impl InMemoryBackupStore {
    /// Method.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl Default for InMemoryBackupStore {
    /// Method.
    fn default() -> Self {
        Self::new()
    }
}
#[async_trait]
impl BackupStore for InMemoryBackupStore {
    /// Method.
    async fn create(
        &self,
        filename: String,
        size_bytes: i64,
        status: String,
    ) -> Result<BackupMetadata> {
        let b = BackupMetadata {
            id: Uuid::now_v7(),
            filename,
            size_bytes,
            status,
        };
        self.inner.lock().unwrap().push(b.clone());
        Ok(b)
    }
    /// Method.
    async fn list(&self) -> Result<Vec<BackupMetadata>> {
        Ok(self.inner.lock().unwrap().clone())
    }
}

/// Item.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct DataDictionaryField {
    /// Field.
    pub id: Uuid,
    /// Field.
    pub table_name: String,
    /// Field.
    pub column_name: String,
    /// Field.
    pub data_type: String,
    /// Field.
    pub description: Option<String>,
}

/// Item.
#[async_trait]
pub trait DataDictionaryStore: Send + Sync {
    /// Method.
    async fn create(
        &self,
        table_name: String,
        column_name: String,
        data_type: String,
        description: Option<String>,
    ) -> Result<DataDictionaryField>;
    /// Method.
    async fn list(&self) -> Result<Vec<DataDictionaryField>>;
}

/// Item.
#[derive(Clone)]
pub struct InMemoryDataDictionaryStore {
    inner: Arc<Mutex<Vec<DataDictionaryField>>>,
}
impl InMemoryDataDictionaryStore {
    /// Method.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl Default for InMemoryDataDictionaryStore {
    /// Method.
    fn default() -> Self {
        Self::new()
    }
}
#[async_trait]
impl DataDictionaryStore for InMemoryDataDictionaryStore {
    /// Method.
    async fn create(
        &self,
        table_name: String,
        column_name: String,
        data_type: String,
        description: Option<String>,
    ) -> Result<DataDictionaryField> {
        let f = DataDictionaryField {
            id: Uuid::now_v7(),
            table_name,
            column_name,
            data_type,
            description,
        };
        self.inner.lock().unwrap().push(f.clone());
        Ok(f)
    }
    /// Method.
    async fn list(&self) -> Result<Vec<DataDictionaryField>> {
        Ok(self.inner.lock().unwrap().clone())
    }
}

/// Item.
#[derive(Clone)]
pub struct AppState {
    /// Field.
    pub store: Arc<dyn UserStore>,
    /// Field.
    pub system_settings: Arc<dyn SystemSettingStore>,
    /// Field.
    pub notifications: Arc<dyn NotificationStore>,
    /// Field.
    pub workflows: Arc<dyn WorkflowStore>,
    /// Field.
    pub backups: Arc<dyn BackupStore>,
    /// Field.
    pub data_dictionary: Arc<dyn DataDictionaryStore>,
}

// --- Identity, organization, and membership (Vegas: aum-admin owns this) ---

/// Item.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Organization {
    /// Field.
    pub id: Uuid,
    /// Field.
    pub name: String,
    /// Field.
    pub external_issuer: String,
    /// Field.
    pub external_org_id: String,
    /// Field.
    pub tenant_id: Uuid,
    /// Field.
    pub status: String,
}

/// Item.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Membership {
    /// Field.
    pub id: Uuid,
    /// Field.
    pub user_id: Uuid,
    /// Field.
    pub organization_id: Uuid,
    /// Field.
    pub role: String,
    /// Field.
    pub status: String,
}

/// Item.
#[derive(Debug, Clone)]
pub struct ResolvedMembership {
    /// Field.
    pub user_id: Uuid,
    /// Field.
    pub organization_id: Uuid,
    /// Field.
    pub tenant_id: Uuid,
    /// Field.
    pub permissions: Vec<String>,
    /// Field.
    pub is_admin: bool,
}

/// Item.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct RegisterOrganization {
    /// Field.
    pub name: String,
    /// Field.
    pub external_issuer: String,
    /// Field.
    pub external_org_id: String,
}

/// Item.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct RegisterMembership {
    /// Field.
    pub user_id: Uuid,
    /// Field.
    pub organization_id: Uuid,
    /// Field.
    pub role: String,
}

/// Item.
#[async_trait]
pub trait OrganizationStore: Send + Sync {
    /// Method.
    async fn create(&self, input: RegisterOrganization) -> Result<Organization>;
    /// Method.
    async fn get(&self, id: Uuid) -> Result<Organization>;
    /// Method.
    async fn get_by_external(&self, issuer: &str, org_id: &str) -> Result<Organization>;
    /// Method.
    async fn list(&self) -> Result<Vec<Organization>>;
}

/// Item.
#[async_trait]
pub trait MembershipStore: Send + Sync {
    /// Method.
    async fn create(&self, input: RegisterMembership) -> Result<Membership>;
    /// Method.
    async fn get(&self, id: Uuid) -> Result<Membership>;
    /// Method.
    async fn list_by_user(&self, user_id: Uuid) -> Result<Vec<Membership>>;
    /// Method.
    async fn get_active(&self, user_id: Uuid, organization_id: Uuid) -> Result<Membership>;
    /// Method.
    async fn update_status(&self, id: Uuid, status: String) -> Result<Membership>;
}

/// Item.
#[async_trait]
pub trait MembershipPermissionStore: Send + Sync {
    /// Method.
    async fn grant(&self, membership_id: Uuid, permission: String) -> Result<()>;
    /// Method.
    async fn list(&self, membership_id: Uuid) -> Result<Vec<String>>;
}

/// Item.
#[async_trait]
pub trait MembershipResolver: Send + Sync {
    /// Method.
    async fn resolve(
        &self,
        issuer: &str,
        subject: &str,
        org_claim: &str,
    ) -> Result<ResolvedMembership>;
}

// In-memory implementations
/// Item.
#[derive(Clone)]
pub struct InMemoryOrganizationStore {
    inner: Arc<Mutex<HashMap<Uuid, Organization>>>,
}
impl InMemoryOrganizationStore {
    /// Method.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

impl Default for InMemoryOrganizationStore {
    /// Method.
    fn default() -> Self {
        Self::new()
    }
}
#[async_trait]
impl OrganizationStore for InMemoryOrganizationStore {
    /// Method.
    async fn create(&self, input: RegisterOrganization) -> Result<Organization> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let org = Organization {
            id: Uuid::now_v7(),
            name: input.name,
            external_issuer: input.external_issuer,
            external_org_id: input.external_org_id,
            tenant_id: Uuid::now_v7(),
            status: "active".into(),
        };
        self.inner.lock().unwrap().insert(org.id, org.clone());
        Ok(org)
    }
    /// Method.
    async fn get(&self, id: Uuid) -> Result<Organization> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    /// Method.
    async fn get_by_external(&self, issuer: &str, org_id: &str) -> Result<Organization> {
        self.inner
            .lock()
            .unwrap()
            .values()
            .find(|o| o.external_issuer == issuer && o.external_org_id == org_id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    /// Method.
    async fn list(&self) -> Result<Vec<Organization>> {
        Ok(self.inner.lock().unwrap().values().cloned().collect())
    }
}

/// Item.
#[derive(Clone)]
pub struct InMemoryMembershipStore {
    inner: Arc<Mutex<HashMap<Uuid, Membership>>>,
}
impl InMemoryMembershipStore {
    /// Method.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

impl Default for InMemoryMembershipStore {
    /// Method.
    fn default() -> Self {
        Self::new()
    }
}
#[async_trait]
impl MembershipStore for InMemoryMembershipStore {
    /// Method.
    async fn create(&self, input: RegisterMembership) -> Result<Membership> {
        let m = Membership {
            id: Uuid::now_v7(),
            user_id: input.user_id,
            organization_id: input.organization_id,
            role: input.role,
            status: "pending".into(),
        };
        self.inner.lock().unwrap().insert(m.id, m.clone());
        Ok(m)
    }
    /// Method.
    async fn get(&self, id: Uuid) -> Result<Membership> {
        self.inner
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    /// Method.
    async fn list_by_user(&self, user_id: Uuid) -> Result<Vec<Membership>> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .values()
            .filter(|m| m.user_id == user_id)
            .cloned()
            .collect())
    }
    /// Method.
    async fn get_active(&self, user_id: Uuid, organization_id: Uuid) -> Result<Membership> {
        self.inner
            .lock()
            .unwrap()
            .values()
            .find(|m| {
                m.user_id == user_id && m.organization_id == organization_id && m.status == "active"
            })
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    /// Method.
    async fn update_status(&self, id: Uuid, status: String) -> Result<Membership> {
        let mut g = self.inner.lock().unwrap();
        let m = g.get_mut(&id).ok_or(ContractError::NotFound)?;
        m.status = status;
        Ok(m.clone())
    }
}

/// Item.
#[derive(Clone)]
pub struct InMemoryMembershipPermissionStore {
    inner: Arc<Mutex<HashMap<Uuid, Vec<String>>>>,
}
impl InMemoryMembershipPermissionStore {
    /// Method.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

impl Default for InMemoryMembershipPermissionStore {
    /// Method.
    fn default() -> Self {
        Self::new()
    }
}
#[async_trait]
impl MembershipPermissionStore for InMemoryMembershipPermissionStore {
    /// Method.
    async fn grant(&self, membership_id: Uuid, permission: String) -> Result<()> {
        self.inner
            .lock()
            .unwrap()
            .entry(membership_id)
            .or_default()
            .push(permission);
        Ok(())
    }
    /// Method.
    async fn list(&self, membership_id: Uuid) -> Result<Vec<String>> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .get(&membership_id)
            .cloned()
            .unwrap_or_default())
    }
}

// Dev resolver: auto-provisions a local user/org/membership for any authenticated subject.
// Production must use PgMembershipResolver with pre-seeded data.
/// Item.
#[derive(Clone)]
pub struct DevMembershipResolver {
    users: Arc<Mutex<HashMap<(String, String), Uuid>>>,
    orgs: Arc<InMemoryOrganizationStore>,
    memberships: Arc<InMemoryMembershipStore>,
    perms: Arc<InMemoryMembershipPermissionStore>,
}
impl DevMembershipResolver {
    /// Method.
    pub fn new() -> Self {
        Self {
            users: Arc::new(Mutex::new(HashMap::new())),
            orgs: Arc::new(InMemoryOrganizationStore::new()),
            memberships: Arc::new(InMemoryMembershipStore::new()),
            perms: Arc::new(InMemoryMembershipPermissionStore::new()),
        }
    }
}

impl Default for DevMembershipResolver {
    /// Method.
    fn default() -> Self {
        Self::new()
    }
}
#[async_trait]
impl MembershipResolver for DevMembershipResolver {
    /// Method.
    async fn resolve(
        &self,
        issuer: &str,
        subject: &str,
        org_claim: &str,
    ) -> Result<ResolvedMembership> {
        // find or create user
        let key = (issuer.to_string(), subject.to_string());
        let user_id = {
            let mut g = self.users.lock().unwrap();
            *g.entry(key).or_insert_with(Uuid::now_v7)
        };
        // find or create org
        let org = match self.orgs.get_by_external(issuer, org_claim).await {
            Ok(o) => o,
            Err(_) => {
                let org_name = if org_claim.trim().is_empty() {
                    "BijMantra".to_string()
                } else {
                    org_claim.to_string()
                };
                self.orgs
                    .create(RegisterOrganization {
                        name: org_name,
                        external_issuer: issuer.to_string(),
                        external_org_id: org_claim.to_string(),
                    })
                    .await?
            }
        };
        // find or create active membership
        let membership = match self.memberships.get_active(user_id, org.id).await {
            Ok(m) => m,
            Err(_) => {
                let m = self
                    .memberships
                    .create(RegisterMembership {
                        user_id,
                        organization_id: org.id,
                        role: "member".into(),
                    })
                    .await?;
                // auto-activate and grant default dev permissions
                let m = self
                    .memberships
                    .update_status(m.id, "active".into())
                    .await?;
                let _ = self
                    .perms
                    .grant(m.id, "germplasm:accession:read".into())
                    .await;
                let _ = self
                    .perms
                    .grant(m.id, "germplasm:accession:write".into())
                    .await;
                let _ = self.perms.grant(m.id, "compute:analysis:run".into()).await;
                let _ = self.perms.grant(m.id, "compute:analysis:read".into()).await;
                m
            }
        };
        if membership.status != "active" {
            return Err(ContractError::Invalid("membership not active".into()));
        }
        // Grant default dev permissions at creation time (see below); here deny by default.
        let permissions = self.perms.list(membership.id).await.unwrap_or_default();
        if permissions.is_empty() {
            return Err(ContractError::Invalid(
                "membership has no granted permissions".into(),
            ));
        }
        Ok(ResolvedMembership {
            user_id,
            organization_id: org.id,
            tenant_id: org.tenant_id,
            permissions,
            is_admin: membership.role == "admin",
        })
    }
}
