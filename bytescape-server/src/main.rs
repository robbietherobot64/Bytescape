//! bytescape.social — federated social server
#![allow(clippy::too_many_arguments)]

mod api;
mod activitypub;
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

use crate::api::event_sources;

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
    activitypub::delivery::start_delivery_worker(state.clone());

    // Start firehose consumer (writes derived index from firehose events)
    pds::firehose_consumer::spawn(db.clone(), std::sync::Arc::new(tokio::sync::Notify::new()));

    // Start AppView relay firehose consumer (indexes Bluesky network posts)
    eprintln!("[AppView] About to call start_consumer...");
    appview::consumer::start_consumer(db.clone());

    // Start background handle resolver (backfills author_handle for 14M+ posts)
    appview::handle_resolver::start_handle_resolver(db.clone());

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
        .merge(activitypub::routes())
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
    let addr: std::net::SocketAddr = "0.0.0.0:8080".parse()
        .expect("invalid bind address");
    socket.bind(addr)
        .expect("Failed to bind to port 8080");

    let listener = socket.listen(1024)
        .expect("Failed to listen on port 8080");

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

    let actor = match db::actors::ActorRow::find_by_user_id(pool, user.id).await {
        Ok(Some(a)) => Some(a),
        Ok(None) => {
            tracing::warn!("event_bootstrap: user {} has no AP actor, skipping", user.username);
            return;
        }
        Err(e) => {
            tracing::warn!("event_bootstrap: failed to find actor: {}", e);
            return;
        }
    };

    let actor = match actor {
        Some(a) => a,
        None => return,
    };

    let our_actor_url = format!("https://{}/@{}", config.domain, actor.username);

    for source in event_sources::get_event_sources() {
        let target_url = match &source.actor_url {
            Some(u) => u.clone(),
            None => {
                tracing::info!("event_bootstrap: no AP actor for {} ({}), skipping",
                    source.platform, source.instance);
                continue;
            }
        };

        // Check if we already queued a follow for this actor
        let already = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM delivery_queue WHERE inbox_url = $1"
        )
        .bind(&target_url)
        .fetch_one(pool)
        .await
        .unwrap_or(0);

        if already > 0 {
            tracing::info!("event_bootstrap: already following {}, skipping", target_url);
            continue;
        }

        // Fetch the remote actor's inbox
        let inbox_url = match fetch_remote_actor_inbox(&target_url).await {
            Ok(url) => url,
            Err(e) => {
                tracing::warn!("event_bootstrap: failed to fetch inbox for {} ({}): {}", 
                    source.platform, source.instance, e);
                continue;
            }
        };

        // Build and enqueue the Follow activity
        let follow_activity = crate::activitypub::activities::follow(&our_actor_url, &target_url);
        let activity_json = match serde_json::to_value(&follow_activity) {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("event_bootstrap: failed to serialize follow: {}", e);
                continue;
            }
        };

        match db::delivery::DeliveryRow::enqueue(pool, user.id, &activity_json, &inbox_url).await {
            Ok(_) => {
                tracing::info!("event_bootstrap: queued Follow for {} -> {} ({})", 
                    our_actor_url, target_url, source.platform);
            }
            Err(e) => {
                tracing::warn!("event_bootstrap: failed to queue follow for {}: {}", source.instance, e);
            }
        }
    }
}

async fn fetch_remote_actor_inbox(actor_url: &str) -> Result<String, String> {
    let resp = reqwest::get(actor_url).await
        .map_err(|e| format!("HTTP error: {}", e))?;
    let doc: serde_json::Value = resp.json().await
        .map_err(|e| format!("JSON parse error: {}", e))?;
    doc.get("inbox").and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| "No inbox field in remote actor".into())
}

async fn clear_seed_events(pool: &DbPool) {
    let _ = sqlx::query(
        "DELETE FROM events WHERE ap_object_id LIKE '%/seed-%'"
    )
    .execute(pool)
    .await;
}
