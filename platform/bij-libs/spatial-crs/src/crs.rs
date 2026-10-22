//! Coordinate Reference System (CRS) representation

use std::fmt;
use std::str::FromStr;
use thiserror::Error;
use crate::axis::AxisOrder;

/// CRS authority
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CrsAuthority {
    /// EPSG (European Petroleum Survey Group)
    EPSG,
    /// OGC (Open Geospatial Consortium)
    OGC,
    /// ESRI
    ESRI,
    /// PROJ (internal)
    PROJ,
    /// Custom/other
    Other,
}

impl fmt::Display for CrsAuthority {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CrsAuthority::EPSG => write!(f, "EPSG"),
            CrsAuthority::OGC => write!(f, "OGC"),
            CrsAuthority::ESRI => write!(f, "ESRI"),
            CrsAuthority::PROJ => write!(f, "PROJ"),
            CrsAuthority::Other => write!(f, "Other"),
        }
    }
}

impl FromStr for CrsAuthority {
    type Err = CrsAuthorityParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_uppercase().as_str() {
            "EPSG" => Ok(CrsAuthority::EPSG),
            "OGC" => Ok(CrsAuthority::OGC),
            "ESRI" => Ok(CrsAuthority::ESRI),
            "PROJ" => Ok(CrsAuthority::PROJ),
            _ => Ok(CrsAuthority::Other),
        }
    }
}

#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub enum CrsAuthorityParseError {
    #[error("invalid CRS authority: {0}")]
    Invalid(String),
}

/// CRS definition source
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CrsDefinition {
    /// EPSG code
    Epsg(u32),
    /// WKT string
    Wkt(String),
    /// PROJ string
    ProjString(String),
    /// WKT with authority
    WktWithAuthority { wkt: String, authority: CrsAuthority, code: String },
    /// Custom definition
    Custom(String),
}

/// CRS definition parse error
#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub enum CrsDefinitionParseError {
    #[error("invalid CRS definition: {reason}")]
    Invalid { reason: String },
    #[error("unsupported CRS definition format: {format}")]
    UnsupportedFormat { format: String },
    #[error("missing required field: {field}")]
    MissingField { field: String },
}

/// Coordinate Reference System
///
/// A CRS uniquely identifies a coordinate reference system.
/// It can be created from EPSG code, WKT, PROJ string, or custom definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Crs {
    definition: CrsDefinition,
    axis_order: Option<crate::axis::AxisOrder>,
    name: Option<String>,
    /// Cached PROJ CRS object (internal)
    #[cfg(feature = "proj")]
    proj_crs: Option<proj::Proj>,
}

impl Crs {
    /// Create a CRS from an EPSG code
    pub fn from_epsg(code: u32) -> Result<Self, crate::error::Error> {
        Ok(Self {
            definition: CrsDefinition::Epsg(code),
            axis_order: None,
            name: None,
            #[cfg(feature = "proj")]
            proj_crs: None,
        })
    }

    /// Create a CRS from a WKT string
    pub fn from_wkt(wkt: impl Into<String>) -> Result<Self, crate::error::Error> {
        let wkt = wkt.into();
        if wkt.trim().is_empty() {
            return Err(crate::error::Error::InvalidCrsDefinition {
                reason: "WKT string is empty".to_string(),
            });
        }
        Ok(Self {
            definition: CrsDefinition::Wkt(wkt),
            axis_order: None,
            name: None,
            #[cfg(feature = "proj")]
            proj_crs: None,
        })
    }

    /// Create a CRS from a PROJ string
    pub fn from_proj_string(proj_string: impl Into<String>) -> Result<Self, crate::error::Error> {
        let proj_string = proj_string.into();
        if proj_string.trim().is_empty() {
            return Err(crate::error::Error::InvalidProjString {
                reason: "PROJ string is empty".to_string(),
            });
        }
        Ok(Self {
            definition: CrsDefinition::ProjString(proj_string),
            axis_order: None,
            name: None,
            #[cfg(feature = "proj")]
            proj_crs: None,
        })
    }

    /// Create a CRS from WKT with explicit authority
    pub fn from_wkt_with_authority(wkt: impl Into<String>, authority: CrsAuthority, code: impl Into<String>) -> Result<Self, crate::error::Error> {
        let wkt = wkt.into();
        if wkt.trim().is_empty() {
            return Err(crate::error::Error::InvalidCrsDefinition {
                reason: "WKT string is empty".to_string(),
            });
        }
        Ok(Self {
            definition: CrsDefinition::WktWithAuthority {
                wkt,
                authority,
                code: code.into(),
            },
            axis_order: None,
            name: None,
            #[cfg(feature = "proj")]
            proj_crs: None,
        })
    }

    /// Get the CRS authority (if from EPSG)
    pub fn authority(&self) -> Option<CrsAuthority> {
        match &self.definition {
            CrsDefinition::Epsg(_) => Some(CrsAuthority::EPSG),
            CrsDefinition::WktWithAuthority { authority, .. } => Some(*authority),
            _ => None,
        }
    }

    /// Get the CRS code (if from EPSG)
    pub fn code(&self) -> Option<u32> {
        match &self.definition {
            CrsDefinition::Epsg(code) => Some(*code),
            CrsDefinition::WktWithAuthority { code, .. } => code.parse().ok(),
            _ => None,
        }
    }

    /// Get the CRS definition
    pub fn definition(&self) -> &CrsDefinition {
        &self.definition
    }

    /// Get the axis order (if set)
    pub fn axis_order(&self) -> Option<crate::axis::AxisOrder> {
        self.axis_order
    }

    /// Set the axis order explicitly
    pub fn with_axis_order(mut self, axis_order: crate::axis::AxisOrder) -> Self {
        self.axis_order = Some(axis_order);
        self
    }

    /// Set the CRS name
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Get the CRS name (if set)
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Get the WKT representation (if available)
    pub fn to_wkt(&self) -> Option<String> {
        match &self.definition {
            CrsDefinition::Wkt(wkt) => Some(wkt.clone()),
            CrsDefinition::WktWithAuthority { wkt, .. } => Some(wkt.clone()),
            _ => None,
        }
    }

    /// Get the PROJ string representation (if available)
    pub fn to_proj_string(&self) -> Option<String> {
        match &self.definition {
            CrsDefinition::ProjString(s) => Some(s.clone()),
            _ => None,
        }
    }

    /// Check if this is a geographic CRS (lat/lon based)
    pub fn is_geographic(&self) -> bool {
        self.axis_order.map(|ao| ao.is_geographic()).unwrap_or(false)
    }

    /// Check if this is a projected CRS (XY based)
    pub fn is_projected(&self) -> bool {
        self.axis_order.map(|ao| ao.is_projected()).unwrap_or(false)
    }

    /// Get the axis order for this CRS (inferred or explicit)
    pub fn effective_axis_order(&self) -> crate::axis::AxisOrder {
        self.axis_order.unwrap_or_else(|| self.infer_axis_order())
    }

    /// Infer axis order from CRS definition
    fn infer_axis_order(&self) -> crate::axis::AxisOrder {
        match &self.definition {
            CrsDefinition::Epsg(code) => {
                // Known EPSG codes
                match *code {
                    4326 | 4269 | 4283 | 4284 => crate::axis::AxisOrder::LatLon, // Geographic 2D
                    4979 | 4980 => crate::axis::AxisOrder::LonLatHeight, // Geographic 3D
                    32600..=32799 => crate::axis::AxisOrder::XY, // UTM zones
                    3857 => crate::axis::AxisOrder::XY, // Web Mercator
                    _ => crate::axis::AxisOrder::XY, // Default to projected
                }
            }
            CrsDefinition::Wkt(wkt) | CrsDefinition::WktWithAuthority { wkt, .. } => {
                let wkt_upper = wkt.to_uppercase();
                if wkt_upper.contains("GEOGCS") || wkt_upper.contains("GEODETICCRS") {
                    crate::axis::AxisOrder::LatLon
                } else if wkt_upper.contains("PROJCS") || wkt_upper.contains("PROJECTEDCRS") {
                    crate::axis::AxisOrder::XY
                } else {
                    crate::axis::AxisOrder::XY
                }
            }
            CrsDefinition::ProjString(proj) => {
                let proj_upper = proj.to_uppercase();
                if proj_upper.contains("+PROJ=LONGITUDE") || proj_upper.contains("+PROJ=LATITUDE") {
                    crate::axis::AxisOrder::LonLat
                } else {
                    crate::axis::AxisOrder::XY
                }
            }
            _ => crate::axis::AxisOrder::XY,
        }
    }
}

impl fmt::Display for Crs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(name) = &self.name {
            write!(f, "{}", name)?;
        } else {
            match &self.definition {
                CrsDefinition::Epsg(code) => write!(f, "EPSG:{}", code)?,
                CrsDefinition::Wkt(_) => write!(f, "WKT(...)")?,
                CrsDefinition::WktWithAuthority { authority, code, .. } => write!(f, "{}:{}", authority, code)?,
                CrsDefinition::ProjString(_) => write!(f, "PROJ(...)")?,
                CrsDefinition::Custom(s) => write!(f, "Custom({})", s)?,
            }
        }
        if let Some(axis_order) = self.axis_order {
            write!(f, " [{}]", axis_order)?;
        }
        Ok(())
    }
}