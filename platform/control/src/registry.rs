//! Control-plane tenant registry: authoritative organization ↔ tenant bindings.
//!
//! ## Purpose
//! Durable record of which organization owns which IdP-issued tenant, the
//! binding lifecycle, append-only history, and succession. Answers *"which
//! organization owns this tenant?"* for provisioning and population flows.
//!
//! ## Non-responsibilities (charter boundaries, enforced by what is absent)
//! - Tenant string issuance (IdP only; this crate never mints or derives).
//! - User, organization, role, and permission storage (application models).
//! - Capability data and placement authority (cells and `ControlPlane`).
//! - Per-request authentication (the OIDC wall → `RequestContext` →
//!   `tenant_home` gate → RLS path is unchanged and never calls here).
//!
//! ## Invariants
//! - One active tenant per organization and one active organization per
//!   tenant; conflicts fail closed, never last-write-wins.
//! - `retired` is terminal; retired strings are never reused.
//! - History is append-only; corrections supersede, never edit.
//! - Every transition writes exactly one history entry.
//! - Organization existence/liveness comes from an injected
//!   [`OrganizationSource`]; the registry owns no organization data.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use bij_kernel::{ActorId, Denial, TenantId};
use serde::{Deserialize, Serialize};

/// Legacy application organization identifier (integer primary key).
/// Referenced as provenance only; the registry never owns organizations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct OrganizationId(i64);

impl OrganizationId {
    pub fn new(id: i64) -> Result<Self, Denial> {
        if id > 0 {
            Ok(Self(id))
        } else {
            Err(Denial::InvalidInput)
        }
    }

    pub fn get(self) -> i64 {
        self.0
    }
}

impl std::fmt::Display for OrganizationId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "org:{}", self.0)
    }
}

/// Chartered binding lifecycle. `Retired` is terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BindingStatus {
    Provisioned,
    Active,
    Suspended,
    Retired,
}

impl BindingStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Provisioned => "provisioned",
            Self::Active => "active",
            Self::Suspended => "suspended",
            Self::Retired => "retired",
        }
    }

    pub fn parse(value: &str) -> Result<Self, Denial> {
        match value {
            "provisioned" => Ok(Self::Provisioned),
            "active" => Ok(Self::Active),
            "suspended" => Ok(Self::Suspended),
            "retired" => Ok(Self::Retired),
            _ => Err(Denial::InvalidInput),
        }
    }

    /// Chartered transitions only. Anything else fails closed.
    pub fn can_transition_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::Provisioned, Self::Active)
                | (Self::Active, Self::Suspended)
                | (Self::Suspended, Self::Active)
                | (Self::Active, Self::Retired)
                | (Self::Suspended, Self::Retired)
        )
    }
}

/// Issuer/authority metadata recorded at bind time (write-once).
/// Provenance only: never secrets, tokens, keys, or user data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorityMeta {
    pub issuer: String,
    pub realm: String,
    pub source_attribute: String,
    pub provisioning_version: String,
    pub first_seen_secs: u64,
}

impl AuthorityMeta {
    pub fn validate(&self, trusted_issuer: &str) -> Result<(), Denial> {
        if self.issuer.trim().is_empty()
            || self.realm.trim().is_empty()
            || self.source_attribute.trim().is_empty()
            || self.provisioning_version.trim().is_empty()
        {
            return Err(Denial::InvalidInput);
        }
        if self.issuer != trusted_issuer {
            return Err(Denial::InvalidInput);
        }
        Ok(())
    }
}

/// Currently effective organization ↔ tenant relationship: one row per tenant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TenantBinding {
    pub tenant_id: TenantId,
    pub organization_id: OrganizationId,
    pub status: BindingStatus,
    pub authority: AuthorityMeta,
    pub created_at_secs: u64,
    pub updated_at_secs: u64,
    /// Set once at replace; the old row retires simultaneously.
    pub successor: Option<TenantId>,
}

/// Lifecycle/history transition vocabulary (charter §4 + correction).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transition {
    Provision,
    Activate,
    Suspend,
    Reactivate,
    Retire,
    Replace,
    /// History note that supersedes nothing structurally (e.g. org rename,
    /// suspension proposal): status unchanged, reason mandatory.
    Correct,
}

impl Transition {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Provision => "provision",
            Self::Activate => "activate",
            Self::Suspend => "suspend",
            Self::Reactivate => "reactivate",
            Self::Retire => "retire",
            Self::Replace => "replace",
            Self::Correct => "correct",
        }
    }

    pub fn parse(value: &str) -> Result<Self, Denial> {
        match value {
            "provision" => Ok(Self::Provision),
            "activate" => Ok(Self::Activate),
            "suspend" => Ok(Self::Suspend),
            "reactivate" => Ok(Self::Reactivate),
            "retire" => Ok(Self::Retire),
            "replace" => Ok(Self::Replace),
            "correct" => Ok(Self::Correct),
            _ => Err(Denial::InvalidInput),
        }
    }
}

/// One append-only history entry. Stores assign `id`; callers never choose it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: i64,
    pub tenant_id: TenantId,
    pub transition: Transition,
    pub prev_status: Option<BindingStatus>,
    pub new_status: BindingStatus,
    pub actor: String,
    pub at_secs: u64,
    pub reason: String,
    pub successor: Option<TenantId>,
}

/// Organization liveness as seen by the registry (owned by the application).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrgStatus {
    Active,
    Inactive,
    Unknown,
}

/// Application organization lookup. The registry owns no organization data;
/// this is the seam where the future application org service plugs in.
/// `StaticOrgSource` below is the explicit temporary/test convention.
pub trait OrganizationSource: Send + Sync {
    fn org_status(&self, org: &OrganizationId) -> Result<OrgStatus, Denial>;
}

/// Explicit placeholder convention: a fixed org roster for tests and local
/// development. Production wiring replaces this with the application org
/// service; the registry logic does not change.
#[derive(Debug, Default)]
pub struct StaticOrgSource {
    active: Vec<i64>,
    inactive: Vec<i64>,
}

impl StaticOrgSource {
    pub fn new(active: Vec<i64>, inactive: Vec<i64>) -> Self {
        Self { active, inactive }
    }
}

impl OrganizationSource for StaticOrgSource {
    fn org_status(&self, org: &OrganizationId) -> Result<OrgStatus, Denial> {
        let id = org.get();
        if self.active.contains(&id) {
            Ok(OrgStatus::Active)
        } else if self.inactive.contains(&id) {
            Ok(OrgStatus::Inactive)
        } else {
            Ok(OrgStatus::Unknown)
        }
    }
}

/// Control-plane actor. `binding_admin` is an explicit grant checked here;
/// its contents/assignment live in the existing application authorization
/// model (no new RBAC). Administering bindings never confers tenant identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryActor {
    pub actor_id: ActorId,
    pub binding_admin: bool,
}

impl RegistryActor {
    pub fn binding_admin(actor_id: ActorId) -> Self {
        Self {
            actor_id,
            binding_admin: true,
        }
    }

    pub fn reader(actor_id: ActorId) -> Self {
        Self {
            actor_id,
            binding_admin: false,
        }
    }

    fn require_admin(&self) -> Result<(), Denial> {
        if self.binding_admin {
            Ok(())
        } else {
            Err(Denial::Unauthorized)
        }
    }
}

/// Persistence boundary for bindings and history. Implementations enforce the
/// uniqueness invariants at the storage layer (partial unique indexes in
/// PostgreSQL; locked check-then-write in memory) so concurrent attempts
/// cannot both become active. Constraint violations surface as
/// [`Denial::InvalidInput`]: fail-closed, never silent reassignment.
#[allow(async_fn_in_trait)]
pub trait RegistryStore: Send + Sync {
    async fn insert_binding(&self, binding: &TenantBinding) -> Result<(), Denial>;
    async fn load_binding(&self, tenant: &TenantId) -> Result<Option<TenantBinding>, Denial>;
    async fn active_binding_for_org(
        &self,
        org: &OrganizationId,
    ) -> Result<Option<TenantBinding>, Denial>;
    /// Status/successor/timestamp changes only; identity fields immutable.
    async fn update_binding(&self, binding: &TenantBinding) -> Result<(), Denial>;
    async fn append_history(&self, entry: &HistoryEntry) -> Result<i64, Denial>;
    async fn history_for_tenant(&self, tenant: &TenantId) -> Result<Vec<HistoryEntry>, Denial>;
    async fn active_tenants(&self) -> Result<Vec<TenantId>, Denial>;
}

/// In-memory contract carrier (tests, local development). Same rules as the
/// durable adapter; one lock held across each check-then-write so races fail
/// closed identically.
#[derive(Debug, Default)]
pub struct MemoryRegistryStore {
    state: Mutex<MemoryState>,
}

#[derive(Debug, Default)]
struct MemoryState {
    bindings: BTreeMap<String, TenantBinding>,
    history: Vec<HistoryEntry>,
    next_history_id: i64,
}

impl MemoryRegistryStore {
    /// Fails the write when another active binding already covers the org.
    fn check_org_free(state: &MemoryState, binding: &TenantBinding) -> Result<(), Denial> {
        let clash = state.bindings.values().any(|other| {
            other.organization_id == binding.organization_id
                && other.status == BindingStatus::Active
                && other.tenant_id.as_str() != binding.tenant_id.as_str()
        });
        if clash {
            return Err(Denial::InvalidInput);
        }
        Ok(())
    }
}

impl RegistryStore for MemoryRegistryStore {
    async fn insert_binding(&self, binding: &TenantBinding) -> Result<(), Denial> {
        let mut state = self.state.lock().map_err(|_| Denial::Storage)?;
        if state.bindings.contains_key(binding.tenant_id.as_str()) {
            return Err(Denial::InvalidInput);
        }
        if binding.status == BindingStatus::Active {
            Self::check_org_free(&state, binding)?;
        }
        state
            .bindings
            .insert(binding.tenant_id.as_str().to_owned(), binding.clone());
        Ok(())
    }

    async fn load_binding(&self, tenant: &TenantId) -> Result<Option<TenantBinding>, Denial> {
        let state = self.state.lock().map_err(|_| Denial::Storage)?;
        Ok(state.bindings.get(tenant.as_str()).cloned())
    }

    async fn active_binding_for_org(
        &self,
        org: &OrganizationId,
    ) -> Result<Option<TenantBinding>, Denial> {
        let state = self.state.lock().map_err(|_| Denial::Storage)?;
        Ok(state
            .bindings
            .values()
            .find(|b| b.organization_id == *org && b.status == BindingStatus::Active)
            .cloned())
    }

    async fn update_binding(&self, binding: &TenantBinding) -> Result<(), Denial> {
        let mut state = self.state.lock().map_err(|_| Denial::Storage)?;
        let current = state
            .bindings
            .get(binding.tenant_id.as_str())
            .ok_or(Denial::InvalidInput)?;
        if current.organization_id != binding.organization_id {
            return Err(Denial::InvalidInput);
        }
        if binding.status == BindingStatus::Active {
            Self::check_org_free(&state, binding)?;
        }
        state
            .bindings
            .insert(binding.tenant_id.as_str().to_owned(), binding.clone());
        Ok(())
    }

    async fn append_history(&self, entry: &HistoryEntry) -> Result<i64, Denial> {
        let mut state = self.state.lock().map_err(|_| Denial::Storage)?;
        state.next_history_id += 1;
        let mut stored = entry.clone();
        stored.id = state.next_history_id;
        state.history.push(stored);
        Ok(state.next_history_id)
    }

    async fn history_for_tenant(&self, tenant: &TenantId) -> Result<Vec<HistoryEntry>, Denial> {
        let state = self.state.lock().map_err(|_| Denial::Storage)?;
        Ok(state
            .history
            .iter()
            .filter(|e| e.tenant_id.as_str() == tenant.as_str())
            .cloned()
            .collect())
    }

    async fn active_tenants(&self) -> Result<Vec<TenantId>, Denial> {
        let state = self.state.lock().map_err(|_| Denial::Storage)?;
        Ok(state
            .bindings
            .values()
            .filter(|b| b.status == BindingStatus::Active)
            .map(|b| b.tenant_id.clone())
            .collect())
    }
}

/// Tenant registry service: lifecycle enforcement over a [`RegistryStore`].
/// Stateless across calls except through the store; safe to share (`Arc`).
pub struct TenantRegistry<S: RegistryStore> {
    store: S,
    orgs: Arc<dyn OrganizationSource>,
    trusted_issuer: String,
}

impl<S: RegistryStore> TenantRegistry<S> {
    pub fn new(store: S, orgs: Arc<dyn OrganizationSource>, trusted_issuer: String) -> Self {
        Self {
            store,
            orgs,
            trusted_issuer,
        }
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    /// Guard against locally derived tenant strings. The registry never
    /// invents identity; a deterministic `org:<digits>` value is unevidenced
    /// minting and is rejected even when well-formed.
    fn reject_derived_tenant(tenant: &TenantId) -> Result<(), Denial> {
        let value = tenant.as_str();
        if let Some(rest) = value.strip_prefix("org:")
            && !rest.is_empty()
            && rest.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(Denial::InvalidInput);
        }
        Ok(())
    }

    /// Reasons are operator audit trail: validate before any state change so
    /// a missing reason can never leave a transition half-applied.
    fn require_reason(reason: &str) -> Result<(), Denial> {
        if reason.trim().is_empty() {
            return Err(Denial::InvalidInput);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn history(
        tenant: &TenantId,
        transition: Transition,
        prev: Option<BindingStatus>,
        new: BindingStatus,
        actor: &RegistryActor,
        at_secs: u64,
        reason: &str,
        successor: Option<TenantId>,
    ) -> Result<HistoryEntry, Denial> {
        if reason.trim().is_empty() {
            return Err(Denial::InvalidInput);
        }
        Ok(HistoryEntry {
            id: 0,
            tenant_id: tenant.clone(),
            transition,
            prev_status: prev,
            new_status: new,
            actor: actor.actor_id.as_str().to_owned(),
            at_secs,
            reason: reason.trim().to_owned(),
            successor,
        })
    }

    /// Create a `provisioned` binding. Requires: admin actor, known active
    /// org, well-formed IdP-issued tenant string from the trusted issuer,
    /// and no existing row or active binding on either side.
    #[allow(clippy::too_many_arguments)]
    pub async fn provision(
        &self,
        actor: &RegistryActor,
        org: OrganizationId,
        tenant: TenantId,
        authority: AuthorityMeta,
        reason: &str,
        now_secs: u64,
    ) -> Result<TenantBinding, Denial> {
        actor.require_admin()?;
        Self::require_reason(reason)?;
        Self::reject_derived_tenant(&tenant)?;
        authority.validate(&self.trusted_issuer)?;
        match self.orgs.org_status(&org)? {
            OrgStatus::Active => {}
            OrgStatus::Inactive | OrgStatus::Unknown => return Err(Denial::InvalidInput),
        }
        if self.store.load_binding(&tenant).await?.is_some() {
            return Err(Denial::InvalidInput);
        }
        if self.store.active_binding_for_org(&org).await?.is_some() {
            return Err(Denial::InvalidInput);
        }
        let binding = TenantBinding {
            tenant_id: tenant.clone(),
            organization_id: org,
            status: BindingStatus::Provisioned,
            authority,
            created_at_secs: now_secs,
            updated_at_secs: now_secs,
            successor: None,
        };
        self.store.insert_binding(&binding).await?;
        let entry = Self::history(
            &tenant,
            Transition::Provision,
            None,
            BindingStatus::Provisioned,
            actor,
            now_secs,
            reason,
            None,
        )?;
        self.store.append_history(&entry).await?;
        Ok(binding)
    }

    /// Shared transition engine with an explicit allowed-previous set, so the
    /// recorded [`Transition`] label always matches the actual state change
    /// (e.g. only `Suspended → Active` may record `Reactivate`).
    #[allow(clippy::too_many_arguments)]
    async fn transition_from(
        &self,
        actor: &RegistryActor,
        tenant: &TenantId,
        allowed_prev: &[BindingStatus],
        next: BindingStatus,
        transition: Transition,
        reason: &str,
        now_secs: u64,
    ) -> Result<TenantBinding, Denial> {
        actor.require_admin()?;
        Self::require_reason(reason)?;
        let mut binding = self
            .store
            .load_binding(tenant)
            .await?
            .ok_or(Denial::InvalidInput)?;
        if !allowed_prev.contains(&binding.status) || !binding.status.can_transition_to(next) {
            return Err(Denial::InvalidInput);
        }
        if !binding.status.can_transition_to(next) {
            return Err(Denial::InvalidInput);
        }
        if matches!(next, BindingStatus::Active)
            && !matches!(
                self.orgs.org_status(&binding.organization_id)?,
                OrgStatus::Active
            )
        {
            return Err(Denial::InvalidInput);
        }
        let prev = binding.status;
        binding.status = next;
        binding.updated_at_secs = now_secs;
        self.store.update_binding(&binding).await?;
        let entry = Self::history(
            tenant,
            transition,
            Some(prev),
            next,
            actor,
            now_secs,
            reason,
            None,
        )?;
        self.store.append_history(&entry).await?;
        Ok(binding)
    }

    pub async fn activate(
        &self,
        actor: &RegistryActor,
        tenant: &TenantId,
        reason: &str,
        now_secs: u64,
    ) -> Result<TenantBinding, Denial> {
        self.transition_from(
            actor,
            tenant,
            &[BindingStatus::Provisioned],
            BindingStatus::Active,
            Transition::Activate,
            reason,
            now_secs,
        )
        .await
    }

    pub async fn suspend(
        &self,
        actor: &RegistryActor,
        tenant: &TenantId,
        reason: &str,
        now_secs: u64,
    ) -> Result<TenantBinding, Denial> {
        self.transition_from(
            actor,
            tenant,
            &[BindingStatus::Active],
            BindingStatus::Suspended,
            Transition::Suspend,
            reason,
            now_secs,
        )
        .await
    }

    pub async fn reactivate(
        &self,
        actor: &RegistryActor,
        tenant: &TenantId,
        reason: &str,
        now_secs: u64,
    ) -> Result<TenantBinding, Denial> {
        self.transition_from(
            actor,
            tenant,
            &[BindingStatus::Suspended],
            BindingStatus::Active,
            Transition::Reactivate,
            reason,
            now_secs,
        )
        .await
    }

    pub async fn retire(
        &self,
        actor: &RegistryActor,
        tenant: &TenantId,
        reason: &str,
        now_secs: u64,
    ) -> Result<TenantBinding, Denial> {
        self.transition_from(
            actor,
            tenant,
            &[BindingStatus::Active, BindingStatus::Suspended],
            BindingStatus::Retired,
            Transition::Retire,
            reason,
            now_secs,
        )
        .await
    }

    /// Replace `old` with a distinct IdP-issued `new` string: the old binding
    /// retires with the successor recorded, and the successor is provisioned
    /// (activation stays a separate operator step). Retired strings are never
    /// accepted as the successor.
    pub async fn replace(
        &self,
        actor: &RegistryActor,
        old: &TenantId,
        new: TenantId,
        authority: AuthorityMeta,
        reason: &str,
        now_secs: u64,
    ) -> Result<(TenantBinding, TenantBinding), Denial> {
        actor.require_admin()?;
        Self::require_reason(reason)?;
        Self::reject_derived_tenant(&new)?;
        authority.validate(&self.trusted_issuer)?;
        if old.as_str() == new.as_str() {
            return Err(Denial::InvalidInput);
        }
        let mut current = self
            .store
            .load_binding(old)
            .await?
            .ok_or(Denial::InvalidInput)?;
        let prev_status = current.status;
        if !matches!(
            prev_status,
            BindingStatus::Active | BindingStatus::Suspended
        ) {
            return Err(Denial::InvalidInput);
        }
        if !matches!(
            self.orgs.org_status(&current.organization_id)?,
            OrgStatus::Active
        ) {
            return Err(Denial::InvalidInput);
        }
        if self.store.load_binding(&new).await?.is_some() {
            return Err(Denial::InvalidInput);
        }
        // Insert the successor first: the old row's successor reference must
        // already exist (foreign key), and a provisioned row conflicts with
        // nothing since uniqueness only constrains active bindings.
        let next = TenantBinding {
            tenant_id: new.clone(),
            organization_id: current.organization_id,
            status: BindingStatus::Provisioned,
            authority,
            created_at_secs: now_secs,
            updated_at_secs: now_secs,
            successor: None,
        };
        self.store.insert_binding(&next).await?;
        let provision_entry = Self::history(
            &new,
            Transition::Provision,
            None,
            BindingStatus::Provisioned,
            actor,
            now_secs,
            reason,
            None,
        )?;
        self.store.append_history(&provision_entry).await?;
        current.status = BindingStatus::Retired;
        current.successor = Some(new.clone());
        current.updated_at_secs = now_secs;
        self.store.update_binding(&current).await?;
        let retire_entry = Self::history(
            old,
            Transition::Replace,
            Some(prev_status),
            BindingStatus::Retired,
            actor,
            now_secs,
            reason,
            Some(new.clone()),
        )?;
        self.store.append_history(&retire_entry).await?;
        Ok((current, next))
    }

    /// History note without status change (org rename, suspension proposal,
    /// repair notes). The binding must be byte-identical afterwards except
    /// for nothing: this method touches history only.
    pub async fn correct(
        &self,
        actor: &RegistryActor,
        tenant: &TenantId,
        reason: &str,
        now_secs: u64,
    ) -> Result<HistoryEntry, Denial> {
        actor.require_admin()?;
        Self::require_reason(reason)?;
        let binding = self
            .store
            .load_binding(tenant)
            .await?
            .ok_or(Denial::InvalidInput)?;
        let entry = Self::history(
            tenant,
            Transition::Correct,
            Some(binding.status),
            binding.status,
            actor,
            now_secs,
            reason,
            None,
        )?;
        let id = self.store.append_history(&entry).await?;
        Ok(HistoryEntry { id, ..entry })
    }

    /// Org deactivation proposes (never performs) suspension: a `Correct`
    /// entry is recorded and the binding stays exactly as it was. The
    /// operator then confirms via [`Self::suspend`].
    pub async fn propose_suspension_on_org_deactivated(
        &self,
        actor: &RegistryActor,
        org: OrganizationId,
        reason: &str,
        now_secs: u64,
    ) -> Result<Option<TenantBinding>, Denial> {
        actor.require_admin()?;
        let Some(binding) = self.store.active_binding_for_org(&org).await? else {
            return Ok(None);
        };
        self.correct(actor, &binding.tenant_id, reason, now_secs)
            .await?;
        Ok(Some(binding))
    }

    /// Validated active-tenant set for the placement-provisioning feed.
    /// A view, not authority: manifests and the gate stay enforcement.
    pub async fn active_tenants(&self, actor: &RegistryActor) -> Result<Vec<TenantId>, Denial> {
        actor.require_admin()?;
        self.store.active_tenants().await
    }

    pub async fn binding_of(
        &self,
        actor: &RegistryActor,
        tenant: &TenantId,
    ) -> Result<Option<TenantBinding>, Denial> {
        actor.require_admin()?;
        self.store.load_binding(tenant).await
    }

    pub async fn history_of(
        &self,
        actor: &RegistryActor,
        tenant: &TenantId,
    ) -> Result<Vec<HistoryEntry>, Denial> {
        actor.require_admin()?;
        self.store.history_for_tenant(tenant).await
    }

    /// Population-readiness verdict for one (org, tenant) pair: organization
    /// active, binding active on that pair, and tenant placed (placement
    /// comes from the caller, never from this registry). `Ok(false)` means
    /// ineligible-by-rule; `Err` means the check itself could not run.
    pub async fn population_ready(
        &self,
        actor: &RegistryActor,
        org: OrganizationId,
        tenant: &TenantId,
        tenant_placed: bool,
    ) -> Result<bool, Denial> {
        actor.require_admin()?;
        if !tenant_placed {
            return Ok(false);
        }
        if !matches!(self.orgs.org_status(&org)?, OrgStatus::Active) {
            return Ok(false);
        }
        let ready = matches!(
            self.store.load_binding(tenant).await?,
            Some(binding)
                if binding.organization_id == org
                    && binding.status == BindingStatus::Active
        );
        Ok(ready)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_transition_table_matches_charter() {
        use BindingStatus::*;
        assert!(Provisioned.can_transition_to(Active));
        assert!(Active.can_transition_to(Suspended));
        assert!(Suspended.can_transition_to(Active));
        assert!(Active.can_transition_to(Retired));
        assert!(Suspended.can_transition_to(Retired));
        assert!(!Provisioned.can_transition_to(Provisioned));
        assert!(!Provisioned.can_transition_to(Suspended));
        assert!(!Provisioned.can_transition_to(Retired));
        assert!(!Active.can_transition_to(Provisioned));
        assert!(!Suspended.can_transition_to(Suspended));
        assert!(!Suspended.can_transition_to(Provisioned));
        assert!(!Retired.can_transition_to(Active));
        assert!(!Retired.can_transition_to(Suspended));
        assert!(!Retired.can_transition_to(Retired));
        assert!(!Retired.can_transition_to(Provisioned));
        assert!(!Active.can_transition_to(Active));
    }

    #[test]
    fn derived_tenant_strings_rejected() {
        assert!(
            TenantRegistry::<MemoryRegistryStore>::reject_derived_tenant(
                &TenantId::parse("org:1").unwrap()
            )
            .is_err()
        );
        assert!(
            TenantRegistry::<MemoryRegistryStore>::reject_derived_tenant(
                &TenantId::parse("tenant.00").unwrap()
            )
            .is_ok()
        );
        assert!(
            TenantRegistry::<MemoryRegistryStore>::reject_derived_tenant(
                &TenantId::parse("organization-7").unwrap()
            )
            .is_ok()
        );
    }

    #[test]
    fn organization_id_rejects_non_positive() {
        assert!(OrganizationId::new(0).is_err());
        assert!(OrganizationId::new(-3).is_err());
        assert_eq!(OrganizationId::new(1).unwrap().get(), 1);
    }
}
