# bij-units Contract

## Purpose

Compile-time dimensional analysis library for BijMantra. Provides type-safe physical quantities with compile-time dimensional checking. Invalid operations (e.g., adding Length to Time) are rejected at compile time with clear, actionable error messages.

## Non-Goals

- Not a full physics engine
- Not a unit conversion library for arbitrary units
- Not a replacement for uom or similar comprehensive libraries
- Not a runtime unit parsing library

## Public API

| Item | Type | Description |
|------|------|-------------|
| `Length`, `Mass`, `Time`, `Temperature` | struct | Base dimension markers |
| `Area`, `Volume`, `Velocity`, `Acceleration`, `MassPerArea`, `Concentration` | struct | Derived dimension markers |
| `Dimensionless` | struct | Dimensionless marker |
| `Quantity<D, V>` | struct | Physical quantity with dimension `D` and value `V` |
| `QuantityError` | enum | Error type for quantity operations |
| `QuantityResult<T>` | type alias | `Result<T, QuantityError>` |

### Dimension Trait

```rust
pub trait Dimension: fmt::Debug + Copy + Clone + PartialEq + Eq + Send + Sync + 'static {
    const NAME: &'static str;
    const SYMBOL: &'static str;
    const IS_DIMENSIONLESS: bool = false;
}
```

### Quantity Operations

| Operation | Constraints | Output Dimension |
|-----------|-------------|------------------|
| `Length + Length` | Same dimension | `Length` |
| `Length - Length` | Same dimension | `Length` |
| `Length * Length` | - | `Area` |
| `Length * Mass` | - | `MassPerArea` |
| `Length * Time` | - | `Velocity` |
| `Length / Time` | - | `Velocity` |
| `Length / Length` | - | `Dimensionless` |
| `Mass / Area` | - | `MassPerArea` |
| `Mass / Volume` | - | `Concentration` |
| `Quantity<D> * scalar` | - | `D` |
| `Quantity<D> / scalar` | - | `D` |
| `scalar * Quantity<D>` | - | `D` |
| `Quantity<D> / Quantity<D>` | Same dimension | `Dimensionless` |

### Unit Constructors (via Traits)

| Dimension | Trait | Methods |
|-----------|-------|---------|
| `Length` | `LengthUnits` | `meters`, `kilometers`, `centimeters`, `millimeters`, `feet`, `inches` |
| `Time` | `TimeUnits` | `seconds`, `milliseconds`, `minutes`, `hours`, `days` |
| `Mass` | `MassUnits` | `kilograms`, `grams`, `tonnes`, `pounds` |
| `Temperature` | `TemperatureUnits` | `kelvin`, `celsius`, `fahrenheit` |
| `Area` | `AreaUnits` | `square_meters`, `square_kilometers`, `hectares`, `acres` |
| `Volume` | `VolumeUnits` | `cubic_meters`, `liters`, `cubic_feet` |
| `Velocity` | `VelocityUnits` | `meters_per_second`, `kilometers_per_hour`, `miles_per_hour` |
| `Acceleration` | `AccelerationUnits` | `meters_per_second_squared` |
| `MassPerArea` | `MassPerAreaUnits` | `kg_per_m2`, `tonnes_per_hectare`, `lbs_per_acre` |
| `Concentration` | `ConcentrationUnits` | `kg_per_m3`, `g_per_liter`, `mg_per_liter`, `ppm` |

### Conversion Methods

All `Quantity<D, f64>` have inherent conversion methods:
- `Length`: `as_meters`, `as_kilometers`, `as_feet`, `as_inches`
- `Time`: `as_seconds`, `as_milliseconds`, `as_minutes`, `as_hours`, `as_days`
- `Mass`: `as_kilograms`, `as_grams`, `as_tonnes`, `as_pounds`
- `Temperature`: `as_kelvin`, `as_celsius`, `as_fahrenheit`
- `Velocity`: `as_meters_per_second`, `as_kilometers_per_hour`, `as_miles_per_hour`
- `Area`: `as_square_meters`, `as_hectares`, `as_acres`
- `Volume`: `as_cubic_meters`, `as_liters`
- `MassPerArea`: `as_kg_per_m2`, `as_tonnes_per_hectare`, `as_lbs_per_acre`
- `Concentration`: `as_kg_per_m3`, `as_g_per_liter`, `as_mg_per_liter`, `as_ppm`

## Inputs

| Parameter | Type | Validation | Constraints |
|-----------|------|------------|-------------|
| `value` (Quantity::new) | `V` | None | Any `V: Copy` |
| `value` (unit constructors) | `f64` | None | Any finite `f64` |
| `rhs` (Add/Sub) | `Quantity<D, V>` | Same dimension | Must have same dimension `D` |
| `rhs` (Mul/Div) | `Quantity<D2, V>` | Compatible dimensions | Output dimension determined by type-level arithmetic |
| `rhs` (scalar Mul/Div) | `V` | - | `V: Copy + Mul/Div<Output=V>` |

## Outputs

| Return | Type | Guarantees |
|--------|------|------------|
| `Quantity::new(value)` | `Quantity<D, V>` | Valid quantity with dimension `D` |
| `Quantity + Quantity` | `Quantity<D, V>` | Same dimension, value added |
| `Quantity - Quantity` | `Quantity<D, V>` | Same dimension, value subtracted |
| `Quantity * Quantity` | `Quantity<D_out, V>` | Output dimension per type-level arithmetic |
| `Quantity / Quantity` | `Quantity<D_out, V>` | Output dimension per type-level arithmetic |
| `Quantity * scalar` | `Quantity<D, V>` | Same dimension, value multiplied |
| `Quantity / scalar` | `Quantity<D, V>` | Same dimension, value divided |
| `Quantity::value()` | `V` | Raw numeric value |
| `Quantity::as_*()` | `f64` | Converted value in target unit |

## Invariants

1. **Construction = validation** — A quantity's dimension is fixed at compile time
2. **Type-level arithmetic** — Output dimensions computed at compile time via type-level arithmetic
3. **No runtime dimension checks** — All dimensional correctness enforced at compile time
4. **Zero-cost abstraction** — `Quantity<D, V>` is a transparent wrapper around `V` (single allocation)
5. **Immutable** — Quantity values never change after construction
6. **Equatable** — `PartialEq`, `Eq`, `Hash` work on the underlying value
7. **Serializable** — `Serialize`/`Deserialize` round-trip preserves validity (with `serde` feature)

**Type-enforced:**
- Cannot add/subtract quantities of different dimensions
- Cannot multiply/divide incompatible dimensions
- Cannot add scalar to quantity

**Runtime-enforced:**
- Division by zero (scalar division)
- Serialization/deserialization errors

## Errors

| Variant | When | Recoverable |
|---------|------|-------------|
| `QuantityError::DivisionByZero` | Division by zero scalar | Yes — check divisor |

Note: Dimensional mismatches are **compile-time errors**, not runtime errors.

## Dependencies

| Crate | Version | Why | Tier |
|-------|---------|-----|------|
| `typenum` | 1.16 | Type-level integers for dimension arithmetic | 1 |
| `thiserror` | 1.0 | Typed error enum | 1 |
| `serde` | 1.0 | Optional serialization (feature-gated) | 1 (optional) |
| `trybuild` | 1.0 | Compile-fail tests (dev) | dev |
| `proptest` | 1.0 | Property tests (dev) | dev |
| `serde_json` | 1.0 | Serialization tests (dev) | dev |

## Testing

- Unit tests: `tests/` module in each source file
- Compile-fail tests: `tests/compile_fail.rs` with `trybuild`
- Property tests: `proptest` for invariant verification
- Doctests: Examples in documentation
- Benchmarks: Not required (no meaningful performance concern)

## Safety

No `unsafe` code. `#![forbid(unsafe_code)]` enforced.

## Maturity Checklist

- [x] `cargo test` passes
- [x] `cargo doc` builds without warnings
- [x] `examples/basic.rs` runs
- [x] `docs/contract.md` accurate
- [x] No forbidden dependencies (only Tier 0-1)
- [x] Public API intentionally designed (minimal, typed)
- [x] Invariants tested (unit + compile-fail tests)
- [x] Compile-fail tests for dimensional safety
- [x] Doctests pass (including compile_fail tests)
- [x] No `unsafe` code

## Future Extensions

- More derived dimensions (Force, Energy, Power, Pressure, etc.)
- More unit systems (Imperial, US Customary, Natural units)
- Angle/dimensionless quantities (radians, degrees, steradians)
- Uncertainty propagation
- Dimensional analysis for arrays/tensors (ndarray integration)
- Python bindings (pyo3)
