//! ActivityPub Outbox — GET/POST /@{username}/outbox
//!
//! GET: Returns paginated activities published by the user. Reads from the `posts`
//! table and wraps each post in a `Create(Note)` activity.
//!
//! POST: Client-to-Server (C2S) protocol endpoint. Accepts activities from
//! authenticated clients and enqueues them for delivery.

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;
use crate::error::*;
use crate::AppState;
use crate::activitypub::{activities, types, ap_response::ap_json};
use crate::db;
use uuid::Uuid;

/// Query params for pagination: ?page=1&limit=20
#[derive(Deserialize)]
pub struct OutboxQuery {
    pub page: Option<u64>,
    pub limit: Option<u64>,
}

/// GET /@{username}/outbox
pub async fn get_outbox(
    Path(username): Path<String>,
    Query(params): Query<OutboxQuery>,
    State(state): State<AppState>,
) -> Result<Response, AppError> {
    let user = db::users::UserRow::find_by_username(&state.db, &username)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("User {}", username)))?;

    let page = params.page.unwrap_or(1).max(1);
    let limit = params.limit.unwrap_or(20).min(100);
    let offset = (page - 1) * limit;

    let posts = db::posts::PostRow::public_feed(
        &state.db, user.id, limit as i64, offset as i64, None, None, None,
    ).await?;

    let domain = &state.config.domain;
    let actor_url = format!("https://{}/@{}", domain, username);
    let outbox_url = format!("{}/outbox", actor_url);

    if page == 1 {
        // First page: return collection with items + next cursor
        let total = db::posts::PostRow::public_feed_count(&state.db, user.id, None).await?;
        let ordered_items: Vec<serde_json::Value> = posts.into_iter().map(|p| {
            let note = activities::NoteContent {
                id: p.id.to_string(),
                content: p.content.to_string(),
                original_timestamp: p.original_ts.timestamp(),
                media_urls: vec![],
            };
            let ap_obj = activities::note_content_to_ap_object(&note, &actor_url);
            let activity = activities::create_note(&actor_url, &ap_obj);
            serde_json::to_value(activity).unwrap_or_default()
        }).collect();

        let mut collection = json!({
            "@context": types::ap_context(),
            "id": outbox_url,
            "type": "OrderedCollection",
            "totalItems": total,
            "first": format!("{}?page=1&limit={}", outbox_url, limit),
        });

        if !ordered_items.is_empty() {
            collection["orderedItems"] = serde_json::Value::Array(ordered_items);
        }

        Ok(ap_json(&collection))
    } else {
        // Subsequent pages: return ordered collection page
        let ordered_items: Vec<serde_json::Value> = posts.into_iter().map(|p| {
            let note = activities::NoteContent {
                id: p.id.to_string(),
                content: p.content.to_string(),
                original_timestamp: p.original_ts.timestamp(),
                media_urls: vec![],
            };
            let ap_obj = activities::note_content_to_ap_object(&note, &actor_url);
            let activity = activities::create_note(&actor_url, &ap_obj);
            serde_json::to_value(activity).unwrap_or_default()
        }).collect();

        let mut page_json = json!({
            "@context": types::ap_context(),
            "id": format!("{}?page={}&limit={}", outbox_url, page, limit),
            "type": "OrderedCollectionPage",
            "partOf": outbox_url,
        });

        if !ordered_items.is_empty() {
            page_json["orderedItems"] = serde_json::Value::Array(ordered_items);
            page_json["next"] = serde_json::Value::String(
                format!("{}?page={}&limit={}", outbox_url, page + 1, limit)
            );
        }

        Ok(ap_json(&page_json))
    }
}

// ---------------------------------------------------------------------------
// POST /@{username}/outbox — Client-to-Server (C2S) protocol
// ---------------------------------------------------------------------------

/// POST /@{username}/outbox
///
/// Accepts an ActivityPub activity from an authenticated client (JWT).
/// Validates the activity type, stores it, and enqueues delivery to followers.
pub async fn post_outbox(
    Path(username): Path<String>,
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(activity): Json<serde_json::Value>,
) -> Result<impl IntoResponse, AppError> {
    // Authenticate via JWT
    let auth = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("Missing or invalid Authorization header".into()))?;
    let claims = crate::auth::validate_token(auth, &state.config.jwt_secret)?;
    let user_id = Uuid::parse_str(&claims.sub)
        .map_err(|_| AppError::Auth("Invalid user ID in token".into()))?;

    // Verify the user matches the path
    let user = db::users::UserRow::find_by_id(&state.db, user_id)
        .await?
        .ok_or_else(|| AppError::NotFound("User not found".into()))?;
    if user.username != username {
        return Err(AppError::Auth("Cannot post to another user's outbox".into()));
    }

    // Load the actor row for signed GET requests
    let actor_row = db::actors::ActorRow::find_by_user_id(&state.db, user.id)
        .await
        .ok()
        .flatten();

    // Validate activity has required fields
    let activity_type = activity.get("type")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::BadRequest("Activity missing type field".into()))?;

    let domain = &state.config.domain;
    let actor_url = format!("https://{}/@{}", domain, username);

    match activity_type {
        "Create" => {
            // Extract the Note object from the Create activity
            let object = activity.get("object")
                .ok_or_else(|| AppError::BadRequest("Create activity missing object".into()))?;

            let content = object.get("content")
                .and_then(|v| v.as_str())
                .unwrap_or("");

            // Store as a local post
            let content_json = serde_json::json!({ "text": content });
            let post = db::posts::PostRow::create(
                &state.db,
                user_id,
                "bytescape",
                None,
                None,
                &content_json,
                "short",
                None,
                None,
                None,
                chrono::Utc::now(),
                false,
                None,
                "public",
            ).await?;

            // Build the Create activity with our actor
            let note_content = activities::NoteContent {
                id: post.id.to_string(),
                content: content.to_string(),
                original_timestamp: post.created_at.timestamp(),
                media_urls: vec![],
            };
            let ap_note = activities::note_content_to_ap_object(&note_content, &actor_url);
            let create_activity = activities::create_note(&actor_url, &ap_note);
            let activity_json = serde_json::to_value(&create_activity).unwrap_or_default();

            // Enqueue to all follower inboxes
            if let Ok(inboxes) = db::followers::FollowerRow::inboxes_for_user(&state.db, user_id).await {
                for inbox_url in inboxes {
                    let _ = db::delivery::DeliveryRow::enqueue(&state.db, user_id, &activity_json, &inbox_url).await;
                }
            }

            let location = format!("{}/activities/{}", actor_url, post.id);
            let mut response = StatusCode::CREATED.into_response();
            response.headers_mut().insert(
                axum::http::header::LOCATION,
                location.parse().unwrap(),
            );
            Ok(response)
        }
        "Delete" => {
            let object_id = activity.get("object")
                .and_then(|v| v.as_str())
                .or_else(|| activity.get("object").and_then(|v| v.get("id")).and_then(|v| v.as_str()))
                .ok_or_else(|| AppError::BadRequest("Delete activity missing object".into()))?;

            let delete_activity = activities::delete(&actor_url, object_id);
            let activity_json = serde_json::to_value(&delete_activity).unwrap_or_default();

            if let Ok(inboxes) = db::followers::FollowerRow::inboxes_for_user(&state.db, user_id).await {
                for inbox_url in inboxes {
                    let _ = db::delivery::DeliveryRow::enqueue(&state.db, user_id, &activity_json, &inbox_url).await;
                }
            }

            Ok(StatusCode::ACCEPTED.into_response())
        }
        "Follow" => {
            let object_id = activity.get("object")
                .and_then(|v| v.as_str())
                .ok_or_else(|| AppError::BadRequest("Follow activity missing object".into()))?;

            let follow_activity = activities::follow(&actor_url, object_id);
            let activity_json = serde_json::to_value(&follow_activity).unwrap_or_default();

            // Fetch target's inbox
            if let Ok(inbox_url) = fetch_target_inbox(&state, object_id, &actor_row.ok_or_else(|| AppError::Internal("Actor not found".into()))?).await {
                let _ = db::delivery::DeliveryRow::enqueue(&state.db, user_id, &activity_json, &inbox_url).await;
            }

            // Store the follow locally
            let _ = db::follows::FollowRow::create(&state.db, user_id, object_id, "ap", None).await;

            Ok(StatusCode::ACCEPTED.into_response())
        }
        "Undo" => {
            let object = activity.get("object")
                .ok_or_else(|| AppError::BadRequest("Undo activity missing object".into()))?;

            // Reconstruct the inner activity from the Undo object
            let inner_type = object.get("type")
                .and_then(|v| v.as_str())
                .ok_or_else(|| AppError::BadRequest("Undo object missing type".into()))?;

            match inner_type {
                "Follow" => {
                    let target_id = object.get("object")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| AppError::BadRequest("Undo(Follow) missing object".into()))?;

                    let follow_activity = activities::follow(&actor_url, target_id);
                    let undo_activity = activities::undo(&actor_url, &follow_activity);
                    let activity_json = serde_json::to_value(&undo_activity).unwrap_or_default();

                    if let Ok(inbox_url) = fetch_target_inbox(&state, target_id, &actor_row.ok_or_else(|| AppError::Internal("Actor not found".into()))?).await {
                        let _ = db::delivery::DeliveryRow::enqueue(&state.db, user_id, &activity_json, &inbox_url).await;
                    }

                    // Remove the local follow
                    let _ = db::follows::FollowRow::delete_by_actor(&state.db, user_id, target_id).await;
                }
                _ => {
                    tracing::info!("outbox: unsupported Undo({}) from @{}", inner_type, username);
                }
            }

            Ok(StatusCode::ACCEPTED.into_response())
        }
        "Like" => {
            let object_id = activity.get("object")
                .and_then(|v| v.as_str())
                .ok_or_else(|| AppError::BadRequest("Like activity missing object".into()))?;
            let like_activity = activities::like(&actor_url, object_id);
            let activity_json = serde_json::to_value(&like_activity).unwrap_or_default();
            if let Ok(inbox_url) = fetch_target_inbox(&state, object_id, &actor_row.ok_or_else(|| AppError::Internal("Actor not found".into()))?).await {
                let _ = db::delivery::DeliveryRow::enqueue(&state.db, user_id, &activity_json, &inbox_url).await;
            }
            Ok(StatusCode::ACCEPTED.into_response())
        }
        "Announce" => {
            let object_id = activity.get("object")
                .and_then(|v| v.as_str())
                .ok_or_else(|| AppError::BadRequest("Announce activity missing object".into()))?;
            let followers_url = format!("{}/followers", actor_url);
            let announce_activity = activities::announce(&actor_url, object_id, &followers_url);
            let activity_json = serde_json::to_value(&announce_activity).unwrap_or_default();
            if let Ok(inbox_url) = fetch_target_inbox(&state, object_id, &actor_row.ok_or_else(|| AppError::Internal("Actor not found".into()))?).await {
                let _ = db::delivery::DeliveryRow::enqueue(&state.db, user_id, &activity_json, &inbox_url).await;
            }
            Ok(StatusCode::ACCEPTED.into_response())
        }
        "Update" => {
            tracing::info!("outbox: received {} from @{} (stub)", activity_type, username);
            Ok(StatusCode::ACCEPTED.into_response())
        }
        _ => {
            Err(AppError::BadRequest(format!("Unsupported activity type: {}", activity_type)))
        }
    }
}

/// Fetch a remote actor's inbox URL from their actor document.
/// Fetch a remote actor's inbox URL using a signed GET request.
/// Required for instances with "secure mode" (GoToSocial, authorized-fetch Mastodon).
async fn fetch_target_inbox(state: &AppState, actor_url: &str, actor: &db::actors::ActorRow) -> Result<String, AppError> {
    let http = reqwest::Client::new();
    let resp = crate::activitypub::signatures::signed_get(&http, actor_url, actor).await
        .map_err(|e| AppError::Internal(format!("Failed to fetch remote actor: {}", e)))?;

    let actor_doc: serde_json::Value = resp.json().await
        .map_err(|e| AppError::Internal(format!("Failed to parse remote actor: {}", e)))?;

    actor_doc.get("inbox")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| AppError::Internal("No inbox in remote actor".into()))
}
