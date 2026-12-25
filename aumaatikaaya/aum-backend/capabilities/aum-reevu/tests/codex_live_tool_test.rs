mod live_fixture;
#[tokio::test]
#[ignore = "requires configured service and live inference opt-in"]
async fn codex_live_tool_call() {
    let reply = live_fixture::chat(
        Default::default(),
        uuid::Uuid::now_v7(),
        "Call bijmantra_calculate_statistics with values [1,2,3] and report the mean.",
    )
    .await;
    let step = &reply["tool_results"][0];
    assert_eq!(step["name"], "calculate_statistics");
    assert_eq!(step["output"]["mean"], 2.0);
}
