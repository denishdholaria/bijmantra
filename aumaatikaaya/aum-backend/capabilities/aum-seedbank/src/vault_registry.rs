//! Organization-scoped vault identities and original registration evidence.
use aum_contracts::{ContractError, Result};
use serde::{Deserialize, Serialize};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::{
    PgSeedBankStore, RegisterVault, Vault,
    movement_store::{LedgerTransaction, database_error},
};

/// Trusted identity and retry key supplied by the authenticated vault handler.
pub struct VaultRegistration {
    pub(crate) request_id: Uuid,
    pub(crate) reason: Option<String>,
    pub(crate) issuer: String,
    pub(crate) subject: String,
}

/// Server-recorded attribution for an organization vault.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VaultReceipt {
    request_id: Uuid,
    reason: Option<String>,
    actor_issuer: String,
    actor_subject: String,
    recorded_at_ms: i64,
}

fn valid(value: &str, max: usize) -> bool {
    !value.is_empty()
        && value.trim() == value
        && value.chars().count() <= max
        && !value.chars().any(char::is_control)
}

async fn select(
    tx: &mut Transaction<'_, Postgres>,
    tenant: Uuid,
    vault: Option<Uuid>,
    request: Option<Uuid>,
) -> Result<Vec<Vault>> {
    sqlx::query_as(
        "SELECT v.id, v.tenant_id, v.name, v.location, v.capacity,
            CASE WHEN r.request_id IS NULL THEN 'null'::jsonb ELSE jsonb_build_object(
                'request_id', r.request_id, 'reason', r.reason, 'actor_issuer', r.actor_issuer,
                'actor_subject', r.actor_subject, 'recorded_at_ms', (extract(epoch FROM r.recorded_at)*1000)::bigint
            ) END AS registration
         FROM seedbank_vaults v LEFT JOIN seedbank_vault_registrations r
              ON (v.tenant_id,v.id)=(r.tenant_id,r.vault_id)
         WHERE v.tenant_id=$1 AND ($2::uuid IS NULL OR v.id=$2)
           AND ($3::uuid IS NULL OR r.request_id=$3)
         ORDER BY v.location, v.name, v.id"
    ).bind(tenant).bind(vault).bind(request).fetch_all(&mut **tx).await.map_err(database_error)
}

impl PgSeedBankStore {
    pub(crate) async fn vault_records(
        &self,
        tenant: Uuid,
        vault: Option<Uuid>,
    ) -> Result<Vec<Vault>> {
        let mut tx = self
            .movement_tx(tenant, LedgerTransaction::Read { audited: false })
            .await?;
        let rows = select(&mut tx, tenant, vault, None).await?;
        tx.commit().await.map_err(database_error)?;
        Ok(rows)
    }

    pub(crate) async fn save_vault(
        &self,
        tenant: Uuid,
        input: RegisterVault,
        registration: Option<VaultRegistration>,
    ) -> Result<Vault> {
        if !valid(&input.name, 128)
            || input.location.as_deref().is_some_and(|s| !valid(s, 240))
            || input.capacity.is_some_and(|capacity| capacity <= 0)
            || registration.as_ref().is_some_and(|r| {
                r.request_id.is_nil() || r.reason.as_deref().is_some_and(|s| !valid(s, 240))
            })
        {
            return Err(ContractError::Invalid(
                "Invalid vault name, location, capacity or registration details".into(),
            ));
        }
        let mut tx = self
            .movement_tx(tenant, LedgerTransaction::Movement)
            .await?;
        // Serialize infrequent registrations within this tenant, including retries
        // and comparisons against labels predating registration receipts.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1,0))")
            .bind(format!("seedbank-vault:{tenant}"))
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        if let Some(attempt) = &registration
            && let Some(saved) = select(&mut tx, tenant, None, Some(attempt.request_id))
                .await?
                .pop()
        {
            if saved.name != input.name
                || saved.location != input.location
                || saved.capacity != input.capacity
                || !saved.registration.as_ref().is_some_and(|r| {
                    r.actor_issuer == attempt.issuer
                        && r.actor_subject == attempt.subject
                        && r.reason == attempt.reason
                })
            {
                return Err(ContractError::Conflict(
                    "This vault request has already been used".into(),
                ));
            }
            tx.commit().await.map_err(database_error)?;
            return Ok(saved);
        }
        if sqlx::query(
            "SELECT 1 FROM seedbank_vaults WHERE tenant_id=$1 AND lower(btrim(name))=lower($2)
                     AND lower(btrim(coalesce(location,'')))=lower(coalesce($3,''))",
        )
        .bind(tenant)
        .bind(&input.name)
        .bind(&input.location)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?
        .is_some()
        {
            return Err(ContractError::Conflict(
                "This vault name is already in use at that location".into(),
            ));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO seedbank_vaults (id,tenant_id,name,location,capacity) VALUES ($1,$2,$3,$4,$5)")
            .bind(id).bind(tenant).bind(&input.name).bind(&input.location).bind(input.capacity)
            .execute(&mut *tx).await.map_err(database_error)?;
        if let Some(attempt) = registration {
            sqlx::query("INSERT INTO seedbank_vault_registrations
                (tenant_id, request_id, vault_id, name, location, capacity, reason, actor_issuer, actor_subject)
                VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)")
                .bind(tenant).bind(attempt.request_id).bind(id).bind(input.name).bind(input.location)
                .bind(input.capacity).bind(attempt.reason).bind(attempt.issuer).bind(attempt.subject)
                .execute(&mut *tx).await.map_err(database_error)?;
        }
        let saved = select(&mut tx, tenant, Some(id), None)
            .await?
            .pop()
            .ok_or(ContractError::NotFound)?;
        tx.commit().await.map_err(database_error)?;
        Ok(saved)
    }
}
