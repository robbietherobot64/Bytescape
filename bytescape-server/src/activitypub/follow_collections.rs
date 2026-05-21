//! ActivityPub Followers / Following collections
//! GET /@{username}/followers — list of remote actors that follow this user
//! GET /@{username}/following — list of remote actors this user follows

use axum::{extract::{Path, State}, Json};
use serde_json::json;
use crate::error::*;
use crate::AppState;
use crate::db;

/// GET /@{username}/followers
pub async fn get_followers(
    Path(username): Path<String>,
    State(state): State<AppState>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user = db::users::UserRow::find_by_username(&state.db, &username)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("User {}", username)))?;

    let followers = db::followers::FollowerRow::list_by_user(&state.db, user.id).await?;

    let domain = &state.config.domain;
    let actor_url = format!("https://{}/@{}", domain, username);

    if followers.is_empty() {
        return Ok(Json(json!({
            "@context": "https://www.w3.org/ns/activitystreams",
            "id": format!("{}/followers", actor_url),
            "type": "OrderedCollection",
            "totalItems": 0,
            "orderedItems": [],
        })));
    }

    let ordered_items: Vec<serde_json::Value> = followers.iter().map(|f| {
        json!(f.actor_id)
    }).collect();

    Ok(Json(json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": format!("{}/followers", actor_url),
        "type": "OrderedCollection",
        "totalItems": ordered_items.len(),
        "orderedItems": ordered_items,
    })))
}

/// GET /@{username}/following
pub async fn get_following(
    Path(username): Path<String>,
    State(state): State<AppState>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user = db::users::UserRow::find_by_username(&state.db, &username)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("User {}", username)))?;

    let follows = db::follows::FollowRow::list_by_user(&state.db, user.id).await?;

    let domain = &state.config.domain;
    let actor_url = format!("https://{}/@{}", domain, username);

    let ordered_items: Vec<serde_json::Value> = follows.iter().map(|f| {
        json!(f.followed_actor)
    }).collect();

    Ok(Json(json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": format!("{}/following", actor_url),
        "type": "OrderedCollection",
        "totalItems": ordered_items.len(),
        "orderedItems": ordered_items,
    })))
}
