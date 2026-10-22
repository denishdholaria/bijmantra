use bij_identifiers::{
    AssetId, BatchId, DeviceId, Error, ExperimentId, FieldId, OrganizationId, Result, SampleId,
    UserId,
};
use std::str::FromStr;

fn main() -> Result<()> {
    println!("=== bij-identifiers demo ===\n");

    // Standard identifiers
    let field = FieldId::new("north-field-01")?;
    let sample = SampleId::new("soil-sample-2024-001")?;
    let device = DeviceId::new("sensor-temp-humidity-01")?;
    let org = OrganizationId::new("acme-agriculture")?;
    let user = UserId::new("jane-smith")?;
    let asset = AssetId::new("sentinel2-image-2024-03-15")?;

    println!("Standard IDs:");
    println!("  Field:      {}", field);
    println!("  Sample:     {}", sample);
    println!("  Device:     {}", device);
    println!("  Org:        {}", org);
    println!("  User:       {}", user);
    println!("  Asset:      {}", asset);

    // Patterned identifiers
    let batch = BatchId::new("batch-20240315-abc123")?;
    let experiment = ExperimentId::new("exp-20240315-xyz789")?;

    println!("\nPatterned IDs:");
    println!("  Batch:      {}", batch);
    println!("  Experiment: {}", experiment);

    // FromStr
    let parsed: FieldId = "parsed-field".parse()?;
    println!("\nParsed via FromStr: {}", parsed);

    // Serialization
    let json = serde_json::to_string(&field)?;
    println!("\nSerialized: {}", json);
    let decoded: FieldId = serde_json::from_str(&json)?;
    println!("Deserialized: {}", decoded);

    // Error handling
    println!("\nError handling:");
    match FieldId::new("INVALID") {
        Ok(_) => println!("  Unexpected success"),
        Err(Error::MustStartWithLetter) => println!("  Correctly rejected: must start with lowercase"),
        Err(e) => println!("  Other error: {}", e),
    }

    match BatchId::new("bad-batch") {
        Ok(_) => println!("  Unexpected success"),
        Err(Error::Invalid { reason }) => println!("  Correctly rejected: {}", reason),
        Err(e) => println!("  Other error: {}", e),
    }

    println!("\n=== All checks passed ===");
    Ok(())
}