//! {{lib_name}} - {{one_line_purpose}}
//!
//! See [README.md](https://github.com/bijmantra/bij-libs/tree/main/{{lib_name}}#readme)
//! and [docs/contract.md](docs/contract.md) for the capability contract.

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![warn(clippy::all)]

// Public API — intentionally minimal
pub mod error;
pub mod types;

pub use error::{Error, Result};
pub use types::{{MainType}};