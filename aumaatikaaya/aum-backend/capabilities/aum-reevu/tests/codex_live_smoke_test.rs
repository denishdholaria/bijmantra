mod live_fixture;
#[tokio::test]
#[ignore = "requires configured service and live inference opt-in"]
async fn codex_live_smoke() {
    let reply = live_fixture::chat(
        Default::default(),
        uuid::Uuid::now_v7(),
        "Reply with exactly: HELLO_LIVE_OK",
    )
    .await;
    assert!(reply["answer"].as_str().unwrap().contains("HELLO_LIVE_OK"));
}
