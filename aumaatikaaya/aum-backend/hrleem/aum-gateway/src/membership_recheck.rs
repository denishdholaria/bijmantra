use crate::AuthenticatedUser;
use aum_admin::{MembershipResolver, ResolvedMembership};
use axum::http::StatusCode;
use std::sync::Arc;
use uuid::Uuid;

/// Request-scoped revalidation for handlers that await an external resource
/// before serving protected content. Resolves membership using the same
/// identity and resolver as the initial gateway check.
#[derive(Clone)]
pub struct MembershipRecheck {
    resolver: Arc<dyn MembershipResolver>,
    user_id: Uuid,
    organization_id: Uuid,
    tenant_id: Uuid,
}

impl MembershipRecheck {
    pub(crate) fn new(
        resolver: Arc<dyn MembershipResolver>,
        original: &ResolvedMembership,
    ) -> Self {
        Self {
            resolver,
            user_id: original.user_id,
            organization_id: original.organization_id,
            tenant_id: original.tenant_id,
        }
    }

    /// Internal account resolved by the gateway for this request, including OIDC logins.
    /// This reads the initial resolution and does not refresh permissions.
    pub fn account_id(&self, user: &AuthenticatedUser) -> Result<Uuid, StatusCode> {
        if user.tenant_id != Some(self.tenant_id) {
            return Err(StatusCode::FORBIDDEN);
        }
        Ok(self.user_id)
    }

    /// Require the same account, organization, tenant and grant at both checks.
    pub async fn require(
        &self,
        user: &AuthenticatedUser,
        permission: &str,
    ) -> Result<(), StatusCode> {
        if !user.permissions.iter().any(|p| p == permission) {
            return Err(StatusCode::FORBIDDEN);
        }
        let current = self.resolve_current(user).await?;
        if !current.permissions.iter().any(|p| p == permission) {
            return Err(StatusCode::FORBIDDEN);
        }
        Ok(())
    }

    /// Check a longer-running request whose authorized operations were selected
    /// from the caller's original grants. Any revoked grant invalidates the plan.
    pub async fn require_current(&self, user: &AuthenticatedUser) -> Result<(), StatusCode> {
        let current = self.resolve_current(user).await?;
        if !user
            .permissions
            .iter()
            .all(|grant| current.permissions.contains(grant))
        {
            return Err(StatusCode::FORBIDDEN);
        }
        Ok(())
    }

    async fn resolve_current(
        &self,
        user: &AuthenticatedUser,
    ) -> Result<ResolvedMembership, StatusCode> {
        self.account_id(user)?;
        let current = self
            .resolver
            .resolve(&user.issuer, &user.subject, &user.tenant_claim)
            .await
            .map_err(|_| StatusCode::FORBIDDEN)?;
        if current.user_id != self.user_id
            || current.organization_id != self.organization_id
            || current.tenant_id != self.tenant_id
        {
            return Err(StatusCode::FORBIDDEN);
        }
        Ok(current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aum_contracts::{ContractError, Result};

    struct Resolver(Option<ResolvedMembership>);

    #[async_trait::async_trait]
    impl MembershipResolver for Resolver {
        async fn resolve(
            &self,
            issuer: &str,
            subject: &str,
            claim: &str,
        ) -> Result<ResolvedMembership> {
            assert_eq!(
                (issuer, subject, claim),
                ("fixture-issuer", "reader", "fixture-org")
            );
            self.0.clone().ok_or(ContractError::NotFound)
        }
    }

    #[tokio::test]
    async fn recheck_requires_a_continuing_membership_and_specific_grant() {
        let original = ResolvedMembership {
            user_id: Uuid::now_v7(),
            tenant_id: Uuid::now_v7(),
            organization_id: Uuid::now_v7(),
            permissions: vec!["read".into()],
            is_admin: true,
        };
        let mut user = AuthenticatedUser {
            issuer: "fixture-issuer".into(),
            subject: "reader".into(),
            tenant_claim: "fixture-org".into(),
            tenant_id: Some(original.tenant_id),
            permissions: original.permissions.clone(),
            is_admin: true,
            email: String::new(),
        };
        let check = |current| MembershipRecheck::new(Arc::new(Resolver(current)), &original);
        assert_eq!(
            check(Some(original.clone())).require(&user, "read").await,
            Ok(())
        );
        for current in [
            None,
            Some(ResolvedMembership {
                permissions: vec!["write".into()],
                ..original.clone()
            }),
            Some(ResolvedMembership {
                user_id: Uuid::now_v7(),
                ..original.clone()
            }),
            Some(ResolvedMembership {
                organization_id: Uuid::now_v7(),
                ..original.clone()
            }),
            Some(ResolvedMembership {
                tenant_id: Uuid::now_v7(),
                ..original.clone()
            }),
        ] {
            assert_eq!(
                check(current.clone()).require_current(&user).await,
                Err(StatusCode::FORBIDDEN)
            );
            assert_eq!(
                check(current).require(&user, "read").await,
                Err(StatusCode::FORBIDDEN)
            );
        }
        assert_eq!(
            check(Some(original.clone())).require_current(&user).await,
            Ok(())
        );
        assert_eq!(check(None).account_id(&user), Ok(original.user_id));
        user.tenant_id = Some(Uuid::now_v7());
        assert_eq!(check(None).account_id(&user), Err(StatusCode::FORBIDDEN));
        user.tenant_id = Some(original.tenant_id);
        user.permissions.clear();
        assert_eq!(
            check(Some(original.clone())).require(&user, "read").await,
            Err(StatusCode::FORBIDDEN)
        );
    }
}
