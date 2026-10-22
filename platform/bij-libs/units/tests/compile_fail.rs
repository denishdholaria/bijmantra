#[test]
fn test_invalid_add_rejected() {
    let t = trybuild::TestCases::new();
    t.compile_fail("trybuild/invalid_add.rs");
}

#[test]
fn test_invalid_add_scalar_rejected() {
    let t = trybuild::TestCases::new();
    t.compile_fail("trybuild/invalid_add_scalar.rs");
}