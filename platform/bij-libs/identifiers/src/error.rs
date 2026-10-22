use thiserror::Error;

#[derive(Error, Debug)]
pub enum Error {
    #[error("invalid identifier: {reason}")]
    Invalid { reason: String },

    #[error("identifier not found: {id}")]
    NotFound { id: String },

    #[error("empty identifier not allowed")]
    Empty,

    #[error("identifier too long: {len} chars (max 64)")]
    TooLong { len: usize },

    #[error("identifier must start with lowercase letter")]
    MustStartWithLetter,

    #[error("identifier contains invalid characters: only lowercase, digits, hyphen allowed")]
    InvalidCharacters,

    #[error("serialization error: {0}")]
    Serialization(String),
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Serialization(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;