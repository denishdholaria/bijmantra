# spatial-crs Capability Contract

## Purpose

`spatial-crs` provides a **correctness boundary** for spatial reference interpretation. It does not perform general spatial computation; it ensures that coordinates, CRS definitions, and transformations carry the semantic information required for correct interpretation.

---

## Guarantees

### 1. Coordinate Dimensionality is Explicit

- `Coordinate2D` and `Coordinate3D` are distinct types.
- A 2D coordinate cannot be implicitly used where a 3D coordinate is required, and vice versa.
- Dimension mismatches are compile-time errors where statically expressible.

### 2. Axis Order is Explicit

- Every coordinate carries an `AxisOrder` (e.g., `LatLon`, `LonLat`, `XY`, `YX`, `LatLonHeight`, `LonLatHeight`, `XYZ`).
- Axis order is not inferred from CRS at construction time; it is an explicit property of the coordinate value.
- Mismatched axis order between a coordinate and its intended CRS interpretation is a runtime error (axis-order mismatch detection).

### 3. CRS Identity and Representation are Preserved

- A `Crs` preserves its authority (EPSG, OGC, etc.), code, and definition (WKT, PROJ string).
- Equality and comparison respect authority and code, not just string representation.
- `Crs::from_epsg(code)` returns a `Crs` with authoritative EPSG identity.
- `Crs::from_wkt(wkt)` and `Crs::from_proj_string(proj)` preserve the original definition string.
- An explicit axis order override is tracked separately from the CRS's inherent axis order.

### 4. Transformation Metadata is Explicit

- A `Transformation` carries:
  - Source and target `Crs`
  - `TransformationMethod` (PROJ pipeline, Helmert, Molodensky, etc.)
  - `TransformationAccuracy` (horizontal, vertical, estimate flag)
  - Grid/datum shift information (when available)
- Metadata is never silently discarded; accuracy information is always accessible.

### 5. Transformation Accuracy is Not Silently Discarded

- `TransformedCoordinate` includes a reference to the transformation metadata.
- Consumers can inspect `accuracy.horizontal`, `accuracy.vertical`, and `accuracy.is_estimate`.
- Missing accuracy is represented explicitly (`Option<f64>`), not as zero or NaN.

---

## Runtime Errors (Not Compile-Time)

The following are **intentionally runtime errors** because they depend on external data or configuration:

- Transformation grid shift or datum file unavailable (`GridUnavailable`)
- PROJ transformation engine failure (`Proj` error)
- CRS not supported by underlying engine (`UnsupportedCrs`)
- Incompatible CRS for transformation where incompatibility depends on CRS properties (e.g., different datums without available transformation)

---

## Non-Goals (Explicitly Outside Boundary)

| Category | Examples |
|----------|----------|
| Geometry engine | Polygon operations, buffering, intersection, union, difference |
| Raster processing | Reprojection, resampling, warping |
| Spatial indexing | R-tree, quadtree, k-d tree, geohash |
| Feature/geometry model | `Feature`, `Geometry`, `Point`, `LineString`, `Polygon`, `Multi*` |
| Coordinate operations | Distance, azimuth, destination point, interpolation |
| Map projection visualization | Tile generation, rendering, symbology |
| Data formats | GeoJSON, Shapefile, GeoPackage, KML, GPX I/O |
| Geocoding | Forward/reverse geocoding, place search |
| Routing | Shortest path, isochrones, network analysis |

---

## Versioning and Stability

- **Core types** (`Coordinate2D`, `Coordinate3D`, `Crs`, `Transformation`, `AxisOrder`): Semantic versioning; breaking changes require major version.
- **PROJ adapter**: Optional feature; may evolve independently.
- **Error variants**: Non-exhaustive; new variants may be added in minor versions.
- **Metadata fields**: May be extended with new optional fields in minor versions.

---

## Dependencies

| Tier | Dependency | Purpose |
|------|------------|---------|
| 0 | `std`, `core` | Foundation |
| 1 | `thiserror` | Error types |
| 1 | `serde` (optional) | Serialization |
| 2 | `proj` (optional, feature-gated) | Transformation execution |

No other dependencies. The library does not depend on `geo-types`, `nalgebra`, or any geometry crate.