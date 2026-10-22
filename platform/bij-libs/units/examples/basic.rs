use bij_units::{Length, Time, Velocity, LengthUnits, TimeUnits};

fn main() {
    let distance = Length::meters(100.0);
    let duration = Time::seconds(10.0);
    let speed = distance / duration; // Velocity
    assert_eq!(speed.as_meters_per_second(), 10.0);
    println!("Distance: {}", distance);
    println!("Duration: {}", duration);
    println!("Speed: {}", speed);
    println!("Speed in m/s: {}", speed.as_meters_per_second());
    println!("Speed in km/h: {}", speed.as_kilometers_per_hour());
}