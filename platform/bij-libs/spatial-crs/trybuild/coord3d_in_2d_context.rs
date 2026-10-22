//! Test: 3D coordinate cannot be used where 2D is expected

use bij_spatial_crs::{Crs, Coordinate3D, Transformation};

fn main() {
    let wgs84 = Crs::from_epsg(4326).unwrap();
    let utm32n = Crs::from_epsg(32632).unwrap();
    let transform = Transformation::new(&wgs84, &utm32n).unwrap();

    // This should NOT compile: passing Coordinate3D to transform()
    let coord_3d = Coordinate3D::lat_lon_height(50.1109, 8.6821, 100.0);
    let _ = transform.transform(coord_3d);
}