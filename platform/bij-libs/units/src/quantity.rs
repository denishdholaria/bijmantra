//! Quantity type - a value with a physical dimension

use crate::dim::{Dimension, Dimensionless};
use std::fmt;
use std::marker::PhantomData;
use std::ops::{Add, Div, Mul, Sub};

/// Error type for quantity operations
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum QuantityError {
    #[error("dimension mismatch: cannot {operation} {lhs} and {rhs}")]
    DimensionMismatch {
        operation: &'static str,
        lhs: &'static str,
        rhs: &'static str,
    },

    #[error("invalid unit conversion: {from} to {to}")]
    InvalidConversion { from: &'static str, to: &'static str },

    #[error("division by zero")]
    DivisionByZero,
}

/// Result type for quantity operations
pub type QuantityResult<T> = Result<T, QuantityError>;

/// A physical quantity with a dimension and value
///
/// The dimension `D` is checked at compile time. Operations between
/// incompatible dimensions are rejected by the type checker.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Quantity<D, V = f64>
where
    D: crate::dim::Dimension,
{
    value: V,
    _dim: PhantomData<D>,
}

impl<D, V> Quantity<D, V>
where
    D: crate::dim::Dimension,
{
    /// Create a new quantity with the given value
    pub fn new(value: V) -> Self {
        Self {
            value,
            _dim: PhantomData,
        }
    }

    /// Get the numeric value
    pub fn value(&self) -> V
    where
        V: Copy,
    {
        self.value
    }

    /// Get the dimension name
    pub fn dimension_name() -> &'static str {
        D::NAME
    }

    /// Get the dimension symbol
    pub fn dimension_symbol() -> &'static str {
        D::SYMBOL
    }

    /// Map the value with a function, preserving the dimension
    pub fn map<F, U>(self, f: F) -> Quantity<D, U>
    where
        F: FnOnce(V) -> U,
    {
        Quantity::new(f(self.value))
    }

    /// Convert to a different numeric type
    pub fn convert<U>(self) -> Quantity<D, U>
    where
        V: Into<U>,
    {
        Quantity::new(self.value.into())
    }
}

/// Display implementation
impl<D, V> fmt::Display for Quantity<D, V>
where
    D: crate::dim::Dimension,
    V: fmt::Display,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.value, D::SYMBOL)
    }
}

/// Addition: only allowed for same dimension
impl<D, V> Add for Quantity<D, V>
where
    D: crate::dim::Dimension,
    V: Add<Output = V> + Copy,
{
    type Output = Quantity<D, V>;

    fn add(self, rhs: Self) -> Self::Output {
        Quantity::new(self.value + rhs.value)
    }
}

/// Subtraction: only allowed for same dimension
impl<D, V> Sub for Quantity<D, V>
where
    D: crate::dim::Dimension,
    V: Sub<Output = V> + Copy,
{
    type Output = Quantity<D, V>;

    fn sub(self, rhs: Self) -> Self::Output {
        Quantity::new(self.value - rhs.value)
    }
}

/// Multiplication: explicit output types
impl<V> Mul<Quantity<crate::dim::Length, V>> for Quantity<crate::dim::Length, V>
where
    V: Mul<Output = V> + Copy,
{
    type Output = Quantity<crate::dim::Area, V>;

    fn mul(self, rhs: Quantity<crate::dim::Length, V>) -> Self::Output {
        Quantity::new(self.value * rhs.value)
    }
}

impl<V> Mul<Quantity<crate::dim::Mass, V>> for Quantity<crate::dim::Length, V>
where
    V: Mul<Output = V> + Copy,
{
    type Output = Quantity<crate::dim::MassPerArea, V>;

    fn mul(self, rhs: Quantity<crate::dim::Mass, V>) -> Self::Output {
        Quantity::new(self.value * rhs.value)
    }
}

impl<V> Mul<Quantity<crate::dim::Length, V>> for Quantity<crate::dim::Mass, V>
where
    V: Mul<Output = V> + Copy,
{
    type Output = Quantity<crate::dim::MassPerArea, V>;

    fn mul(self, rhs: Quantity<crate::dim::Length, V>) -> Self::Output {
        Quantity::new(self.value * rhs.value)
    }
}

impl<V> Mul<Quantity<crate::dim::Length, V>> for Quantity<crate::dim::Time, V>
where
    V: Mul<Output = V> + Copy,
{
    type Output = Quantity<crate::dim::Velocity, V>;

    fn mul(self, rhs: Quantity<crate::dim::Length, V>) -> Self::Output {
        Quantity::new(self.value * rhs.value)
    }
}

/// Division: explicit output types
impl<V> Div<Quantity<crate::dim::Time, V>> for Quantity<crate::dim::Length, V>
where
    V: Div<Output = V> + Copy,
{
    type Output = Quantity<crate::dim::Velocity, V>;

    fn div(self, rhs: Quantity<crate::dim::Time, V>) -> Self::Output {
        Quantity::new(self.value / rhs.value)
    }
}

impl<V> Div<Quantity<crate::dim::Length, V>> for Quantity<crate::dim::Length, V>
where
    V: Div<Output = V> + Copy,
{
    type Output = Quantity<crate::dim::Dimensionless, V>;

    fn div(self, rhs: Quantity<crate::dim::Length, V>) -> Self::Output {
        Quantity::new(self.value / rhs.value)
    }
}

impl<V> Div<Quantity<crate::dim::Area, V>> for Quantity<crate::dim::Mass, V>
where
    V: Div<Output = V> + Copy,
{
    type Output = Quantity<crate::dim::MassPerArea, V>;

    fn div(self, rhs: Quantity<crate::dim::Area, V>) -> Self::Output {
        Quantity::new(self.value / rhs.value)
    }
}

impl<V> Div<Quantity<crate::dim::Volume, V>> for Quantity<crate::dim::Mass, V>
where
    V: Div<Output = V> + Copy,
{
    type Output = Quantity<crate::dim::Concentration, V>;

    fn div(self, rhs: Quantity<crate::dim::Volume, V>) -> Self::Output {
        Quantity::new(self.value / rhs.value)
    }
}

/// Scalar multiplication
impl<D, V> Mul<V> for Quantity<D, V>
where
    D: crate::dim::Dimension,
    V: Mul<Output = V> + Copy,
{
    type Output = Quantity<D, V>;

    fn mul(self, rhs: V) -> Self::Output {
        Quantity::new(self.value * rhs)
    }
}

/// Scalar division
impl<D, V> Div<V> for Quantity<D, V>
where
    D: crate::dim::Dimension,
    V: Div<Output = V> + Copy,
{
    type Output = Quantity<D, V>;

    fn div(self, rhs: V) -> Self::Output {
        Quantity::new(self.value / rhs)
    }
}

/// Serde serialization
#[cfg(feature = "serde")]
impl<D, V> serde::Serialize for Quantity<D, V>
where
    D: crate::dim::Dimension,
    V: serde::Serialize,
{
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.value.serialize(serializer)
    }
}

#[cfg(feature = "serde")]
impl<'de, D, V> serde::Deserialize<'de> for Quantity<D, V>
where
    D: crate::dim::Dimension,
    V: serde::Deserialize<'de>,
{
    fn deserialize<DE>(deserializer: DE) -> Result<Self, DE::Error>
    where
        DE: serde::Deserializer<'de>,
    {
        V::deserialize(deserializer).map(Quantity::new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Length, Time, Velocity, Area};

    #[test]
    fn create_quantity() {
        let q = Quantity::<Length, f64>::new(10.0);
        assert_eq!(q.value(), 10.0);
    }

    #[test]
    fn add_same_dimension() {
        let a = Quantity::<Length, f64>::new(5.0);
        let b = Quantity::<Length, f64>::new(3.0);
        let c = a + b;
        assert_eq!(c.value(), 8.0);
    }

    #[test]
    fn subtract_same_dimension() {
        let a = Quantity::<Length, f64>::new(10.0);
        let b = Quantity::<Length, f64>::new(3.0);
        let c = a - b;
        assert_eq!(c.value(), 7.0);
    }

    #[test]
    fn multiply_length_length() {
        let a = Quantity::<Length, f64>::new(10.0);
        let b = Quantity::<Length, f64>::new(5.0);
        let area = a * b;
        assert_eq!(area.value(), 50.0);
    }

    #[test]
    fn divide_length_time() {
        let d = Quantity::<Length, f64>::new(100.0);
        let t = Quantity::<Time, f64>::new(10.0);
        let v = d / t;
        assert_eq!(v.value(), 10.0);
    }

    #[test]
    fn scalar_multiplication() {
        let d = Quantity::<Length, f64>::new(10.0);
        let doubled = d * 2.0;
        assert_eq!(doubled.value(), 20.0);
    }

    #[test]
    fn scalar_division() {
        let d = Quantity::<Length, f64>::new(10.0);
        let half = d / 2.0;
        assert_eq!(half.value(), 5.0);
    }

}
