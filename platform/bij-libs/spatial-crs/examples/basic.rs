use bij_spatial_crs::{Crs, Coordinate2D, Coordinate3D, Transformation};

fn main() -> Result<(), bij_spatial_crs::Error> {
    println!("=== bij-spatial-crs basic example ===\n");

    // Define common CRS
    let wgs84 = Crs::from_epsg(4326)?;
    let utm32n = Crs::from_epsg(32632)?;

    println!("Source CRS: {}", wgs84);
    println!("Target CRS: {}", utm32n);

    // Create a coordinate in WGS84 (lat/lon)
    let coordinate = Coordinate2D::lat_lon(50.1109, 8.6821); // Frankfurt, Germany
    println!("\nOriginal coordinate (WGS84): {}", coordinate);

    // Create transformation
    let transform = Transformation::new(&wgs84, &utm32n)?;

    // Transform
    let result = transform.transform(coordinate)?;

    println!("\nTransformed coordinate (UTM32N): {}", result.coordinate());
    println!("Method: {}", result.metadata().method);
    println!("Accuracy: {:?}", result.metadata().accuracy);

    // Demonstrate axis order handling
    println!("\n=== Axis Order Examples ===");

    let latlon = Coordinate2D::lat_lon(50.1109, 8.6821);
    println!("\nLatLon: {}", latlon);

    let lonlat = Coordinate2D::lon_lat(8.6821, 50.1109);
    println!("LonLat: {}", lonlat);

    let xy = Coordinate2D::xy(500000.0, 5500000.0);
    println!("XY: {}", xy);

    // Show coordinate parsing
    println!("\n=== Coordinate Parsing ===");
    let parsed: Coordinate2D = "50.1109, 8.6821".parse().unwrap();
    println!("Parsed: {}", parsed);

    let parsed3d: Coordinate3D = "8.6821, 50.1109, 100.0".parse().unwrap();
    println!("Parsed 3D: {}", parsed3d);

    // Show axis order handling
    println!("\n=== Axis Order Examples ===");
    let latlon = Coordinate2D::lat_lon(50.1109, 8.6821);
    println!("LatLon order: {} (axis names: {:?})", latlon, latlon.axis_order().axis_names());

    let lonlat = Coordinate2D::lon_lat(8.6821, 50.1109);
    println!("LonLat order: {} (axis names: {:?})", lonlat, lonlat.axis_order().axis_names());

    let xy = Coordinate2D::xy(500000.0, 5500000.0);
    println!("XY order: {} (axis names: {:?})", xy, xy.axis_order().axis_names());

    println!("\n=== CRS Examples ===");
    let wgs84 = Crs::from_epsg(4326)?;
    println!("WGS84: {}", wgs84);

    let utm32n = Crs::from_epsg(32632)?;
    println!("UTM32N: {}", utm32n);

    let web_mercator = Crs::from_epsg(3857)?;
    println!("Web Mercator: {}", web_mercator);

    let wgs84_3d = Crs::from_epsg(4979)?;
    println!("WGS84 3D: {}", wgs84_3d);

    // Show transformation
    println!("\n=== Transformation ===");
    let wgs84 = Crs::from_epsg(4326)?;
    let utm32n = Crs::from_epsg(32632)?;

    let transform = Transformation::new(&wgs84, &utm32n)?;
    println!("Transformation: {}", transform);

    let coord = Coordinate2D::lat_lon(50.1109, 8.6821);
    let result = transform.transform(coord)?;

    println!("Source: {}", result.coordinate());
    println!("Metadata: {}", result.metadata());

    println!("\n=== Done ===");
    Ok(())
}