use aum_field::ApiDoc;
use utoipa::OpenApi;

#[test]
fn openapi_spec_serializes() {
    let spec = ApiDoc::openapi().to_pretty_json().unwrap();
    assert!(spec.contains("/"));
    std::fs::write("/tmp/opencode/field-openapi.json", &spec).ok();
}
