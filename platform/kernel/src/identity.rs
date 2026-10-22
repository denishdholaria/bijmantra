//! Stable identity strings used on every wire.
//!
//! Newtypes exist so a tenant id cannot be passed where a shard id is required.
//! Parsing fails closed on empty values.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::denial::Denial;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CellTypeId(String);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct InstanceId(String);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ShardId(String);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TenantId(String);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ActorId(String);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CapabilityId(String);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct IdempotencyKey(String);

macro_rules! id_impl {
    ($name:ident) => {
        impl $name {
            pub fn parse(value: impl AsRef<str>) -> Result<Self, Denial> {
                let trimmed = value.as_ref().trim();
                if trimmed.is_empty() {
                    Err(Denial::InvalidInput)
                } else {
                    Ok(Self(trimmed.to_owned()))
                }
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl FromStr for $name {
            type Err = Denial;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                Self::parse(value)
            }
        }
    };
}

id_impl!(CellTypeId);
id_impl!(InstanceId);
id_impl!(ShardId);
id_impl!(TenantId);
id_impl!(ActorId);
id_impl!(CapabilityId);

impl IdempotencyKey {
    /// 8–128 ASCII token characters. Same rule as the retained prototype
    /// contract so existing clients can keep their keys.
    pub fn parse(value: impl AsRef<str>) -> Result<Self, Denial> {
        let trimmed = value.as_ref().trim();
        let valid_len = (8..=128).contains(&trimmed.len());
        let valid_chars = trimmed
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'));
        if valid_len && valid_chars {
            Ok(Self(trimmed.to_owned()))
        } else {
            Err(Denial::InvalidInput)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for IdempotencyKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for IdempotencyKey {
    type Err = Denial;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_identity_fails_closed() {
        assert_eq!(TenantId::parse("  ").unwrap_err(), Denial::InvalidInput);
    }

    #[test]
    fn short_idempotency_key_rejected() {
        assert_eq!(
            IdempotencyKey::parse("short").unwrap_err(),
            Denial::InvalidInput
        );
    }

    #[test]
    fn valid_idempotency_key_accepted() {
        assert!(IdempotencyKey::parse("adjust-01").is_ok());
    }
}
