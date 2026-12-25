use aum_forecasting::{ForecastStore, InMemoryForecastStore, RegisterForecast};

#[tokio::test]
async fn register_and_list() {
    let store = InMemoryForecastStore::new();
    let x = store
        .register(RegisterForecast {
            name: "F1".into(),
            value: 1.5,
            unit: "kg".into(),
            forecast_type: "yield".into(),
        })
        .await
        .unwrap();
    assert_eq!(x.name, "F1");
    assert_eq!(store.list().await.unwrap().len(), 1);
}

#[tokio::test]
async fn register_requires_name() {
    let store = InMemoryForecastStore::new();
    let res = store
        .register(RegisterForecast {
            name: "".into(),
            value: 0.0,
            unit: "".into(),
            forecast_type: "".into(),
        })
        .await;
    assert!(res.is_err());
}

#[tokio::test]
async fn update_existing() {
    let store = InMemoryForecastStore::new();
    let x = store
        .register(RegisterForecast {
            name: "F1".into(),
            value: 1.0,
            unit: "kg".into(),
            forecast_type: "yield".into(),
        })
        .await
        .unwrap();
    let y = store
        .update(
            x.id,
            RegisterForecast {
                name: "F2".into(),
                value: 2.0,
                unit: "g".into(),
                forecast_type: "price".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(y.name, "F2");
}

#[tokio::test]
async fn delete_existing() {
    let store = InMemoryForecastStore::new();
    let x = store
        .register(RegisterForecast {
            name: "F1".into(),
            value: 0.0,
            unit: "".into(),
            forecast_type: "".into(),
        })
        .await
        .unwrap();
    store.delete(x.id).await.unwrap();
    assert_eq!(store.list().await.unwrap().len(), 0);
}
