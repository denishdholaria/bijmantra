use aum_marketplace::{InMemoryOrderStore, OrderStore, RegisterOrder};

#[tokio::test]
async fn register_and_list() {
    let store = InMemoryOrderStore::new();
    let x = store
        .register(RegisterOrder {
            product_name: "P".into(),
            variety_name: "V".into(),
            quantity: 2,
            unit_price: 3.0,
            customer_name: "C".into(),
        })
        .await
        .unwrap();
    assert_eq!(x.product_name, "P");
    assert_eq!(x.total_price, 6.0);
    assert_eq!(x.status, "pending");
    assert_eq!(store.list().await.unwrap().len(), 1);
}

#[tokio::test]
async fn register_requires_product_name() {
    let store = InMemoryOrderStore::new();
    let res = store
        .register(RegisterOrder {
            product_name: "".into(),
            variety_name: "".into(),
            quantity: 1,
            unit_price: 1.0,
            customer_name: "".into(),
        })
        .await;
    assert!(res.is_err());
}

#[tokio::test]
async fn cancel_pending() {
    let store = InMemoryOrderStore::new();
    let x = store
        .register(RegisterOrder {
            product_name: "P".into(),
            variety_name: "V".into(),
            quantity: 1,
            unit_price: 1.0,
            customer_name: "C".into(),
        })
        .await
        .unwrap();
    let y = store.cancel(x.id).await.unwrap();
    assert_eq!(y.status, "cancelled");
}

#[tokio::test]
async fn cancel_completed_fails() {
    let store = InMemoryOrderStore::new();
    let x = store
        .register(RegisterOrder {
            product_name: "P".into(),
            variety_name: "V".into(),
            quantity: 1,
            unit_price: 1.0,
            customer_name: "C".into(),
        })
        .await
        .unwrap();
    store.update_status(x.id, "completed".into()).await.unwrap();
    let res = store.cancel(x.id).await;
    assert!(res.is_err());
}

#[tokio::test]
async fn refund_completed() {
    let store = InMemoryOrderStore::new();
    let x = store
        .register(RegisterOrder {
            product_name: "P".into(),
            variety_name: "V".into(),
            quantity: 1,
            unit_price: 1.0,
            customer_name: "C".into(),
        })
        .await
        .unwrap();
    store.update_status(x.id, "completed".into()).await.unwrap();
    let y = store.refund(x.id).await.unwrap();
    assert_eq!(y.status, "refunded");
}

#[tokio::test]
async fn refund_pending_fails() {
    let store = InMemoryOrderStore::new();
    let x = store
        .register(RegisterOrder {
            product_name: "P".into(),
            variety_name: "V".into(),
            quantity: 1,
            unit_price: 1.0,
            customer_name: "C".into(),
        })
        .await
        .unwrap();
    let res = store.refund(x.id).await;
    assert!(res.is_err());
}
