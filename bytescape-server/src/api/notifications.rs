use axum::{
    extract::{Path, State},
    http::HeaderMap,
    Json,
};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{AppState, error::AppError, db::notifications::NotificationRow};
use crate::auth;

fn extract_user_id(headers: &axum::http::HeaderMap, secret: &str) -> Result<uuid::Uuid, AppError> {
    let auth_header = headers
        .get("Authorization")
        .and_then(|h| h.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("Missing or invalid Authorization header".into()))?;
    let claims = auth::validate_token(auth_header, secret)?;
    uuid::Uuid::parse_str(&claims.sub).map_err(|_| AppError::Auth("Invalid user ID in token".into()))
}

pub fn routes() -> axum::Router<AppState> {
    axum::Router::new()
        .route("/api/notifications", axum::routing::get(list_notifications))
        .route("/api/notifications/unread-count", axum::routing::get(unread_count))
        .route("/api/notifications/{id}/read", axum::routing::post(mark_read))
        .route("/api/notifications/read-all", axum::routing::post(mark_all_read))
}

async fn list_notifications(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let notifications = NotificationRow::find_by_user(&state.db, user_id, 20).await?;
    Ok(Json(json!({ "notifications": notifications })))
}

async fn unread_count(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let count = NotificationRow::find_unread_count(&state.db, user_id).await?;
    Ok(Json(json!({ "count": count })))
}

async fn mark_read(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    NotificationRow::mark_read(&state.db, id, user_id).await?;
    Ok(Json(json!({ "status": "read" })))
}

async fn mark_all_read(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    NotificationRow::mark_all_read(&state.db, user_id).await?;
    Ok(Json(json!({ "status": "all_read" })))
}