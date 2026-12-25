use aum_monitoring::{InMemoryMetricStore, MetricStore, RegisterMetric};

#[tokio::test]
async fn register_and_list() {
    let store = InMemoryMetricStore::new();
    let x = store
        .register(RegisterMetric { name: "x".into() })
        .await
        .unwrap();
    assert_eq!(x.name, "x");
    assert_eq!(store.list().await.unwrap().len(), 1);
}
