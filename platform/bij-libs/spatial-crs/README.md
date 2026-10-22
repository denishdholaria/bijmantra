# bij-spatial-crs

Coordinate reference system representation and transformation for BijMantra.

**Status:** Experimental — not yet integrated into BijMantra architecture.

---

## Purpose

Provide a **scientific abstraction layer** over coordinate reference systems and transformations.

`spatial-crs` owns the **scientific semantics** of coordinate reference systems and transformations.
PROJ owns the **transformation execution**.

This library does **not** expose PROJ types directly. It provides a stable, scientific abstraction
over coordinate reference systems that happens to use PROJ for execution.

---

## Non-Goals

- Not a geometry library (intersection, buffering, etc.)
- Not a raster library
- Not a field/crop/agriculture library
- Not a QGIS/desktop GIS replacement
- Not a PROJ wrapper that merely re-exports PROJ types

---

## Quickstart

```rust
use bij_spatial_crs::{Crs, Coordinate, Transformation, AxisOrder};

fn main() -> Result<(), bij_spatial_crs::Error> {
    // Define CRS by EPSG code
    let wgs84 = Crs::from_epsg(4326)?;
    let utm32n = Crs::from_epsg(32632)?;

    // Create a coordinate with explicit axis order
    let coordinate = Coordinate::new(8.6821, 50.1109, AxisOrder::LatLon);

    // Transform
    let transformed = Transformation::new(&wgs84, &utm32n)?.transform(coordinate)?;

    println!("WGS84: {}", coordinate);
    println!("UTM32N: {} (zone 32N)", transformed);
    println!("Accuracy: {:?}", transformed.metadata().accuracy);

    Ok(())
}
```

---

## Core Concepts

| Concept | Type | Description |
|---------|------|-------------|
| **CRS** | `Crs` | Coordinate reference system identity (EPSG, WKT, PROJ string) |
| **Coordinate** | `Coordinate` | Typed coordinate with explicit axis order |
| **Transformation** | `Transformation` | CRS-to-CRS transformation with metadata |
| **Result** | `TransformedCoordinate` | Coordinate + transformation metadata |
| **Axis Order** | `AxisOrder` | Explicit axis semantics (LatLon, LonLat, XY, etc.) |

---

## Axis Order — Explicit, Not Implicit

Coordinates **always** carry explicit axis order. No implicit "LAT/LON" or "X/Y" assumptions.

```rust
use bij_spatial_crs::{Coordinate, AxisOrder};

// Explicit axis order — no ambiguity
let latlon = Coordinate::new(50.1109, 8.6821, AxisOrder::LatLon);
let lonlat = Coordinate::new(8.6821, 50.1109, AxisOrder::LonLat);
let xy = Coordinate::new(500000.0, 5000000.0, AxisOrder::XY);
```

---

## Transformation Metadata — Honest About Accuracy

Transformation results include metadata about what the underlying engine can substantiate:

```rust
let result = transformation.transform(coordinate)?;

println!("Coordinate: {}", result.coordinate());
println!("Method: {}", result.metadata().method);
println!("Accuracy: {:?}", result.metadata().accuracy);
println!("Grid used: {:?}", result.metadata().grid_used);
```

**Accuracy is not promised** — it is reported honestly based on what the underlying
transformation engine (PROJ) can substantiate. Grid shifts, network resources,
and datum transformations all affect actual accuracy.

---

## Errors — Scientific, Not Implementation

Errors describe **what went wrong scientifically**, not which PROJ function failed:

```rust
use bij_spatial_crs::{Error, Crs};

let crs = Crs::from_epsg(999999).unwrap_err();
// Error::UnknownCrs { code: 999999 }
```

---

## External Ecosystem — Contained

```
BijMantra
      │
      ▼
┌─────────────────────┐
│   spatial-crs       │
│                     │
│ Crs                 │
│ Coordinate          │
│ Transformation      │
│ TransformedCoordinate│
│ AxisOrder           │
│ Error               │
│                     │
│ PROJ Adapter        │
└──────────┬──────────┘
           │
           ▼
       proj (0.31+)
           │
           ▼
       PROJ 9.6+
```

The `proj` crate is an **implementation detail**, not a public dependency.

---

## Status

**Experimental** — API may change. See `docs/contract.md` for the full capability contract.

---

## License

Apache-2.0 OR MIT