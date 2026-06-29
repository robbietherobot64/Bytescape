//! API — Followers/following routes with source badge info.

use axum::{
    extract::{Query, State},
    http::HeaderMap,
    routing::get,
    Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{auth, db, error::AppError, AppState};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/followers", get(followers_handler))
        .route("/api/following", get(following_handler))
}

fn extract_user_id(headers: &HeaderMap, secret: &str) -> Result<Uuid, AppError> {
    let auth = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("Missing or invalid Authorization header".into()))?;
    let claims = auth::validate_token(auth, secret)?;
    Uuid::parse_str(&claims.sub).map_err(|_| AppError::Auth("Invalid user ID in token".into()))
}

#[derive(Debug, Deserialize)]
pub struct FollowListQuery {
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct FollowUserView {
    pub id: String,
    pub name: String,
    pub handle: String,
    pub avatar: Option<String>,
    pub source: String,
    pub source_platform: Option<String>,
    pub followed_at: String,
}

#[derive(Debug, Serialize)]
pub struct FollowListResponse {
    pub items: Vec<FollowUserView>,
    pub has_more: bool,
}

async fn followers_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<FollowListQuery>,
) -> Result<Json<FollowListResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let limit = query.limit.unwrap_or(50).min(200);

    let follows = db::follows::FollowRow::list_followers(&state.db, user_id).await?;

    let mut items: Vec<FollowUserView> = Vec::new();
    for f in &follows {
        if let Some(follower) = db::users::UserRow::find_by_id(&state.db, f.follower_id).await.map_err(AppError::Database)? {
            let source = if f.source == "import" { "import".to_string() } else { "bytescape".to_string() };
            let source_platform = if f.source == "import" { f.source_platform.clone() } else { None };
            items.push(FollowUserView {
                id: follower.id.to_string(),
                name: follower.display_name,
                handle: format!("@{}", follower.username),
                avatar: follower.avatar_url,
                source,
                source_platform,
                followed_at: f.created_at.to_rfc3339(),
            });
        }
    }

    let has_more = items.len() >= limit as usize;
    Ok(Json(FollowListResponse { items, has_more }))
}

async fn following_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<FollowListQuery>,
) -> Result<Json<FollowListResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let follows = db::follows::FollowRow::list_by_user(&state.db, user_id).await?;

    let mut items: Vec<FollowUserView> = Vec::new();
    for f in &follows {
        if f.status != "accepted" {
            continue;
        }
        let username = f.followed_actor.rsplit('/').next().unwrap_or(&f.followed_actor);
        let target_user = db::users::UserRow::find_by_username(&state.db, username.trim_start_matches('@'))
            .await
            .map_err(AppError::Database)?;

        let source = if f.source == "import" { "import".to_string() } else { "bytescape".to_string() };
        let source_platform = if f.source == "import" { f.source_platform.clone() } else { None };

        if let Some(u) = target_user {
            items.push(FollowUserView {
                id: u.id.to_string(),
                name: u.display_name,
                handle: format!("@{}", u.username),
                avatar: u.avatar_url,
                source,
                source_platform,
                followed_at: f.created_at.to_rfc3339(),
            });
        } else {
            items.push(FollowUserView {
                id: f.followed_actor.clone(),
                name: username.to_string(),
                handle: format!("@{}", username),
                avatar: None,
                source,
                source_platform,
                followed_at: f.created_at.to_rfc3339(),
            });
        }
    }

    // Also include RSS subscriptions
    if let Ok(rss_subs) = db::subscriptions::SubscriptionRow::find_by_category(&state.db, user_id, "rss").await {
        for sub in &rss_subs {
            items.push(FollowUserView {
                id: sub.id.to_string(),
                name: sub.label.clone(),
                handle: sub.source_id.clone(),
                avatar: None,
                source: "rss".to_string(),
                source_platform: Some(sub.source_id.clone()),
                followed_at: sub.created_at.to_rfc3339(),
            });
        }
    }

    // Sort by followed_at descending
    items.sort_by(|a, b| b.followed_at.cmp(&a.followed_at));

    let limit = query.limit.unwrap_or(50).min(200) as usize;
    let has_more = items.len() > limit;
    items.truncate(limit);

    Ok(Json(FollowListResponse { items, has_more }))
}
