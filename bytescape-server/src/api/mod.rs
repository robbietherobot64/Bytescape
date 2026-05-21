//! REST API for the frontend — routes registered here.

use axum::{Router, routing::get};
use crate::AppState;

pub mod auth;
pub mod profile;
pub mod feed;
pub mod vault;
pub mod identity;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/health", get(|| async { "ok" }))
        .merge(auth::routes())
        .merge(profile::routes())
        .merge(feed::routes())
        .merge(vault::routes())
        .merge(identity::routes())
}
