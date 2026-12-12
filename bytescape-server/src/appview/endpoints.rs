//! Local AppView endpoints — serve search and feed queries from local index.

use axum::{
    extract::{Query, State},
    Json,
};
use crate::db::DbPool;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use crate::AppState;
use crate::error::AppError;

#[derive(Deserialize)]
pub struct SearchPostsQuery {
    pub q: String,
    #[serde(default = "default_limit")]
    pub limit: u32,
}

fn default_limit() -> u32 { 25 }

#[derive(Deserialize)]
pub struct AuthorFeedQuery {
    pub actor: String,
    #[serde(default = "default_limit")]
    pub limit: u32,
}

/// One `appview_posts` row as both handlers read it: uri, cid, author_did,
/// author_handle, text, created_at, embeds, labels.
type PostRow = (String, String, String, Option<String>, Option<String>, Option<chrono::DateTime<chrono::Utc>>, Option<Value>, Option<Value>);

/// Shared row reader for both handlers.
async fn fetch_rows(db: &DbPool, sql: &str, arg: &str, limit: i64) -> Result<Vec<PostRow>, AppError> {
    sqlx::query_as::<_, PostRow>(sql)
        .bind(arg)
        .bind(limit)
        .fetch_all(db)
        .await
        .map_err(|e| AppError::Internal(format!("AppView query failed: {}", e)))
}

/// Public-surface gate for the unauthenticated XRPC mirrors (issues #8/#101):
/// with no viewer there is no preference to read, so the default applies —
/// Exclude, the same answer `/api/feed` gives without a session. Uses the
/// shared `api::feed::filter` predicates (stored labels, text markers, tag
/// index) plus the owner's Amazon-spam rule; no second filtering convention.
pub(crate) async fn retain_public_posts(db: &DbPool, rows: Vec<PostRow>) -> Vec<PostRow> {
    let uris: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
    let tagged = crate::api::feed::filter::nsfw_tag_index_uris(db, &uris).await;
    rows.into_iter()
        .filter(|r| {
            let text = r.4.as_deref().unwrap_or("");
            let labels: Vec<String> = r.7
                .as_ref()
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            !crate::api::feed::filter::is_amazon_spam_raw(text, r.6.as_ref())
                && !tagged.contains(&r.0)
                && !crate::api::feed::filter::is_nsfw_content(text, &labels)
        })
        .collect()
}
/// GET /xrpc/app.bsky.feed.searchPosts — search local AppView index.
pub async fn search_posts(
    State(state): State<AppState>,
    Query(q): Query<SearchPostsQuery>,
) -> Result<Json<Value>, AppError> {
    let limit = q.limit.min(100) as i64;
    let pattern = format!("%{}%", q.q.replace('%', "\\%").replace('_', "\\_"));
    
    let rows = fetch_rows(
        &state.db,
        "SELECT uri, cid, author_did, author_handle, text, created_at, embeds, labels \
         FROM appview_posts \
         WHERE text ILIKE $1 AND text IS NOT NULL AND text != '' \
         ORDER BY created_at DESC NULLS LAST \
         LIMIT $2",
        &pattern,
        limit,
    )
    .await?;
    let rows = retain_public_posts(&state.db, rows).await;
    let posts: Vec<Value> = rows.iter().map(|(uri, cid, did, handle, text, created, _, _)| {
        json!({
            "uri": uri,
            "cid": cid,
            "author": {
                "did": did,
                "handle": handle,
            },
            "record": {
                "text": text,
                "createdAt": created.map(|c| c.to_rfc3339()),
            },
        })
    }).collect();
    
    Ok(Json(json!({ "posts": posts })))
}

/// GET /xrpc/app.bsky.feed.getAuthorFeed — fetch posts by author from local index.
pub async fn get_author_feed(
    State(state): State<AppState>,
    Query(q): Query<AuthorFeedQuery>,
) -> Result<Json<Value>, AppError> {
    let limit = q.limit.min(100) as i64;
    
    let rows = fetch_rows(
        &state.db,
        "SELECT uri, cid, author_did, author_handle, text, created_at, embeds, labels \
         FROM appview_posts \
         WHERE author_did = $1 OR author_handle = $1 \
         ORDER BY created_at DESC NULLS LAST \
         LIMIT $2",
        &q.actor,
        limit,
    )
    .await?;
    let rows = retain_public_posts(&state.db, rows).await;
    let feed: Vec<Value> = rows.iter().map(|(uri, cid, did, handle, text, created, _, _)| {
        json!({
            "post": {
                "uri": uri,
                "cid": cid,
                "author": {
                    "did": did,
                    "handle": handle,
                },
                "record": {
                    "text": text,
                    "createdAt": created.map(|c| c.to_rfc3339()),
                },
            }
        })
    }).collect();
    
    Ok(Json(json!({ "feed": feed })))
}

/// Get routes for AppView endpoints.
pub fn routes() -> axum::Router<AppState> {
    axum::Router::new()
        .route("/xrpc/app.bsky.feed.searchPosts", axum::routing::get(search_posts))
        .route("/xrpc/app.bsky.feed.getAuthorFeed", axum::routing::get(get_author_feed))
}