mod api;
mod config;
mod db;
mod error;
mod pds;

use axum::routing::get;
use axum::extract::State;
use axum::Json;
use serde_json::json;
use tracing_subscriber::EnvFilter;

use config::AppConfig;

/// Shared application state passed to all handlers.
#[derive(Clone)]
pub struct AppState {
    pub config: std::sync::Arc<AppConfig>,
    pub db: db::DbPool,
}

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

    // Connect to database and run migrations
    let db_pool = db::connect(&config.database_url)
        .await
        .expect("failed to connect to database");

    tracing::info!("database connected and migrations complete");

    // Build shared state
    let port = config.port;
    let state = AppState {
        config: std::sync::Arc::new(config),
        db: db_pool,
    };

    // Build router: health + API routes
    let app = api::routes(
        axum::Router::new()
            .route("/api/health", get(health_check))
    )
    .with_state(state);

    // Bind and serve
    let addr = format!("0.0.0.0:{}", port);
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .expect("failed to bind to address");

    tracing::info!(addr = %addr, "server listening");
    axum::serve(listener, app)
        .await
        .expect("server error");
}

/// Health check endpoint. Returns 200 with server status and DB connectivity.
async fn health_check(State(state): State<AppState>) -> Json<serde_json::Value> {
    // Verify DB connectivity
    let db_ok = sqlx::query("SELECT 1")
        .execute(&state.db)
        .await
        .is_ok();

    Json(json!({
        "status": if db_ok { "ok" } else { "degraded" },
        "version": env!("CARGO_PKG_VERSION"),
        "database": if db_ok { "connected" } else { "error" },
    }))
}
