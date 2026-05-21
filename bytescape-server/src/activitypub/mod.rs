//! ActivityPub routes — inbox, outbox, actor document, WebFinger.

use axum::{Router, routing::{get, post}};
use crate::AppState;

pub mod types;
pub mod actor;
pub mod signatures;
pub mod webfinger;
pub mod activities;
pub mod ed25519;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/@{username}", get(actor::actor_json))
        .route("/@{username}/inbox", post(inbox_stub))
        .route("/@{username}/outbox", get(outbox_stub))
        .route("/@{username}/followers", get(followers_stub))
        .route("/@{username}/following", get(following_stub))
        .route("/.well-known/webfinger", get(webfinger::webfinger_handler))
}

async fn inbox_stub() -> &'static str { "inbox — implement me" }
async fn outbox_stub() -> &'static str { "outbox — implement me" }
async fn followers_stub() -> &'static str { "followers — implement me" }
async fn following_stub() -> &'static str { "following — implement me" }
