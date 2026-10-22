//! Coordinate representation with explicit axis order

use std::fmt;
use std::str::FromStr;
use crate::axis::{AxisOrder, AxisDirection, AxisOrderParseError};
use crate::error::{Error, Result};

/// 2D coordinate with explicit axis order
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coordinate2D {
    x: f64,
    y: f64,
    axis_order: AxisOrder,
}

/// 3D coordinate with explicit axis order
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coordinate3D {
    x: f64,
    y: f64,
    z: f64,
    axis_order: AxisOrder,
}

/// Coordinate trait for unified operations
pub trait Coord {
    fn axis_order(&self) -> AxisOrder;
    fn dimension(&self) -> usize;
    fn get(&self, index: usize) -> Option<f64>;
    fn set(&mut self, index: usize, value: f64) -> Result<()>;
    fn iter(&self) -> Box<dyn Iterator<Item = f64> + '_>;
    fn axis_name(&self, index: usize) -> Option<&'static str>;
}

/// 2D coordinate constructor
impl Coordinate2D {
    pub fn new(x: f64, y: f64, axis_order: AxisOrder) -> Self { Self { x, y, axis_order } }
    pub fn lat_lon(lat: f64, lon: f64) -> Self { Self::new(lat, lon, AxisOrder::LatLon) }
    pub fn lon_lat(lon: f64, lat: f64) -> Self { Self::new(lon, lat, AxisOrder::LonLat) }
    pub fn xy(x: f64, y: f64) -> Self { Self::new(x, y, AxisOrder::XY) }
    pub fn yx(y: f64, x: f64) -> Self { Self::new(y, x, AxisOrder::YX) }
    pub fn x(&self) -> f64 { self.x }
    pub fn y(&self) -> f64 { self.y }
    pub fn lat(&self) -> f64 { match self.axis_order { AxisOrder::LatLon => self.x, AxisOrder::LonLat => self.y, AxisOrder::LatLonHeight => self.x, _ => self.x } }
    pub fn lon(&self) -> f64 { match self.axis_order { AxisOrder::LatLon => self.y, AxisOrder::LonLat => self.x, AxisOrder::LonLatHeight => self.y, _ => self.y } }
    pub fn axis_order(&self) -> AxisOrder { self.axis_order }
    pub fn axis_order_ref(&self) -> &AxisOrder { &self.axis_order }
    pub fn with_axis_order(self, new_order: AxisOrder) -> Result<Self> {
        if self.axis_order.dimension() != new_order.dimension() { return Err(Error::InvalidDimension { expected: new_order.dimension(), actual: self.axis_order.dimension() }); }
        Ok(Self { x: self.x, y: self.y, axis_order: new_order })
    }
}

impl Coordinate3D {
    pub fn new(x: f64, y: f64, z: f64, axis_order: AxisOrder) -> Self { Self { x, y, z, axis_order } }
    pub fn lat_lon_height(lat: f64, lon: f64, height: f64) -> Self { Self::new(lat, lon, height, AxisOrder::LatLonHeight) }
    pub fn lon_lat_height(lon: f64, lat: f64, height: f64) -> Self { Self::new(lon, lat, height, AxisOrder::LonLatHeight) }
    pub fn xyz(x: f64, y: f64, z: f64) -> Self { Self::new(x, y, z, AxisOrder::XYZ) }
    pub fn x(&self) -> f64 { self.x }
    pub fn y(&self) -> f64 { self.y }
    pub fn z(&self) -> f64 { self.z }
    pub fn lat(&self) -> f64 { match self.axis_order { AxisOrder::LatLonHeight => self.x, AxisOrder::LonLatHeight => self.y, _ => self.x } }
    pub fn lon(&self) -> f64 { match self.axis_order { AxisOrder::LatLonHeight => self.y, AxisOrder::LonLatHeight => self.x, _ => self.y } }
    pub fn height(&self) -> f64 { self.z }
    pub fn axis_order(&self) -> AxisOrder { self.axis_order }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Coordinate { Coord2D(Coordinate2D), Coord3D(Coordinate3D) }

impl Coordinate {
    pub fn as_2d(&self) -> Option<&Coordinate2D> { match self { Coordinate::Coord2D(c) => Some(c), _ => None } }
    pub fn as_3d(&self) -> Option<&Coordinate3D> { match self { Coordinate::Coord3D(c) => Some(c), _ => None } }
    pub fn into_2d(self) -> Option<Coordinate2D> { match self { Coordinate::Coord2D(c) => Some(c), _ => None } }
    pub fn into_3d(self) -> Option<Coordinate3D> { match self { Coordinate::Coord3D(c) => Some(c), _ => None } }
    pub fn axis_order(&self) -> AxisOrder { match self { Coordinate::Coord2D(c) => c.axis_order(), Coordinate::Coord3D(c) => c.axis_order() } }
    pub fn dimension(&self) -> usize { match self { Coordinate::Coord2D(c) => c.dimension(), Coordinate::Coord3D(c) => c.dimension() } }
    pub fn get(&self, index: usize) -> Option<f64> { match self { Coordinate::Coord2D(c) => c.get(index), Coordinate::Coord3D(c) => c.get(index) } }
    pub fn set(&mut self, index: usize, value: f64) -> Result<()> { match self { Coordinate::Coord2D(c) => c.set(index, value), Coordinate::Coord3D(c) => c.set(index, value) } }
    fn iter(&self) -> Box<dyn Iterator<Item = f64> + '_> { match self { Coordinate::Coord2D(c) => c.iter(), Coordinate::Coord3D(c) => c.iter() } }
    fn axis_name(&self, index: usize) -> Option<&'static str> { match self { Coordinate::Coord2D(c) => c.axis_name(index), Coordinate::Coord3D(c) => c.axis_name(index) } }
}

impl fmt::Display for Coordinate2D { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { let names = self.axis_order.axis_names(); write!(f, "{}={:.6}, {}={:.6}", names[0], self.x, names[1], self.y) } }
impl fmt::Display for Coordinate3D { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { let names = self.axis_order.axis_names(); write!(f, "{}={:.6}, {}={:.6}, {}={:.6}", names[0], self.x, names[1], self.y, names[2], self.z) } }
impl fmt::Display for Coordinate { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { match self { Coordinate::Coord2D(c) => write!(f, "{}", c), Coordinate::Coord3D(c) => write!(f, "{}", c) } } }
impl From<Coordinate2D> for Coordinate { fn from(c: Coordinate2D) -> Self { Coordinate::Coord2D(c) } }
impl From<Coordinate3D> for Coordinate { fn from(c: Coordinate3D) -> Self { Coordinate::Coord3D(c) } }

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CoordinateParseError { #[error("invalid coordinate format: {0}")] InvalidFormat(String), #[error("axis order mismatch: expected {expected}, got {actual}")] AxisOrderMismatch { expected: String, actual: String }, #[error("dimension mismatch: expected {expected}D, got {actual}D")] DimensionMismatch { expected: usize, actual: usize } }

impl FromStr for Coordinate2D {
    type Err = CoordinateParseError;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        let parts: Vec<&str> = s.split(',').map(|s| s.trim()).collect();
        if parts.len() != 2 {
            return Err(CoordinateParseError::InvalidFormat("expected 2 components (x,y or lat,lon)".to_string()));
        }
        let x = parts[0].parse::<f64>().map_err(|_| CoordinateParseError::InvalidFormat("invalid number".to_string()))?;
        let y = parts[1].parse::<f64>().map_err(|_| CoordinateParseError::InvalidFormat("invalid number".to_string()))?;
        Ok(Self::new(x, y, AxisOrder::LatLon))
    }
}

impl FromStr for Coordinate3D {
    type Err = CoordinateParseError;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        let parts: Vec<&str> = s.split(',').map(|s| s.trim()).collect();
        if parts.len() != 3 {
            return Err(CoordinateParseError::InvalidFormat("expected 3 components (x,y,z or lat,lon,height)".to_string()));
        }
        let x = parts[0].parse::<f64>().map_err(|_| CoordinateParseError::InvalidFormat("invalid number".to_string()))?;
        let y = parts[1].parse::<f64>().map_err(|_| CoordinateParseError::InvalidFormat("invalid number".to_string()))?;
        let z = parts[2].parse::<f64>().map_err(|_| CoordinateParseError::InvalidFormat("invalid number".to_string()))?;
        Ok(Self::new(x, y, z, AxisOrder::XYZ))
    }
}

impl FromStr for Coordinate {
    type Err = CoordinateParseError;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        let parts: Vec<&str> = s.split(',').map(|s| s.trim()).collect();
        match parts.len() {
            2 => Coordinate2D::from_str(s).map(Coordinate::Coord2D),
            3 => Coordinate3D::from_str(s).map(Coordinate::Coord3D),
            _ => Err(CoordinateParseError::InvalidFormat("expected 2 or 3 components".to_string()))
        }
    }
}

impl Coord for Coordinate2D {
    fn axis_order(&self) -> AxisOrder { self.axis_order }
    fn dimension(&self) -> usize { 2 }
    fn get(&self, index: usize) -> Option<f64> { match index { 0 => Some(self.x), 1 => Some(self.y), _ => None } }
    fn set(&mut self, index: usize, value: f64) -> Result<()> {
        match index {
            0 => { self.x = value; Ok(()) }
            1 => { self.y = value; Ok(()) }
            _ => Err(Error::InvalidDimension { expected: 2, actual: index + 1 })
        }
    }
    fn iter(&self) -> Box<dyn Iterator<Item = f64> + '_> { Box::new([self.x, self.y].into_iter()) }
    fn axis_name(&self, index: usize) -> Option<&'static str> { self.axis_order.axis_names().get(index).copied() }
}

impl Coord for Coordinate3D {
    fn axis_order(&self) -> AxisOrder { self.axis_order }
    fn dimension(&self) -> usize { 3 }
    fn get(&self, index: usize) -> Option<f64> { match index { 0 => Some(self.x), 1 => Some(self.y), 2 => Some(self.z), _ => None } }
    fn set(&mut self, index: usize, value: f64) -> Result<()> {
        match index {
            0 => { self.x = value; Ok(()) }
            1 => { self.y = value; Ok(()) }
            2 => { self.z = value; Ok(()) }
            _ => Err(Error::InvalidDimension { expected: 3, actual: index + 1 })
        }
    }
    fn iter(&self) -> Box<dyn Iterator<Item = f64> + '_> { Box::new([self.x, self.y, self.z].into_iter()) }
    fn axis_name(&self, index: usize) -> Option<&'static str> { self.axis_order.axis_names().get(index).copied() }
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn coordinate2d_creation() { let coord = Coordinate2D::new(1.0, 2.0, AxisOrder::XY); assert_eq!(coord.x(), 1.0); assert_eq!(coord.y(), 2.0); assert_eq!(coord.axis_order(), AxisOrder::XY); }
    #[test] fn lat_lon_constructor() { let coord = Coordinate2D::lat_lon(50.1109, 8.6821); assert_eq!(coord.lat(), 50.1109); assert_eq!(coord.lon(), 8.6821); assert_eq!(coord.axis_order(), AxisOrder::LatLon); }
    #[test] fn lon_lat_constructor() { let coord = Coordinate2D::lon_lat(8.6821, 50.1109); assert_eq!(coord.lon(), 8.6821); assert_eq!(coord.lat(), 50.1109); assert_eq!(coord.axis_order(), AxisOrder::LonLat); }
    #[test] fn coordinate_display() { let coord = Coordinate2D::lat_lon(50.1109, 8.6821); let display = format!("{}", coord); assert!(display.contains("50.1109")); assert!(display.contains("8.6821")); }
}