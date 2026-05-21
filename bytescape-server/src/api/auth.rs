//! API — Authentication routes.
//! (Stub — implementation built incrementally.)

use axum::{Router, routing::post};
use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/auth/signup", post(signup))
        .route("/api/auth/login", post(login))
}

async fn signup() -> &'static str { "TODO" }
async fn login() -> &'static str { "TODO" }
