//! PDS→AP bridge — when a PDS record is created/updated/deleted,
//! also enqueue ActivityPub delivery to the user's AP followers.

use crate::activitypub::activities;
use crate::db;
use chrono::Utc;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

/// Bridge a PDS record write to AP delivery.
/// Called after firehose emit in createRecord/putRecord/deleteRecord.
pub async fn bridge_create(
    pool: &PgPool,
    did: &str,
    collection: &str,
    rkey: &str,
    record: &Value,
) -> Result<(), String> {
    // Only bridge AP-federatable types
    if collection != "app.bsky.feed.post" {
        return Ok(());
    }

    // Extract handle from DID (did:web:handle.domain → handle)
    let handle = did
        .strip_prefix("did:web:")
        .and_then(|rest| rest.split('.').next())
        .unwrap_or("unknown");

    // Find the Bytescape user by handle (PDS account handle = BS username)
    let user = sqlx::query_as::<_, (Uuid,)>(
        "SELECT id FROM users WHERE username = $1",
    )
    .bind(handle)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("DB error finding user: {e}"))?;

    let (user_id,) = match user {
        Some(u) => u,
        None => return Ok(()), // No matching user — skip AP delivery
    };

    // Build AP Note from PDS record
    let domain = crate::activitypub::actor::ap_domain();
    let actor_url = format!("https://{}/@{}", domain, handle);
    let text = record.get("text").and_then(|v| v.as_str()).unwrap_or("");
    let object_id = format!("at://{}/{}/{}", did, collection, rkey);

    let note = serde_json::json!({
        "id": format!("{}/objects/{}", actor_url, rkey),
        "type": "Note",
        "attributedTo": actor_url,
        "content": text,
        "published": Utc::now().to_rfc3339(),
        "to": ["https://www.w3.org/ns/activitystreams#Public"],
    });

    let create_activity = serde_json::json!({
        "id": format!("{}/activities/{}", actor_url, rkey),
        "type": "Create",
        "actor": actor_url,
        "object": note,
        "to": ["https://www.w3.org/ns/activitystreams#Public"],
        "published": Utc::now().to_rfc3339(),
    });

    // Enqueue to all AP follower inboxes
    let inboxes = db::followers::FollowerRow::inboxes_for_user(pool, user_id)
        .await
        .map_err(|e| format!("Failed to fetch follower inboxes: {e}"))?;

    let inbox_count = inboxes.len();
    for inbox_url in inboxes {
        let _ = db::delivery::DeliveryRow::enqueue(
            pool,
            user_id,
            &create_activity,
            &inbox_url,
        )
        .await;
    }

    tracing::info!("PDS→AP bridge: enqueued Create for {} to {} AP followers", did, inbox_count);

    Ok(())
}

/// Bridge a PDS record deletion to AP delivery.
pub async fn bridge_delete(
    pool: &PgPool,
    did: &str,
    collection: &str,
    rkey: &str,
) -> Result<(), String> {
    if collection != "app.bsky.feed.post" {
        return Ok(());
    }

    let handle = did
        .strip_prefix("did:web:")
        .and_then(|rest| rest.split('.').next())
        .unwrap_or("unknown");

    let user = sqlx::query_as::<_, (Uuid,)>(
        "SELECT id FROM users WHERE username = $1",
    )
    .bind(handle)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("DB error: {e}"))?;

    let (user_id,) = match user {
        Some(u) => u,
        None => return Ok(()),
    };

    let domain = crate::activitypub::actor::ap_domain();
    let actor_url = format!("https://{}/@{}", domain, handle);
    let object_id = format!("{}/objects/{}", actor_url, rkey);

    let delete_activity = serde_json::json!({
        "id": format!("{}/activities/delete-{}", actor_url, rkey),
        "type": "Delete",
        "actor": actor_url,
        "object": {
            "id": object_id,
            "type": "Tombstone",
        },
        "to": ["https://www.w3.org/ns/activitystreams#Public"],
    });

    let inboxes = db::followers::FollowerRow::inboxes_for_user(pool, user_id)
        .await
        .map_err(|e| format!("Failed to fetch inboxes: {e}"))?;

    let inbox_count = inboxes.len();
    for inbox_url in inboxes {
        let _ = db::delivery::DeliveryRow::enqueue(
            pool,
            user_id,
            &delete_activity,
            &inbox_url,
        )
        .await;
    }

    tracing::info!("PDS→AP bridge: enqueued Delete for {} to {} AP followers", did, inbox_count);

    Ok(())
}