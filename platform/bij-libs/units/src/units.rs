//! Unit types and constructors

use crate::dim::{Dimension, Length, Mass, Time, Temperature};
use crate::quantity::Quantity;

/// Length units
pub trait LengthUnits {
    /// Meters (base unit)
    fn meters(value: f64) -> Quantity<Length, f64> {
        Quantity::new(value)
    }

    /// Kilometers
    fn kilometers(value: f64) -> Quantity<Length, f64> {
        Quantity::new(value * 1000.0)
    }

    /// Centimeters
    fn centimeters(value: f64) -> Quantity<Length, f64> {
        Quantity::new(value / 100.0)
    }

    /// Millimeters
    fn millimeters(value: f64) -> Quantity<Length, f64> {
        Quantity::new(value / 1000.0)
    }

    /// Feet
    fn feet(value: f64) -> Quantity<Length, f64> {
        Quantity::new(value * 0.3048)
    }

    /// Inches
    fn inches(value: f64) -> Quantity<Length, f64> {
        Quantity::new(value * 0.0254)
    }
}

/// Time units
pub trait TimeUnits {
    /// Seconds (base unit)
    fn seconds(value: f64) -> Quantity<Time, f64> {
        Quantity::new(value)
    }

    /// Milliseconds
    fn milliseconds(value: f64) -> Quantity<Time, f64> {
        Quantity::new(value / 1000.0)
    }

    /// Minutes
    fn minutes(value: f64) -> Quantity<Time, f64> {
        Quantity::new(value * 60.0)
    }

    /// Hours
    fn hours(value: f64) -> Quantity<Time, f64> {
        Quantity::new(value * 3600.0)
    }

    /// Days
    fn days(value: f64) -> Quantity<Time, f64> {
        Quantity::new(value * 86400.0)
    }
}

/// Mass units
pub trait MassUnits {
    /// Kilograms (base unit)
    fn kilograms(value: f64) -> Quantity<Mass, f64> {
        Quantity::new(value)
    }

    /// Grams
    fn grams(value: f64) -> Quantity<Mass, f64> {
        Quantity::new(value / 1000.0)
    }

    /// Tonnes
    fn tonnes(value: f64) -> Quantity<Mass, f64> {
        Quantity::new(value * 1000.0)
    }

    /// Pounds
    fn pounds(value: f64) -> Quantity<Mass, f64> {
        Quantity::new(value * 0.45359237)
    }
}

/// Temperature units
pub trait TemperatureUnits {
    /// Kelvin (base unit)
    fn kelvin(value: f64) -> Quantity<Temperature, f64> {
        Quantity::new(value)
    }

    /// Celsius
    fn celsius(value: f64) -> Quantity<Temperature, f64> {
        Quantity::new(value + 273.15)
    }

    /// Fahrenheit
    fn fahrenheit(value: f64) -> Quantity<Temperature, f64> {
        Quantity::new((value - 32.0) * 5.0 / 9.0 + 273.15)
    }
}

/// Derived quantity constructors
pub mod derived {
    use crate::dim::{Area, Volume, Velocity, Acceleration, MassPerArea, Concentration};
    use crate::quantity::Quantity;

    /// Area units
    pub trait AreaUnits {
        fn square_meters(value: f64) -> Quantity<Area, f64> {
            Quantity::new(value)
        }

        fn square_kilometers(value: f64) -> Quantity<Area, f64> {
            Quantity::new(value * 1_000_000.0)
        }

        fn hectares(value: f64) -> Quantity<Area, f64> {
            Quantity::new(value * 10_000.0)
        }

        fn acres(value: f64) -> Quantity<Area, f64> {
            Quantity::new(value * 4046.86)
        }
    }

    /// Volume units
    pub trait VolumeUnits {
        fn cubic_meters(value: f64) -> Quantity<Volume, f64> {
            Quantity::new(value)
        }

        fn liters(value: f64) -> Quantity<Volume, f64> {
            Quantity::new(value / 1000.0)
        }

        fn cubic_feet(value: f64) -> Quantity<Volume, f64> {
            Quantity::new(value * 0.0283168)
        }
    }

    /// Velocity units
    pub trait VelocityUnits {
        fn meters_per_second(value: f64) -> Quantity<Velocity, f64> {
            Quantity::new(value)
        }

        fn kilometers_per_hour(value: f64) -> Quantity<Velocity, f64> {
            Quantity::new(value / 3.6)
        }

        fn miles_per_hour(value: f64) -> Quantity<Velocity, f64> {
            Quantity::new(value * 0.44704)
        }
    }

    /// Acceleration units
    pub trait AccelerationUnits {
        fn meters_per_second_squared(value: f64) -> Quantity<Acceleration, f64> {
            Quantity::new(value)
        }
    }

    /// Mass per area units
    pub trait MassPerAreaUnits {
        fn kg_per_m2(value: f64) -> Quantity<MassPerArea, f64> {
            Quantity::new(value)
        }

        fn tonnes_per_hectare(value: f64) -> Quantity<MassPerArea, f64> {
            Quantity::new(value * 0.1)
        }

        fn lbs_per_acre(value: f64) -> Quantity<MassPerArea, f64> {
            Quantity::new(value * 0.000112085)
        }
    }

    /// Concentration units
    pub trait ConcentrationUnits {
        fn kg_per_m3(value: f64) -> Quantity<Concentration, f64> {
            Quantity::new(value)
        }

        fn g_per_liter(value: f64) -> Quantity<Concentration, f64> {
            Quantity::new(value)
        }

        fn mg_per_liter(value: f64) -> Quantity<Concentration, f64> {
            Quantity::new(value / 1000.0)
        }

        fn ppm(value: f64) -> Quantity<Concentration, f64> {
            Quantity::new(value / 1000.0)
        }
    }
}

/// Implement unit constructors for base dimensions
impl LengthUnits for crate::Length {}
impl TimeUnits for crate::Time {}
impl MassUnits for crate::Mass {}
impl TemperatureUnits for crate::Temperature {}

impl derived::AreaUnits for crate::Area {}
impl derived::VolumeUnits for crate::Volume {}
impl derived::VelocityUnits for crate::Velocity {}
impl derived::AccelerationUnits for crate::Acceleration {}
impl derived::MassPerAreaUnits for crate::MassPerArea {}
impl derived::ConcentrationUnits for crate::Concentration {}

/// Re-export common units
pub mod si {
    pub use crate::units::{
        LengthUnits, TimeUnits, MassUnits, TemperatureUnits,
        derived::*,
    };
}

/// Conversion methods for quantities
impl crate::Quantity<crate::Length, f64> {
    pub fn as_meters(&self) -> f64 { self.value() }
    pub fn as_kilometers(&self) -> f64 { self.value() / 1000.0 }
    pub fn as_feet(&self) -> f64 { self.value() / 0.3048 }
    pub fn as_inches(&self) -> f64 { self.value() / 0.0254 }
}

impl crate::Quantity<crate::Time, f64> {
    pub fn as_seconds(&self) -> f64 { self.value() }
    pub fn as_milliseconds(&self) -> f64 { self.value() * 1000.0 }
    pub fn as_minutes(&self) -> f64 { self.value() / 60.0 }
    pub fn as_hours(&self) -> f64 { self.value() / 3600.0 }
    pub fn as_days(&self) -> f64 { self.value() / 86400.0 }
}

impl crate::Quantity<crate::Mass, f64> {
    pub fn as_kilograms(&self) -> f64 { self.value() }
    pub fn as_grams(&self) -> f64 { self.value() * 1000.0 }
    pub fn as_tonnes(&self) -> f64 { self.value() / 1000.0 }
    pub fn as_pounds(&self) -> f64 { self.value() / 0.45359237 }
}

impl crate::Quantity<crate::Temperature, f64> {
    pub fn as_kelvin(&self) -> f64 { self.value() }
    pub fn as_celsius(&self) -> f64 { self.value() - 273.15 }
    pub fn as_fahrenheit(&self) -> f64 { (self.value() - 273.15) * 9.0 / 5.0 + 32.0 }
}

impl crate::Quantity<crate::Velocity, f64> {
    pub fn as_meters_per_second(&self) -> f64 { self.value() }
    pub fn as_kilometers_per_hour(&self) -> f64 { self.value() * 3.6 }
    pub fn as_miles_per_hour(&self) -> f64 { self.value() / 0.44704 }
}

impl crate::Quantity<crate::Area, f64> {
    pub fn as_square_meters(&self) -> f64 { self.value() }
    pub fn as_hectares(&self) -> f64 { self.value() / 10000.0 }
    pub fn as_acres(&self) -> f64 { self.value() / 4046.86 }
}

impl crate::Quantity<crate::Volume, f64> {
    pub fn as_cubic_meters(&self) -> f64 { self.value() }
    pub fn as_liters(&self) -> f64 { self.value() * 1000.0 }
}

impl crate::Quantity<crate::MassPerArea, f64> {
    pub fn as_kg_per_m2(&self) -> f64 { self.value() }
    pub fn as_tonnes_per_hectare(&self) -> f64 { self.value() * 10.0 }
    pub fn as_lbs_per_acre(&self) -> f64 { self.value() / 0.000112085 }
}

impl crate::Quantity<crate::Concentration, f64> {
    pub fn as_kg_per_m3(&self) -> f64 { self.value() }
    pub fn as_g_per_liter(&self) -> f64 { self.value() }
    pub fn as_mg_per_liter(&self) -> f64 { self.value() * 1000.0 }
    pub fn as_ppm(&self) -> f64 { self.value() * 1000.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Length, Time, Velocity, Area, Mass, MassPerArea, Concentration};
    use crate::units::{LengthUnits, TimeUnits, MassUnits, TemperatureUnits};
    use crate::units::derived::{AreaUnits, VolumeUnits, VelocityUnits, MassPerAreaUnits, ConcentrationUnits};

    #[test]
    fn length_units() {
        assert_eq!(Length::meters(1000.0).value(), 1000.0);
        assert_eq!(Length::kilometers(1.0).value(), 1000.0);
        assert_eq!(Length::centimeters(100.0).value(), 1.0);
        assert_eq!(Length::millimeters(1000.0).value(), 1.0);
        assert!((Length::feet(1.0).value() - 0.3048).abs() < 1e-10);
        assert!((Length::inches(1.0).value() - 0.0254).abs() < 1e-10);
    }

    #[test]
    fn time_units() {
        assert_eq!(Time::seconds(1000.0).value(), 1000.0);
        assert_eq!(Time::milliseconds(1000.0).value(), 1.0);
        assert_eq!(Time::minutes(1.0).value(), 60.0);
        assert_eq!(Time::hours(1.0).value(), 3600.0);
        assert_eq!(Time::days(1.0).value(), 86400.0);
    }

    #[test]
    fn mass_units() {
        assert_eq!(Mass::kilograms(1.0).value(), 1.0);
        assert_eq!(Mass::grams(1000.0).value(), 1.0);
        assert_eq!(Mass::tonnes(1.0).value(), 1000.0);
        assert!((Mass::pounds(1.0).value() - 0.45359237).abs() < 1e-10);
    }

    #[test]
    fn temperature_units() {
        assert_eq!(crate::Temperature::kelvin(273.15).value(), 273.15);
        assert!((crate::Temperature::celsius(0.0).value() - 273.15).abs() < 1e-10);
        assert!((crate::Temperature::fahrenheit(32.0).value() - 273.15).abs() < 1e-10);
    }

    #[test]
    fn derived_area() {
        assert_eq!(crate::Area::square_meters(10000.0).value(), 10000.0);
        assert_eq!(crate::Area::hectares(1.0).value(), 10000.0);
        assert!((crate::Area::acres(1.0).value() - 4046.86).abs() < 1e-6);
    }

    #[test]
    fn derived_volume() {
        assert_eq!(crate::Volume::cubic_meters(1.0).value(), 1.0);
        assert_eq!(crate::Volume::liters(1000.0).value(), 1.0);
    }

    #[test]
    fn derived_velocity() {
        assert_eq!(crate::Velocity::meters_per_second(10.0).value(), 10.0);
        assert!((crate::Velocity::kilometers_per_hour(36.0).value() - 10.0).abs() < 1e-10);
        assert!((crate::Velocity::miles_per_hour(22.3694).value() - 10.0).abs() < 1e-4);
    }

    #[test]
    fn derived_mass_per_area() {
        assert_eq!(crate::MassPerArea::kg_per_m2(100.0).value(), 100.0);
        assert!((crate::MassPerArea::tonnes_per_hectare(1.0).value() - 0.1).abs() < 1e-10);
    }

    #[test]
    fn derived_concentration() {
        assert_eq!(crate::Concentration::kg_per_m3(1.0).value(), 1.0);
        assert_eq!(crate::Concentration::g_per_liter(1.0).value(), 1.0);
        assert_eq!(crate::Concentration::mg_per_liter(1000.0).value(), 1.0);
    }

    #[test]
    fn conversions() {
        let d = crate::Length::meters(1000.0);
        assert_eq!(d.as_kilometers(), 1.0);
        assert!((d.as_feet() - 3280.84).abs() < 1.0);

        let v = crate::Velocity::meters_per_second(10.0);
        assert!((v.as_kilometers_per_hour() - 36.0).abs() < 1e-10);
    }
}