//! bytescape.social — federated social server
#![allow(clippy::too_many_arguments)]

mod api;
mod appview;
pub mod auth;
mod config;
pub mod constants;
mod db;
mod error;
pub mod identity;
mod oauth;
mod oauth_server;
mod pds;

use axum::Router;
use config::AppConfig;
use db::DbPool;
use std::sync::Arc;
use std::collections::HashMap;
use std::sync::Mutex;
use tower_http::cors::CorsLayer;
use tower_http::services::ServeDir;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub db: DbPool,
    pub og_cache: Arc<Mutex<HashMap<String, serde_json::Value>>>,
}

#[tokio::main]
async fn main() {
    let _ = dotenvy::dotenv();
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
        og_cache: Arc::new(Mutex::new(HashMap::new())),
    };

    {
        let db2 = db.clone();
        let cfg = config.clone();
        tokio::spawn(async move { bootstrap_event_follows(&db2, &cfg).await; });
    }
    {
        let db3 = db.clone();
        tokio::spawn(async move { clear_seed_events(&db3).await; });
    }

    api::bluesky_chat::start_background_sync(state.clone());

    // Start firehose consumer (writes derived index from firehose events)
    pds::firehose_consumer::spawn(db.clone(), std::sync::Arc::new(tokio::sync::Notify::new()));

    // Start AppView relay firehose consumer (indexes Bluesky network posts)
    // Disabled until we have users — set APPVIEW_CONSUMER=true to enable
    if std::env::var("APPVIEW_CONSUMER").as_deref() == Ok("true") {
        eprintln!("[AppView] Starting relay firehose consumer...");
        appview::consumer::start_consumer(db.clone());
        appview::handle_resolver::start_handle_resolver(db.clone());
    } else {
        eprintln!("[AppView] Relay firehose consumer disabled (set APPVIEW_CONSUMER=true to enable)");
    }

    // Background task: process expired soft-deletions every hour
    {
        let db = db.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
                match crate::db::users::UserRow::purge_expired(&db).await {
                    Ok(count) => {
                        if count > 0 {
                            tracing::info!("Purged {} expired soft-deleted accounts", count);
                        }
                    }
                    Err(e) => tracing::error!("Failed to purge expired deletions: {}", e),
                }
            }
        });
    }

    let mut app = Router::new()
        .nest("/_matrix", api::matrix::routes())
        .merge(api::routes())
        .merge(pds::routes())
        .merge(appview::endpoints::routes())
        .merge(oauth_server::routes())
        .merge(api::og::routes())
        .with_state(state);

    if use_local {
        app = app.nest_service("/uploads", ServeDir::new("uploads"));
    }

    let app = app
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http());

    let socket = tokio::net::TcpSocket::new_v4()
        .expect("Failed to create socket");
    socket.set_reuseaddr(true)
        .expect("Failed to set SO_REUSEADDR");
    #[cfg(target_os = "linux")]
    let _ = socket.set_reuseport(true);
    let bind_port = config.port;
    let addr: std::net::SocketAddr = format!("0.0.0.0:{}", bind_port).parse()
        .expect("invalid bind address");
    socket.bind(addr)
        .expect("Failed to bind port");

    let listener = socket.listen(1024)
        .expect("Failed to listen on configured port");

    tracing::info!("bytescape.social server starting on 0.0.0.0:{}", bind_port);
    axum::serve(listener, app)
        .await
        .expect("Server failed");
}

async fn bootstrap_event_follows(_pool: &DbPool, _config: &AppConfig) {
    // AP removed — event follows via ActivityPub are no longer supported
    tracing::info!("event_bootstrap: AP removed, skipping");
}

async fn clear_seed_events(pool: &DbPool) {
    let _ = sqlx::query(
        "DELETE FROM events WHERE ap_object_id LIKE '%/seed-%'"
    )
    .execute(pool)
    .await;
}
