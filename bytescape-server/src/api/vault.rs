//! API — Vault routes (media gallery + file browser).

use axum::{Router, routing::get};
use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/vault", get(vault_index))
        .route("/api/vault/media/{id}", get(media_detail))
}

async fn vault_index() -> &'static str { "TODO" }
async fn media_detail() -> &'static str { "TODO" }
