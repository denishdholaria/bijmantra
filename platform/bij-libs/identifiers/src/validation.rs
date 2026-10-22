use crate::error::{Error, Result};
use once_cell::sync::Lazy;
use regex::Regex;

/// Standard identifier pattern: lowercase letter, then lowercase/digits/hyphen, 2-63 more chars
static STD_PATTERN: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^[a-z][a-z0-9-]{2,63}$").expect("valid std identifier regex")
});

/// Batch pattern: batch-YYYYMMDD-xxxxxx
static BATCH_PATTERN: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^batch-\d{8}-[a-z0-9]{6}$").expect("valid batch regex")
});

/// Experiment pattern: exp-YYYYMMDD-xxxxxx
static EXPERIMENT_PATTERN: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^exp-\d{8}-[a-z0-9]{6}$").expect("valid experiment regex")
});

/// Validate a standard identifier (FieldId, SampleId, DeviceId, etc.)
pub fn validate_std(id: &str) -> Result<()> {
    if id.is_empty() {
        return Err(Error::Empty);
    }
    if id.len() > 64 {
        return Err(Error::TooLong { len: id.len() });
    }
    if !id.chars().next().unwrap().is_ascii_lowercase() {
        return Err(Error::MustStartWithLetter);
    }
    if !STD_PATTERN.is_match(id) {
        return Err(Error::InvalidCharacters);
    }
    Ok(())
}

/// Validate batch identifier
pub fn validate_batch(id: &str) -> Result<()> {
    if id.is_empty() {
        return Err(Error::Empty);
    }
    if !BATCH_PATTERN.is_match(id) {
        return Err(Error::Invalid {
            reason: "batch ID must match pattern: batch-YYYYMMDD-xxxxxx".to_string(),
        });
    }
    Ok(())
}

/// Validate experiment identifier
pub fn validate_experiment(id: &str) -> Result<()> {
    if id.is_empty() {
        return Err(Error::Empty);
    }
    if !EXPERIMENT_PATTERN.is_match(id) {
        return Err(Error::Invalid {
            reason: "experiment ID must match pattern: exp-YYYYMMDD-xxxxxx".to_string(),
        });
    }
    Ok(())
}

/// Validate custom pattern identifier
pub fn validate_custom(id: &str, pattern: &Regex, type_name: &str) -> Result<()> {
    if id.is_empty() {
        return Err(Error::Empty);
    }
    if !pattern.is_match(id) {
        return Err(Error::Invalid {
            reason: format!("{type_name} does not match required pattern"),
        });
    }
    Ok(())
}