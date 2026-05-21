//! API — Profile routes.
//! (Stub — implementation built incrementally.)

use axum::{Router, routing::{get, put}};
use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/profile/me", get(get_profile).put(update_profile))
        .route("/api/profile/{username}", get(public_profile))
        .route("/api/profile/{username}/feed", get(public_feed))
}

async fn get_profile() -> &'static str { "TODO" }
async fn update_profile() -> &'static str { "TODO" }
async fn public_profile() -> &'static str { "TODO" }
async fn public_feed() -> &'static str { "TODO" }
