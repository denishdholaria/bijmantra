# Evaluation: `bij-units` Design Approaches

**Date:** 2026-08-19
**Status:** Evaluation complete — decision recorded

---

## Approaches Compared

| Aspect | uom (0.38) | Custom Minimal |
|--------|------------|----------------|
| **Compile-time safety** | ✅ Full SI dimensions | ✅ Proven feasible |
| **Error messages** | ❌ Verbose typenum noise | ✅ Clean (with simple types) |
| **Dependency weight** | ❌ Heavy (typenum, many features) | ✅ Minimal (typenum only) |
| **Compile time** | ❌ ~25s first build | ✅ ~2s first build |
| **SI coverage** | ✅ Complete | ✅ Extensible |
| **Serialization** | ✅ Built-in | ✅ Implementable |
| **API ergonomics** | ⚠️ Verbose types | ✅ Can be designed |
| **Error message quality** | ❌ Exposes typenum internals | ✅ Controllable |
| **Extensibility** | ✅ Feature flags | ✅ Type-level traits |
| **Learning curve** | ⚠️ Complex | ✅ Can be simpler |

---

## Key Finding: uom Error Message Quality

**uom error for `Length + Time`:**
```
error[E0308]: mismatched types
   --> trybuild/invalid_add.rs:12:26
    |
12 |     let bad = distance + time;
   |                          ^^^^ expected `Quantity<..., _, f64>`, found `Quantity<..., _, f64>`
    |
    = note: expected struct `Quantity<dyn Dimension<I = Z0, J = Z0, Kind = (dyn Kind + 'static), L = PInt<UInt<UTerm, B1>>, M = Z0, N = Z0, T = Z0, Th = Z0>, _, f64>`
              found struct `Quantity<dyn Dimension<I = Z0, J = Z0, Kind = (dyn Kind + 'static), L = Z0, M = Z0, N = Z0, T = PInt<UInt<UTerm, B1>>, Th = Z0>, dyn uom::si::Units<f64, amount_of_substance = uom::si::amount_of_substance::mole, electric_current = uom::si::electric_current::ampere, length = uom::si::length::meter, luminous_intensity = uom::si::luminous_intensity::candela, mass = uom::si::mass::kilogram, thermodynamic_temperature = uom::si::thermodynamic_temperature::kelvin, time = uom::si::time::second>, f64>`
```

**Problem:** The error message exposes internal typenum machinery (`PInt<UInt<UTerm, B1>>`, `Z0`, `dyn Dimension`, etc.) making it nearly impossible for a domain user to understand what went wrong.

---

## Decision: Custom Minimal with Focused Error Messages

We will implement a **custom minimal library** that:

1. Uses typenum internally for type-level arithmetic
2. **Wraps error messages** with custom traits to produce actionable diagnostics
3. Provides **compile-fail tests** for every invalid operation
4. Starts with **4 base dimensions**: Length, Mass, Time, Temperature
4. Derives: Area, Volume, Velocity, MassPerArea, Concentration

### Design: Type-Level Dimensions with Clean Errors

```rust
// User sees this:
let distance = Length::meters(10.0);
let time = Time::seconds(5.0);
let bad = distance + time; // Compile error: "Cannot add Length and Time"

// Not this:
// expected `Quantity<dyn Dimension<I = Z0, J = Z0, Kind = (dyn Kind + 'static), L = PInt<UInt<UTerm, B1>>...`
```

### Implementation Strategy

1. **Internal typenum** for type-level arithmetic (Prod, Quot)
2. **Marker traits** for dimensions (`Length`, `Time`, `Mass`, `Temperature`)
3. **Custom `Dimension` trait** that provides human-readable names
4. **Error message customization** via trait bounds that produce readable diagnostics
5. **Compile-fail tests** for every invalid operation using `trybuild`

---

## Dimensional Safety Model (Contract Requirement)

The contract will explicitly document which operations are rejected at compile time:

| Operation | Result | Example |
|-----------|--------|---------|
| `Length + Length` | ✅ | `Length::meters(5.0) + Length::meters(3.0)` |
| `Length + Time` | ❌ | `Length::meters(5.0) + Time::seconds(3.0)` |
| `Length + f64` | ❌ | `Length::meters(5.0) + 3.0` |
| `Length * Length` | ✅ → Area | `Length * Length` |
| `Length * Time` | ✅ → Length·Time | `Length * Time` |
| `Length / Time` | ✅ → Velocity | `Length / Time` |
| `Length / Length` | ✅ → Dimensionless | `Length / Length` |
| `Mass / Area` | ✅ → MassPerArea | `Mass::kg(100.0) / Area::m2(10.0)` |
| `Mass / Volume` | ✅ → Concentration | `Mass::kg(1.0) / Volume::m3(1.0)` |
| `Length / Time / Time` | ✅ → Acceleration | `Velocity / Time` |

---

## Compile-Fail Test Strategy

Using `trybuild` to verify every rejected operation:

```rust
#[test]
fn cannot_add_length_and_time() {
    let t = trybuild::TestCases::new();
    t.compile_fail("trybuild/cannot_add_length_time.rs");
}

#[test]
fn cannot_add_quantity_and_scalar() {
    let t = trybuild::TestCases::new();
    t.compile_fail("trybuild/cannot_add_scalar.rs");
}

#[test]
fn cannot_compare_different_dimensions() {
    let t = trybuild::TestCases::new();
    t.compile_fail("trybuild/cannot_compare.rs");
}
```

Each `.stderr` file is committed and checked — the test **fails** if the error message changes.

---

## Implementation Plan

### Phase 1: Core Types (Week 1)
- `Dimension` trait with `NAME: &str` and `BASE: DimensionVector`
- Base dimensions: `Length`, `Mass`, `Time`, `Temperature`
- `Quantity<D, V>` wrapper
- Constructors: `Length::meters()`, `Mass::kilograms()`, etc.

### Phase 2: Operations (Week 1-2)
- `Add`/`Sub` for same dimension
- `Mul`/`Div` for dimension arithmetic
- Scalar `Mul`/`Div`
- Unit conversion: `Length::meters(1000.0).to_kilometers()`

### Phase 3: Error Message Polish (Week 2)
- Custom trait bounds that produce readable errors
- `trybuild` tests for every invalid operation
- Error message regression tests

### Phase 4: Derived Quantities (Week 2)
- Area, Volume, Velocity, Acceleration
- MassPerArea, Concentration, Pressure
- Temperature conversions (Celsius/Kelvin)

### Phase 5: Serialization (Week 3, optional feature)
- Serde impl for `Quantity<D, V>`
- Round-trip tests

---

## Acceptance Criteria

| Criterion | Test |
|-----------|------|
| `Length + Time` fails at compile time | `trybuild` test passes |
| `Length + f64` fails at compile time | `trybuild` test passes |
| `Length / Time` produces `Velocity` | Unit test passes |
| `Length * Length` produces `Area` | Unit test passes |
| `Mass / Area` produces `MassPerArea` | Unit test passes |
| Error message for `Length + Time` contains "Length" and "Time" | `trybuild` test with expected stderr |
| `cargo test` < 5s (after first build) | Benchmark |
| First build < 10s | Benchmark |
| Zero `unsafe` | `#![forbid(unsafe_code)]` |

---

## Next Step

Implement the custom minimal library with the above design, starting with the core types and compile-fail tests.