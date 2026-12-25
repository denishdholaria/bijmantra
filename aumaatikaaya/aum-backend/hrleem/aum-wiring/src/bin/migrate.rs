#[tokio::main]
async fn main() {
    aum_wiring::migrate_from_env().await;
    println!("migrations completed");
}
