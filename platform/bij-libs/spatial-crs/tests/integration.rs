//! Integration tests for spatial-crs

use bij_spatial_crs::{Crs, Coordinate2D, Coordinate3D, Transformation, AxisOrder, AxisOrder::*, CrsAuthority, AxisDirection, AxisUnit};

#[test]
fn crs_from_epsg() {
    let wgs84 = Crs::from_epsg(4326).unwrap();
    assert_eq!(wgs84.authority(), Some(CrsAuthority::EPSG));
    assert_eq!(wgs84.code(), Some(4326));
}

#[test]
fn crs_from_wkt() {
    let wkt = "GEOGCS[\"WGS 84\",DATUM[\"WGS_1984\",SPHEROID[\"WGS 84\",6378137,298.257223563,AUTHORITY[\"EPSG\",\"7030\"]],AUTHORITY[\"EPSG\",\"6326\"]],PRIMEM[\"Greenwich\",0,AUTHORITY[\"EPSG\",\"8901\"]],UNIT[\"degree\",0.0174532925199433,AUTHORITY[\"EPSG\",\"9122\"]],AUTHORITY[\"EPSG\",\"4326\"]]";
    let crs = Crs::from_wkt(wkt).unwrap();
    assert!(crs.to_wkt().is_some());
}

#[test]
fn crs_from_proj_string() {
    let proj = "+proj=longlat +datum=WGS84 +no_defs";
    let crs = Crs::from_proj_string(proj).unwrap();
    assert!(crs.to_proj_string().is_some());
}

#[test]
fn coordinate_creation() {
    let coord = Coordinate2D::lat_lon(50.1109, 8.6821);
    assert_eq!(coord.lat(), 50.1109);
    assert_eq!(coord.lon(), 8.6821);
    assert_eq!(coord.axis_order(), AxisOrder::LatLon);

    let coord = Coordinate2D::lon_lat(8.6821, 50.1109);
    assert_eq!(coord.lon(), 8.6821);
    assert_eq!(coord.lat(), 50.1109);
    assert_eq!(coord.axis_order(), AxisOrder::LonLat);

    let coord = Coordinate2D::xy(100.0, 200.0);
    assert_eq!(coord.x(), 100.0);
    assert_eq!(coord.y(), 200.0);
    assert_eq!(coord.axis_order(), AxisOrder::XY);
}

#[test]
fn coordinate_3d() {
    let coord = Coordinate3D::lat_lon_height(50.1109, 8.6821, 100.0);
    assert_eq!(coord.lat(), 50.1109);
    assert_eq!(coord.lon(), 8.6821);
    assert_eq!(coord.height(), 100.0);
    assert_eq!(coord.axis_order(), AxisOrder::LatLonHeight);
}

#[test]
fn coordinate_equality() {
    let a = Coordinate2D::lat_lon(50.1109, 8.6821);
    let b = Coordinate2D::lat_lon(50.1109, 8.6821);
    let c = Coordinate2D::lat_lon(50.1109, 8.6822);
    assert_eq!(a, b);
    assert_ne!(a, c);
}

#[test]
fn axis_order_dimensions() {
    assert_eq!(LatLon.dimension(), 2);
    assert_eq!(LonLat.dimension(), 2);
    assert_eq!(XY.dimension(), 2);
    assert_eq!(XYZ.dimension(), 3);
    assert_eq!(LonLatHeight.dimension(), 3);
    assert_eq!(LatLonHeight.dimension(), 3);
}

#[test]
fn axis_order_geographic() {
    assert!(LatLon.is_geographic());
    assert!(LonLat.is_geographic());
    assert!(!XY.is_geographic());
    assert!(LonLatHeight.is_geographic());
    assert!(LatLonHeight.is_geographic());
    assert!(!XYZ.is_geographic());
}

#[test]
fn axis_order_projected() {
    assert!(!LatLon.is_projected());
    assert!(!LonLat.is_projected());
    assert!(XY.is_projected());
    assert!(YX.is_projected());
    assert!(!LonLatHeight.is_projected());
    assert!(!LatLonHeight.is_projected());
    assert!(XYZ.is_projected());
}

#[test]
fn coordinate_operations() {
    let a = Coordinate2D::lat_lon(50.1109, 8.6821);
    let b = Coordinate2D::lat_lon(50.1110, 8.6822);
    assert_eq!(a, a);
    assert_ne!(a, b);
}

#[test]
fn coordinate_display() {
    let coord = Coordinate2D::lat_lon(50.1109, 8.6821);
    let display = format!("{}", coord);
    assert!(display.contains("50.1109"));
    assert!(display.contains("8.6821"));
    assert!(display.contains("Latitude"));
    assert!(display.contains("Longitude"));
}

#[test]
fn coordinate_3d_display() {
    let coord = Coordinate3D::lat_lon_height(50.1109, 8.6821, 100.0);
    let display = format!("{}", coord);
    assert!(display.contains("50.1109"));
    assert!(display.contains("8.6821"));
    assert!(display.contains("100.0"));
    assert!(display.contains("Height"));
}

#[test]
fn coordinate_parsing() {
    let coord: Coordinate2D = "50.1109, 8.6821".parse().unwrap();
    assert_eq!(coord.lat(), 50.1109);
    assert_eq!(coord.lon(), 8.6821);
    assert_eq!(coord.axis_order(), AxisOrder::LatLon);

    let coord: Coordinate3D = "8.6821, 50.1109, 100.0".parse().unwrap();
    assert_eq!(coord.x(), 8.6821);
    assert_eq!(coord.y(), 50.1109);
    assert_eq!(coord.z(), 100.0);
}

#[test]
fn crs_axis_order_inference() {
    let wgs84 = Crs::from_epsg(4326).unwrap();
    assert_eq!(wgs84.effective_axis_order(), AxisOrder::LatLon);

    let utm32n = Crs::from_epsg(32632).unwrap();
    assert_eq!(utm32n.effective_axis_order(), AxisOrder::XY);

    let web_mercator = Crs::from_epsg(3857).unwrap();
    assert_eq!(web_mercator.effective_axis_order(), AxisOrder::XY);
}

#[test]
fn crs_explicit_axis_order() {
    let wgs84 = Crs::from_epsg(4326).unwrap().with_axis_order(AxisOrder::LonLat);
    assert_eq!(wgs84.axis_order(), Some(AxisOrder::LonLat));
    assert_eq!(wgs84.effective_axis_order(), AxisOrder::LonLat);
}

#[test]
fn transformation_creation() {
    let wgs84 = Crs::from_epsg(4326).unwrap();
    let utm32n = Crs::from_epsg(32632).unwrap();
    let transform = Transformation::new(&wgs84, &utm32n).unwrap();
    assert_eq!(transform.source_crs().code(), Some(4326));
    assert_eq!(transform.target_crs().code(), Some(32632));
}

#[test]
fn transformation_incompatible_dimensions() {
    let wgs84 = Crs::from_epsg(4326).unwrap(); // 2D geographic
    let wgs84_3d = Crs::from_epsg(4979).unwrap(); // 3D geographic
    let transform = Transformation::new(&wgs84, &wgs84_3d);
    assert!(transform.is_err());
}

#[test]
fn transformation_metadata() {
    let wgs84 = Crs::from_epsg(4326).unwrap();
    let utm32n = Crs::from_epsg(32632).unwrap();
    let transform = Transformation::new(&wgs84, &utm32n).unwrap();

    let coord = Coordinate2D::lat_lon(50.1109, 8.6821);
    let result = transform.transform(coord).unwrap();

    let metadata = result.metadata();
    assert_eq!(metadata.source_axis_order, AxisOrder::LatLon);
    assert_eq!(metadata.target_axis_order, AxisOrder::XY);
}

#[test]
fn transformation_error_axis_mismatch() {
    let wgs84 = Crs::from_epsg(4326).unwrap();
    let utm32n = Crs::from_epsg(32632).unwrap();
    let transform = Transformation::new(&wgs84, &utm32n).unwrap();

    // Try to transform XY coordinate with LatLon CRS
    let coord = Coordinate2D::xy(100.0, 200.0); // XY axis order
    let result = transform.transform(coord);
    assert!(result.is_err());
}

#[test]
fn transformation_display() {
    let wgs84 = Crs::from_epsg(4326).unwrap();
    let utm32n = Crs::from_epsg(32632).unwrap();
    let transform = Transformation::new(&wgs84, &utm32n).unwrap();
    let display = format!("{}", transform);
    assert!(display.contains("4326"));
    assert!(display.contains("32632"));
}

#[test]
fn axis_order_parsing() {
    assert_eq!("latlon".parse::<AxisOrder>().unwrap(), LatLon);
    assert_eq!("lonlat".parse::<AxisOrder>().unwrap(), LonLat);
    assert_eq!("xy".parse::<AxisOrder>().unwrap(), XY);
    assert_eq!("yx".parse::<AxisOrder>().unwrap(), YX);
    assert_eq!("xyz".parse::<AxisOrder>().unwrap(), XYZ);
    assert_eq!("lonlatheight".parse::<AxisOrder>().unwrap(), LonLatHeight);
    assert_eq!("latlonheight".parse::<AxisOrder>().unwrap(), LatLonHeight);
}

#[test]
fn coordinate_from_str() {
    let coord: Coordinate2D = "50.1109, 8.6821".parse().unwrap();
    assert_eq!(coord.lat(), 50.1109);
    assert_eq!(coord.lon(), 8.6821);

    let coord: Coordinate3D = "8.6821, 50.1109, 100.0".parse().unwrap();
    assert_eq!(coord.x(), 8.6821);
    assert_eq!(coord.y(), 50.1109);
    assert_eq!(coord.z(), 100.0);
}

#[test]
fn axis_direction_display() {
    assert_eq!(format!("{}", AxisDirection::North), "North");
    assert_eq!(format!("{}", AxisDirection::East), "East");
}

#[test]
fn axis_unit_display() {
    assert_eq!(format!("{}", AxisUnit::Degree), "degree");
    assert_eq!(format!("{}", AxisUnit::Meter), "metre");
}

#[test]
fn crs_display() {
    let wgs84 = Crs::from_epsg(4326).unwrap();
    let display = format!("{}", wgs84);
    assert!(display.contains("4326"));
    assert!(display.contains("EPSG"));
}