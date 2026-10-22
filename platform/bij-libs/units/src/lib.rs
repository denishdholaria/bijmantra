//! bij-units - Compile-time dimensional analysis for BijMantra
//!
//! Provides type-safe physical quantities with compile-time dimensional checking.
//! Invalid operations (e.g., adding Length to Time) are rejected at compile time
//! with clear, actionable error messages.
//!
//! # Example
//!
//! ```rust
//! use bij_units::{Length, Time, Velocity, Quantity};
//!
//! let distance = Quantity::<Length>::new(100.0);
//! let duration = Quantity::<Time>::new(10.0);
//! let speed = distance / duration; // Velocity
//! assert_eq!(speed.as_meters_per_second(), 10.0);
//! ```
//!
//! # Dimensional Safety
//!
//! The following operations are **rejected at compile time**:
//!
//! ```compile_fail
//! use bij_units::{Length, Time, Quantity};
//! let _ = Quantity::<Length>::new(5.0) + Quantity::<Time>::new(10.0); // Error: cannot add Length and Time
//! ```
//!
//! ```compile_fail
//! use bij_units::{Length, Quantity};
//! let _ = Quantity::<Length>::new(5.0) + 10.0; // Error: cannot add Length and scalar
//! ```
//!
//! See `docs/contract.md` for the complete Dimensional Safety Model.

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![warn(clippy::all)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

pub mod dim;
pub mod quantity;
pub mod units;

pub use dim::{
    Acceleration, Area, Concentration, Dimension, Dimensionless, Length, Mass, MassPerArea,
    Temperature, Time, Velocity, Volume,
};
pub use quantity::{Quantity, QuantityError};
pub use units::*;

/// Re-exports for common usage
pub mod prelude {
    pub use crate::{
        Acceleration, Area, Concentration, Length, Mass, MassPerArea, Quantity, Temperature, Time,
        Velocity, Volume,
    };
}
