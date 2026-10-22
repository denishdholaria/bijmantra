//! Test adding scalar to quantity (should fail)

use uom::si::f64::*;
use uom::si::length::meter;

fn main() {
    let distance = Length::new::<meter>(10.0);
    let bad = distance + 5.0;
}