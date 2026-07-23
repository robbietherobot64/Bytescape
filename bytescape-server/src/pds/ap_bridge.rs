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
    domain: &str,
) -> Result<(), String> {
    // Only bridge AP-federatable types
    if collection != "app.bsky.feed.post" {
        return Ok(());
    }

    // Extract handle from DID: everything between "did:web:" and ".{domain}"
    // Correctly handles dotted usernames like john.doe
    let handle = did
        .strip_prefix("did:web:")
        .and_then(|rest| {
            let suffix = format!(".{}", domain);
            rest.strip_suffix(&suffix)
        })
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
    let actor_url = format!("https://{}/@{}", domain, handle);
    let text = record.as_str()
        .or_else(|| record.get("text").and_then(|v| v.as_str()))
        .unwrap_or("");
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
        "@context": ["https://www.w3.org/ns/activitystreams"],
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
        if let Err(e) = db::delivery::DeliveryRow::enqueue(
            pool,
            user_id,
            &create_activity,
            &inbox_url,
        )
        .await {
            tracing::warn!("PDS→AP bridge: failed to enqueue Create for {} to {}: {}", did, inbox_url, e);
        }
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
    domain: &str,
) -> Result<(), String> {
    if collection != "app.bsky.feed.post" {
        return Ok(());
    }

    // Extract handle from DID: everything between "did:web:" and ".{domain}"
    let handle = did
        .strip_prefix("did:web:")
        .and_then(|rest| {
            let suffix = format!(".{}", domain);
            rest.strip_suffix(&suffix)
        })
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

    let actor_url = format!("https://{}/@{}", domain, handle);
    let object_id = format!("{}/objects/{}", actor_url, rkey);

    let delete_activity = serde_json::json!({
        "@context": ["https://www.w3.org/ns/activitystreams"],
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
        if let Err(e) = db::delivery::DeliveryRow::enqueue(
            pool,
            user_id,
            &delete_activity,
            &inbox_url,
        )
        .await {
            tracing::warn!("PDS→AP bridge: failed to enqueue Delete for {} to {}: {}", did, inbox_url, e);
        }
    }

    tracing::info!("PDS→AP bridge: enqueued Delete for {} to {} AP followers", did, inbox_count);

    Ok(())
}

/// AP→PDS bridge: when an AP Create(Note) arrives in the inbox,
/// create a PDS record so the post appears in the firehose + derived index.
pub async fn bridge_inbound_create(
    pool: &sqlx::PgPool,
    domain: &str,
    user: &db::users::UserRow,
    note: &Value,
) -> Result<(), String> {
    use crate::pds::account::PdsAccount;
    use crate::pds::storage::SqlxPostgresStorage;
    use rsky_repo::repo::Repo;
    use rsky_repo::types::{RecordCreateOrUpdateOp, RecordWriteEnum, RecordWriteOp, WriteOpAction, Lex};
    use rsky_repo::storage::Ipld;
    use std::collections::BTreeMap;
    use std::str::FromStr;
    use std::sync::Arc;
    use tokio::sync::RwLock;

    // The PDS record is created under the LOCAL user's DID (the inbox owner),
    // not the remote actor's DID — this is because the post is being stored
    // in the local user's repo as an imported/federated post.
    let did = format!("did:web:{}.{}", user.username, domain);

    // Load the local user's PDS account (for signing key)
    // Auto-create if it doesn't exist (AP users get PDS accounts on first inbound activity)
    let account = match PdsAccount::load(pool, &did).await {
        Ok(Some(a)) => a,
        Ok(None) => {
            // Create PDS account for this user
            PdsAccount::create(pool, &user.username, domain)
                .await
                .map_err(|e| format!("Failed to create PDS account for {}: {}", did, e))?
        }
        Err(e) => return Err(format!("Failed to load PDS account for {}: {}", did, e)),
    };

    // Build the PDS record from the AP Note
    let content = note.get("content").and_then(|v| v.as_str()).unwrap_or("");
    let object_id = note.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let published = note.get("published").and_then(|v| v.as_str()).unwrap_or("");

    // Check for inReplyTo (conversation threading)
    let in_reply_to = note.get("inReplyTo").and_then(|v| v.as_str());

    let mut record_map = BTreeMap::new();
    record_map.insert("$type".to_string(), Lex::Ipld(Ipld::String("app.bsky.feed.post".to_string())));
    record_map.insert("text".to_string(), Lex::Ipld(Ipld::String(content.to_string())));
    record_map.insert("createdAt".to_string(), Lex::Ipld(Ipld::String(published.to_string())));

    // If this is a reply, add reply metadata
    if let Some(reply_to) = in_reply_to {
        record_map.insert("reply".to_string(), Lex::Ipld(Ipld::Map(vec![
            ("root".to_string(), Ipld::String(reply_to.to_string())),
            ("parent".to_string(), Ipld::String(reply_to.to_string())),
        ].into_iter().collect())));

        // Try to find the parent record in our derived index
        // The reply_to URL might be an AP object URL or an at:// URI
        if let Ok(parent_rows) = sqlx::query_as::<_, (String, String)>(
            "SELECT collection, rkey FROM pds_indexed_records WHERE did = $1 AND (value_json::text LIKE $2 OR value_json::text LIKE $3)",
        )
        .bind(&did)
        .bind(format!("%{}%", reply_to))
        .bind(format!("%{}%", reply_to.replace("/", "%2F")))
        .fetch_all(pool)
        .await
        {
            if let Some((col, rkey)) = parent_rows.first() {
                record_map.insert("reply".to_string(), Lex::Ipld(Ipld::Map(vec![
                    ("root".to_string(), Ipld::Map(vec![
                        ("uri".to_string(), Ipld::String(format!("at://{}/{}/{}", did, col, rkey))),
                    ].into_iter().collect())),
                    ("parent".to_string(), Ipld::Map(vec![
                        ("uri".to_string(), Ipld::String(format!("at://{}/{}/{}", did, col, rkey))),
                    ].into_iter().collect())),
                ].into_iter().collect())));
            }
        }
    }

    // Generate a rkey for the federated post
    use rsky_common::tid::Ticker;
    let rkey = Ticker::new().next(None).0;

    // Write to PDS repo
    let storage = Arc::new(RwLock::new(SqlxPostgresStorage::new(pool.clone(), did.clone())));
    let mut repo = match Repo::load(storage.clone(), None).await {
        Ok(r) => r,
        Err(_) => {
            Repo::create(storage.clone(), did.clone(), &account.keypair, None)
                .await
                .map_err(|e| format!("Repo create failed: {e}"))?
        }
    };

    let write_op = RecordWriteOp::Create(RecordCreateOrUpdateOp {
        action: WriteOpAction::Create,
        collection: "app.bsky.feed.post".to_string(),
        rkey: rkey.clone(),
        record: record_map,
    });

    let commit_data = repo
        .format_commit(RecordWriteEnum::Single(write_op.clone()), &account.keypair)
        .await
        .map_err(|e| format!("format_commit failed: {e}"))?;

    repo.apply_commit(commit_data.clone())
        .await
        .map_err(|e| format!("apply_commit failed: {e}"))?;

    // Emit firehose event for the inbound AP post
    let record_cid = commit_data.new_blocks.map.keys().last().cloned();
    let ops = vec![(
        rsky_repo::types::CommitAction::Create,
        format!("app.bsky.feed.post/{}", rkey),
        record_cid.and_then(|s| lexicon_cid::Cid::try_from(s.as_str()).ok()),
    )];
    let _ = crate::pds::firehose_emit::emit_commit(pool, &did, &commit_data, ops).await;

    tracing::info!("AP→PDS bridge: created PDS record for inbound AP post {} → at://{}/app.bsky.feed.post/{}", object_id, did, rkey);

    Ok(())
}