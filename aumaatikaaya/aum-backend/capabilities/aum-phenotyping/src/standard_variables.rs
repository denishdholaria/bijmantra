//! Standard observation variable definitions and fieldbook links.

use async_trait::async_trait;
use aum_contracts::{ContractError, FieldTrait, Method, ObservationEditor, Result, Scale, Trait};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A reference to the definition in an external vocabulary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VariableReference {
    /// Identifier assigned by the source.
    pub id: String,
    /// Vocabulary or source-system identifier.
    pub source: String,
}

/// Definition created from existing vocabulary components.
#[derive(Debug, Deserialize)]
pub struct RegisterStandardVariable {
    /// Display label for the full observation variable.
    pub name: String,
    /// Shared trait identifier.
    pub trait_id: Uuid,
    /// Shared method identifier.
    pub method_id: Uuid,
    /// Shared scale identifier.
    pub scale_id: Uuid,
    /// Optional source vocabulary reference supplied by the author.
    pub external_reference: Option<VariableReference>,
}

/// Complete observation variable scoped to its owning organization.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StandardVariable {
    /// Stable observation-variable ID.
    pub id: Uuid,
    /// Display label.
    pub name: String,
    /// Trait being measured.
    pub r#trait: Trait,
    /// Method used to take the measurement.
    pub method: Method,
    /// Numeric scale and recorded unit.
    pub scale: Scale,
    /// Optional vocabulary reference.
    pub external_reference: Option<VariableReference>,
}

/// Filters admitted to the standard variable collection.
#[derive(Default)]
pub struct StandardVariableFilter {
    /// Match a variable ID.
    pub id: Option<Uuid>,
    /// Match a trait ID.
    pub trait_id: Option<Uuid>,
    /// Match a method ID.
    pub method_id: Option<Uuid>,
    /// Match a scale ID.
    pub scale_id: Option<Uuid>,
}

/// Scope and persist complete definitions and their fieldbook links.
#[async_trait]
pub trait StandardVariableStore: Send + Sync {
    /// Record an attributed definition from shared catalog components.
    async fn register_definition(
        &self,
        tenant: Uuid,
        input: RegisterStandardVariable,
        actor: ObservationEditor,
    ) -> Result<StandardVariable>;
    /// Read a tenant-scoped page and total.
    async fn definitions(
        &self,
        tenant: Uuid,
        filter: StandardVariableFilter,
        limit: usize,
        offset: usize,
    ) -> Result<(usize, Vec<StandardVariable>)>;
    /// Permanently associate a field trait with an approved variable for new measurements.
    async fn map_field_trait(
        &self,
        tenant: Uuid,
        field: Uuid,
        variable: Uuid,
        actor: ObservationEditor,
    ) -> Result<FieldTrait>;
}

pub(crate) fn validate_text(value: &str, limit: usize, field: &str) -> Result<String> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > limit || value.chars().any(char::is_control) {
        return Err(ContractError::Invalid(format!(
            "Provide {field} of 1 to {limit} characters without control characters"
        )));
    }
    Ok(value.to_owned())
}
