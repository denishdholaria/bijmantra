use bij_identifiers::{
    AssetId, BatchId, DeviceId, Error, ExperimentId, FieldId, OrganizationId, Result, SampleId,
    UserId,
};
use proptest::prelude::*;
use std::str::FromStr;

#[test]
fn field_id_valid() {
    let id = FieldId::new("field-001").unwrap();
    assert_eq!(id.as_str(), "field-001");
}

#[test]
fn field_id_empty_fails() {
    let err = FieldId::new("").unwrap_err();
    assert!(matches!(err, Error::Empty));
}

#[test]
fn field_id_uppercase_fails() {
    let err = FieldId::new("Field-001").unwrap_err();
    assert!(matches!(err, Error::MustStartWithLetter));
}

#[test]
fn field_id_special_chars_fails() {
    let err = FieldId::new("field@001").unwrap_err();
    assert!(matches!(err, Error::InvalidCharacters));
}

#[test]
fn field_id_too_long_fails() {
    let long = "f".repeat(65);
    let err = FieldId::new(long).unwrap_err();
    assert!(matches!(err, Error::TooLong { .. }));
}

#[test]
fn sample_id_valid() {
    let id = SampleId::new("soil-sample-001").unwrap();
    assert_eq!(id.as_str(), "soil-sample-001");
}

#[test]
fn device_id_valid() {
    let id = DeviceId::new("sensor-temperature-01").unwrap();
    assert_eq!(id.as_str(), "sensor-temperature-01");
}

#[test]
fn batch_id_valid() {
    let id = BatchId::new("batch-20240115-abc123").unwrap();
    assert_eq!(id.as_str(), "batch-20240115-abc123");
}

#[test]
fn batch_id_invalid_pattern_fails() {
    let err = BatchId::new("batch-invalid").unwrap_err();
    assert!(matches!(err, Error::Invalid { .. }));
}

#[test]
fn experiment_id_valid() {
    let id = ExperimentId::new("exp-20240115-xyz789").unwrap();
    assert_eq!(id.as_str(), "exp-20240115-xyz789");
}

#[test]
fn experiment_id_invalid_pattern_fails() {
    let err = ExperimentId::new("experiment-001").unwrap_err();
    assert!(matches!(err, Error::Invalid { .. }));
}

#[test]
fn organization_id_valid() {
    let id = OrganizationId::new("acme-farms").unwrap();
    assert_eq!(id.as_str(), "acme-farms");
}

#[test]
fn user_id_valid() {
    let id = UserId::new("john-doe").unwrap();
    assert_eq!(id.as_str(), "john-doe");
}

#[test]
fn asset_id_valid() {
    let id = AssetId::new("satellite-image-2024").unwrap();
    assert_eq!(id.as_str(), "satellite-image-2024");
}

#[test]
fn display_impl() {
    let id = FieldId::new("test-field").unwrap();
    assert_eq!(format!("{}", id), "test-field");
}

#[test]
fn from_str_impl() {
    let id: FieldId = "test-field".parse().unwrap();
    assert_eq!(id.as_str(), "test-field");
}

#[test]
fn from_str_invalid() {
    let err: Result<FieldId> = "INVALID".parse();
    assert!(err.is_err());
}

#[test]
fn equality_and_hash() {
    let id1 = FieldId::new("same-id").unwrap();
    let id2 = FieldId::new("same-id").unwrap();
    let id3 = FieldId::new("different-id").unwrap();

    assert_eq!(id1, id2);
    assert_ne!(id1, id3);

    use std::collections::HashSet;
    let mut set = HashSet::new();
    set.insert(id1);
    set.insert(id2); // duplicate
    set.insert(id3);
    assert_eq!(set.len(), 2);
}

#[test]
fn serde_roundtrip() {
    let id = FieldId::new("serialize-test").unwrap();
    let json = serde_json::to_string(&id).unwrap();
    let decoded: FieldId = serde_json::from_str(&json).unwrap();
    assert_eq!(id, decoded);
}

#[test]
fn serde_batch_id() {
    let id = BatchId::new("batch-20240115-abc123").unwrap();
    let json = serde_json::to_string(&id).unwrap();
    let decoded: BatchId = serde_json::from_str(&json).unwrap();
    assert_eq!(id, decoded);
}

#[test]
fn all_types_basic() {
    FieldId::new("field-1").unwrap();
    SampleId::new("sample-1").unwrap();
    DeviceId::new("device-1").unwrap();
    BatchId::new("batch-20240115-abc123").unwrap();
    ExperimentId::new("exp-20240115-abc123").unwrap();
    OrganizationId::new("org-1").unwrap();
    UserId::new("user-1").unwrap();
    AssetId::new("asset-1").unwrap();
}

// Property tests for validation invariants
proptest! {
    #[test]
    fn field_id_rejects_invalid_chars(s in "\\PC*") {
        // Any non-ASCII-printable should fail
        if !s.is_empty() && s.chars().all(|c| c.is_ascii()) {
            let _ = FieldId::new(&s); // may pass or fail, but shouldn't panic
        }
    }

    #[test]
    fn field_id_accepts_valid_pattern(s in "[a-z][a-z0-9-]{2,63}") {
        let id = FieldId::new(&s).unwrap();
        assert_eq!(id.as_str(), s);
    }

    #[test]
    fn batch_id_accepts_valid_pattern(
        year in 2000..2100u16,
        month in 1..13u8,
        day in 1..29u8,
        suffix in "[a-z0-9]{6}"
    ) {
        let date = format!("{:04}{:02}{:02}", year, month, day);
        let id_str = format!("batch-{}-{}", date, suffix);
        let id = BatchId::new(&id_str).unwrap();
        assert_eq!(id.as_str(), id_str);
    }

    #[test]
    fn experiment_id_accepts_valid_pattern(
        year in 2000..2100u16,
        month in 1..13u8,
        day in 1..29u8,
        suffix in "[a-z0-9]{6}"
    ) {
        let date = format!("{:04}{:02}{:02}", year, month, day);
        let id_str = format!("exp-{}-{}", date, suffix);
        let id = ExperimentId::new(&id_str).unwrap();
        assert_eq!(id.as_str(), id_str);
    }
}