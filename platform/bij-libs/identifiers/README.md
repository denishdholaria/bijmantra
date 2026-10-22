# bij-identifiers

Typed domain identifiers with compile-time validation and invariants.

## Non-Goals

- Not a UUID/generator library (use `uuid` crate directly)
- Not a database ORM — no persistence logic
- Not a global registry — identifiers are values, not entities

## Quickstart

```rust
use bij_identifiers::{FieldId, SampleId, DeviceId};

fn main() {
    let field = FieldId::new("field-001")?;
    let sample = SampleId::new("sample-2024-001")?;
    let device = DeviceId::new("sensor-abc")?;

    println!("Field: {}", field);
    println!("Sample: {}", sample);
    println!("Device: {}", device);
    Ok::<(), bij_identifiers::Error>(())
}
```

## Identifier Types

| Type | Pattern | Use Case |
|------|---------|----------|
| `FieldId` | `^[a-z][a-z0-9-]{2,63}$` | Agricultural fields |
| `SampleId` | `^[a-z][a-z0-9-]{2,63}$` | Soil, tissue, water samples |
| `DeviceId` | `^[a-z][a-z0-9-]{2,63}$` | IoT sensors, drones, stations |
| `BatchId` | `^batch-[0-9]{8}-[a-z0-9]{6}$` | Processing batches |
| `OrganizationId` | `^[a-z][a-z0-9-]{2,63}$` | Tenants, orgs, farms |
| `UserId` | `^[a-z][a-z0-9-]{2,63}$` | Human users |
| `AssetId` | `^[a-z][a-z0-9-]{2,63}$` | Files, images, models |
| `ExperimentId` | `^exp-[0-9]{8}-[a-z0-9]{6}$` | Research experiments |
| `GenericId` | Custom pattern | Ad-hoc / extensible |

All types:
- Are `Copy`, `Clone`, `PartialEq`, `Eq`, `Hash`
- Implement `Display`, `FromStr`, `Serialize`, `Deserialize`
- Validate on construction — **invalid IDs cannot exist**
- Are zero-cost wrappers around `String` (single allocation)

## Status

Pre-1.0 — API may change. See `CHANGELOG.md`.

## License

Apache-2.0 OR MIT