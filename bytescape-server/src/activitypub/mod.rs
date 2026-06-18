#![allow(dead_code)]
//! ActivityPub routes — inbox, outbox, actor document, WebFinger, followers.

use axum::{Router, routing::{get, post}};
use crate::AppState;

pub mod types;
pub mod actor;
pub mod signatures;
pub mod webfinger;
pub mod activities;
pub mod ed25519;
pub mod outbox;
pub mod follow_collections;
pub mod inbox;
pub mod delivery;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/@{username}", get(actor::actor_json))
        .route("/@{username}/inbox", post(inbox::receive))
        .route("/@{username}/outbox", get(outbox::get_outbox))
        .route("/@{username}/followers", get(follow_collections::get_followers))
        .route("/@{username}/following", get(follow_collections::get_following))
        .route("/.well-known/webfinger", get(webfinger::webfinger_handler))
}
