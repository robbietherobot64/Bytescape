//! RSS subscription endpoints (v2 frontend `rssApi`).
//!
//! Reuses the `feed_sources` table with `source_type = 'rss'` to persist RSS
//! feed subscriptions. The RSS URL is stored in the `target` column; the
//! label defaults to the URL when not provided by the caller.

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::Json;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::api::profile::viewer_id_from_headers;
use crate::db::feed_sources::FeedSourceRow;
use crate::error::{AppError, AppResult};
use crate::AppState;

/// The v2 frontend `RssSubscription` contract.
#[derive(Debug, Serialize)]
pub struct RssSubscription {
    pub id: String,
    pub source: String,
    pub source_id: String,
    pub label: String,
    pub icon: Option<String>,
    pub category: String,
    pub enabled: bool,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_fetched_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fetch_error: Option<String>,
}

/// Map a `feed_sources` row (source_type = 'rss') to the frontend
/// `RssSubscription` shape. `enabled` is always true; `last_fetched_at` and
/// `fetch_error` are not stored in the DB and default to `None`.
fn to_rss_subscription(row: &FeedSourceRow) -> RssSubscription {
    RssSubscription {
        id: row.id.to_string(),
        source: row.source_type.clone(),
        source_id: row.target.clone(),
        label: row.label.clone(),
        icon: Some("📡".to_string()),
        category: "rss".to_string(),
        enabled: true,
        url: row.target.clone(),
        last_fetched_at: None,
        fetch_error: None,
    }
}

/// GET /api/rss/subscriptions
///
/// List the viewer's RSS subscriptions, mapped to the frontend
/// `RssSubscription` shape.
pub async fn list_rss(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<Vec<RssSubscription>>> {
    let user_id = viewer_id_from_headers(&state, &headers)
        .ok_or_else(|| AppError::Auth("Login required".into()))?;

    let all = FeedSourceRow::list_by_user(&state.db, user_id).await?;
    let rss: Vec<RssSubscription> = all
        .iter()
        .filter(|r| r.source_type == "rss")
        .map(to_rss_subscription)
        .collect();

    Ok(Json(rss))
}

/// POST /api/rss/subscriptions
///
/// Create (or idempotently update the label of) an RSS subscription.
/// The `url` field is the RSS feed URL, stored in the `target` column.
#[derive(Debug, Deserialize)]
pub struct CreateRssRequest {
    pub url: String,
    pub label: Option<String>,
}

pub async fn create_rss(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateRssRequest>,
) -> AppResult<Json<RssSubscription>> {
    let user_id = viewer_id_from_headers(&state, &headers)
        .ok_or_else(|| AppError::Auth("Login required".into()))?;

    let url = req.url.trim().to_string();
    if url.is_empty() {
        return Err(AppError::BadRequest("RSS feed URL is empty".into()));
    }

    let label = req
        .label
        .filter(|l| !l.trim().is_empty())
        .unwrap_or_else(|| url.clone());

    let row = FeedSourceRow::upsert(&state.db, user_id, "rss", &url, &label).await?;
    Ok(Json(to_rss_subscription(&row)))
}

/// DELETE /api/rss/subscriptions/{id}
///
/// Remove an RSS subscription owned by the viewer. Returns `{ "deleted": true }`
/// on success, 404 if the subscription doesn't exist or isn't an RSS source.
pub async fn delete_rss(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let user_id = viewer_id_from_headers(&state, &headers)
        .ok_or_else(|| AppError::Auth("Login required".into()))?;

    // Verify the row exists, belongs to this user, and is an RSS source.
    let Some(row) = FeedSourceRow::find_by_id(&state.db, id).await? else {
        return Err(AppError::NotFound("RSS subscription not found".into()));
    };
    if row.user_id != user_id || row.source_type != "rss" {
        return Err(AppError::NotFound("RSS subscription not found".into()));
    }

    let deleted = FeedSourceRow::delete_by_id(&state.db, user_id, id).await?;
    if !deleted {
        return Err(AppError::NotFound("RSS subscription not found".into()));
    }
    Ok(Json(serde_json::json!({ "deleted": true })))
}

/// GET /api/rss/feed
///
/// Returns the combined feed from RSS sources. Delegates to the main feed
/// endpoint with `source_categories=rss`, which restricts the timeline to
/// posts authored by the viewer's RSS source targets (feed_sources rows with
/// `source_type = 'rss'`). RSS targets are feed URLs, so until ingested posts
/// are indexed against them this returns an empty feed rather than the full
/// timeline.
pub async fn rss_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<crate::api::feed::FeedResponse>> {
    let params = crate::api::feed::FeedParams {
        cursor: None,
        limit: 30,
        sort: None,
        mutuals_only: false,
        source_categories: Some("rss".to_string()),
        sources: None,
    };
    crate::api::feed::get_feed(State(state), headers, axum::extract::Query(params)).await
}
