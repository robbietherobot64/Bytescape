mod config;
mod error;

use axum::routing::get;
use axum::Json;
use serde_json::json;
use tracing_subscriber::EnvFilter;

use config::AppConfig;

#[tokio::main]
async fn main() {
    // Initialize logging
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    // Load config
    let config = AppConfig::from_env();

    tracing::info!(domain = %config.domain, port = config.port, "starting bytescape-server");

    // Build router
    let app = axum::Router::new()
        .route("/api/health", get(health_check));

    // Bind and serve
    let addr = format!("0.0.0.0:{}", config.port);
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .expect("failed to bind to address");

    tracing::info!(addr = %addr, "server listening");
    axum::serve(listener, app)
        .await
        .expect("server error");
}

/// Health check endpoint. Returns 200 with server status.
async fn health_check() -> Json<serde_json::Value> {
    Json(json!({
        "status": "ok",
        "version": env!("CARGO_PKG_VERSION"),
    }))
}
