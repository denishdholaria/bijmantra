//! Axis definitions and axis order semantics

use std::fmt;
use std::str::FromStr;
use thiserror::Error;

/// Axis direction
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AxisDirection {
    /// North
    North,
    /// South
    South,
    /// East
    East,
    /// West
    West,
    /// Up
    Up,
    /// Down
    Down,
    /// Other (custom)
    Other,
}

impl fmt::Display for AxisDirection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AxisDirection::North => write!(f, "North"),
            AxisDirection::South => write!(f, "South"),
            AxisDirection::East => write!(f, "East"),
            AxisDirection::West => write!(f, "West"),
            AxisDirection::Up => write!(f, "Up"),
            AxisDirection::Down => write!(f, "Down"),
            AxisDirection::Other => write!(f, "Other"),
        }
    }
}

/// Axis unit
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AxisUnit {
    /// Degree
    Degree,
    /// Meter
    Meter,
    /// Foot
    Foot,
    /// Foot (US survey)
    UsFoot,
    /// Radian
    Radian,
    /// Other
    Other,
}

impl fmt::Display for AxisUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AxisUnit::Degree => write!(f, "degree"),
            AxisUnit::Meter => write!(f, "metre"),
            AxisUnit::Foot => write!(f, "foot"),
            AxisUnit::UsFoot => write!(f, "US survey foot"),
            AxisUnit::Radian => write!(f, "radian"),
            AxisUnit::Other => write!(f, "other"),
        }
    }
}

/// Axis definition
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Axis {
    pub name: String,
    pub abbreviation: String,
    pub direction: AxisDirection,
    pub unit: AxisUnit,
}

impl Axis {
    pub fn new(name: impl Into<String>, abbreviation: impl Into<String>, direction: AxisDirection, unit: AxisUnit) -> Self {
        Self {
            name: name.into(),
            abbreviation: abbreviation.into(),
            direction,
            unit,
        }
    }
}

/// Axis order — explicit coordinate interpretation
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AxisOrder {
    /// Latitude, Longitude (traditional geographic)
    LatLon,
    /// Longitude, Latitude (ISO 19111, EPSG standard)
    LonLat,
    /// X, Y (projected)
    XY,
    /// Y, X (some projected systems)
    YX,
    /// X, Y, Z
    XYZ,
    /// Longitude, Latitude, Height
    LonLatHeight,
    /// Latitude, Longitude, Height
    LatLonHeight,
}

impl AxisOrder {
    /// Number of components in this axis order
    pub fn dimension(&self) -> usize {
        match self {
            AxisOrder::LatLon | AxisOrder::LonLat | AxisOrder::XY | AxisOrder::YX => 2,
            AxisOrder::XYZ | AxisOrder::LonLatHeight | AxisOrder::LatLonHeight => 3,
        }
    }

    /// Check if this axis order is geographic (lat/lon based)
    pub fn is_geographic(&self) -> bool {
        matches!(self, AxisOrder::LatLon | AxisOrder::LonLat | AxisOrder::LonLatHeight | AxisOrder::LatLonHeight)
    }

    /// Check if this axis order is projected (XY based)
    pub fn is_projected(&self) -> bool {
        matches!(self, AxisOrder::XY | AxisOrder::YX | AxisOrder::XYZ)
    }

    /// Get the axis names for this order
    pub fn axis_names(&self) -> &'static [&'static str] {
        match self {
            AxisOrder::LatLon => &["Latitude", "Longitude"],
            AxisOrder::LonLat => &["Longitude", "Latitude"],
            AxisOrder::XY => &["X", "Y"],
            AxisOrder::YX => &["Y", "X"],
            AxisOrder::XYZ => &["X", "Y", "Z"],
            AxisOrder::LonLatHeight => &["Longitude", "Latitude", "Height"],
            AxisOrder::LatLonHeight => &["Latitude", "Longitude", "Height"],
        }
    }
}

impl fmt::Display for AxisOrder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AxisOrder::LatLon => write!(f, "LatLon"),
            AxisOrder::LonLat => write!(f, "LonLat"),
            AxisOrder::XY => write!(f, "XY"),
            AxisOrder::YX => write!(f, "YX"),
            AxisOrder::XYZ => write!(f, "XYZ"),
            AxisOrder::LonLatHeight => write!(f, "LonLatHeight"),
            AxisOrder::LatLonHeight => write!(f, "LatLonHeight"),
        }
    }
}

#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub enum AxisOrderParseError {
    #[error("unknown axis order: {0}")]
    Unknown(String),
    #[error("invalid axis order format: {0}")]
    InvalidFormat(String),
}

impl FromStr for AxisOrder {
    type Err = AxisOrderParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "latlon" | "lat,lon" | "latitude,longitude" => Ok(AxisOrder::LatLon),
            "lonlat" | "lon,lat" | "longitude,latitude" => Ok(AxisOrder::LonLat),
            "xy" | "x,y" | "easting,northing" => Ok(AxisOrder::XY),
            "yx" | "y,x" | "northing,easting" => Ok(AxisOrder::YX),
            "xyz" | "x,y,z" => Ok(AxisOrder::XYZ),
            "lonlatheight" | "lon,lat,height" | "longitude,latitude,height" => Ok(AxisOrder::LonLatHeight),
            "latlonheight" | "lat,lon,height" | "latitude,longitude,height" => Ok(AxisOrder::LatLonHeight),
            _ => Err(AxisOrderParseError::Unknown(s.to_string())),
        }
    }
}

impl From<AxisOrder> for [f64; 2] {
    fn from(order: AxisOrder) -> Self {
        match order.dimension() {
            2 => [0.0, 0.0],
            3 => [0.0, 0.0],  // 3D axis order treated as 2D (first two components)
            _ => [0.0, 0.0],
        }
    }
}

impl From<AxisOrder> for [f64; 3] {
    fn from(order: AxisOrder) -> Self {
        match order.dimension() {
            3 => [0.0, 0.0, 0.0],
            2 => [0.0, 0.0, 0.0],  // 2D axis order treated as 3D (with zero Z)
            _ => [0.0, 0.0, 0.0],
        }
    }
}