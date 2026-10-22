//! Test compile-time rejections

use uom::si::f64::*;
use uom::si::length::meter;
use uom::si::time::second;

fn main() {
    let distance = Length::new::<meter>(10.0);
    let time = Time::new::<second>(5.0);

    // This should NOT compile: adding Length + Time
    let bad = distance + time;
}