//! Error types for spatial-crs

use thiserror::Error;

/// Result type for spatial-crs operations
pub type Result<T> = std::result::Result<T, Error>;

/// Errors that can occur during CRS operations
#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Unknown or unsupported CRS
    #[error("unknown CRS: {description}")]
    UnknownCrs { description: String },

    /// Invalid CRS definition
    #[error("invalid CRS definition: {reason}")]
    InvalidCrsDefinition { reason: String },

    /// CRS not supported by the underlying engine
    #[error("CRS not supported by transformation engine: {description}")]
    UnsupportedCrs { description: String },

    /// Incompatible CRS for transformation
    #[error("cannot transform between {source_crs} and {target_crs}: {reason}")]
    IncompatibleCrs {
        source_crs: String,
        target_crs: String,
        reason: String,
    },

    /// Invalid coordinate for the given CRS
    #[error("invalid coordinate for CRS {crs}: {reason}")]
    InvalidCoordinate { crs: String, reason: String },

    /// Axis order mismatch
    #[error("axis order mismatch: expected {expected}, got {actual}")]
    AxisOrderMismatch { expected: String, actual: String },

    /// Transformation failed
    #[error("transformation failed: {reason}")]
    TransformationFailed { reason: String },

    /// PROJ-specific error (wrapped)
    #[error("PROJ error: {message}")]
    Proj { message: String },

    /// Invalid axis order
    #[error("invalid axis order: {description}")]
    InvalidAxisOrder { description: String },

    /// Invalid coordinate dimension
    #[error("invalid coordinate dimension: expected {expected}, got {actual}")]
    InvalidDimension { expected: usize, actual: usize },

    /// Precision/accuracy information not available
    #[error("accuracy metadata not available for this transformation")]
    AccuracyUnavailable,

    /// Grid shift or datum transformation not available
    #[error("required grid shift or datum transformation not available: {description}")]
    GridUnavailable { description: String },

    /// Invalid WKT
    #[error("invalid WKT: {reason}")]
    InvalidWkt { reason: String },

    /// Invalid PROJ string
    #[error("invalid PROJ string: {reason}")]
    InvalidProjString { reason: String },

    /// Axis order mismatch between coordinate and CRS
    #[error("coordinate axis order {coord_order} incompatible with CRS axis order {crs_order}")]
    AxisOrderCrsMismatch { coord_order: String, crs_order: String },

    /// Generic error
    #[error("spatial-crs error: {message}")]
    Other { message: String },
}

impl From<std::io::Error> for Error {
    fn from(err: std::io::Error) -> Self {
        Error::Other {
            message: err.to_string(),
        }
    }
}