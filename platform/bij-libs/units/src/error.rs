//! Error types

use thiserror::Error;

#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub enum Error {
    #[error("dimension mismatch: cannot {operation} {lhs} and {rhs}")]
    DimensionMismatch {
        operation: &'static str,
        lhs: &'static str,
        rhs: &'static str,
    },

    #[error("invalid unit conversion: {from} to {to}")]
    InvalidConversion { from: &'static str, to: &'static str },

    #[error("division by zero")]
    DivisionByZero,
}

pub type Result<T> = std::result::Result<T, Error>;