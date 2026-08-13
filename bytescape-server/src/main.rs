use bytescape_server::{api, config, db, AppState};
use axum::routing::get;
use axum::extract::State;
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

    // Connect to database and run migrations
    let db_pool = db::connect(&config.database_url)
        .await
        .expect("failed to connect to database");

    tracing::info!("database connected and migrations complete");

    // Start firehose consumer background task
    bytescape_server::appview::firehose_consumer::start(db_pool.clone());
    tracing::info!("firehose consumer started");

    // Build shared state
    let port = config.port;
    let state = AppState {
        config: std::sync::Arc::new(config),
        db: db_pool,
        handle_cache: Some(bytescape_server::appview::handle_resolver::new_cache()),
        import_hub: std::sync::Arc::new(bytescape_server::api::import::ImportProgressHub::new()),
        notif_tx: AppState::notification_channel(),
    };

    // Static frontend (production build): serve dist/ from the same origin so
    // OAuth client metadata, API and SPA all live at :8080. Client-side routes
    // fall back to index.html; unknown /api paths 404 via ServeDir first.
    let static_dir = std::env::var("STATIC_DIR").unwrap_or_else(|_| "bytescape-frontend/dist".to_string());
    let spa = tower_http::services::ServeDir::new(&static_dir)
        .fallback(tower_http::services::ServeFile::new(format!("{static_dir}/index.html")));

    // Build router: health + API routes
    let app = api::routes(
        axum::Router::new()
            .route("/api/health", get(health_check))
    )
    .with_state(state)
    .fallback_service(spa);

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
