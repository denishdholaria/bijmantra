use crate::{
    BackupMetadata, BackupStore, DataDictionaryField, DataDictionaryStore, SystemSetting,
    SystemSettingStore, Workflow, WorkflowStore,
};
use crate::{ContractError, RegisterUser, Result, User, UserStore};
use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed store.
pub struct PgUserStore {
    pool: PgPool,
}
impl PgUserStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS users (
    id UUID PRIMARY KEY,
    email TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    password_hash TEXT NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    is_superuser BOOLEAN NOT NULL DEFAULT FALSE,
    external_issuer TEXT,
    external_subject TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(external_issuer, external_subject)
);
ALTER TABLE users ADD COLUMN IF NOT EXISTS external_issuer TEXT;
ALTER TABLE users ADD COLUMN IF NOT EXISTS external_subject TEXT;"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl UserStore for PgUserStore {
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
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO users (id, email, name, password_hash, is_active, is_superuser, external_issuer, external_subject) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(id).bind(&input.email).bind(&input.name).bind(&password_hash).bind(true).bind(false).bind(None::<String>).bind(None::<String>)
            .execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(User {
            id,
            email: input.email,
            name: input.name,
            password_hash,
            is_active: true,
            is_superuser: false,
            external_issuer: None,
            external_subject: None,
        })
    }
    async fn get(&self, id: Uuid) -> Result<User> {
        let row: Option<(Uuid, String, String, String, bool, bool, Option<String>, Option<String>)> = sqlx::query_as("SELECT id, email, name, password_hash, is_active, is_superuser, external_issuer, external_subject FROM users WHERE id = $1")
            .bind(id).fetch_optional(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, email, name, password_hash, is_active, is_superuser, ei, es)) => Ok(User {
                id,
                email,
                name,
                password_hash,
                is_active,
                is_superuser,
                external_issuer: ei,
                external_subject: es,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn get_by_email(&self, email: &str) -> Result<User> {
        let row: Option<(Uuid, String, String, String, bool, bool, Option<String>, Option<String>)> = sqlx::query_as("SELECT id, email, name, password_hash, is_active, is_superuser, external_issuer, external_subject FROM users WHERE email = $1")
            .bind(email).fetch_optional(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, email, name, password_hash, is_active, is_superuser, ei, es)) => Ok(User {
                id,
                email,
                name,
                password_hash,
                is_active,
                is_superuser,
                external_issuer: ei,
                external_subject: es,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<User>> {
        let rows: Vec<(Uuid, String, String, String, bool, bool, Option<String>, Option<String>)> = sqlx::query_as("SELECT id, email, name, password_hash, is_active, is_superuser, external_issuer, external_subject FROM users")
            .fetch_all(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, email, name, password_hash, is_active, is_superuser, ei, es)| User {
                    id,
                    email,
                    name,
                    password_hash,
                    is_active,
                    is_superuser,
                    external_issuer: ei,
                    external_subject: es,
                },
            )
            .collect())
    }

    async fn set_superuser(&self, id: Uuid, value: bool) -> Result<()> {
        sqlx::query("UPDATE users SET is_superuser=$2 WHERE id=$1")
            .bind(id)
            .bind(value)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
    async fn bootstrap_first_admin(&self, id: Uuid) -> Result<bool> {
        let res = sqlx::query("UPDATE users SET is_superuser=TRUE WHERE id=$1 AND is_active=TRUE AND NOT EXISTS (SELECT 1 FROM users WHERE is_superuser=TRUE)")
            .bind(id).execute(&self.pool).await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(res.rows_affected() > 0)
    }
}

// --- Organization / Membership Pg stores ---

use crate::{
    Membership, MembershipPermissionStore, MembershipResolver, MembershipStore, Organization,
    OrganizationStore, RegisterMembership, RegisterOrganization, ResolvedMembership,
};

/// PostgreSQL-backed store.
pub struct PgOrganizationStore {
    pool: PgPool,
}
impl PgOrganizationStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS organizations (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    external_issuer TEXT NOT NULL,
    external_org_id TEXT NOT NULL,
    tenant_id UUID NOT NULL UNIQUE,
    status TEXT NOT NULL DEFAULT 'active',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(external_issuer, external_org_id)
);"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl OrganizationStore for PgOrganizationStore {
    async fn create(&self, input: RegisterOrganization) -> Result<Organization> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let id = Uuid::now_v7();
        let tenant_id = Uuid::now_v7();
        sqlx::query("INSERT INTO organizations (id, name, external_issuer, external_org_id, tenant_id, status) VALUES ($1,$2,$3,$4,$5,'active')")
            .bind(id).bind(&input.name).bind(&input.external_issuer).bind(&input.external_org_id).bind(tenant_id)
            .execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Organization {
            id,
            name: input.name,
            external_issuer: input.external_issuer,
            external_org_id: input.external_org_id,
            tenant_id,
            status: "active".into(),
        })
    }
    async fn get(&self, id: Uuid) -> Result<Organization> {
        let row: Option<(Uuid,String,String,String,Uuid,String)> = sqlx::query_as("SELECT id,name,external_issuer,external_org_id,tenant_id,status FROM organizations WHERE id=$1")
            .bind(id).fetch_optional(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, ei, eo, tenant_id, status)) => Ok(Organization {
                id,
                name,
                external_issuer: ei,
                external_org_id: eo,
                tenant_id,
                status,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn get_by_external(&self, issuer: &str, org_id: &str) -> Result<Organization> {
        let row: Option<(Uuid,String,String,String,Uuid,String)> = sqlx::query_as("SELECT id,name,external_issuer,external_org_id,tenant_id,status FROM organizations WHERE external_issuer=$1 AND external_org_id=$2")
            .bind(issuer).bind(org_id).fetch_optional(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, name, ei, eo, tenant_id, status)) => Ok(Organization {
                id,
                name,
                external_issuer: ei,
                external_org_id: eo,
                tenant_id,
                status,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list(&self) -> Result<Vec<Organization>> {
        let rows: Vec<(Uuid, String, String, String, Uuid, String)> = sqlx::query_as(
            "SELECT id,name,external_issuer,external_org_id,tenant_id,status FROM organizations",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, ei, eo, tenant_id, status)| Organization {
                id,
                name,
                external_issuer: ei,
                external_org_id: eo,
                tenant_id,
                status,
            })
            .collect())
    }
}

/// PostgreSQL-backed store.
pub struct PgMembershipStore {
    pool: PgPool,
}
impl PgMembershipStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS memberships (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL,
    organization_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    role TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(user_id, organization_id)
);"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl MembershipStore for PgMembershipStore {
    async fn create(&self, input: RegisterMembership) -> Result<Membership> {
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO memberships (id, user_id, organization_id, role, status) VALUES ($1,$2,$3,$4,'pending')")
            .bind(id).bind(input.user_id).bind(input.organization_id).bind(&input.role)
            .execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Membership {
            id,
            user_id: input.user_id,
            organization_id: input.organization_id,
            role: input.role,
            status: "pending".into(),
        })
    }
    async fn get(&self, id: Uuid) -> Result<Membership> {
        let row: Option<(Uuid, Uuid, Uuid, String, String)> = sqlx::query_as(
            "SELECT id,user_id,organization_id,role,status FROM memberships WHERE id=$1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, user_id, organization_id, role, status)) => Ok(Membership {
                id,
                user_id,
                organization_id,
                role,
                status,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn list_by_user(&self, user_id: Uuid) -> Result<Vec<Membership>> {
        let rows: Vec<(Uuid, Uuid, Uuid, String, String)> = sqlx::query_as(
            "SELECT id,user_id,organization_id,role,status FROM memberships WHERE user_id=$1",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, user_id, organization_id, role, status)| Membership {
                id,
                user_id,
                organization_id,
                role,
                status,
            })
            .collect())
    }
    async fn get_active(&self, user_id: Uuid, organization_id: Uuid) -> Result<Membership> {
        let row: Option<(Uuid,Uuid,Uuid,String,String)> = sqlx::query_as("SELECT id,user_id,organization_id,role,status FROM memberships WHERE user_id=$1 AND organization_id=$2 AND status='active'")
            .bind(user_id).bind(organization_id).fetch_optional(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        match row {
            Some((id, user_id, organization_id, role, status)) => Ok(Membership {
                id,
                user_id,
                organization_id,
                role,
                status,
            }),
            None => Err(ContractError::NotFound),
        }
    }
    async fn update_status(&self, id: Uuid, status: String) -> Result<Membership> {
        sqlx::query("UPDATE memberships SET status=$2, updated_at=NOW() WHERE id=$1")
            .bind(id)
            .bind(&status)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        self.get(id).await
    }
}

/// PostgreSQL-backed store.
pub struct PgMembershipPermissionStore {
    pool: PgPool,
}
impl PgMembershipPermissionStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS membership_permissions (
    membership_id UUID NOT NULL REFERENCES memberships(id) ON DELETE CASCADE,
    permission TEXT NOT NULL,
    PRIMARY KEY (membership_id, permission)
);"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl MembershipPermissionStore for PgMembershipPermissionStore {
    async fn grant(&self, membership_id: Uuid, permission: String) -> Result<()> {
        sqlx::query("INSERT INTO membership_permissions (membership_id, permission) VALUES ($1,$2) ON CONFLICT DO NOTHING")
            .bind(membership_id).bind(&permission).execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
    async fn list(&self, membership_id: Uuid) -> Result<Vec<String>> {
        let rows: Vec<(String,)> =
            sqlx::query_as("SELECT permission FROM membership_permissions WHERE membership_id=$1")
                .bind(membership_id)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows.into_iter().map(|(p,)| p).collect())
    }
}

// --- PgMembershipResolver ---

/// PostgreSQL-backed store.
pub struct PgMembershipResolver {
    pool: PgPool,
    orgs: PgOrganizationStore,
    memberships: PgMembershipStore,
    perms: PgMembershipPermissionStore,
}
impl PgMembershipResolver {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool: pool.clone(),
            orgs: PgOrganizationStore::new(pool.clone()),
            memberships: PgMembershipStore::new(pool.clone()),
            perms: PgMembershipPermissionStore::new(pool),
        }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        // ensure users has external columns (already in PgUserStore migrate)
        self.orgs.migrate().await?;
        self.memberships.migrate().await?;
        self.perms.migrate().await?;
        Ok(())
    }
    async fn get_or_create_user(&self, issuer: &str, subject: &str) -> Result<Uuid> {
        // lookup
        let row: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM users WHERE external_issuer=$1 AND external_subject=$2")
                .bind(issuer)
                .bind(subject)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        if let Some((id,)) = row {
            return Ok(id);
        }
        // create minimal user
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO users (id, email, name, password_hash, is_active, is_superuser, external_issuer, external_subject) VALUES ($1,$2,$3,$4,TRUE,FALSE,$5,$6)")
            .bind(id).bind(format!("{}@external", subject)).bind(subject).bind("").bind(issuer).bind(subject)
            .execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(id)
    }
}
#[async_trait]
impl MembershipResolver for PgMembershipResolver {
    async fn resolve(
        &self,
        issuer: &str,
        subject: &str,
        org_claim: &str,
    ) -> Result<ResolvedMembership> {
        if issuer == "local" {
            let user_id = Uuid::parse_str(subject).map_err(|_| ContractError::NotFound)?;
            let rows: Vec<(Uuid, Uuid, Uuid, String)> = sqlx::query_as(
                "SELECT m.id, o.id, o.tenant_id, m.role
                 FROM memberships m JOIN organizations o ON o.id=m.organization_id
                 JOIN users u ON u.id=m.user_id
                 WHERE u.id=$1 AND u.is_active AND o.external_issuer='local'
                   AND u.external_issuer IS NULL AND u.external_subject IS NULL
                   AND o.status='active' AND m.status='active'
                 LIMIT 2",
            )
            .bind(user_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| ContractError::Internal(error.to_string()))?;
            let [(membership_id, organization_id, tenant_id, role)] = rows.as_slice() else {
                return Err(ContractError::Invalid(
                    "Exactly one active local organization membership is required".into(),
                ));
            };
            let permissions = self.perms.list(*membership_id).await?;
            if permissions.is_empty() {
                return Err(ContractError::Invalid(
                    "membership has no granted permissions".into(),
                ));
            }
            return Ok(ResolvedMembership {
                user_id,
                organization_id: *organization_id,
                tenant_id: *tenant_id,
                permissions,
                is_admin: role == "admin",
            });
        }
        let user_id = self.get_or_create_user(issuer, subject).await?;
        // Enforce local account active status
        let active: Option<(bool,)> = sqlx::query_as("SELECT is_active FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        if !active.map(|(a,)| a).unwrap_or(false) {
            return Err(ContractError::Invalid("user account is not active".into()));
        }
        let org = self.orgs.get_by_external(issuer, org_claim).await?; // must be pre-provisioned
        if org.status != "active" {
            return Err(ContractError::Invalid("organization inactive".into()));
        }
        let membership = self.memberships.get_active(user_id, org.id).await?;
        if membership.status != "active" {
            return Err(ContractError::Invalid("membership not active".into()));
        }
        // Propagate permission-store errors; deny by default on empty.
        let permissions = self.perms.list(membership.id).await?;
        if permissions.is_empty() {
            return Err(ContractError::Invalid(
                "membership has no granted permissions".into(),
            ));
        }
        let is_admin = membership.role == "admin";
        Ok(ResolvedMembership {
            user_id,
            organization_id: org.id,
            tenant_id: org.tenant_id,
            permissions,
            is_admin,
        })
    }
}

// --- Pg stores for admin domains ---

/// PostgreSQL-backed store.
pub struct PgSystemSettingStore {
    pool: PgPool,
}
impl PgSystemSettingStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS system_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl SystemSettingStore for PgSystemSettingStore {
    async fn get(&self, key: &str) -> Result<Option<String>> {
        let row: Option<(String,)> =
            sqlx::query_as("SELECT value FROM system_settings WHERE key=$1")
                .bind(key)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(row.map(|(v,)| v))
    }
    async fn set(&self, key: String, value: String) -> Result<SystemSetting> {
        sqlx::query("INSERT INTO system_settings (key, value) VALUES ($1,$2) ON CONFLICT (key) DO UPDATE SET value=$2")
            .bind(&key).bind(&value).execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(SystemSetting { key, value })
    }
    async fn list(&self) -> Result<Vec<SystemSetting>> {
        let rows: Vec<(String, String)> = sqlx::query_as("SELECT key, value FROM system_settings")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(key, value)| SystemSetting { key, value })
            .collect())
    }
}

/// PostgreSQL-backed store.
pub struct PgNotificationStore {
    pool: PgPool,
}
impl PgNotificationStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(include_str!("../migrations/001_personal_notifications.sql"))
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }

    pub(crate) fn inbox_pool(&self) -> &PgPool {
        &self.pool
    }
}

/// PostgreSQL-backed store.
pub struct PgWorkflowStore {
    pool: PgPool,
}
impl PgWorkflowStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS workflows (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'draft',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl WorkflowStore for PgWorkflowStore {
    async fn create(&self, name: String, status: String) -> Result<Workflow> {
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO workflows (id, name, status) VALUES ($1,$2,$3)")
            .bind(id)
            .bind(&name)
            .bind(&status)
            .execute(&self.pool)
            .await
            .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(Workflow { id, name, status })
    }
    async fn list(&self) -> Result<Vec<Workflow>> {
        let rows: Vec<(Uuid, String, String)> =
            sqlx::query_as("SELECT id, name, status FROM workflows")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, name, status)| Workflow { id, name, status })
            .collect())
    }
}

/// PostgreSQL-backed store.
pub struct PgBackupStore {
    pool: PgPool,
}
impl PgBackupStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS backup_metadata (
    id UUID PRIMARY KEY,
    filename TEXT NOT NULL,
    size_bytes BIGINT NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'completed',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl BackupStore for PgBackupStore {
    async fn create(
        &self,
        filename: String,
        size_bytes: i64,
        status: String,
    ) -> Result<BackupMetadata> {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO backup_metadata (id, filename, size_bytes, status) VALUES ($1,$2,$3,$4)",
        )
        .bind(id)
        .bind(&filename)
        .bind(size_bytes)
        .bind(&status)
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(BackupMetadata {
            id,
            filename,
            size_bytes,
            status,
        })
    }
    async fn list(&self) -> Result<Vec<BackupMetadata>> {
        let rows: Vec<(Uuid, String, i64, String)> = sqlx::query_as(
            "SELECT id, filename, size_bytes, status FROM backup_metadata ORDER BY created_at DESC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(id, filename, size_bytes, status)| BackupMetadata {
                id,
                filename,
                size_bytes,
                status,
            })
            .collect())
    }
}

/// PostgreSQL-backed store.
pub struct PgDataDictionaryStore {
    pool: PgPool,
}
impl PgDataDictionaryStore {
    /// Create a new PostgreSQL store with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    /// Run database migrations for this store.
    pub async fn migrate(&self) -> Result<()> {
        sqlx::raw_sql(
            r#"CREATE TABLE IF NOT EXISTS data_dictionary_fields (
    id UUID PRIMARY KEY,
    table_name TEXT NOT NULL,
    column_name TEXT NOT NULL,
    data_type TEXT NOT NULL,
    description TEXT
);"#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(())
    }
}
#[async_trait]
impl DataDictionaryStore for PgDataDictionaryStore {
    async fn create(
        &self,
        table_name: String,
        column_name: String,
        data_type: String,
        description: Option<String>,
    ) -> Result<DataDictionaryField> {
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO data_dictionary_fields (id, table_name, column_name, data_type, description) VALUES ($1,$2,$3,$4,$5)")
            .bind(id).bind(&table_name).bind(&column_name).bind(&data_type).bind(&description).execute(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(DataDictionaryField {
            id,
            table_name,
            column_name,
            data_type,
            description,
        })
    }
    async fn list(&self) -> Result<Vec<DataDictionaryField>> {
        let rows: Vec<(Uuid,String,String,String,Option<String>)> = sqlx::query_as("SELECT id, table_name, column_name, data_type, description FROM data_dictionary_fields").fetch_all(&self.pool).await.map_err(|e| ContractError::Internal(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(
                |(id, table_name, column_name, data_type, description)| DataDictionaryField {
                    id,
                    table_name,
                    column_name,
                    data_type,
                    description,
                },
            )
            .collect())
    }
}
