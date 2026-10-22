//! Test: 2D coordinate cannot be used where 3D is expected

use bij_spatial_crs::{Crs, Coordinate2D, Transformation};

fn main() {
    let wgs84 = Crs::from_epsg(4326).unwrap();
    let utm32n = Crs::from_epsg(32632).unwrap();
    let transform = Transformation::new(&wgs84, &utm32n).unwrap();

    // This should NOT compile: passing Coordinate2D to transform_3d()
    let coord_2d = Coordinate2D::lat_lon(50.1109, 8.6821);
    let _ = transform.transform_3d(coord_2d);
}