#![allow(dead_code)]
//! REST API for the frontend — routes registered here.

use axum::{
    Router,
    extract::State,
    http::StatusCode,
    Json,
    routing::get,
};
use serde_json::json;
use crate::AppState;
pub mod matrix;
pub mod bluesky_chat;

pub mod auth;
pub mod profile;
pub mod feed;
pub mod feedgen;
pub mod vault;
pub mod identity;
pub mod oauth;
pub mod accounts;
pub mod subscriptions;
pub mod interest_sources;
pub mod prefs;
pub mod events;
pub mod posts;
pub mod rss;
pub mod rss_sync;
pub mod forums;
pub mod follow;
pub mod stories;
pub mod import;
pub mod import_facebook;
pub mod import_instagram;
pub mod og;
pub mod google_import;
pub mod exchange;
pub mod export;
pub mod notifications;
pub mod mute;
pub mod settings;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/.well-known/matrix/client", get(matrix::matrix_well_known))
        .route("/api/health", get(health_check))
        .merge(auth::routes())
        .merge(profile::routes())
        .merge(feed::routes())
        .merge(feedgen::routes())
        .merge(vault::routes())
        .merge(identity::routes())
        .merge(oauth::routes())
        .merge(accounts::routes())
        .merge(subscriptions::routes())
        .merge(events::routes())
        .merge(bluesky_chat::routes())
        .merge(posts::routes())
        .merge(rss::routes())
        .merge(import::routes())
        .merge(import_facebook::routes())
        .merge(import_instagram::routes())
        .merge(google_import::routes())
        .merge(forums::routes())
        .merge(follow::routes())
        .merge(stories::routes())
        .merge(exchange::routes())
        .merge(export::routes())
        .merge(notifications::routes())
        .merge(mute::routes())
        .merge(settings::routes())
}

pub async fn health_check(State(state): State<AppState>) -> impl axum::response::IntoResponse {
    match sqlx::query("SELECT 1").fetch_one(&state.db).await {
        Ok(_) => (StatusCode::OK, Json(json!({"status": "ok", "database": "connected"}))),
        Err(e) => (StatusCode::SERVICE_UNAVAILABLE, Json(json!({"status": "error", "message": e.to_string()}))),
    }
}
