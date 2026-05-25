//! REST API for the frontend — routes registered here.

use axum::{Router, routing::get};
use crate::AppState;
pub mod matrix;
pub mod bluesky_chat;

pub mod auth;
pub mod profile;
pub mod feed;
pub mod vault;
pub mod identity;
pub mod oauth;
pub mod accounts;
pub mod subscriptions;
pub mod interest_sources;
pub mod events;
pub mod event_sources;
pub mod posts;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/.well-known/matrix/client", get(matrix::matrix_well_known))
        .route("/api/health", get(|| async { "ok" }))
        .merge(auth::routes())
        .merge(profile::routes())
        .merge(feed::routes())
        .merge(vault::routes())
        .merge(identity::routes())
        .merge(oauth::routes())
        .merge(accounts::routes())
        .merge(subscriptions::routes())
        .merge(events::routes())
        .merge(bluesky_chat::routes())
        .merge(posts::routes())
}
