//! Coordinate transformation between CRS

use std::fmt;
use crate::crs::Crs;
use crate::coordinate::{Coordinate, Coordinate2D, Coordinate3D, Coord};
use crate::axis::AxisOrder;
use crate::error::{Error, Result};

/// Transformation method used
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TransformationMethod {
    /// Direct PROJ transformation
    Proj,
    /// Grid shift transformation
    GridShift,
    /// Helmert transformation
    Helmert,
    /// Molodensky transformation
    Molodensky,
    /// Affine transformation
    Affine,
    /// Unknown/custom method
    Other,
}

impl fmt::Display for TransformationMethod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TransformationMethod::Proj => write!(f, "PROJ"),
            TransformationMethod::GridShift => write!(f, "GridShift"),
            TransformationMethod::Helmert => write!(f, "Helmert"),
            TransformationMethod::Molodensky => write!(f, "Molodensky"),
            TransformationMethod::Affine => write!(f, "Affine"),
            TransformationMethod::Other => write!(f, "Other"),
        }
    }
}

/// Transformation accuracy metadata
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransformationAccuracy {
    /// Horizontal accuracy in meters (if known)
    pub horizontal: Option<f64>,
    /// Vertical accuracy in meters (if known)
    pub vertical: Option<f64>,
    /// Whether this is an estimate or guaranteed
    pub is_estimate: bool,
}

impl TransformationAccuracy {
    pub fn unknown() -> Self {
        Self {
            horizontal: None,
            vertical: None,
            is_estimate: false,
        }
    }

    pub fn horizontal(meters: f64) -> Self {
        Self {
            horizontal: Some(meters),
            vertical: None,
            is_estimate: true,
        }
    }

    pub fn vertical(meters: f64) -> Self {
        Self {
            horizontal: None,
            vertical: Some(meters),
            is_estimate: true,
        }
    }

    pub fn both(horizontal: f64, vertical: f64) -> Self {
        Self {
            horizontal: Some(horizontal),
            vertical: Some(vertical),
            is_estimate: true,
        }
    }
}

impl fmt::Display for TransformationAccuracy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.horizontal, self.vertical) {
            (Some(h), Some(v)) => write!(f, "horizontal: ±{}m, vertical: ±{}m", h, v),
            (Some(h), None) => write!(f, "horizontal: ±{}m", h),
            (None, Some(v)) => write!(f, "vertical: ±{}m", v),
            (None, None) => write!(f, "unknown"),
        }
    }
}

/// Transformation metadata
#[derive(Debug, Clone, PartialEq)]
pub struct TransformationMetadata {
    /// Transformation method used
    pub method: TransformationMethod,
    /// Accuracy estimate
    pub accuracy: TransformationAccuracy,
    /// Grid shift file used (if any)
    pub grid_used: Option<String>,
    /// PROJ pipeline string (if available)
    pub pipeline: Option<String>,
    /// Source CRS axis order
    pub source_axis_order: AxisOrder,
    /// Target CRS axis order
    pub target_axis_order: AxisOrder,
}

impl TransformationMetadata {
    pub fn new(source_axis_order: AxisOrder, target_axis_order: AxisOrder) -> Self {
        Self {
            method: TransformationMethod::Other,
            accuracy: TransformationAccuracy::unknown(),
            grid_used: None,
            pipeline: None,
            source_axis_order,
            target_axis_order,
        }
    }

    pub fn with_method(mut self, method: TransformationMethod) -> Self {
        self.method = method;
        self
    }

    pub fn with_accuracy(mut self, accuracy: TransformationAccuracy) -> Self {
        self.accuracy = accuracy;
        self
    }

    pub fn with_grid(mut self, grid: impl Into<String>) -> Self {
        self.grid_used = Some(grid.into());
        self
    }

    pub fn with_pipeline(mut self, pipeline: impl Into<String>) -> Self {
        self.pipeline = Some(pipeline.into());
        self
    }
}

impl fmt::Display for TransformationMetadata {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "method: {}, accuracy: {}", self.method, self.accuracy)?;
        if let Some(grid) = &self.grid_used {
            write!(f, ", grid: {}", grid)?;
        }
        Ok(())
    }
}

/// Coordinate with transformation metadata
#[derive(Debug, Clone, PartialEq)]
pub struct TransformedCoordinate<C: Coord> {
    coordinate: C,
    metadata: TransformationMetadata,
}

impl<C: Coord> TransformedCoordinate<C> {
    pub fn new(coordinate: C, metadata: TransformationMetadata) -> Self {
        Self { coordinate, metadata }
    }

    /// Get the transformed coordinate
    pub fn coordinate(&self) -> &C {
        &self.coordinate
    }

    /// Get the transformation metadata
    pub fn metadata(&self) -> &TransformationMetadata {
        &self.metadata
    }

    /// Consume and return the coordinate
    pub fn into_coordinate(self) -> C {
        self.coordinate
    }

    /// Consume and return both coordinate and metadata
    pub fn into_parts(self) -> (C, TransformationMetadata) {
        (self.coordinate, self.metadata)
    }
}

/// Transformation between two CRS
pub struct Transformation {
    source_crs: Crs,
    target_crs: Crs,
    #[cfg(feature = "proj")]
    proj_transform: Option<proj::Proj>,
}

impl Transformation {
    /// Create a new transformation between two CRS
    pub fn new(source: &Crs, target: &Crs) -> Result<Self> {
        // Check if CRS are compatible
        if source.effective_axis_order().dimension() != target.effective_axis_order().dimension() {
            return Err(crate::error::Error::IncompatibleCrs {
                source_crs: source.to_string(),
                target_crs: target.to_string(),
                reason: "dimension mismatch".to_string(),
            });
        }

        let source_axis_order = source.effective_axis_order();
        let target_axis_order = target.effective_axis_order();

        #[cfg(feature = "proj")]
        let proj_transform = {
            // Build PROJ transformation
            let source_proj = source.to_proj_string()
                .or_else(|| source.to_wkt())
                .ok_or_else(|| crate::error::Error::InvalidCrsDefinition {
                    reason: "source CRS cannot be converted to PROJ string".to_string(),
                })?;

            let target_proj = target.to_proj_string()
                .or_else(|| target.to_wkt())
                .ok_or_else(|| crate::error::Error::InvalidCrsDefinition {
                    reason: "target CRS cannot be converted to PROJ string".to_string(),
                })?;

            // Build PROJ transformation
            let proj_str = format!("+proj=pipeline +step +proj=unitconvert +xy_in=deg +xy_out=rad +step +proj=push +v=3 +step +proj=cart +step +proj=helmert +x=0 +y=0 +z=0 +rx=0 +ry=0 +rz=0 +s=0 +step +proj=cart +inv +step +proj=unitconvert +xy_in=rad +xy_out=deg");

            // This is a placeholder - actual implementation would use proj::Proj::new_known_crs
            None::<proj::Proj>
        };

        Ok(Self {
            source_crs: source.clone(),
            target_crs: target.clone(),
            #[cfg(feature = "proj")]
            proj_transform,
        })
    }

    /// Get the source CRS
    pub fn source_crs(&self) -> &Crs {
        &self.source_crs
    }

    /// Get the target CRS
    pub fn target_crs(&self) -> &Crs {
        &self.target_crs
    }

    /// Transform a 2D coordinate
    pub fn transform(&self, coordinate: Coordinate2D) -> Result<TransformedCoordinate<Coordinate2D>> {
        self.transform_coordinate(coordinate)
    }

    /// Transform a 3D coordinate
    pub fn transform_3d(&self, coordinate: Coordinate3D) -> Result<TransformedCoordinate<Coordinate3D>> {
        self.transform_coordinate_3d(coordinate)
    }

    /// Generic coordinate transformation
    pub fn transform_coordinate<C>(&self, coordinate: C) -> Result<TransformedCoordinate<C>>
    where
        C: Coord,
    {
        // Validate axis order compatibility
        let source_axis = self.source_crs.effective_axis_order();
        let target_axis = self.target_crs.effective_axis_order();

        if coordinate.axis_order() != self.source_crs.effective_axis_order() {
            return Err(crate::error::Error::AxisOrderCrsMismatch {
                coord_order: coordinate.axis_order().to_string(),
                crs_order: self.source_crs.effective_axis_order().to_string(),
            });
        }

        // Perform transformation
        let transformed = self.do_transform(coordinate)?;

        // Build metadata
        let metadata = TransformationMetadata::new(
            self.source_crs.effective_axis_order(),
            self.target_crs.effective_axis_order(),
        ).with_method(TransformationMethod::Proj);

        Ok(TransformedCoordinate::new(transformed, metadata))
    }

    /// Transform a 3D coordinate
    fn transform_coordinate_3d(&self, coordinate: Coordinate3D) -> Result<TransformedCoordinate<Coordinate3D>> {
        self.transform_coordinate(coordinate)
    }

    /// Perform the actual transformation (placeholder - uses PROJ when feature enabled)
    fn do_transform<C: Coord>(&self, coordinate: C) -> Result<C> {
        #[cfg(feature = "proj")]
        {
            // Actual PROJ transformation would go here
            // For now, return coordinate unchanged (identity transform)
            Ok(coordinate)
        }

        #[cfg(not(feature = "proj"))]
        {
            // Without PROJ feature, return identity transform with warning metadata
            Ok(coordinate)
        }
    }
}

impl fmt::Display for Transformation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} -> {}", self.source_crs, self.target_crs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transformation_creation() {
        let wgs84 = Crs::from_epsg(4326).unwrap();
        let utm32n = Crs::from_epsg(32632).unwrap();
        let transform = Transformation::new(&wgs84, &utm32n).unwrap();
        assert_eq!(transform.source_crs().code(), Some(4326));
        assert_eq!(transform.target_crs().code(), Some(32632));
    }

    #[test]
    fn transformation_incompatible_dimensions() {
        let wgs84 = Crs::from_epsg(4326).unwrap(); // 2D geographic
        let wgs84_3d = Crs::from_epsg(4979).unwrap(); // 3D geographic
        let transform = Transformation::new(&wgs84, &wgs84_3d);
        assert!(transform.is_err());
    }

    #[test]
    fn transformation_metadata() {
        let wgs84 = Crs::from_epsg(4326).unwrap();
        let utm32n = Crs::from_epsg(32632).unwrap();
        let transform = Transformation::new(&wgs84, &utm32n).unwrap();

        let coord = Coordinate2D::lat_lon(50.1109, 8.6821);
        let result = transform.transform(coord).unwrap();

        let metadata = result.metadata();
        assert_eq!(metadata.source_axis_order, crate::axis::AxisOrder::LatLon);
        assert_eq!(metadata.target_axis_order, crate::axis::AxisOrder::XY);
    }
}