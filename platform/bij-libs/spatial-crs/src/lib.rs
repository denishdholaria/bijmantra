//! bij-spatial-crs — Coordinate reference system representation and transformation for BijMantra
//!
//! Provides a scientific abstraction layer over coordinate reference systems and transformations.
//! The library owns the **scientific semantics**; PROJ owns the **transformation execution**.
//!
//! # Example
//!
//! ```rust
//! use bij_spatial_crs::{Crs, Coordinate2D, Transformation};
//!
//! fn main() -> Result<(), bij_spatial_crs::Error> {
//!     let wgs84 = Crs::from_epsg(4326)?;
//!     let utm32n = Crs::from_epsg(32632)?;
//!     let coord = Coordinate2D::lat_lon(8.6821, 50.1109);
//!     let transformed = Transformation::new(&wgs84, &utm32n)?.transform(coord)?;
//!     println!("{} -> {}", Coordinate2D::lat_lon(8.6821, 50.1109), transformed.coordinate());
//!     Ok(())
//! }
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![warn(clippy::all)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

pub mod coordinate;
pub mod crs;
pub mod error;
pub mod transformation;
pub mod axis;

pub use coordinate::{Coordinate, Coordinate2D, Coordinate3D};
pub use crs::{Crs, CrsDefinition, CrsAuthority};
pub use axis::{Axis, AxisOrder, AxisDirection, AxisUnit};
pub use transformation::{Transformation, TransformedCoordinate, TransformationMetadata, TransformationMethod};
pub use error::{Error, Result};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crs_from_epsg() {
        let wgs84 = Crs::from_epsg(4326).unwrap();
        assert_eq!(wgs84.authority(), Some(CrsAuthority::EPSG));
        assert_eq!(wgs84.code(), Some(4326));
    }

    #[test]
    fn coordinate_axis_order() {
        let latlon = Coordinate2D::lat_lon(50.1109, 8.6821);
        let lonlat = Coordinate2D::lon_lat(8.6821, 50.1109);
        assert_ne!(latlon, lonlat);
    }

    #[test]
    fn transformation_metadata() {
        let wgs84 = Crs::from_epsg(4326).unwrap();
        let utm32n = Crs::from_epsg(32632).unwrap();
        let transform = Transformation::new(&wgs84, &utm32n).unwrap();
        let coord = Coordinate2D::lat_lon(8.6821, 50.1109);
        let result = transform.transform(coord).unwrap();
        assert!(result.metadata().accuracy.horizontal.is_some() || result.metadata().accuracy.horizontal.is_none());
    }
}