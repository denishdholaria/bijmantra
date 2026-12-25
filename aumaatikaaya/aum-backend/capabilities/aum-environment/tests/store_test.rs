use aum_environment::{
    InMemoryStationStore, RegisterSoilProfile, RegisterStation, RegisterWeatherObservation,
    StationStore,
};

#[tokio::test]
async fn register_and_list() {
    let store = InMemoryStationStore::new();
    let x = store
        .register(RegisterStation {
            name: "x".into(),
            location: None,
            elevation_m: None,
        })
        .await
        .unwrap();
    assert_eq!(x.name, "x");
    assert_eq!(store.list().await.unwrap().len(), 1);
}

#[tokio::test]
async fn weather_roundtrip() {
    let store = InMemoryStationStore::new();
    let s = store
        .register(RegisterStation {
            name: "st".into(),
            location: None,
            elevation_m: None,
        })
        .await
        .unwrap();
    let w = store
        .add_weather(RegisterWeatherObservation {
            station_id: s.id,
            observed_at: "2026-01-01".into(),
            temperature_c: Some(20.0),
            humidity_pct: None,
            rainfall_mm: None,
            wind_speed_ms: None,
        })
        .await
        .unwrap();
    assert_eq!(w.station_id, s.id);
    let ws = store.list_weather(s.id).await.unwrap();
    assert_eq!(ws.len(), 1);
}

#[tokio::test]
async fn soil_roundtrip() {
    let store = InMemoryStationStore::new();
    let p = store
        .register_soil(RegisterSoilProfile {
            location: "field-1".into(),
            ph: Some(6.5),
            organic_matter_pct: None,
            nitrogen_ppm: None,
            phosphorus_ppm: None,
            potassium_ppm: None,
            sampled_at: "2026-01-01".into(),
        })
        .await
        .unwrap();
    assert_eq!(p.location, "field-1");
    assert_eq!(store.list_soil().await.unwrap().len(), 1);
}

#[tokio::test]
async fn weather_get() {
    let store = InMemoryStationStore::new();
    let s = store
        .register(RegisterStation {
            name: "st".into(),
            location: None,
            elevation_m: None,
        })
        .await
        .unwrap();
    let w = store
        .add_weather(RegisterWeatherObservation {
            station_id: s.id,
            observed_at: "2026-01-01".into(),
            temperature_c: Some(20.0),
            humidity_pct: None,
            rainfall_mm: None,
            wind_speed_ms: None,
        })
        .await
        .unwrap();
    let got = store.get_weather(w.id).await.unwrap();
    assert_eq!(got.id, w.id);
}

#[tokio::test]
async fn soil_get() {
    let store = InMemoryStationStore::new();
    let p = store
        .register_soil(RegisterSoilProfile {
            location: "field-1".into(),
            ph: Some(6.5),
            organic_matter_pct: None,
            nitrogen_ppm: None,
            phosphorus_ppm: None,
            potassium_ppm: None,
            sampled_at: "2026-01-01".into(),
        })
        .await
        .unwrap();
    let got = store.get_soil(p.id).await.unwrap();
    assert_eq!(got.id, p.id);
}

#[tokio::test]
async fn weather_update_delete() {
    let store = InMemoryStationStore::new();
    let s = store
        .register(RegisterStation {
            name: "st".into(),
            location: None,
            elevation_m: None,
        })
        .await
        .unwrap();
    let w = store
        .add_weather(RegisterWeatherObservation {
            station_id: s.id,
            observed_at: "2026-01-01".into(),
            temperature_c: Some(20.0),
            humidity_pct: None,
            rainfall_mm: None,
            wind_speed_ms: None,
        })
        .await
        .unwrap();
    let w2 = store
        .update_weather(
            w.id,
            RegisterWeatherObservation {
                station_id: s.id,
                observed_at: "2026-01-02".into(),
                temperature_c: Some(21.0),
                humidity_pct: None,
                rainfall_mm: None,
                wind_speed_ms: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(w2.temperature_c, Some(21.0));
    store.delete_weather(w.id).await.unwrap();
    assert!(store.get_weather(w.id).await.is_err());
}

#[tokio::test]
async fn soil_update_delete() {
    let store = InMemoryStationStore::new();
    let p = store
        .register_soil(RegisterSoilProfile {
            location: "field-1".into(),
            ph: Some(6.5),
            organic_matter_pct: None,
            nitrogen_ppm: None,
            phosphorus_ppm: None,
            potassium_ppm: None,
            sampled_at: "2026-01-01".into(),
        })
        .await
        .unwrap();
    let p2 = store
        .update_soil(
            p.id,
            RegisterSoilProfile {
                location: "field-2".into(),
                ph: Some(7.0),
                organic_matter_pct: None,
                nitrogen_ppm: None,
                phosphorus_ppm: None,
                potassium_ppm: None,
                sampled_at: "2026-01-02".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(p2.location, "field-2");
    store.delete_soil(p.id).await.unwrap();
    assert!(store.get_soil(p.id).await.is_err());
}
