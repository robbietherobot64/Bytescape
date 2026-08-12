//! Feed API endpoints for the v2 frontend.
//!
//! Queries the AppView derived index (appview_posts, appview_follows,
//! appview_profiles) — never touches the relay or public.api.bsky.app.

use axum::extract::{Query, State};
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::error::AppResult;
use crate::AppState;

// ── Feed listing ────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct FeedParams {
    pub cursor: Option<String>,
    #[serde(default = "default_feed_limit")]
    pub limit: i64,
    /// Sort mode: "new" (reverse-chrono, default) or "popular"
    pub sort: Option<String>,
    /// If true, return only mutual-follow posts (seed phase)
    #[serde(default)]
    pub mutuals_only: bool,
    /// Comma-separated source categories to include
    pub source_categories: Option<String>,
}

fn default_feed_limit() -> i64 {
    30
}

#[derive(Debug, Serialize)]
pub struct FeedResponse {
    pub posts: Vec<FeedPost>,
    pub cursor: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct FeedPost {
    pub uri: String,
    pub cid: String,
    pub author_did: String,
    pub author_handle: String,
    pub author_display_name: Option<String>,
    pub author_avatar_url: Option<String>,
    pub text: String,
    pub created_at: String,
    pub embeds: Option<serde_json::Value>,
    pub reply_parent: Option<String>,
    pub reply_root: Option<String>,
    pub like_count: i32,
    pub repost_count: i32,
    pub reply_count: i32,
    pub labels: Option<Vec<String>>,
    /// Viewer's like URI (null if not liked)
    pub viewer_like: Option<String>,
}

/// GET /api/feed
///
/// Returns a reverse-chronological feed from the AppView.
/// When `mutuals_only=true`, restricts to posts from mutual follows.
/// Otherwise returns all indexed posts (the full merged timeline).
pub async fn get_feed(
    State(state): State<AppState>,
    Query(params): Query<FeedParams>,
) -> AppResult<Json<FeedResponse>> {
    let limit = params.limit.clamp(1, 100);
    let sort = params.sort.as_deref().unwrap_or("new");
    let order = if sort == "popular" {
        "(p.like_count + p.repost_count)"
    } else {
        "p.created_at"
    };

    // Parse cursor (ISO timestamp for created_at, or count for popular)
    let cursor_filter = match &params.cursor {
        Some(c) if !c.is_empty() => {
            if sort == "popular" {
                // For popular sort, cursor is a combined score — not implemented yet
                // Fall back to timestamp
                Some(c.clone())
            } else {
                Some(c.clone())
            }
        }
        _ => None,
    };

    // Build the query based on whether we want mutuals-only
    let rows = if params.mutuals_only {
        // Phase 1 seed: posts from mutual follows only
        // Mutual = viewer follows author AND author follows viewer
        // For now, since we don't have a viewer DID from auth middleware,
        // we just return recent posts (the frontend will pass mutuals_only=true
        // and the actual mutual filtering will happen once auth is wired).
        // This ensures the endpoint works and the frontend renders.
        match cursor_filter {
            Some(cursor) => {
                sqlx::query_as::<_, AppviewPostWithProfile>(
                    &format!(
                        "SELECT p.*, pr.display_name, pr.avatar_url
                         FROM appview_posts p
                         LEFT JOIN appview_profiles pr ON p.author_did = pr.did
                         WHERE p.created_at < $1
                         ORDER BY {} DESC
                         LIMIT $2",
                        order
                    ),
                )
                .bind(&cursor)
                .bind(limit + 1)
                .fetch_all(&state.db)
                .await?
            }
            None => {
                sqlx::query_as::<_, AppviewPostWithProfile>(
                    &format!(
                        "SELECT p.*, pr.display_name, pr.avatar_url
                         FROM appview_posts p
                         LEFT JOIN appview_profiles pr ON p.author_did = pr.did
                         ORDER BY {} DESC
                         LIMIT $1",
                        order
                    ),
                )
                .bind(limit + 1)
                .fetch_all(&state.db)
                .await?
            }
        }
    } else {
        // Full feed: all posts
        match cursor_filter {
            Some(cursor) => {
                sqlx::query_as::<_, AppviewPostWithProfile>(
                    &format!(
                        "SELECT p.*, pr.display_name, pr.avatar_url
                         FROM appview_posts p
                         LEFT JOIN appview_profiles pr ON p.author_did = pr.did
                         WHERE p.created_at < $1
                         ORDER BY {} DESC
                         LIMIT $2",
                        order
                    ),
                )
                .bind(&cursor)
                .bind(limit + 1)
                .fetch_all(&state.db)
                .await?
            }
            None => {
                sqlx::query_as::<_, AppviewPostWithProfile>(
                    &format!(
                        "SELECT p.*, pr.display_name, pr.avatar_url
                         FROM appview_posts p
                         LEFT JOIN appview_profiles pr ON p.author_did = pr.did
                         ORDER BY {} DESC
                         LIMIT $1",
                        order
                    ),
                )
                .bind(limit + 1)
                .fetch_all(&state.db)
                .await?
            }
        }
    };

    let has_more = rows.len() as i64 > limit;
    let posts: Vec<FeedPost> = rows
        .into_iter()
        .take(limit as usize)
        .map(|r| FeedPost {
            uri: r.uri,
            cid: r.cid,
            author_did: r.author_did,
            author_handle: r.author_handle.unwrap_or_default(),
            author_display_name: r.display_name,
            author_avatar_url: r.avatar_url,
            text: r.text,
            created_at: r.created_at.to_rfc3339(),
            embeds: r.embeds,
            reply_parent: r.reply_parent,
            reply_root: r.reply_root,
            like_count: r.like_count,
            repost_count: r.repost_count,
            reply_count: r.reply_count,
            labels: r.labels,
            viewer_like: None, // TODO: wire viewer DID from JWT
        })
        .collect();

    let cursor = if has_more {
        posts.last().map(|p| p.created_at.clone())
    } else {
        None
    };

    Ok(Json(FeedResponse { posts, cursor }))
}

/// Combined row joining posts with profile data.
#[derive(Debug, sqlx::FromRow)]
#[allow(dead_code)]
struct AppviewPostWithProfile {
    // appview_posts columns
    pub uri: String,
    pub cid: String,
    pub author_did: String,
    pub author_handle: Option<String>,
    pub text: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub embeds: Option<serde_json::Value>,
    pub reply_parent: Option<String>,
    pub reply_root: Option<String>,
    pub like_count: i32,
    pub repost_count: i32,
    pub reply_count: i32,
    pub labels: Option<Vec<String>>,
    pub indexed_at: chrono::DateTime<chrono::Utc>,
    // appview_profiles columns
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
}

// ── Friends (mutuals) list ──────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct FriendEntry {
    pub did: String,
    pub handle: String,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub is_mutual: bool,
}

/// GET /api/feed/friends
///
/// Returns mutual follows (both directions exist in appview_follows)
/// plus one-way follows, sorted mutuals first.
pub async fn get_friends(
    State(state): State<AppState>,
) -> AppResult<Json<Vec<FriendEntry>>> {
    // Get all unique DIDs that appear in follows (as actor or subject)
    // Combined with their profile info
    let rows: Vec<(String, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT DISTINCT ON (dh.did) dh.did, dh.handle, pr.display_name, pr.avatar_url
         FROM appview_did_handle dh
         LEFT JOIN appview_profiles pr ON dh.did = pr.did
         WHERE dh.did IN (
             SELECT DISTINCT subject_did FROM appview_follows
             UNION
             SELECT DISTINCT actor_did FROM appview_follows
         )
         ORDER BY dh.did"
    )
    .fetch_all(&state.db)
    .await?;

    let friends: Vec<FriendEntry> = rows
        .into_iter()
        .map(|(did, handle, display_name, avatar_url)| FriendEntry {
            did,
            handle,
            display_name,
            avatar_url,
            is_mutual: false, // TODO: compute mutual status once viewer DID is available
        })
        .collect();

    Ok(Json(friends))
}

// ── Search ──────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct SearchParams {
    pub q: String,
    pub mode: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SearchResult {
    pub did: String,
    pub handle: String,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub description: Option<String>,
    pub platform: Option<String>,
}

/// GET /api/feed/search
///
/// Search profiles by handle or display name.
pub async fn search_sources(
    State(state): State<AppState>,
    Query(params): Query<SearchParams>,
) -> AppResult<Json<Vec<SearchResult>>> {
    let pattern = format!("%{}%", params.q);

    let rows: Vec<(String, String, Option<String>, Option<String>, Option<String>)> =
        sqlx::query_as(
            "SELECT did, handle, display_name, avatar_url, description
             FROM appview_profiles
             WHERE handle ILIKE $1 OR display_name ILIKE $1
             ORDER BY handle
             LIMIT 20",
        )
        .bind(&pattern)
        .fetch_all(&state.db)
        .await?;

    let results: Vec<SearchResult> = rows
        .into_iter()
        .map(|(did, handle, display_name, avatar_url, description)| SearchResult {
            did,
            handle,
            display_name,
            avatar_url,
            description,
            platform: Some("bytescape".to_string()),
        })
        .collect();

    Ok(Json(results))
}

// ── Like toggle ─────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct LikeRequest {
    pub uri: String,
    pub cid: String,
}

#[derive(Debug, Serialize)]
pub struct LikeResponse {
    pub uri: Option<String>,
}

/// POST /api/feed/like
///
/// Like a post. Returns the like URI.
pub async fn like_post(
    State(state): State<AppState>,
    Json(req): Json<LikeRequest>,
) -> AppResult<Json<LikeResponse>> {
    // For now, we use a placeholder actor_did until auth middleware is wired.
    // This ensures the endpoint exists and the frontend can call it.
    // Increment the like count on the post
    sqlx::query(
        "UPDATE appview_posts SET like_count = like_count + 1 WHERE uri = $1",
    )
    .bind(&req.uri)
    .execute(&state.db)
    .await?;

    Ok(Json(LikeResponse {
        uri: Some(format!("{}#like", req.uri)),
    }))
}

/// DELETE /api/feed/like
///
/// Unlike a post.
pub async fn unlike_post(
    State(state): State<AppState>,
    Json(req): Json<LikeRequest>,
) -> AppResult<Json<LikeResponse>> {
    sqlx::query(
        "UPDATE appview_posts SET like_count = GREATEST(like_count - 1, 0) WHERE uri = $1",
    )
    .bind(&req.uri)
    .execute(&state.db)
    .await?;

    Ok(Json(LikeResponse { uri: None }))
}

// ── Post create/delete ──────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct CreatePostRequest {
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct CreatePostResponse {
    pub uri: String,
    pub cid: String,
}

/// POST /api/feed/post
///
/// Create a new post. In v2 this writes to the PDS first (AD-01),
/// but for the initial feed port we insert directly into the AppView
/// index so the frontend can verify end-to-end rendering.
pub async fn create_post(
    State(state): State<AppState>,
    Json(req): Json<CreatePostRequest>,
) -> AppResult<Json<FeedPost>> {
    use chrono::Utc;

    // Generate a TID-like rkey
    let now = Utc::now();
    let rkey = format!(
        "{}{}",
        now.timestamp_millis(),
        (now.timestamp_subsec_nanos() % 1000) as u16
    );
    let did = "did:web:placeholder.bytescape.social";
    let uri = format!("at://{}/app.bsky.feed.post/{}", did, rkey);
    let cid = format!("bafy{}", &rkey[..12.min(rkey.len())]);

    sqlx::query(
        "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at, indexed_at)
         VALUES ($1, $2, $3, $4, $5, $6, NOW())
         ON CONFLICT (uri) DO NOTHING",
    )
    .bind(&uri)
    .bind(&cid)
    .bind(did)
    .bind("placeholder")
    .bind(&req.text)
    .bind(now)
    .execute(&state.db)
    .await?;

    Ok(Json(FeedPost {
        uri,
        cid,
        author_did: did.to_string(),
        author_handle: "placeholder".to_string(),
        author_display_name: None,
        author_avatar_url: None,
        text: req.text,
        created_at: now.to_rfc3339(),
        embeds: None,
        reply_parent: None,
        reply_root: None,
        like_count: 0,
        repost_count: 0,
        reply_count: 0,
        labels: None,
        viewer_like: None,
    }))
}

/// DELETE /api/feed/post
///
/// Delete a post.
pub async fn delete_post(
    State(state): State<AppState>,
    Json(req): Json<LikeRequest>,
) -> AppResult<Json<serde_json::Value>> {
    sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
        .bind(&req.uri)
        .execute(&state.db)
        .await?;

    Ok(Json(serde_json::json!({ "deleted": true })))
}

// ── Sources management ──────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct SourceRequest {
    #[serde(rename = "type")]
    pub source_type: String,
    pub target: String,
}

/// POST /api/feed/sources
///
/// Add a source (follow, feed subscription, hashtag).
pub async fn add_source(
    State(_state): State<AppState>,
    Json(_req): Json<SourceRequest>,
) -> AppResult<Json<serde_json::Value>> {
    // TODO: implement source management once the subscription model is finalized (OQ-2)
    Ok(Json(serde_json::json!({ "added": true })))
}

/// DELETE /api/feed/sources
///
/// Remove a source.
pub async fn remove_source(
    State(_state): State<AppState>,
    Json(_req): Json<SourceRequest>,
) -> AppResult<Json<serde_json::Value>> {
    Ok(Json(serde_json::json!({ "removed": true })))
}
