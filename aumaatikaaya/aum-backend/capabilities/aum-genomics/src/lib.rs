//! Genomics capability: variants and genomic data.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
//!
//! Concurrency note: in-memory stores in this crate use `Arc<Mutex<...>>` (shared store handles).
//! This is a deliberate, documented exception to BRE-001 §6.1 for in-memory development stores;
//! production uses `Pg*Store` adapters with single ownership. See the engineering standard §6.1
//! and §23 for the exception record.
/// Re-exports of genomics domain contracts.
pub mod interface;
/// PostgreSQL-backed store implementations.
pub mod pg;
/// REST API route handlers.
pub mod routes;
pub use pg::PgVariantStore;
pub use routes::ApiDoc;
pub use routes::routes;

use async_trait::async_trait;
use aum_contracts::{ContractError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

// Re-export contract types
pub use aum_contracts::{RegisterVariant, Variant, VariantStore};

/// Struct.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
pub struct GwasResult {
    /// Field.
    pub id: Uuid,
    /// Field.
    pub trait_name: String,
    /// Field.
    pub marker_name: String,
    /// Field.
    pub chromosome: String,
    /// Field.
    pub position: i64,
    /// Field.
    pub p_value: f64,
    /// Field.
    pub effect_size: f64,
}

/// Struct.
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
pub struct RegisterGwasResult {
    /// Field.
    pub trait_name: String,
    /// Field.
    pub marker_name: String,
    /// Field.
    pub chromosome: String,
    /// Field.
    pub position: i64,
    /// Field.
    pub p_value: f64,
    /// Field.
    pub effect_size: f64,
}

/// Struct.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
pub struct Qtl {
    /// Field.
    pub id: Uuid,
    /// Field.
    pub trait_name: String,
    /// Field.
    pub chromosome: String,
    /// Field.
    pub start_pos: i64,
    /// Field.
    pub end_pos: i64,
    /// Field.
    pub lod_score: f64,
    /// Field.
    pub r_squared: f64,
}

/// Struct.
#[derive(Debug, Deserialize, ts_rs::TS, utoipa::ToSchema)]
#[ts(export)]
pub struct RegisterQtl {
    /// Field.
    pub trait_name: String,
    /// Field.
    pub chromosome: String,
    /// Field.
    pub start_pos: i64,
    /// Field.
    pub end_pos: i64,
    /// Field.
    pub lod_score: f64,
    /// Field.
    pub r_squared: f64,
}

#[async_trait]
/// Store trait for genomics data.
pub trait GenomicsStore: Send + Sync {
    /// Method.
    async fn register_variant(&self, input: RegisterVariant) -> Result<Variant>;
    /// Method.
    async fn get_variant(&self, id: Uuid) -> Result<Variant>;
    /// Method.
    async fn list_variants(&self) -> Result<Vec<Variant>>;
    /// Method.
    async fn list_variants_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Variant>>;
    /// Method.
    async fn count_variants(&self) -> Result<usize>;
    /// Method.
    async fn delete_variant(&self, id: Uuid) -> Result<()>;
    /// Method.
    async fn register_gwas(&self, input: RegisterGwasResult) -> Result<GwasResult>;
    /// Method.
    async fn get_gwas(&self, id: Uuid) -> Result<GwasResult>;
    /// Method.
    async fn list_gwas(&self) -> Result<Vec<GwasResult>>;
    /// Method.
    async fn list_gwas_paginated(&self, limit: usize, offset: usize) -> Result<Vec<GwasResult>>;
    /// Method.
    async fn count_gwas(&self) -> Result<usize>;
    /// Method.
    async fn delete_gwas(&self, id: Uuid) -> Result<()>;
    /// Method.
    async fn register_qtl(&self, input: RegisterQtl) -> Result<Qtl>;
    /// Method.
    async fn get_qtl(&self, id: Uuid) -> Result<Qtl>;
    /// Method.
    async fn list_qtls(&self) -> Result<Vec<Qtl>>;
    /// Method.
    async fn list_qtls_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Qtl>>;
    /// Method.
    async fn count_qtls(&self) -> Result<usize>;
    /// Method.
    async fn delete_qtl(&self, id: Uuid) -> Result<()>;
}

// In-memory impl (delegates Variant to InMemoryVariantStore pattern)
/// In-memory genomics store for development and testing.
#[derive(Clone)]
pub struct InMemoryGenomicsStore {
    variants: Arc<Mutex<HashMap<Uuid, Variant>>>,
    gwas: Arc<Mutex<Vec<GwasResult>>>,
    qtls: Arc<Mutex<Vec<Qtl>>>,
}
impl Default for InMemoryGenomicsStore {
    fn default() -> Self {
        Self::new()
    }
}
impl InMemoryGenomicsStore {
    /// Create a new empty in-memory store.
    pub fn new() -> Self {
        Self {
            variants: Arc::new(Mutex::new(HashMap::new())),
            gwas: Arc::new(Mutex::new(Vec::new())),
            qtls: Arc::new(Mutex::new(Vec::new())),
        }
    }
}
#[async_trait]
impl GenomicsStore for InMemoryGenomicsStore {
    /// Method.
    async fn register_variant(&self, input: RegisterVariant) -> Result<Variant> {
        if input.name.trim().is_empty() {
            return Err(ContractError::Invalid("name required".into()));
        }
        let v = Variant {
            id: Uuid::now_v7(),
            name: input.name,
            chromosome: input.chromosome,
        };
        self.variants.lock().unwrap().insert(v.id, v.clone());
        Ok(v)
    }
    /// Method.
    async fn get_variant(&self, id: Uuid) -> Result<Variant> {
        self.variants
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    /// Method.
    async fn list_variants(&self) -> Result<Vec<Variant>> {
        Ok(self.variants.lock().unwrap().values().cloned().collect())
    }
    /// Method.
    async fn list_variants_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Variant>> {
        let all: Vec<Variant> = self.variants.lock().unwrap().values().cloned().collect();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    /// Method.
    async fn count_variants(&self) -> Result<usize> {
        Ok(self.variants.lock().unwrap().len())
    }
    /// Method.
    async fn delete_variant(&self, id: Uuid) -> Result<()> {
        if self.variants.lock().unwrap().remove(&id).is_none() {
            return Err(ContractError::NotFound);
        }
        Ok(())
    }
    /// Method.
    async fn register_gwas(&self, input: RegisterGwasResult) -> Result<GwasResult> {
        let g = GwasResult {
            id: Uuid::now_v7(),
            trait_name: input.trait_name,
            marker_name: input.marker_name,
            chromosome: input.chromosome,
            position: input.position,
            p_value: input.p_value,
            effect_size: input.effect_size,
        };
        self.gwas.lock().unwrap().push(g.clone());
        Ok(g)
    }
    /// Method.
    async fn get_gwas(&self, id: Uuid) -> Result<GwasResult> {
        self.gwas
            .lock()
            .unwrap()
            .iter()
            .find(|g| g.id == id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    /// Method.
    async fn list_gwas(&self) -> Result<Vec<GwasResult>> {
        Ok(self.gwas.lock().unwrap().clone())
    }
    /// Method.
    async fn list_gwas_paginated(&self, limit: usize, offset: usize) -> Result<Vec<GwasResult>> {
        let all: Vec<GwasResult> = self.gwas.lock().unwrap().clone();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    /// Method.
    async fn count_gwas(&self) -> Result<usize> {
        Ok(self.gwas.lock().unwrap().len())
    }
    /// Method.
    async fn delete_gwas(&self, id: Uuid) -> Result<()> {
        let mut g = self.gwas.lock().unwrap();
        let before = g.len();
        g.retain(|x| x.id != id);
        if g.len() == before {
            return Err(ContractError::NotFound);
        }
        Ok(())
    }
    /// Method.
    async fn register_qtl(&self, input: RegisterQtl) -> Result<Qtl> {
        let q = Qtl {
            id: Uuid::now_v7(),
            trait_name: input.trait_name,
            chromosome: input.chromosome,
            start_pos: input.start_pos,
            end_pos: input.end_pos,
            lod_score: input.lod_score,
            r_squared: input.r_squared,
        };
        self.qtls.lock().unwrap().push(q.clone());
        Ok(q)
    }
    /// Method.
    async fn get_qtl(&self, id: Uuid) -> Result<Qtl> {
        self.qtls
            .lock()
            .unwrap()
            .iter()
            .find(|q| q.id == id)
            .cloned()
            .ok_or(ContractError::NotFound)
    }
    /// Method.
    async fn list_qtls(&self) -> Result<Vec<Qtl>> {
        Ok(self.qtls.lock().unwrap().clone())
    }
    /// Method.
    async fn list_qtls_paginated(&self, limit: usize, offset: usize) -> Result<Vec<Qtl>> {
        let all: Vec<Qtl> = self.qtls.lock().unwrap().clone();
        Ok(all.into_iter().skip(offset).take(limit).collect())
    }
    /// Method.
    async fn count_qtls(&self) -> Result<usize> {
        Ok(self.qtls.lock().unwrap().len())
    }
    /// Method.
    async fn delete_qtl(&self, id: Uuid) -> Result<()> {
        let mut g = self.qtls.lock().unwrap();
        let before = g.len();
        g.retain(|x| x.id != id);
        if g.len() == before {
            return Err(ContractError::NotFound);
        }
        Ok(())
    }
}

// Also keep VariantStore impl for backward compat (aum-contracts trait)
#[async_trait]
impl VariantStore for InMemoryGenomicsStore {
    /// Method.
    async fn register(&self, input: RegisterVariant) -> Result<Variant> {
        self.register_variant(input).await
    }
    /// Method.
    async fn get(&self, id: Uuid) -> Result<Variant> {
        self.get_variant(id).await
    }
    /// Method.
    async fn list(&self) -> Result<Vec<Variant>> {
        self.list_variants().await
    }
}

/// Struct.
#[derive(Clone)]
pub struct AppState {
    /// Field.
    pub store: Arc<dyn GenomicsStore>,
}
