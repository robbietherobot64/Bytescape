//! bytescape.social — federated social server

mod api;
mod activitypub;
pub mod auth;
mod config;
mod db;
mod error;
pub mod identity;

use axum::Router;
use config::AppConfig;
use db::DbPool;
use std::sync::Arc;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub db: DbPool,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let config = AppConfig::from_env().expect("Failed to load config");
    let db = db::connect(&config.database_url).await;

    let state = AppState {
        config: Arc::new(config),
        db,
    };

    let app = Router::new()
        .merge(api::routes())
        .merge(activitypub::routes())
        .with_state(state)
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http());

    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080")
        .await
        .expect("Failed to bind to port 8080");

    tracing::info!("bytescape.social server starting on 0.0.0.0:8080");
    axum::serve(listener, app)
        .await
        .expect("Server failed");
}
