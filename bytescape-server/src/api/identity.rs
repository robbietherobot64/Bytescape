//! API — Identity routes.

use axum::{Router, http::StatusCode, routing::get};
use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/identity/did", get(super::super::identity::get_did_handler))
        .route("/api/identity/also-known-as", get(get_aka).post(update_aka))
}

async fn get_aka() -> (StatusCode, &'static str) {
    (StatusCode::NOT_IMPLEMENTED, "also-known-as lookup is not implemented yet")
}
async fn update_aka() -> (StatusCode, &'static str) {
    (StatusCode::NOT_IMPLEMENTED, "also-known-as updates are not implemented yet")
}
