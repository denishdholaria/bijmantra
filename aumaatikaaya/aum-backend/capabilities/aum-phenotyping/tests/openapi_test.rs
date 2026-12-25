use aum_phenotyping::ApiDoc;
use utoipa::OpenApi;

#[test]
fn openapi_spec_serializes() {
    let spec = ApiDoc::openapi().to_pretty_json().unwrap();
    assert!(spec.contains("/phenotyping/traits"));
}
