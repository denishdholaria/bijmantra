use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};

/// {{MainType}} - {{main_type_purpose}}
///
/// Invariants:
/// - {{invariant_1}}
/// - {{invariant_2}}
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct {{MainType}} {
    // Core fields with invariants enforced by constructor
    id: String,
}

impl {{MainType}} {
    /// Create a new {{MainType}}.
    ///
    /// # Errors
    /// Returns `Error::Invalid{{Concept}}` if {{validation_condition}}.
    pub fn new(id: impl Into<String>) -> Result<Self> {
        let id = id.into();
        // Validate invariants
        if id.is_empty() {
            return Err(Error::Invalid{{Concept}} {
                reason: "id cannot be empty".to_string(),
            });
        }
        Ok(Self { id })
    }

    /// Get the identifier.
    pub fn id(&self) -> &str {
        &self.id
    }
}

impl std::fmt::Display for {{MainType}} {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{{MainType}}({})", self.id)
    }
}

impl std::str::FromStr for {{MainType}} {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        Self::new(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_valid() {
        let t = {{MainType}}::new("test-123").unwrap();
        assert_eq!(t.id(), "test-123");
    }

    #[test]
    fn new_empty_fails() {
        let err = {{MainType}}::new("").unwrap_err();
        assert!(matches!(err, Error::Invalid{{Concept}} { .. }));
    }
}