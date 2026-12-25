use aum_inventory::ApiDoc;
use utoipa::OpenApi;

#[test]
fn openapi_spec_serializes() {
    let spec = ApiDoc::openapi().to_pretty_json().unwrap();
    // Basic sanity: spec contains our paths
    assert!(spec.contains("/items"));
    assert!(spec.contains("Item"));
    // Write snapshot for drift comparison (informational)
    std::fs::write("/tmp/opencode/inventory-openapi.json", &spec).ok();
}
