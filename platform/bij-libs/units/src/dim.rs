//! Dimension types - simple marker types for compile-time dimensional checking

use std::fmt;

/// Dimension trait
pub trait Dimension: fmt::Debug + Copy + Clone + PartialEq + Eq + Send + Sync + 'static {
    const NAME: &'static str;
    const SYMBOL: &'static str;
    const IS_DIMENSIONLESS: bool = false;
}

/// Base dimensions
macro_rules! base_dimension {
    ($name:ident, $symbol:expr) => {
        #[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
        pub struct $name;

        impl Dimension for $name {
            const NAME: &'static str = stringify!($name);
            const SYMBOL: &'static str = $symbol;
            const IS_DIMENSIONLESS: bool = false;
        }
    };
}

/// Derived dimensions
macro_rules! derived_dimension {
    ($name:ident, $symbol:expr) => {
        #[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
        pub struct $name;

        impl Dimension for $name {
            const NAME: &'static str = stringify!($name);
            const SYMBOL: &'static str = $symbol;
            const IS_DIMENSIONLESS: bool = false;
        }
    };
}

/// Base dimensions
base_dimension!(Length, "L");
base_dimension!(Mass, "M");
base_dimension!(Time, "T");
base_dimension!(Temperature, "Θ");

/// Derived dimensions
derived_dimension!(Area, "L²");
derived_dimension!(Volume, "L³");
derived_dimension!(Velocity, "L/T");
derived_dimension!(Acceleration, "L/T²");
derived_dimension!(MassPerArea, "M/L²");
derived_dimension!(Concentration, "M/L³");

/// Dimensionless
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub struct Dimensionless;

impl Dimension for Dimensionless {
    const NAME: &'static str = "Dimensionless";
    const SYMBOL: &'static str = "1";
    const IS_DIMENSIONLESS: bool = true;
}

/// Convert dimension to human-readable string
pub fn dimension_name<D: Dimension>() -> &'static str {
    D::NAME
}