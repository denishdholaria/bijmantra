# spatial-crs Architectural Decisions

## ADR-001: Explicit Axis Order as Coordinate Property

**Status**: Accepted

**Context**: Spatial software historically suffers from silent axis-order bugs (LatLon vs LonLat, XY vs YX). CRS definitions (EPSG, WKT) often imply axis order, but coordinate values themselves may come from external sources with different conventions.

**Decision**: Axis order is an explicit property of `Coordinate2D` and `Coordinate3D`, not inferred from the CRS at construction time.

**Consequences**:
- Coordinate construction requires specifying axis order (`Coordinate2D::lat_lon(lat, lon)`, `Coordinate2D::xy(x, y)`, etc.)
- A coordinate can be validated against a CRS's effective axis order at transformation time (runtime check)
- CRS axis order inference remains available (`Crs::effective_axis_order()`) for interoperability
- Compile-fail tests will enforce that axis-order mismatches are caught where statically expressible

**Alternatives considered**:
- Infer axis order from CRS at coordinate creation → rejected: loses information when coordinate originates outside CRS context
- Make axis order a phantom type parameter → rejected: ergonomic cost too high for foundation library

---

## ADR-002: Separate Coordinate Types for 2D and 3D

**Status**: Accepted

**Context**: Mixing 2D and 3D coordinates is a common source of errors. Some systems use `Option<f64>` for Z, others use separate types.

**Decision**: `Coordinate2D` and `Coordinate3D` are distinct concrete types. A sum type `Coordinate` enum wraps both for heterogeneous collections.

**Consequences**:
- Dimension mismatches are compile-time errors in homogeneous contexts
- Heterogeneous contexts (e.g., coordinate arrays) use the `Coordinate` enum with runtime dimension checking
- No `Option<f64>` for Z; 3D is a first-class type

**Alternatives considered**:
- Single `Coordinate` with `Option<f64>` for Z → rejected: dimension becomes implicit
- Generic `Coordinate<const D: usize>` → rejected: const generics ergonomics not worth it for 2/3D only

---

## ADR-003: CRS Representation Preserves Authority and Definition

**Status**: Accepted

**Context**: CRS identity matters for correctness. Two CRS with same parameters but different authorities (EPSG:4326 vs OGC:CRS84) have different axis order semantics.

**Decision**: `Crs` preserves:
- Authority (`CrsAuthority::EPSG`, `CrsAuthority::OGC`, etc.)
- Authority code (e.g., 4326)
- Original definition string (WKT or PROJ string)
- Explicit axis order override (separate from inherent axis order)

**Consequences**:
- `Crs::from_epsg(4326)` and `Crs::from_epsg(4979)` are distinct (2D vs 3D)
- `Crs::from_wkt(wkt)` preserves the exact WKT string
- Equality respects authority and code, not just parameter equivalence
- Transformation metadata records source/target CRS identity for provenance

---

## ADR-004: Transformation Metadata is First-Class

**Status**: Accepted

**Context**: Transformation accuracy is often discarded after coordinate transformation, leading to silent precision loss.

**Decision**: `Transformation` produces `TransformedCoordinate<C>` which wraps the result coordinate AND a reference to `TransformationMetadata`.

**Consequences**:
- Consumers must explicitly access `.coordinate()` and `.metadata()`
- Accuracy (`horizontal`, `vertical`, `is_estimate`) is always available
- Method and grid information preserved for audit/provenance
- No implicit "success = accurate" assumption

**Alternatives considered**:
- Return just the transformed coordinate → rejected: loses accuracy information
- Return `Result<Coordinate, Error>` with accuracy in error → rejected: accuracy is not an error

---

## ADR-005: PROJ as Optional Feature-Gated Adapter

**Status**: Accepted

**Context**: PROJ is a heavy native dependency (C library, system packages, complex build). Many consumers only need CRS representation and validation, not executable transformations.

**Decision**: 
- Core library (`spatial-crs`) has **no native dependencies**
- PROJ integration is behind optional `proj` feature
- `Transformation::new()` returns a transformation with optional `proj::Proj` handle
- Without `proj` feature, transformations are identity/stub with metadata

**Consequences**:
- Library compiles and tests without PROJ installed
- Consumers opt in to executable transformations
- Clear separation: representation vs execution
- Future backends (e.g., `geoutils`, custom) can implement same `Transformation` interface

**Alternatives considered**:
- Make PROJ a required dependency → rejected: violates Tier 0/1 dependency principle
- Abstract transformation engine behind trait → rejected: over-engineering for current scope

---

## ADR-006: No Geometry Types

**Status**: Accepted

**Context**: Geometry types (Point, LineString, Polygon) pull in significant complexity and dependencies.

**Decision**: `spatial-crs` provides **coordinate reference**, not geometry. It exports `Coordinate2D`, `Coordinate3D`, `Crs`, `Transformation`, `AxisOrder`. No `Point`, `Geometry`, `Feature`.

**Consequences**:
- Library remains small (~2000 lines)
- Consumers bring their own geometry model or use `geo-types` independently
- No version coupling to geometry crate evolution

---

## ADR-007: Compile-Time Invariants via Type System

**Status**: Accepted (to be implemented via compile-fail tests)

**Decision**: Where possible, invalid spatial usage should be a compile error:
- 2D coordinate used in 3D context
- Axis order mismatch where statically known
- Incompatible CRS dimension in transformation construction

**Implementation**: Compile-fail tests in `tests/compile_fail.rs` using `trybuild`.

**Non-goals for compile-time**:
- CRS compatibility requiring runtime data (datum shifts, grid availability)
- Transformation path existence
- Numerical precision/validity

---

## ADR-008: Error Model Distinguishes Representation vs Execution

**Status**: Accepted

**Decision**: Error enum separates:
- **Representation errors** (invalid WKT, unknown CRS, axis order mismatch): always detectable
- **Execution errors** (PROJ failure, grid unavailable, unsupported CRS): depend on engine/data

**Consequences**:
- Consumers can handle representation errors statically (validation)
- Execution errors require runtime handling
- `Transformation::new()` validates CRS compatibility (dimension); execution errors deferred to `.transform()`

---

## ADR-009: No Default CRS or Axis Order

**Status**: Accepted

**Decision**: No `Default` implementation for `Crs` or `AxisOrder`. No "WGS84 by default".

**Rationale**: Spatial correctness requires explicit intent. Implicit defaults are the source of the bugs this library prevents.

---

## ADR-010: Coordinate Equality Respects Axis Order

**Status**: Accepted

**Decision**: Two coordinates with same numeric values but different axis order are **not equal**.

```rust
Coordinate2D::lat_lon(50.0, 8.0) != Coordinate2D::lon_lat(8.0, 50.0)
```

**Rationale**: Equality implies interchangeability. Different axis order means different semantic interpretation.