use utoipa::OpenApi;

#[test]
fn grm_run_contract_is_in_the_analysis_openapi_document() {
    let spec = aum_genx::analysis::AnalysisApiDoc::openapi();
    let value = serde_json::to_value(spec).unwrap();
    assert!(value["paths"]["/compute/grm"]["post"].is_object());
    assert!(value["paths"]["/compute/runs/{id}"]["get"].is_object());
    assert!(value["components"]["schemas"]["AnalysisRun"].is_object());
}
