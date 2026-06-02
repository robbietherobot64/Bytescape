//! ActivityPub Outbox — GET /@{username}/outbox
//!
//! Returns paginated activities published by the user. Reads from the `posts`
//! table and wraps each post in a `Create(Note)` activity.

use axum::{extract::{Path, Query, State}, Json};
use serde::Deserialize;
use serde_json::json;
use crate::error::*;
use crate::AppState;
use crate::activitypub;
use crate::db;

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
) -> Result<Json<serde_json::Value>, AppError> {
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
            let note = activitypub::activities::NoteContent {
                id: p.id.to_string(),
                content: p.content.to_string(),
                original_timestamp: p.original_ts.timestamp(),
            };
            let ap_obj = activitypub::activities::note_content_to_ap_object(&note, &actor_url);
            let activity = activitypub::activities::create_note(&actor_url, &ap_obj);
            serde_json::to_value(activity).unwrap_or_default()
        }).collect();

        let mut collection = json!({
            "@context": activitypub::types::ap_context(),
            "id": outbox_url,
            "type": "OrderedCollection",
            "totalItems": total,
            "first": format!("{}?page=1&limit={}", outbox_url, limit),
        });

        if !ordered_items.is_empty() {
            collection["orderedItems"] = serde_json::Value::Array(ordered_items);
        }

        Ok(Json(collection))
    } else {
        // Subsequent pages: return ordered collection page
        let ordered_items: Vec<serde_json::Value> = posts.into_iter().map(|p| {
            let note = activitypub::activities::NoteContent {
                id: p.id.to_string(),
                content: p.content.to_string(),
                original_timestamp: p.original_ts.timestamp(),
            };
            let ap_obj = activitypub::activities::note_content_to_ap_object(&note, &actor_url);
            let activity = activitypub::activities::create_note(&actor_url, &ap_obj);
            serde_json::to_value(activity).unwrap_or_default()
        }).collect();

        let mut page_json = json!({
            "@context": activitypub::types::ap_context(),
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

        Ok(Json(page_json))
    }
}
