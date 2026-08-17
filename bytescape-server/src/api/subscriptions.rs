//! Subscription endpoints (v2 frontend `subscriptionApi`).
//!
//! Reuses the `feed_sources` table (FR-10) and maps each row to the
//! frontend's `Subscription` shape. There is no `enabled` / `icon` /
//! `category` column; subscriptions are implicitly enabled and the display
//! metadata is derived from `source_type`.

#![allow(dead_code)]

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::Json;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::api::profile::viewer_id_from_headers;
use crate::db::feed_sources::FeedSourceRow;
use crate::error::{AppError, AppResult};
use crate::AppState;

/// The v2 frontend `Subscription` contract.
#[derive(Debug, Serialize)]
pub struct Subscription {
    pub id: String,
    pub source: String,
    pub source_id: String,
    pub label: String,
    pub icon: Option<String>,
    pub category: String,
    pub enabled: bool,
}

/// Default icon for a source type, mirroring the sidebar categories.
fn default_icon(source_type: &str) -> Option<String> {
    match source_type {
        "feed" => Some("📡".to_string()),
        "hashtag" => Some("#️⃣".to_string()),
        "subscription" => Some("🔗".to_string()),
        _ => None,
    }
}

/// Map a `feed_sources` row to the frontend `Subscription` shape.
/// `enabled` is always true (no column stores it); `category` mirrors the
/// source type and `icon` is derived from it.
fn to_subscription(row: &FeedSourceRow) -> Subscription {
    Subscription {
        id: row.id.to_string(),
        source: row.source_type.clone(),
        source_id: row.target.clone(),
        label: row.label.clone(),
        icon: default_icon(&row.source_type),
        category: row.source_type.clone(),
        enabled: true,
    }
}

/// GET /api/subscriptions
///
/// List the viewer's source subscriptions, mapped to the frontend
/// `Subscription` shape.
pub async fn list_subscriptions(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<Vec<Subscription>>> {
    let user_id = viewer_id_from_headers(&state, &headers)
        .ok_or_else(|| AppError::Auth("Login required".into()))?;
    let rows = FeedSourceRow::list_by_user(&state.db, user_id).await?;
    Ok(Json(rows.iter().map(to_subscription).collect()))
}

/// POST /api/subscriptions
///
/// Create (or idempotently update the label of) a source subscription.
/// `icon` and `category` are accepted for contract parity but not stored;
/// they are derived on read.
#[derive(Debug, Deserialize)]
pub struct CreateSubscriptionRequest {
    pub source: String,
    pub source_id: String,
    pub label: Option<String>,
    pub icon: Option<String>,
    pub category: Option<String>,
}

pub async fn create_subscription(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateSubscriptionRequest>,
) -> AppResult<Json<Subscription>> {
    let user_id = viewer_id_from_headers(&state, &headers)
        .ok_or_else(|| AppError::Auth("Login required".into()))?;

    let source = req.source.trim().to_string();
    let source_id = req.source_id.trim().trim_start_matches('#').to_string();
    if source.is_empty() {
        return Err(AppError::BadRequest("Subscription source is empty".into()));
    }
    if !matches!(source.as_str(), "feed" | "hashtag" | "subscription") {
        return Err(AppError::BadRequest(format!(
            "Unknown subscription source: {}",
            source
        )));
    }
    if source_id.is_empty() {
        return Err(AppError::BadRequest("Subscription source_id is empty".into()));
    }
    let label = req
        .label
        .filter(|l| !l.trim().is_empty())
        .unwrap_or_else(|| source_id.clone());

    let row =
        FeedSourceRow::upsert(&state.db, user_id, &source, &source_id, &label).await?;
    Ok(Json(to_subscription(&row)))
}

/// PATCH /api/subscriptions/{id}
///
/// Toggle a subscription's enabled state. All `feed_sources` rows are
/// implicitly enabled (no column stores this), so the request records the
/// intent but the stored row is unchanged; the current subscription is
/// returned so the frontend contract resolves.
#[derive(Debug, Deserialize)]
pub struct ToggleSubscriptionRequest {
    pub enabled: bool,
}

pub async fn toggle_subscription(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<ToggleSubscriptionRequest>,
) -> AppResult<Json<Subscription>> {
    let user_id = viewer_id_from_headers(&state, &headers)
        .ok_or_else(|| AppError::Auth("Login required".into()))?;

    let Some(row) = FeedSourceRow::find_by_id(&state.db, id).await? else {
        return Err(AppError::NotFound("Subscription not found".into()));
    };
    if row.user_id != user_id {
        return Err(AppError::NotFound("Subscription not found".into()));
    }
    // Disabling subscriptions is not currently supported; reject the
    // request rather than silently ignoring the flag.
    if !req.enabled {
        return Err(AppError::BadRequest(
            "Disabling subscriptions is not supported".into(),
        ));
    }
    Ok(Json(to_subscription(&row)))
}

/// DELETE /api/subscriptions/{id}
///
/// Remove a source subscription owned by the viewer. Returns 404 if the
/// subscription does not exist or is not owned by the viewer.
pub async fn delete_subscription(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let user_id = viewer_id_from_headers(&state, &headers)
        .ok_or_else(|| AppError::Auth("Login required".into()))?;

    let deleted = FeedSourceRow::delete_by_id(&state.db, user_id, id).await?;
    if !deleted {
        return Err(AppError::NotFound("Subscription not found".into()));
    }
    Ok(Json(serde_json::json!({ "deleted": true })))
}
