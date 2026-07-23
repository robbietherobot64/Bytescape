//! ActivityPub Inbox — POST /@{username}/inbox
//!
//! Receives activities from remote fediverse servers. Each request is:
//! 1. Authenticated via HTTP Signature
//! 2. Parsed into an activity type
//! 3. Routed to the correct handler
//!
//! Supported activity types:
//! - Follow → Auto-accept, store follower in DB
//! - Create(Note) → Store post in recipient's feed
//! - Create(Page) → Store forum post in recipient's feed
//! - Like → Record like (stub: future)
//! - Announce → Record boost (stub: future)
//! - Undo(Follow) → Remove follower
//! - Delete → Remove stored post
//! - Accept/Reject → Record follow response (stub: future)

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use crate::error::*;
use crate::AppState;
use crate::db;
use crate::activitypub::{signatures, activities};
use serde_json::Value;

/// POST /@{username}/inbox
pub async fn receive(
    Path(username): Path<String>,
    State(state): State<AppState>,
    headers: HeaderMap,
    uri: Uri,
    body: String,
) -> Result<StatusCode, AppError> {
    // 1. Verify the user exists
    let user = db::users::UserRow::find_by_username(&state.db, &username)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("User {}", username)))?;

    // 2. Parse the incoming activity
    let activity: Value = serde_json::from_str(&body)
        .map_err(|e| AppError::BadRequest(format!("Invalid activity JSON: {}", e)))?;

    let activity_type = activity.get("type")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::BadRequest("Activity missing type field".into()))?;

    let actor_id = activity.get("actor")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown");

    let _object_id = activity.get("object")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    // 3. Fetch the remote actor's public key for signature verification
    // Load the inbox owner's actor row for signed GET (secure mode support)
    let local_actor = db::actors::ActorRow::find_by_user_id(&state.db, user.id)
        .await
        .ok()
        .flatten();
    let remote_public_key = match local_actor {
        Some(ref actor) => fetch_remote_public_key(actor_id, actor).await.unwrap_or_else(|_| String::new()),
        None => {
            tracing::warn!("inbox: no local actor for {}, cannot sign GET", user.username);
            String::new()
        }
    };

    // Use the actual request URI path for signature verification
    let request_path = uri.path();

    if !remote_public_key.is_empty() {
        // Verify the signature
        verify_inbox_signature(&headers, &body, &remote_public_key, request_path)?;
    } else {
        // Can't verify — accept anyway with a warning
        tracing::warn!("inbox: cannot fetch public key for {}, accepting activity without verification", actor_id);
    }

    // 4. Route the activity by type
    match activity_type {
        "Follow" => handle_follow(&state, &user, actor_id, &activity).await?,
        "Create" => handle_create(&state, &user, &activity).await?,
        "Like" => handle_like(&state, &user, &activity).await?,
        "Announce" => handle_announce(&state, &user, &activity).await?,
        "Undo" => handle_undo(&state, &user, &activity).await?,
        "Delete" => handle_delete(&state, &user, &activity).await?,
        "Accept" | "Reject" | "Update" => {
            // These are handled silently for now
            tracing::info!("inbox: received {} from {}, ignoring", activity_type, actor_id);
        }
        _ => {
            tracing::warn!("inbox: unknown activity type {} from {}", activity_type, actor_id);
        }
    }

    // Always return 202 Accepted per AP spec
    Ok(StatusCode::ACCEPTED)
}

/// Verify the HTTP Signature on the incoming request.
/// Supports both RSA-SHA256 (Mastodon) and Ed25519 signatures.
fn verify_inbox_signature(
    headers: &HeaderMap,
    _body: &str,
    public_key_pem: &str,
    request_path: &str,
) -> Result<(), AppError> {
    let sig_header = headers.get("signature")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| AppError::BadRequest("Missing Signature header".into()))?;

    let params = signatures::parse_signature_header(sig_header)
        .ok_or_else(|| AppError::BadRequest("Invalid Signature header".into()))?;

    let host = headers.get("host")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("bytescape.social");

    let date = headers.get("date")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    let signing_string = signatures::rebuild_signing_string(
        "post",
        request_path,
        host,
        date,
        None,
        &params.headers,
    );

    // Detect algorithm from signature header — try RSA first, then Ed25519
    let is_rsa = sig_header.contains("rsa-sha256");

    let verified = if is_rsa {
        signatures::verify_rsa_signature(&params.signature, &signing_string, public_key_pem)
    } else {
        signatures::verify_ed25519_signature(&params.signature, &signing_string, public_key_pem)
    };

    if !verified {
        return Err(AppError::Auth("HTTP signature verification failed".into()));
    }

    Ok(())
}

/// Fetch a remote actor's public key PEM from their actor document.
/// Uses signed GET (required for instances with secure mode like GoToSocial).
async fn fetch_remote_public_key(actor_url: &str, actor: &db::actors::ActorRow) -> Result<String, AppError> {
    let http = reqwest::Client::new();
    let resp = crate::activitypub::signatures::signed_get(&http, actor_url, actor).await
        .map_err(|e| AppError::Internal(format!("Failed to fetch remote actor: {}", e)))?;

    let actor_doc: Value = resp.json().await
        .map_err(|e| AppError::Internal(format!("Failed to parse remote actor: {}", e)))?;

    let public_key = actor_doc.get("publicKey")
        .ok_or_else(|| AppError::Internal("No publicKey in remote actor".into()))?;

    let pem = public_key.get("publicKeyPem")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Internal("No publicKeyPem in remote actor".into()))?;

    Ok(pem.to_string())
}

/// Handle a Follow activity — auto-accept and store follower.
async fn handle_follow(
    state: &AppState,
    user: &db::users::UserRow,
    actor_id: &str,
    activity: &Value,
) -> Result<(), AppError> {
    // Try to extract inbox from the activity's actor object first,
    // then fall back to fetching the remote actor profile.
    let remote_inbox = activity.get("actor")
        .and_then(|v| v.as_str())
        .and_then(|_| {
            // Some servers include the full actor object in the activity
            None::<String>
        })
        .or_else(|| {
            // Try fetching the actor profile
            None
        });

    let remote_inbox = if remote_inbox.is_some() {
        remote_inbox.unwrap()
    } else {
        // Fetch the remote actor's inbox for the Accept response
        match fetch_remote_inbox(actor_id).await {
            Ok(inbox) => inbox,
            Err(e) => {
                tracing::warn!("inbox: failed to fetch remote inbox for {}: {}", actor_id, e);
                // Construct a reasonable default: replace /users/X with /users/X/inbox
                let constructed = if actor_id.contains("/users/") {
                    let base = actor_id.trim_end_matches('/');
                    // Use http for localhost, https otherwise
                    if base.starts_with("https://localhost") {
                        format!("http://{}/inbox", base.strip_prefix("https://").unwrap_or(base))
                    } else {
                        format!("{}/inbox", base)
                    }
                } else if actor_id.contains("/@") {
                    let base = actor_id.trim_end_matches('/');
                    if base.starts_with("https://localhost") {
                        format!("http://{}/inbox", base.strip_prefix("https://").unwrap_or(base))
                    } else {
                        format!("{}/inbox", base)
                    }
                } else {
                    String::new()
                };
                tracing::info!("inbox: constructed inbox URL: {}", constructed);
                constructed
            }
        }
    };

    // Store the follower
    db::followers::FollowerRow::create(
        &state.db,
        actor_id,
        &remote_inbox,
        user.id,
    ).await?;

    tracing::info!("inbox: {} followed @{}", actor_id, user.username);

    // Build Accept activity wrapping the original Follow
    let domain = &state.config.domain;
    let actor_url = format!("https://{}/@{}", domain, user.username);
    let accept = activities::accept(&actor_url, activity);
    let activity_json = serde_json::to_value(&accept).unwrap_or_default();

    // Enqueue delivery to the remote actor's inbox
    if !remote_inbox.is_empty() {
        match db::delivery::DeliveryRow::enqueue(&state.db, user.id, &activity_json, &remote_inbox).await {
            Ok(_) => tracing::info!("inbox: enqueued Accept for @{} -> {}", user.username, remote_inbox),
            Err(e) => tracing::warn!("inbox: failed to enqueue Accept for @{}: {}", user.username, e),
        }
    } else {
        tracing::warn!("inbox: no inbox URL for {}, cannot send Accept", actor_id);
    }

    Ok(())
}

/// Handle a Create activity — store the post in the recipient's feed.
async fn handle_create(
    state: &AppState,
    user: &db::users::UserRow,
    activity: &Value,
) -> Result<(), AppError> {
    let obj = activity.get("object")
        .ok_or_else(|| AppError::BadRequest("Create activity missing object".into()))?;

    let object_type = obj.get("type").and_then(|v| v.as_str()).unwrap_or("Note");
    let content = obj.get("content").and_then(|v| v.as_str()).unwrap_or("");
    let object_id = obj.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let published = obj.get("published")
        .and_then(|v| v.as_str())
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&chrono::Utc))
        .unwrap_or_else(chrono::Utc::now);

    if object_type == "Event" {
        let name = obj.get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Untitled Event");
        let event_content = obj.get("content").and_then(|v| v.as_str());
        let content_html = event_content;  // same HTML content
        let start_time = obj.get("startTime")
            .and_then(|v| v.as_str())
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.with_timezone(&chrono::Utc));
        let end_time = obj.get("endTime")
            .and_then(|v| v.as_str())
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.with_timezone(&chrono::Utc));
        let location = obj.get("location").cloned();
        let attributed_to = obj.get("attributedTo")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown");
        let picture_url = obj.get("image")
            .and_then(|v| v.get("url").or(Some(v)))
            .and_then(|v| v.as_str())
            .or_else(|| {
                obj.get("attachment")
                    .and_then(|a| a.as_array())
                    .and_then(|arr| {
                        arr.iter().find(|a| {
                            let t = a.get("type").and_then(|t| t.as_str());
                            let mt = a.get("mediaType").and_then(|m| m.as_str());
                            t == Some("Image") || t == Some("Document")
                                || mt.map(|x| x.starts_with("image/")).unwrap_or(false)
                        })
                    })
                    .and_then(|img| img.get("url").and_then(|u| u.as_str()))
            });
        let source_url = obj.get("id")
            .or(obj.get("url"))
            .and_then(|v| v.as_str());

        let normalized_location = match &location {
            Some(loc) => {
                if loc.is_string() {
                    Some(serde_json::json!({ "name": loc }))
                } else if loc.get("name").is_some() {
                    Some(loc.clone())
                } else {
                    None
                }
            }
            None => None,
        };

        if let Some(st) = start_time {
            db::events::EventRow::upsert(
                &state.db,
                object_id,
                attributed_to,
                name,
                event_content,
                content_html,
                st,
                end_time,
                normalized_location,
                source_url,
                picture_url,
                "activitypub",
                user.id,
            ).await?;
        }

        tracing::info!("inbox: stored Event '{}' for @{}", object_id, user.username);
        return Ok(());
    }

    let source = "activitypub";
    let content_type = match object_type {
        "Page" => "article",
        "Article" => "article",
        "Video" => "video",
        "Image" => "image",
        _ => "microblog",
    };

    let content_value = serde_json::json!({
        "text": content,
        "type": object_type,
    });

    // Store the post
    db::posts::PostRow::create(
        &state.db,
        user.id,
        source,
        Some(object_id),
        Some(object_id),
        &content_value,
        content_type,
        None,      // community
        None,      // reply_parent_id
        None,      // reshared_post_id
        published,
        true,      // is_imported
        None,       // import_session_id
        "public",
    ).await?;

    tracing::info!("inbox: stored {} post '{}' for @{}", object_type, object_id, user.username);

    // AP→PDS bridge: create a PDS record for this inbound post
    // so it appears in the ATProto firehose and derived index
    if let Err(e) = crate::pds::ap_bridge::bridge_inbound_create(
        &state.db,
        &state.config.domain,
        user,
        obj,
    ).await {
        tracing::warn!("inbox: AP→PDS bridge failed for {}: {}", object_id, e);
    }

    Ok(())
}

/// Handle a Like activity — record the like as a ❤️ reaction and increment likes_count.
async fn handle_like(
    state: &AppState,
    user: &db::users::UserRow,
    activity: &Value,
) -> Result<(), AppError> {
    let object_url = activity.get("object")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::BadRequest("Like activity missing object".into()))?;

    let post = db::posts::PostRow::find_by_ap_object_id(&state.db, object_url)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to look up post: {}", e)))?;

    let post = match post {
        Some(p) => p,
        None => {
            tracing::info!("inbox: Like for unknown post {}, ignoring", object_url);
            return Ok(());
        }
    };

    let actor_id = activity.get("actor")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown");

    db::reactions::ReactionRow::upsert(&state.db, &post.id.to_string(), user.id, "❤️").await
        .map_err(|e| AppError::Internal(format!("Failed to upsert reaction: {}", e)))?;

    sqlx::query("UPDATE posts SET likes_count = likes_count + 1 WHERE id = $1")
        .bind(post.id)
        .execute(&state.db)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to increment likes_count: {}", e)))?;

    tracing::info!("inbox: {} liked post {} (likes_count={})", actor_id, post.id, post.likes_count + 1);

    Ok(())
}

/// Handle an Announce activity — record the boost (stub).
async fn handle_announce(
    _state: &AppState,
    user: &db::users::UserRow,
    _activity: &Value,
) -> Result<(), AppError> {
    tracing::info!("inbox: received Announce for @{} (stub)", user.username);
    Ok(())
}

/// Handle Undo — supports Undo(Follow) to remove followers.
async fn handle_undo(
    state: &AppState,
    user: &db::users::UserRow,
    activity: &Value,
) -> Result<(), AppError> {
    let obj = activity.get("object")
        .ok_or_else(|| AppError::BadRequest("Undo activity missing object".into()))?;

    let obj_type = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");

    match obj_type {
        "Follow" => {
            let actor_id = obj.get("actor")
                .and_then(|v| v.as_str())
                .unwrap_or("");

            if !actor_id.is_empty() {
                db::followers::FollowerRow::remove(&state.db, actor_id, user.id).await?;
                tracing::info!("inbox: {} unfollowed @{}", actor_id, user.username);
            }
        }
        "Like" => {
            tracing::info!("inbox: received Undo(Like) for @{} (stub)", user.username);
        }
        _ => {
            tracing::warn!("inbox: unknown Undo type {}", obj_type);
        }
    }

    Ok(())
}

/// Handle Delete — remove a stored post and its reactions.
async fn handle_delete(
    state: &AppState,
    user: &db::users::UserRow,
    activity: &Value,
) -> Result<(), AppError> {
    let object_id = activity.get("object")
        .and_then(|v| v.as_str())
        .or_else(|| activity.get("object").and_then(|v| v.get("id")).and_then(|v| v.as_str()))
        .unwrap_or("");

    if object_id.is_empty() {
        tracing::warn!("inbox: Delete activity missing object for @{}", user.username);
        return Ok(());
    }

    let post = db::posts::PostRow::find_by_ap_object_id(&state.db, object_id)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to look up post: {}", e)))?;

    let post = match post {
        Some(p) => p,
        None => {
            tracing::info!("inbox: Delete for unknown post {}, ignoring", object_id);
            return Ok(());
        }
    };

    sqlx::query("DELETE FROM reactions WHERE post_id = $1")
        .bind(post.id.to_string())
        .execute(&state.db)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to delete reactions: {}", e)))?;

    db::posts::PostRow::delete_by_id(&state.db, post.id).await
        .map_err(|e| AppError::Internal(format!("Failed to delete post: {}", e)))?;

    tracing::info!("inbox: deleted post {} for @{} (requested by remote)", post.id, user.username);

    Ok(())
}

/// Fetch a remote actor's inbox URL from their actor document.
async fn fetch_remote_inbox(actor_url: &str) -> Result<String, AppError> {
    let client = reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .build()
        .map_err(|e| AppError::Internal(format!("Failed to build HTTP client: {}", e)))?;

    let resp = client.get(actor_url)
        .header("Accept", "application/activity+json")
        .send().await
        .map_err(|e| AppError::Internal(format!("Failed to fetch remote actor: {}", e)))?;

    let actor_doc: Value = resp.json().await
        .map_err(|e| AppError::Internal(format!("Failed to parse remote actor: {}", e)))?;

    let inbox = actor_doc.get("inbox")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Internal("No inbox in remote actor".into()))?;

    Ok(inbox.to_string())
}

// ---------------------------------------------------------------------------
// POST /inbox — Shared Inbox (W3C AP §7.1.3)
// ---------------------------------------------------------------------------

/// POST /inbox
///
/// Shared inbox endpoint. Accepts activities addressed to multiple local users
/// and routes to each recipient's handler. De-duplicates per W3C §7.1.3.
pub async fn shared_receive(
    State(state): State<AppState>,
    headers: HeaderMap,
    uri: Uri,
    body: String,
) -> Result<StatusCode, AppError> {
    // Parse the incoming activity
    let activity: Value = serde_json::from_str(&body)
        .map_err(|e| AppError::BadRequest(format!("Invalid activity JSON: {}", e)))?;

    let actor_id = activity.get("actor")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown");

    // Fetch the remote actor's public key for signature verification
    // For shared inbox, use the instance actor (or first available actor) for signed GET
    let default_actor = match db::actors::ActorRow::find_by_user_id(&state.db, 
        sqlx::query_as::<_, (uuid::Uuid,)>("SELECT id FROM users LIMIT 1")
            .fetch_one(&state.db).await
            .map(|(id,)| id).unwrap_or_default()
    ).await {
        Ok(actor) => actor,
        Err(e) => {
            tracing::warn!("shared_inbox: failed to find default actor: {}", e);
            None
        }
    };

    let remote_public_key = match default_actor {
        Some(ref actor) => fetch_remote_public_key(actor_id, actor).await.unwrap_or_else(|_| String::new()),
        None => {
            tracing::warn!("shared_inbox: no actor available for signed GET");
            String::new()
        }
    };

    // Use the actual request URI path for signature verification
    let request_path = uri.path();

    if !remote_public_key.is_empty() {
        verify_inbox_signature(&headers, &body, &remote_public_key, request_path)?;
    } else {
        tracing::warn!("shared_inbox: cannot fetch public key for {}, accepting without verification", actor_id);
    }

    // Collect all recipient addresses from to, cc, and aud fields
    let domain = &state.config.domain;
    let mut recipient_usernames: Vec<String> = Vec::new();

    for field in &["to", "cc", "aud"] {
        if let Some(addresses) = activity.get(*field) {
            match addresses {
                Value::String(s) => {
                    if let Some(username) = extract_local_username(s, domain)
                        && !recipient_usernames.contains(&username)
                    {
                        recipient_usernames.push(username);
                    }
                }
                Value::Array(arr) => {
                    for addr in arr {
                        if let Some(s) = addr.as_str()
                            && let Some(username) = extract_local_username(s, domain)
                            && !recipient_usernames.contains(&username)
                        {
                            recipient_usernames.push(username);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    if recipient_usernames.is_empty() {
        tracing::warn!("shared_inbox: no local recipients found for activity from {}", actor_id);
        return Ok(StatusCode::ACCEPTED);
    }

    // Route to each recipient
    for username in &recipient_usernames {
        if let Ok(Some(user)) = db::users::UserRow::find_by_username(&state.db, username).await {
            let activity_type = activity.get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown");

            match activity_type {
                "Follow" => { let _ = handle_follow(&state, &user, actor_id, &activity).await; }
                "Create" => { let _ = handle_create(&state, &user, &activity).await; }
                "Like" => { let _ = handle_like(&state, &user, &activity).await; }
                "Announce" => { let _ = handle_announce(&state, &user, &activity).await; }
                "Undo" => { let _ = handle_undo(&state, &user, &activity).await; }
                "Delete" => { let _ = handle_delete(&state, &user, &activity).await; }
                _ => {
                    tracing::info!("shared_inbox: unknown type {} for @{}", activity_type, username);
                }
            }
        }
    }

    Ok(StatusCode::ACCEPTED)
}

/// Extract a local username from an ActivityPub address.
/// Matches patterns like `https://domain/@username` or `https://domain/user/username`.
fn extract_local_username(address: &str, domain: &str) -> Option<String> {
    let prefix = format!("https://{}/", domain);
    if address.starts_with(&prefix) {
        let path = &address[prefix.len()..];
        // Match @username/inbox or @username pattern
        if let Some(at_rest) = path.strip_prefix('@') {
            return at_rest.split('/').next().map(|s| s.to_string());
        }
        // Match user/uuid pattern (shared inbox addressing)
        if let Some(rest) = path.strip_prefix("user/") {
            return rest.split('/').next().map(|s| s.to_string());
        }
    }
    None
}
