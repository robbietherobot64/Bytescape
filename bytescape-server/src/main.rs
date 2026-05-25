//! bytescape.social — federated social server

mod api;
mod activitypub;
pub mod auth;
mod config;
mod db;
mod error;
pub mod identity;
mod oauth;

use axum::Router;
use config::AppConfig;
use db::DbPool;
use std::sync::Arc;
use tower_http::cors::CorsLayer;
use tower_http::services::ServeDir;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

use crate::api::event_sources;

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

    let use_local = config.s3_bucket.is_empty();
    if use_local {
        std::fs::create_dir_all("./uploads/avatars").ok();
        std::fs::create_dir_all("./uploads/headers").ok();
        tracing::info!("Local file upload mode: ./uploads/");
    }

    let state = AppState {
        config: Arc::new(config.clone()),
        db: db.clone(),
    };

    bootstrap_event_follows(&db, &config).await;
    clear_seed_events(&db).await;

    let mut app = Router::new()
        .nest("/_matrix", api::matrix::routes())
        .merge(api::routes())
        .merge(activitypub::routes())
        .with_state(state);

    if use_local {
        app = app.nest_service("/uploads", ServeDir::new("uploads"));
    }

    let app = app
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

async fn bootstrap_event_follows(pool: &DbPool, config: &AppConfig) {
    let user = match db::users::UserRow::find_by_username(pool, "admin").await {
        Ok(Some(u)) => Some(u),
        Ok(None) | Err(_) => {
            match sqlx::query_as::<_, db::users::UserRow>(
                "SELECT * FROM users ORDER BY created_at ASC LIMIT 1"
            )
            .fetch_optional(pool)
            .await
            {
                Ok(Some(u)) => Some(u),
                Ok(None) => {
                    tracing::info!("event_bootstrap: no users in DB, skipping event follows");
                    return;
                }
                Err(e) => {
                    tracing::warn!("event_bootstrap: failed to find user: {}", e);
                    return;
                }
            }
        }
    };

    let user = match user {
        Some(u) => u,
        None => return,
    };

    for source in event_sources::get_event_sources() {
        // AP follows require a publicly reachable inbox — skip for now,
        // events are discovered via GraphQL instead.
        let _ = source;
    }
}

async fn clear_seed_events(pool: &DbPool) {
    let _ = sqlx::query(
        "DELETE FROM events WHERE ap_object_id LIKE '%/seed-%'"
    )
    .execute(pool)
    .await;
}
