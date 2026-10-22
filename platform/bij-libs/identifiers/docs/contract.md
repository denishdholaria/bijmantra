# bij-identifiers Contract

## Purpose

Typed domain identifiers with compile-time validation and invariants — prevents invalid IDs from ever being constructed.

## Non-Goals

- Not a UUID/generator library (use `uuid` crate directly)
- Not a database ORM — no persistence logic
- Not a global registry — identifiers are values, not entities
- Not a resolution service — no lookup by ID

## Public API

| Item | Type | Description |
|------|------|-------------|
| `FieldId` | struct | Agricultural field identifier |
| `SampleId` | struct | Sample identifier (soil, tissue, water) |
| `DeviceId` | struct | IoT device/sensor identifier |
| `BatchId` | struct | Processing batch identifier |
| `ExperimentId` | struct | Research experiment identifier |
| `OrganizationId` | struct | Organization/tenant/farm identifier |
| `UserId` | struct | Human user identifier |
| `AssetId` | struct | Asset/file/image/model identifier |
| `GenericId` | struct | Generic identifier with custom pattern |
| `Error` | enum | All possible errors |
| `Result<T>` | type alias | `std::result::Result<T, Error>` |

## Inputs

| Parameter | Type | Validation | Constraints |
|-----------|------|------------|-------------|
| `id` (std types) | `&str` / `String` | Regex `^[a-z][a-z0-9-]{2,63}$` | Must start with lowercase, 3-64 chars |
| `id` (BatchId) | `&str` / `String` | Regex `^batch-\d{8}-[a-z0-9]{6}$` | Date + 6-char suffix |
| `id` (ExperimentId) | `&str` / `String` | Regex `^exp-\d{8}-[a-z0-9]{6}$` | Date + 6-char suffix |
| `id`, `pattern` (GenericId) | `&str`, `&'static Regex` | Custom regex | Pattern must be `'static` |

## Outputs

| Return | Type | Guarantees |
|--------|------|------------|
| `Type::new(id)` | `Result<Type>` | Valid ID or `Error` |
| `id.as_str()` | `&str` | Original validated string |
| `format!("{}", id)` | `String` | Original validated string |
| `id.parse::<Type>()` | `Result<Type>` | Valid ID or `Error` |

## Invariants

1. **Construction = validation** — an identifier value *cannot exist* in an invalid state
2. **Zero-cost** — each type is a transparent wrapper around `String` (single allocation)
3. **Immutable** — identifier values never change after construction
4. **Equatable** — `PartialEq`, `Eq`, `Hash` work on the underlying string
5. **Serializable** — `Serialize`/`Deserialize` round-trip preserves validity

**Type-enforced:**
- `FieldId` cannot be passed where `SampleId` expected
- Invalid strings cannot construct any identifier type

**Runtime-enforced:**
- Pattern validation on every construction
- Empty string rejection
- Length limits (max 64 chars for standard types)

## Errors

| Variant | When | Recoverable |
|---------|------|-------------|
| `Error::Empty` | Empty string provided | Yes — provide non-empty |
| `Error::TooLong { len }` | > 64 chars | Yes — shorten |
| `Error::MustStartWithLetter` | First char not lowercase | Yes — fix first char |
| `Error::InvalidCharacters` | Chars outside `[a-z0-9-]` | Yes — sanitize |
| `Error::Invalid { reason }` | Pattern mismatch (BatchId, ExperimentId, GenericId) | Yes — fix format |
| `Error::NotFound { id }` | Not used by this library (reserved for consumers) | N/A |

## Dependencies

| Crate | Version | Why |
|-------|---------|-----|
| `thiserror` | 1.0 | Typed error enum |
| `serde` | 1.0 | Optional serialization (feature-gated) |
| `regex` | 1.10 | Pattern validation |
| `once_cell` | 1.19 | Compiled regex caching |
| `proptest` | 1.0 | Property tests (dev) |

## Testing

- Unit tests: `tests/integration.rs` — 30+ cases covering all types, errors, serde, equality
- Property tests: `tests/integration.rs` — proptest for valid/invalid pattern generation
- Benchmarks: not required (no meaningful performance concern for ID validation)

## Safety

No `unsafe` code. `#![forbid(unsafe_code)]` enforced.

## Maturity Checklist

- [x] `cargo test` passes
- [x] `cargo doc` builds without warnings
- [x] `examples/basic.rs` runs
- [x] `docs/contract.md` accurate
- [x] No forbidden dependencies (no application/runtime deps)
- [x] Public API intentionally designed (minimal, typed)
- [x] Invariants tested (unit + property)