#[test]
fn test_coord2d_in_3d_context_rejected() {
    let t = trybuild::TestCases::new();
    t.compile_fail("trybuild/coord2d_in_3d_context.rs");
}

#[test]
fn test_coord3d_in_2d_context_rejected() {
    let t = trybuild::TestCases::new();
    t.compile_fail("trybuild/coord3d_in_2d_context.rs");
}