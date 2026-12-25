//! Seed bank capability: vaults, exchanges, inventory.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
use async_trait::async_trait;
use aum_contracts::{ContractError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

mod brapi_transactions;
mod lot_movement;
mod movement_store;
/// PostgreSQL-backed store implementations.
pub mod pg;
mod read_receipts;
mod vault_registry;
pub use vault_registry::{VaultReceipt, VaultRegistration};
/// REST API route handlers.
pub mod routes;
pub use brapi_transactions::{
    transaction_read_profile, transaction_routes, transaction_write_profile,
};
pub use lot_movement::movement_routes;
/// Re-export of PostgreSQL seed bank store.
pub use pg::PgSeedBankStore;
/// Re-export of route builder.
pub use routes::routes;

/// A seed bank vault.
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Vault {
    /// Vault ID.
    pub id: Uuid,
    /// Tenant ID.
    pub tenant_id: Uuid,
    /// Vault name.
    pub name: String,
    /// Vault location.
    pub location: Option<String>,
    /// Vault capacity.
    pub capacity: Option<i32>,
    /// Original registration evidence, if available to the reader.
    #[sqlx(json)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registration: Option<VaultReceipt>,
}
/// Registration input for a vault.
#[derive(Debug, Deserialize)]
pub struct RegisterVault {
    /// Vault name.
    pub name: String,
    /// Vault location.
    pub location: Option<String>,
    /// Vault capacity.
    pub capacity: Option<i32>,
}

/// A seed exchange.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Exchange {
    /// Exchange ID.
    pub id: Uuid,
    /// Tenant ID.
    pub tenant_id: Uuid,
    /// Accession ID.
    pub accession_id: Option<Uuid>,
    /// Partner name.
    pub partner: String,
    /// Exchange quantity.
    /// Exchange quantity.
    pub quantity: i32,
    /// Exchange status.
    pub status: String,
}
/// Registration input for a seed exchange.
#[derive(Debug, Deserialize)]
pub struct RegisterExchange {
    /// Accession ID.
    pub accession_id: Option<Uuid>,
    /// Partner name.
    pub partner: String,
    /// Exchange quantity.
    pub quantity: i32,
}

/// A seed bank inventory item.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryItem {
    /// Inventory ID.
    pub id: Uuid,
    /// Tenant ID.
    pub tenant_id: Uuid,
    /// Vault ID.
    pub vault_id: Option<Uuid>,
    /// Accession ID.
    pub accession_id: Option<Uuid>,
    /// Inventory quantity.
    pub quantity: i32,
    /// Initial viability percentage.
    pub initial_viability: Option<f64>,
    /// Current viability percentage.
    pub current_viability: Option<f64>,
    /// Last viability test date (ISO 8601).
    pub last_viability_test: Option<String>,
}
/// Registration input for seed bank inventory.
#[derive(Debug, Deserialize)]
pub struct RegisterInventory {
    /// Vault ID.
    pub vault_id: Option<Uuid>,
    /// Accession ID.
    pub accession_id: Option<Uuid>,
    /// Inventory quantity.
    pub quantity: i32,
    /// Initial viability percentage.
    pub initial_viability: Option<f64>,
    /// Current viability percentage.
    pub current_viability: Option<f64>,
    /// Last viability test date (ISO 8601).
    pub last_viability_test: Option<String>,
}

/// Store trait for seed bank.
#[async_trait]
pub trait SeedBankStore: Send + Sync {
    /// Register a new vault.
    async fn register_vault(&self, tenant_id: Uuid, input: RegisterVault) -> Result<Vault>;
    /// Persist the registration receipt and vault atomically. No in-memory fallback.
    async fn register_attributed_vault(
        &self,
        _tenant: Uuid,
        _input: RegisterVault,
        _registration: VaultRegistration,
    ) -> Result<Vault> {
        Err(ContractError::Internal(
            "Persistent vault registry unavailable".into(),
        ))
    }
    /// List all vaults.
    async fn list_vaults(&self, tenant_id: Uuid) -> Result<Vec<Vault>>;
    /// Get a vault by ID.
    async fn get_vault(&self, tenant_id: Uuid, id: Uuid) -> Result<Vault>;
    /// Register a new exchange.
    async fn register_exchange(&self, tenant_id: Uuid, input: RegisterExchange)
    -> Result<Exchange>;
    /// List all exchanges.
    async fn list_exchanges(&self, tenant_id: Uuid) -> Result<Vec<Exchange>>;
    /// Register new inventory.
    async fn register_inventory(
        &self,
        tenant_id: Uuid,
        input: RegisterInventory,
    ) -> Result<InventoryItem>;
    /// List all inventory.
    async fn list_inventory(&self, tenant_id: Uuid) -> Result<Vec<InventoryItem>>;
    /// Get seed bank statistics.
    async fn stats(&self, tenant_id: Uuid) -> Result<serde_json::Value>;
}

/// In-memory seed bank store for development and testing.
#[derive(Clone)]
pub struct InMemorySeedBankStore {
    vaults: Arc<Mutex<HashMap<Uuid, Vault>>>,
    exchanges: Arc<Mutex<Vec<Exchange>>>,
    inventory: Arc<Mutex<Vec<InventoryItem>>>,
    germplasm: Option<Arc<dyn aum_contracts::GermplasmStore>>,
}
impl Default for InMemorySeedBankStore {
    fn default() -> Self {
        Self::new()
    }
}
impl InMemorySeedBankStore {
    /// Create a new empty in-memory seed bank store.
    pub fn new() -> Self {
        Self {
            vaults: Arc::new(Mutex::new(HashMap::new())),
            exchanges: Arc::new(Mutex::new(Vec::new())),
            inventory: Arc::new(Mutex::new(Vec::new())),
            germplasm: None,
        }
    }
    /// Create a new in-memory store wired to the supplied germplasm store.
    pub fn new_with_store(germplasm: Arc<dyn aum_contracts::GermplasmStore>) -> Self {
        Self {
            vaults: Arc::new(Mutex::new(HashMap::new())),
            exchanges: Arc::new(Mutex::new(Vec::new())),
            inventory: Arc::new(Mutex::new(Vec::new())),
            germplasm: Some(germplasm),
        }
    }
    /// Supply the Germplasm store used for accession validation.
    pub fn set_germplasm_store(&mut self, store: Arc<dyn aum_contracts::GermplasmStore>) {
        self.germplasm = Some(store);
    }
}

#[async_trait]
impl SeedBankStore for InMemorySeedBankStore {
    async fn register_vault(&self, tenant_id: Uuid, input: RegisterVault) -> Result<Vault> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let v = Vault {
            id: Uuid::now_v7(),
            tenant_id,
            name: input.name,
            location: input.location,
            capacity: input.capacity,
            registration: None,
        };
        self.vaults.lock().unwrap().insert(v.id, v.clone());
        Ok(v)
    }
    async fn list_vaults(&self, tenant_id: Uuid) -> Result<Vec<Vault>> {
        Ok(self
            .vaults
            .lock()
            .unwrap()
            .values()
            .filter(|v| v.tenant_id == tenant_id)
            .cloned()
            .collect())
    }
    async fn get_vault(&self, tenant_id: Uuid, id: Uuid) -> Result<Vault> {
        self.vaults
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .filter(|v| v.tenant_id == tenant_id)
            .ok_or(ContractError::NotFound)
    }
    async fn register_exchange(
        &self,
        tenant_id: Uuid,
        input: RegisterExchange,
    ) -> Result<Exchange> {
        if let Some(aid) = input.accession_id
            && let Some(store) = &self.germplasm
        {
            store
                .get(tenant_id, aid)
                .await
                .map_err(|_| ContractError::Invalid("accession not found for tenant".into()))?;
        }
        let e = Exchange {
            id: Uuid::now_v7(),
            tenant_id,
            accession_id: input.accession_id,
            partner: input.partner,
            quantity: input.quantity,
            status: "pending".into(),
        };
        self.exchanges.lock().unwrap().push(e.clone());
        Ok(e)
    }
    async fn list_exchanges(&self, tenant_id: Uuid) -> Result<Vec<Exchange>> {
        Ok(self
            .exchanges
            .lock()
            .unwrap()
            .iter()
            .filter(|e| e.tenant_id == tenant_id)
            .cloned()
            .collect())
    }
    async fn register_inventory(
        &self,
        tenant_id: Uuid,
        input: RegisterInventory,
    ) -> Result<InventoryItem> {
        if let Some(vid) = input.vault_id {
            let vault = self.vaults.lock().unwrap().get(&vid).cloned();
            match vault {
                Some(v) if v.tenant_id == tenant_id => {}
                _ => return Err(ContractError::Invalid("vault not found for tenant".into())),
            }
        }
        if let Some(aid) = input.accession_id
            && let Some(store) = &self.germplasm
        {
            store
                .get(tenant_id, aid)
                .await
                .map_err(|_| ContractError::Invalid("accession not found for tenant".into()))?;
        }
        let i = InventoryItem {
            id: Uuid::now_v7(),
            tenant_id,
            vault_id: input.vault_id,
            accession_id: input.accession_id,
            quantity: input.quantity,
            initial_viability: input.initial_viability,
            current_viability: input.current_viability,
            last_viability_test: input.last_viability_test,
        };
        self.inventory.lock().unwrap().push(i.clone());
        Ok(i)
    }
    async fn list_inventory(&self, tenant_id: Uuid) -> Result<Vec<InventoryItem>> {
        Ok(self
            .inventory
            .lock()
            .unwrap()
            .iter()
            .filter(|i| i.tenant_id == tenant_id)
            .cloned()
            .collect())
    }
    async fn stats(&self, tenant_id: Uuid) -> Result<serde_json::Value> {
        let active_vaults = self
            .vaults
            .lock()
            .unwrap()
            .values()
            .filter(|v| v.tenant_id == tenant_id)
            .count();
        Ok(serde_json::json!({
            "total_accessions": 0,
            "active_vaults": active_vaults,
            "pending_viability": 0,
            "scheduled_regeneration": 0
        }))
    }
}

/// Application state for seed bank routes.
#[derive(Clone)]
pub struct AppState {
    /// Seed bank store handle.
    pub store: Arc<dyn SeedBankStore>,
}
