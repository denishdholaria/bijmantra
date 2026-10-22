//! bij-identifiers - Typed domain identifiers with validation and invariants
//!
//! See [README.md](https://github.com/bijmantra/bij-libs/tree/main/identifiers#readme)
//! and [docs/contract.md](docs/contract.md) for the capability contract.

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![warn(clippy::all)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

mod error;
mod types;
mod validation;

pub use error::{Error, Result};
pub use types::{
    AssetId, BatchId, DeviceId, ExperimentId, FieldId, GenericId, OrganizationId, SampleId, UserId,
};

#[cfg(feature = "serde")]
pub use types::serde_impl;