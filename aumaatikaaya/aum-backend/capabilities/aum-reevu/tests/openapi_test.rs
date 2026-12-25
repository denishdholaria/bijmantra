use aum_reevu::ApiDoc;
use utoipa::OpenApi;

#[test]
fn openapi_describes_tool_selection_and_streaming() {
    let spec = serde_json::to_value(ApiDoc::openapi()).unwrap();
    let paths = &spec["paths"];
    let catalog = &paths["/reevu/tools/specs"]["get"]["responses"]["200"]["content"];
    assert_eq!(
        catalog["application/json"]["schema"]["items"]["$ref"],
        "#/components/schemas/ToolSpec"
    );
    for path in ["/chat/", "/chat/stream"] {
        let request = &paths[path]["post"]["requestBody"]["content"]["application/json"];
        assert_eq!(request["schema"]["$ref"], "#/components/schemas/ChatInput");
    }
    let stream = &paths["/chat/stream"]["post"]["responses"]["200"]["content"];
    assert!(stream["text/event-stream"].is_object());
    let schemas = &spec["components"]["schemas"];
    let input = &schemas["ChatInput"]["properties"];
    assert_eq!(input["allow_tools"]["type"], "boolean");
    assert_eq!(
        input["tool_calls"]["items"]["$ref"],
        "#/components/schemas/Call"
    );
    assert!(schemas["Call"]["properties"]["arguments"].is_object());
    assert!(schemas["ToolSpec"]["properties"]["input_schema"].is_object());
}
