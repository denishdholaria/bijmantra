use aum_wiring::build_app_from_env;
use aum_wiring::config::AppConfig;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

#[tokio::main]
#[allow(clippy::disallowed_methods)]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    // Fail closed on configuration errors before binding a listener.
    let cfg = match AppConfig::from_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("aum-wiring configuration error: {}", e);
            std::process::exit(2);
        }
    };
    if cfg.environment == aum_wiring::config::Environment::Production && cfg.database_url.is_none()
    {
        eprintln!("aum-wiring configuration error: production startup requires DATABASE_URL");
        std::process::exit(2);
    }

    let app = build_app_from_env().await.layer(TraceLayer::new_for_http());

    let bind_addr = std::env::var("AUM_BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .expect("bind AUM API listener");
    println!(
        "aum-wiring listening on http://{}",
        listener.local_addr().expect("read AUM API address")
    );
    axum::serve(listener, app).await.unwrap();
}
