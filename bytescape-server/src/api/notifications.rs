//! Notifications API (FR-25 — BYTES-60).
//!
//! Serves the in-app notification feed: list (filterable by type), unread
//! badge count, read/unread tracking, and real-time delivery over SSE.
//!
//! Notifications are app-DB records (`notifications` table) generated at the
//! engagement write points (likes/reposts/replies/mentions in `api::feed`,
//! follows in `api::profile`, wall posts and visitor comments in
//! `api::profile`) and — for self-notifications — suppressed by the insert
//! helper. FR-26 mutes suppress notifications at insert time.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::sse::{Event, KeepAlive, Sse};
use serde::{Deserialize, Serialize};
use tokio_stream::StreamExt;
use uuid::Uuid;

use crate::AppState;
use crate::db::notifications::NotificationRow;
use crate::error::{AppError, AppResult};

// ── Response shape ─────────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct NotificationEntry {
    pub id: String,
    /// `like` | `repost` | `follow` | `reply` | `mention` | `profile_comment`
    pub r#type: String,
    pub actor_did: String,
    pub actor_handle: String,
    pub actor_display_name: Option<String>,
    pub actor_avatar_url: Option<String>,
    pub subject_uri: Option<String>,
    pub subject_text: Option<String>,
    pub read: bool,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct NotificationListResponse {
    pub notifications: Vec<NotificationEntry>,
    pub cursor: Option<String>,
}

// ── Auth helper ────────────────────────────────────────────────────

/// Resolve the authenticated viewer's AT DID from the Bearer token.
async fn viewer_did(state: &AppState, headers: &HeaderMap) -> AppResult<String> {
    let user_id = crate::api::profile::viewer_id_from_headers(state, headers)
        .ok_or_else(|| AppError::Auth("Not authenticated".into()))?;
    let did: Option<String> = sqlx::query_scalar("SELECT did FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(&state.db)
        .await?;
    did.filter(|d| !d.is_empty())
        .ok_or_else(|| AppError::Auth("Account has no AT DID".into()))
}

/// Resolve an actor DID to (handle, display_name, avatar_url). Bytescape
/// users come from `users`; network DIDs fall back to the AppView index.
async fn actor_profile(
    state: &AppState,
    actor_did: &str,
) -> (String, Option<String>, Option<String>) {
    if let Some(row) = sqlx::query_as::<_, (String, Option<String>, Option<String>)>(
        "SELECT username, display_name, avatar_url FROM users WHERE did = $1",
    )
    .bind(actor_did)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten()
    {
        return row;
    }
    sqlx::query_as::<_, (String, Option<String>, Option<String>)>(
        "SELECT dh.handle, pr.display_name, pr.avatar_url
         FROM appview_did_handle dh
         LEFT JOIN appview_profiles pr ON pr.did = dh.did
         WHERE dh.did = $1",
    )
    .bind(actor_did)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten()
    .unwrap_or_else(|| (actor_did.to_string(), None, None))
}

async fn row_to_entry(state: &AppState, row: NotificationRow) -> NotificationEntry {
    let (actor_handle, actor_display_name, actor_avatar_url) =
        actor_profile(state, &row.actor_did).await;
    NotificationEntry {
        id: row.id.to_string(),
        r#type: row.r#type,
        actor_did: row.actor_did,
        actor_handle,
        actor_display_name,
        actor_avatar_url,
        subject_uri: row.subject_uri,
        subject_text: row.subject_text,
        read: row.read,
        created_at: row.created_at.to_rfc3339(),
    }
}

// ── Shared insert helper (FR-25 generation + SSE broadcast) ────────
//
// Every notification write point calls this: it inserts via the mute-aware
// db helper and, on success, broadcasts a compact event so connected SSE
// clients (the NotificationBell) can refresh the badge/feed instantly.

pub async fn insert_notification(
    state: &AppState,
    user_did: &str,
    ntype: &str,
    actor_did: &str,
    subject_uri: Option<&str>,
    subject_text: Option<&str>,
) {
    let Ok(Some(row)) = NotificationRow::insert(
        &state.db,
        user_did,
        ntype,
        actor_did,
        subject_uri,
        subject_text,
    )
    .await
    else {
        return;
    };
    let _ = state.notif_tx.send(serde_json::json!({
        "user_did": user_did,
        "id": row.id,
        "type": ntype,
        "actor_did": actor_did,
        "created_at": row.created_at,
    }));
}

// ── Notification type constants (FR-25) ─────────────────────────────

/// Follow notification type.
pub const NT_FOLLOW: &str = "follow";
/// Like notification type.
pub const NT_LIKE: &str = "like";
/// Repost notification type.
pub const NT_REPOST: &str = "repost";
/// Reply notification type.
pub const NT_REPLY: &str = "reply";
/// Mention notification type.
pub const NT_MENTION: &str = "mention";
/// Comment notification type.
pub const NT_COMMENT: &str = "comment";
/// Event RSVP notification type (FR-17 / OQ-7): the event author is
/// notified when someone RSVPs to their event.
pub const NT_EVENT_RSVP: &str = "event_rsvp";
/// Event comment notification type (FR-17 / OQ-7): the event author is
/// notified when someone comments on their event.
pub const NT_EVENT_COMMENT: &str = "event_comment";
/// Group chat message notification type (FR-20 / BYTES-63): space members
/// are notified when a new room message arrives (sender excluded).
pub const NT_CHAT_MESSAGE: &str = "chat_message";

/// Convenience alias used by social_graph and other modules.
pub async fn create_and_publish(
    state: &AppState,
    user_did: &str,
    ntype: &str,
    actor_did: &str,
    subject_uri: Option<&str>,
    subject_text: Option<&str>,
) {
    insert_notification(state, user_did, ntype, actor_did, subject_uri, subject_text).await;
}

// ── GET /api/notifications ─────────────────────────────────────────
//
// Notification feed (FR-25), newest first. `type` narrows to one kind;
// `cursor` (ISO timestamp) keyset-paginates. Auth required.

#[derive(Debug, Deserialize)]
pub struct ListParams {
    pub r#type: Option<String>,
    pub cursor: Option<String>,
    #[serde(default = "default_limit")]
    pub limit: i64,
}

fn default_limit() -> i64 {
    30
}

pub async fn list_notifications(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<ListParams>,
) -> AppResult<Json<NotificationListResponse>> {
    let did = viewer_did(&state, &headers).await?;

    // Whitelist the notification types (never trust input into SQL).
    let ntype = params.r#type.as_deref().filter(|t| {
        matches!(
            *t,
            "like" | "repost" | "follow" | "reply" | "mention" | "profile_comment"
                | "event_rsvp" | "event_comment" | "chat_message"
        )
    });

    let cursor: Option<chrono::DateTime<chrono::Utc>> = match &params.cursor {
        Some(c) if !c.is_empty() => Some(
            chrono::DateTime::parse_from_rfc3339(c)
                .map_err(|_| {
                    AppError::BadRequest("invalid cursor (expected ISO timestamp)".into())
                })?
                .with_timezone(&chrono::Utc),
        ),
        _ => None,
    };

    let rows = NotificationRow::list_for_user(&state.db, &did, ntype, params.limit, cursor).await?;
    let limit = params.limit.clamp(1, 100) as usize;
    let has_more = rows.len() > limit;

    let mut notifications = Vec::with_capacity(rows.len().min(limit));
    for row in rows.into_iter().take(limit) {
        notifications.push(row_to_entry(&state, row).await);
    }

    let next_cursor = if has_more {
        notifications.last().map(|n| n.created_at.clone())
    } else {
        None
    };

    Ok(Json(NotificationListResponse {
        notifications,
        cursor: next_cursor,
    }))
}

// ── GET /api/notifications/unread-count ────────────────────────────

pub async fn unread_count(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<serde_json::Value>> {
    let did = viewer_did(&state, &headers).await?;
    let count = NotificationRow::unread_count(&state.db, &did).await?;
    Ok(Json(serde_json::json!({ "unread": count })))
}

// ── POST /api/notifications/{id}/read ──────────────────────────────
//
// Mark one notification read. The notification must belong to the viewer.

pub async fn mark_read(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> AppResult<Json<serde_json::Value>> {
    let did = viewer_did(&state, &headers).await?;
    let id = Uuid::parse_str(&id).map_err(|_| AppError::BadRequest("invalid id".into()))?;
    let updated =
        sqlx::query("UPDATE notifications SET read = TRUE WHERE id = $1 AND user_did = $2")
            .bind(id)
            .bind(&did)
            .execute(&state.db)
            .await?;
    if updated.rows_affected() == 0 {
        return Err(AppError::NotFound("Notification not found".into()));
    }
    Ok(Json(serde_json::json!({ "ok": true })))
}

// ── POST /api/notifications/read-all ───────────────────────────────

pub async fn mark_all_read(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<serde_json::Value>> {
    let did = viewer_did(&state, &headers).await?;
    NotificationRow::mark_all_read(&state.db, &did).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

// ── GET /api/notifications/stream ──────────────────────────────────
//
// Real-time delivery (FR-25): SSE stream of `notification` events for the
// viewer. EventSource cannot set headers, so auth is a `?token=` query
// param validated against the access-token secret (same pattern as the
// import progress stream). Clients refetch GET /api/notifications on event
// receipt; a `ready` event carries the current unread count on connect.

#[derive(Debug, Deserialize)]
pub struct StreamQuery {
    pub token: String,
}

pub async fn stream(
    State(state): State<AppState>,
    Query(params): Query<StreamQuery>,
) -> AppResult<Sse<impl tokio_stream::Stream<Item = Result<Event, std::convert::Infallible>>>> {
    let claims = crate::auth::jwt::validate_access_token(&state.config.jwt_secret, &params.token)
        .map_err(|_| AppError::Auth("invalid or expired token".into()))?;
    let user_id =
        Uuid::parse_str(&claims.sub).map_err(|_| AppError::Auth("invalid token subject".into()))?;
    let did: Option<String> = sqlx::query_scalar("SELECT did FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(&state.db)
        .await?;
    let Some(did) = did else {
        return Err(AppError::Auth("Account has no AT DID".into()));
    };

    let unread = NotificationRow::unread_count(&state.db, &did).await?;
    let ready = Event::default()
        .event("ready")
        .data(serde_json::json!({ "unread": unread }).to_string());

    let rx = state.notif_tx.subscribe();
    let did_clone = did.clone();
    let live = tokio_stream::wrappers::BroadcastStream::new(rx).filter_map(move |item| {
        let Ok(payload) = item else { return None };
        if payload.get("user_did").and_then(|v| v.as_str()) != Some(did_clone.as_str()) {
            return None;
        }
        Some(Ok::<_, std::convert::Infallible>(
            Event::default()
                .event("notification")
                .data(payload.to_string()),
        ))
    });

    let stream = tokio_stream::iter(vec![Ok::<_, std::convert::Infallible>(ready)]).chain(live);
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}
