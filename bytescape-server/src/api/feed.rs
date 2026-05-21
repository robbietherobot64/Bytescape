//! API — Feed routes.

use axum::{Router, routing::get};
use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/feed", get(feed))
        .route("/api/feed/subscriptions", get(subscriptions))
        .route("/api/feed/notifications", get(notifications))
}

async fn feed() -> &'static str { "TODO" }
async fn subscriptions() -> &'static str { "TODO" }
async fn notifications() -> &'static str { "TODO" }
