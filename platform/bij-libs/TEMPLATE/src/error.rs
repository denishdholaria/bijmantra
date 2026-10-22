use thiserror::Error;

#[derive(Error, Debug)]
pub enum Error {
    #[error("invalid {{concept}}: {reason}")]
    Invalid{{Concept}} { reason: String },

    // Add variants only when the library needs them
}

pub type Result<T> = std::result::Result<T, Error>;