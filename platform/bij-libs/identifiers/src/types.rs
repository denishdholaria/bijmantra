use crate::error::{Error, Result};
use crate::validation;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::ops::Deref;
use std::str::FromStr;

/// Macro to define a standard identifier type with validation
macro_rules! define_std_id {
    ($name:ident, $doc:expr) => {
        #[doc = $doc]
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub struct $name(String);

        impl $name {
            /// Create a new identifier with validation.
            ///
            /// # Errors
            /// Returns `Error::Invalid` if the ID doesn't match the required pattern.
            pub fn new(id: impl Into<String>) -> Result<Self> {
                let id = id.into();
                validation::validate_std(&id)?;
                Ok(Self(id))
            }

            /// Get the raw identifier string.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl Deref for $name {
            type Target = str;

            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.0)
            }
        }

        impl FromStr for $name {
            type Err = Error;

            fn from_str(s: &str) -> Result<Self> {
                Self::new(s)
            }
        }

        impl Serialize for $name {
            fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
            where
                S: Serializer,
            {
                serializer.serialize_str(&self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
            where
                D: Deserializer<'de>,
            {
                let s = String::deserialize(deserializer)?;
                Self::new(s).map_err(serde::de::Error::custom)
            }
        }
    };
}

/// Macro to define a patterned identifier type (batch, experiment)
macro_rules! define_pattern_id {
    ($name:ident, $doc:expr, $validate_fn:expr) => {
        #[doc = $doc]
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub struct $name(String);

        impl $name {
            /// Create a new identifier with validation.
            ///
            /// # Errors
            /// Returns `Error::Invalid` if the ID doesn't match the required pattern.
            pub fn new(id: impl Into<String>) -> Result<Self> {
                let id = id.into();
                $validate_fn(&id)?;
                Ok(Self(id))
            }

            /// Get the raw identifier string.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl Deref for $name {
            type Target = str;

            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.0)
            }
        }

        impl FromStr for $name {
            type Err = Error;

            fn from_str(s: &str) -> Result<Self> {
                Self::new(s)
            }
        }

        impl Serialize for $name {
            fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
            where
                S: Serializer,
            {
                serializer.serialize_str(&self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
            where
                D: Deserializer<'de>,
            {
                let s = String::deserialize(deserializer)?;
                Self::new(s).map_err(serde::de::Error::custom)
            }
        }
    };
}

/// Macro to define a generic identifier with custom pattern
macro_rules! define_generic_id {
    ($name:ident, $doc:expr) => {
        #[doc = $doc]
        #[derive(Debug, Clone)]
        pub struct $name {
            value: String,
            pattern_str: &'static str,
            pattern: &'static regex::Regex,
        }

        impl $name {
            /// Create a new generic identifier with a custom pattern.
            ///
            /// # Errors
            /// Returns `Error::Invalid` if the ID doesn't match the pattern.
            pub fn new(id: impl Into<String>, pattern: &'static regex::Regex) -> Result<Self> {
                let id = id.into();
                validation::validate_custom(&id, pattern, stringify!($name))?;
                Ok(Self {
                    value: id,
                    pattern_str: pattern.as_str(),
                    pattern,
                })
            }

            /// Get the raw identifier string.
            pub fn as_str(&self) -> &str {
                &self.value
            }

            /// Get the pattern string used for validation.
            pub fn pattern_str(&self) -> &str {
                self.pattern_str
            }

            /// Get the compiled pattern used for validation.
            pub fn pattern(&self) -> &'static regex::Regex {
                self.pattern
            }
        }

        impl PartialEq for $name {
            fn eq(&self, other: &Self) -> bool {
                self.value == other.value && self.pattern_str == other.pattern_str
            }
        }

        impl Eq for $name {}

        impl Hash for $name {
            fn hash<H: Hasher>(&self, state: &mut H) {
                self.value.hash(state);
                self.pattern_str.hash(state);
            }
        }

        impl Deref for $name {
            type Target = str;

            fn deref(&self) -> &Self::Target {
                &self.value
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.value
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.value)
            }
        }

        impl FromStr for $name {
            type Err = Error;

            fn from_str(s: &str) -> Result<Self> {
                // Cannot implement FromStr without a default pattern
                // Use new() with explicit pattern instead
                Err(Error::Invalid {
                    reason: "GenericId requires explicit pattern; use GenericId::new(id, pattern)".to_string(),
                })
            }
        }

        impl Serialize for $name {
            fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
            where
                S: Serializer,
            {
                serializer.serialize_str(&self.value)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
            where
                D: Deserializer<'de>,
            {
                // Cannot deserialize without pattern — use serde_impl module for custom deserialization
                Err(serde::de::Error::custom(
                    "GenericId cannot be deserialized directly; use serde_impl::GenericIdWrapper",
                ))
            }
        }
    };
}

// Define standard identifier types
define_std_id!(
    FieldId,
    "Agricultural field identifier. Pattern: ^[a-z][a-z0-9-]{2,63}$"
);
define_std_id!(
    SampleId,
    "Sample identifier (soil, tissue, water, etc.). Pattern: ^[a-z][a-z0-9-]{2,63}$"
);
define_std_id!(
    DeviceId,
    "IoT device/sensor identifier. Pattern: ^[a-z][a-z0-9-]{2,63}$"
);
define_std_id!(
    OrganizationId,
    "Organization/tenant/farm identifier. Pattern: ^[a-z][a-z0-9-]{2,63}$"
);
define_std_id!(
    UserId,
    "Human user identifier. Pattern: ^[a-z][a-z0-9-]{2,63}$"
);
define_std_id!(
    AssetId,
    "Asset/file/image/model identifier. Pattern: ^[a-z][a-z0-9-]{2,63}$"
);

// Define patterned identifier types
define_pattern_id!(
    BatchId,
    "Processing batch identifier. Pattern: ^batch-YYYYMMDD-xxxxxx$",
    validation::validate_batch
);
define_pattern_id!(
    ExperimentId,
    "Research experiment identifier. Pattern: ^exp-YYYYMMDD-xxxxxx$",
    validation::validate_experiment
);

// Define generic identifier
define_generic_id!(
    GenericId,
    "Generic identifier with custom validation pattern"
);

/// Serde support module for types that need custom serialization
#[cfg(feature = "serde")]
pub mod serde_impl {
    use super::*;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    /// Wrapper for GenericId that includes pattern in serialized form
    #[derive(Serialize, Deserialize)]
    pub struct GenericIdWrapper {
        value: String,
        pattern: String,
    }

    impl GenericIdWrapper {
        pub fn into_generic_id(self) -> Result<GenericId> {
            let pattern = regex::Regex::new(&self.pattern).map_err(|e| Error::Invalid {
                reason: format!("invalid pattern regex: {e}"),
            })?;
            GenericId::new(self.value, Box::leak(Box::new(pattern)))
        }
    }

    impl From<GenericId> for GenericIdWrapper {
        fn from(id: GenericId) -> Self {
            let pattern = id.pattern_str().to_string();
            let value = id.value;
            Self { value, pattern }
        }
    }
}