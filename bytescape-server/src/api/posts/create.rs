use axum::{extract::State, http::HeaderMap, Json};
use serde::{Deserialize, Serialize};

use crate::db;
use crate::error::AppError;
use crate::oauth;
use crate::AppState;

use super::CrossPostResult;
use super::extract_user_id;

// ---------------------------------------------------------------------------
// POST /api/posts/create
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct CreatePostRequest {
    content: String,
    visibility: String,
    platforms: Vec<String>,
    media_urls: Vec<String>,
    link_url: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct CreatePostResponse {
    ok: bool,
    post: PostResult,
    cross_posts: Vec<CrossPostResult>,
    errors: Vec<String>,
}

#[derive(Serialize)]
struct PostResult {
    id: String,
    url: Option<String>,
    content: String,
    visibility: String,
    created_at: String,
}

pub(super) async fn create_post_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreatePostRequest>,
) -> Result<Json<CreatePostResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    // Validate content length (max 300 chars — Bluesky's limit)
    if req.content.len() > 300 {
        return Err(AppError::BadRequest(
            "Content exceeds 300 character limit".into(),
        ));
    }

    if req.content.trim().is_empty() && req.media_urls.is_empty() {
        return Err(AppError::BadRequest(
            "Post must have text or media".into(),
        ));
    }

    // Validate visibility
    let visibility = match req.visibility.as_str() {
        "public" | "followers" | "friends" => req.visibility.clone(),
        _ => return Err(AppError::BadRequest("Invalid visibility. Must be: public, followers, or friends".into())),
    };

    let http = reqwest::Client::new();

    // Get user info for the author display
    let user = db::users::UserRow::find_by_id(&state.db, user_id)
        .await?
        .ok_or_else(|| AppError::NotFound("User not found".into()))?;

    // Build content JSON
    let content_json = serde_json::json!({
        "text": req.content,
        "mentions": [],
        "hashtags": [],
        "links": [],
        "media_urls": req.media_urls,
    });

    // Store post in Bytescape DB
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
        &visibility,
    )
    .await?;

    // ── Cross-post/error accumulators (available to all identity paths) ──
    let mut cross_posts: Vec<CrossPostResult> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    // ── Load posting identities ──
    let posting_identities = db::posting_identities::PostingIdentityRow::find_by_user(&state.db, user_id)
        .await
        .unwrap_or_default();
    let at_identity = posting_identities.iter().find(|pi| pi.protocol == "atproto");
    let ap_identity = posting_identities.iter().find(|pi| pi.protocol == "activitypub");

    // ── AT Protocol path: PDS write or external Bluesky post ──
    let at_is_bytescape = at_identity.map_or(true, |pi| pi.identity_type == "bytescape");

    if at_is_bytescape {
        // identity_type = 'bytescape' → existing PDS write path
        // createRecord triggers firehose → AP bridge → AP delivery
        if visibility == "public" {
            let pds_account = sqlx::query_as::<_, (String,)>(
                "SELECT did FROM pds_accounts WHERE user_id = $1"
            )
            .bind(user_id)
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten();

            if let Some((did,)) = pds_account {
                let record = serde_json::json!({
                    "$type": "app.bsky.feed.post",
                    "text": &req.content,
                    "createdAt": chrono::Utc::now().to_rfc3339(),
                });

                let rkey = format!("{}", post.id);
                match crate::pds::create_record_internal(
                    &state.db, &did, "app.bsky.feed.post", Some(&rkey), &record, Some(&state.config.domain),
                ).await {
                    Ok((uri, cid, _rev)) => {
                        tracing::info!("PDS createRecord: {} (cid={})", uri, cid);
                    }
                    Err(e) => {
                        tracing::warn!("PDS createRecord failed (post still stored in DB): {}", e);
                    }
                }
            }
        }
    } else if req.platforms.iter().any(|p| p == "bluesky") {
        // identity_type = 'linked' → post to external PDS via linked account's OAuth+DPoP
        // Skip Bytescape PDS write. Store cross_post record.
        tracing::info!("[bluesky_linked] AT identity is linked, posting to external PDS");
        if let Some(linked_id) = at_identity.unwrap().linked_account_id {
            if let Ok(Some(acct)) = db::accounts::LinkedAccountRow::find_by_id(&state.db, linked_id).await {
                let pds = crate::oauth::bluesky::get_pds_url(&acct.metadata);
                let did = acct.metadata["did"].as_str().unwrap_or(&acct.external_id);
                tracing::info!("[bluesky_linked] posting to external PDS: did={}, pds={}", did, pds);

                // A4-T15: Validate token freshness before posting
                let access_token = if let Some(expires_at) = acct.token_expires_at {
                    if chrono::Utc::now() >= expires_at {
                        // Token expired — attempt refresh
                        tracing::info!("[bluesky_linked] Token expired at {}, attempting refresh", expires_at);
                        match oauth::bluesky::refresh_session(&http, &state.db, &acct).await {
                            Ok(new_token) => {
                                tracing::info!("[bluesky_linked] Token refreshed successfully");
                                Some(new_token)
                            }
                            Err(e) => {
                                tracing::error!("[bluesky_linked] Token refresh failed: {}", e);
                                let msg = if acct.refresh_token.is_none() {
                                    "Bluesky token expired and no refresh token available. Please re-link your account.".to_string()
                                } else {
                                    format!("Bluesky token refresh failed: {}. Please re-link your account.", e)
                                };
                                errors.push(msg);
                                cross_posts.push(CrossPostResult {
                                    platform: "bluesky".into(),
                                    ok: false,
                                    url: None,
                                    error: Some("Token expired, re-link required".into()),
                                });
                                None
                            }
                        }
                    } else {
                        Some(acct.access_token.clone())
                    }
                } else {
                    // No token expiry stored — may be pre-DPoP account without refresh token
                    if acct.refresh_token.is_none() {
                        tracing::warn!("[bluesky_linked] No token_expires_at and no refresh_token — legacy account");
                    }
                    Some(acct.access_token.clone())
                };

                if let Some(access_token) = access_token {
                let create_result = if let Some(dpop_hex) = &acct.dpop_private_key {
                    if !dpop_hex.is_empty() {
                        match hex::decode(dpop_hex) {
                            Ok(dpop_seed) => {
                                match oauth::bluesky::BlueskyApiClient::new(&access_token, &dpop_seed, &pds) {
                                    Ok(client) => client.create_record(did, &req.content, &req.media_urls, req.link_url.as_deref()).await,
                                    Err(e) => Err(format!("Failed to create Bluesky client: {}", e)),
                                }
                            }
                            Err(e) => Err(format!("Failed to decode DPoP key: {}", e)),
                        }
                    } else {
                        oauth::bluesky::create_post(&http, &pds, &access_token, did, &req.content, &req.media_urls, req.link_url.as_deref()).await
                    }
                } else {
                    oauth::bluesky::create_post(&http, &pds, &access_token, did, &req.content, &req.media_urls, req.link_url.as_deref()).await
                };

                match create_result {
                    Ok(uri) => {
                        let external_handle = format!("@{}", acct.external_username);
                        if let Err(e) = db::cross_posts::CrossPostRow::create(&state.db, post.id, user_id, "bluesky", &uri, Some(&uri), Some(&external_handle)).await {
                            tracing::error!("[bluesky_linked] Failed to store cross_post: {}", e);
                        }
                    }
                    Err(e) => {
                        tracing::error!("[bluesky_linked] External PDS post failed: {}", e);
                    }
                }
                } // end if let Some(access_token)
            } else {
                tracing::warn!("[bluesky_linked] Linked account {} not found", linked_id);
            }
        }
    }

    // ── Load linked accounts (used for AP identity check and cross-posting) ──
    let accounts = db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id)
        .await
        .map_err(AppError::Database)?;

    // ── ActivityPub delivery (if public or "mastodon" in platforms) ──
    let wants_ap = visibility == "public" || req.platforms.iter().any(|p| p == "mastodon");
    // Check if AP identity is linked to a Mastodon account (external instance handles federation)
    let ap_is_linked_mastodon = ap_identity
        .filter(|pi| pi.identity_type == "linked")
        .and_then(|pi| pi.linked_account_id)
        .and_then(|lid| accounts.iter().find(|a| a.id == lid))
        .map_or(false, |acct| acct.provider == "mastodon");
    // A4-T16: When AP identity is bytescape, skip Mastodon cross-post entirely (AP bridge covers it)
    let ap_is_bytescape = ap_identity.map_or(true, |pi| pi.identity_type == "bytescape");

    if wants_ap && !ap_is_linked_mastodon && at_is_bytescape {
        // AP identity is 'bytescape' → deliver via AP
        // If we already wrote to PDS (at_is_bytescape + public + PDS exists), the AP bridge handles delivery.
        // This fallback path handles: no PDS account, or non-public posts that still need AP delivery.
        let username = &user.username;
        let domain = &state.config.domain;

        let pds_account = sqlx::query_as::<_, (String,)>(
            "SELECT did FROM pds_accounts WHERE user_id = $1"
        )
        .bind(user_id)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();

        if pds_account.is_none() {
            // No PDS account — fall back to direct AP delivery (v1.0 path)
            tracing::info!("No PDS account for {}, using direct AP delivery", username);

            let actor_url = format!("https://{}/@{}", domain, username);
            let post_text = content_json.get("text").and_then(|v| v.as_str()).unwrap_or("");
            let create_activity = serde_json::json!({
                "@context": ["https://www.w3.org/ns/activitystreams"],
                "id": format!("{}/activities/{}", actor_url, post.id),
                "type": "Create",
                "actor": actor_url,
                "object": {
                    "id": format!("{}/objects/{}", actor_url, post.id),
                    "type": "Note",
                    "attributedTo": actor_url,
                    "content": post_text,
                    "published": chrono::Utc::now().to_rfc3339(),
                    "to": ["https://www.w3.org/ns/activitystreams#Public"],
                },
                "to": ["https://www.w3.org/ns/activitystreams#Public"],
                "published": chrono::Utc::now().to_rfc3339(),
            });

            if let Ok(inboxes) = db::followers::FollowerRow::inboxes_for_user(&state.db, user_id).await {
                for inbox_url in inboxes {
                    if let Err(e) = db::delivery::DeliveryRow::enqueue(&state.db, user_id, &create_activity, &inbox_url).await {
                        tracing::warn!("Failed to enqueue Create delivery to {}: {}", inbox_url, e);
                    }
                }
            }
        }
    } else if wants_ap && ap_is_linked_mastodon {
        // AP identity is 'linked' to Mastodon → skip AP delivery
        // The external Mastodon post federates on its own (Council H6)
        tracing::info!("[ap_linked] AP identity linked to Mastodon, skipping Bytescape AP delivery");
    }

    // ── Cross-post to external platforms (non-authoritative accounts only) ──

    // Cross-post to Bluesky (only when AT identity is NOT 'bytescape' — PDS write covers it)
    if req.platforms.iter().any(|p| p == "bluesky") && at_is_bytescape {
        // AT identity is bytescape → PDS write already handled Bluesky posting
        // Skip cross-post to the authoritative Bluesky account
        tracing::info!("[bluesky_crosspost] AT identity is bytescape, skipping cross-post");
    } else if req.platforms.iter().any(|p| p == "bluesky") {
        // AT identity is 'linked' — cross-post to read-only Bluesky accounts (not the authoritative one)
        let authoritative_id = at_identity.and_then(|pi| pi.linked_account_id);
        tracing::info!("[bluesky_crosspost] attempting Bluesky cross-post to read-only accounts");
        if let Some(acct) = accounts.iter().find(|a| a.provider == "bluesky" && Some(a.id) != authoritative_id) {
            let pds = crate::oauth::bluesky::get_pds_url(&acct.metadata);
            let did = acct.metadata["did"]
                .as_str()
                .unwrap_or(&acct.external_id);
            tracing::info!("[bluesky_crosspost] found account: did={}, pds={}, external_username={}, dpop_key_present={}", did, pds, acct.external_username, acct.dpop_private_key.is_some());

            let create_result = if let Some(dpop_hex) = &acct.dpop_private_key {
                if !dpop_hex.is_empty() {
                    tracing::info!("[bluesky_crosspost] using DPoP auth");
                    match hex::decode(dpop_hex) {
                        Ok(dpop_seed) => {
                            tracing::info!("[bluesky_crosspost] decoded dpop key ({} bytes), creating client to {}", dpop_seed.len(), pds);
                            match oauth::bluesky::BlueskyApiClient::new(
                                &acct.access_token, &dpop_seed, &pds,
                            ) {
                                Ok(client) => {
                                    tracing::info!("[bluesky_crosspost] client created, calling create_record");
                                    client.create_record(did, &req.content, &req.media_urls, req.link_url.as_deref()).await
                                }
                                Err(e) => Err(format!("Failed to create Bluesky client: {}", e)),
                            }
                        }
                        Err(e) => Err(format!("Failed to decode DPoP key: {}", e)),
                    }
                } else {
                    tracing::info!("[bluesky_crosspost] empty dpop key, falling back to Bearer");
                    oauth::bluesky::create_post(
                        &http, &pds, &acct.access_token, did,
                        &req.content, &req.media_urls, req.link_url.as_deref(),
                    ).await
                }
            } else {
                tracing::info!("[bluesky_crosspost] no dpop key, falling back to Bearer");
                oauth::bluesky::create_post(
                    &http, &pds, &acct.access_token, did,
                    &req.content, &req.media_urls, req.link_url.as_deref(),
                ).await
            };

            match create_result {
                Ok(uri) => {
                    let external_handle = format!("@{}", acct.external_username);
                    match db::cross_posts::CrossPostRow::create(
                        &state.db, post.id, user_id, "bluesky", &uri,
                        Some(&uri), Some(&external_handle),
                    ).await {
                        Ok(_) => tracing::info!("[cross_post] Stored bluesky cross_post for post {}", post.id),
                        Err(e) => tracing::error!("[cross_post] Failed to store bluesky cross_post: {}", e),
                    }
                    cross_posts.push(CrossPostResult {
                        platform: "bluesky".into(),
                        ok: true,
                        url: Some(uri),
                        error: None,
                    });
                }
                Err(e) => {
                    let err_msg = format!("Bluesky cross-post failed: {}", e);
                    tracing::error!("[bluesky_crosspost] {}", err_msg);
                    errors.push(err_msg.clone());
                    cross_posts.push(CrossPostResult {
                        platform: "bluesky".into(),
                        ok: false,
                        url: None,
                        error: Some(e),
                    });
                }
            }
        } else {
            errors.push("No Bluesky account linked".into());
            cross_posts.push(CrossPostResult {
                platform: "bluesky".into(),
                ok: false,
                url: None,
                error: Some("No Bluesky account linked".into()),
            });
        }
    }

    // Cross-post to Mastodon
    // Skip if AP identity is linked to Mastodon (external instance handles its own federation)
    // A4-T16: Also skip if AP identity is bytescape (AP bridge covers fediverse delivery)
    if req.platforms.iter().any(|p| p == "mastodon") && !ap_is_linked_mastodon && !ap_is_bytescape {
        if let Some(acct) = accounts.iter().find(|a| a.provider == "mastodon") {
            let instance = acct.metadata["instance"]
                .as_str()
                .unwrap_or("mastodon.social");

            let client = oauth::mastodon::MastodonApiClient::new(&acct.access_token, instance);

            // Upload media to Mastodon first if there are media URLs
            let mut media_ids: Vec<String> = Vec::new();
            let upload_root = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
            tracing::info!("[mastodon_crosspost] media_urls: {:?}", req.media_urls);
            for media_url in &req.media_urls {
                let bytes_result = if media_url.starts_with("/uploads/") {
                    let rel_path = media_url.trim_start_matches("/uploads/");
                    let file_path = upload_root.join("uploads").join(rel_path);
                    tracing::info!("[mastodon_crosspost] Reading file from disk: {}", file_path.display());
                    std::fs::read(&file_path).map_err(|e| {
                        let msg = format!("Failed to read {}: {}", file_path.display(), e);
                        tracing::error!("[mastodon_crosspost] {}", msg);
                        msg
                    })
                } else {
                    let msg = "Unsupported media URL format (expected /uploads/ prefix)".to_string();
                    tracing::error!("[mastodon_crosspost] {}", msg);
                    Err(msg)
                };
                let (file_bytes_vec, mime) = match bytes_result {
                    Ok(bytes) => {
                        let mime = if media_url.ends_with(".png") { "image/png" }
                            else if media_url.ends_with(".gif") { "image/gif" }
                            else if media_url.ends_with(".webp") { "image/webp" }
                            else if media_url.ends_with(".mp4") { "video/mp4" }
                            else { "image/jpeg" };
                        (bytes, mime.to_string())
                    }
                    Err(e) => {
                        errors.push(format!("Mastodon media read: {}", e));
                        continue;
                    }
                };
                tracing::info!("[mastodon_crosspost] Uploading {} bytes (mime={}) to Mastodon", file_bytes_vec.len(), mime);
                match client.upload_media(file_bytes_vec, &mime, None).await {
                    Ok(mid) => {
                        tracing::info!("[mastodon_crosspost] Media uploaded, id={}", mid);
                        media_ids.push(mid);
                    }
                    Err(e) => {
                        let msg = format!("Mastodon media upload failed: {}", e);
                        tracing::error!("[mastodon_crosspost] {}", msg);
                        errors.push(msg);
                    }
                }
            }

            // Determine status text: use 📷 for media-only posts, error for truly empty
            let status_text = if req.content.trim().is_empty() && !media_ids.is_empty() {
                "📷".to_string()
            } else if req.content.trim().is_empty() && media_ids.is_empty() {
                let msg = "Mastodon post has no text and no uploaded media".to_string();
                tracing::error!("[mastodon_crosspost] {}", msg);
                errors.push(msg.clone());
                cross_posts.push(CrossPostResult {
                    platform: "mastodon".into(),
                    ok: false,
                    url: None,
                    error: Some(msg),
                });
                String::new()
            } else {
                req.content.clone()
            };

            // Map visibility
            let mastodon_visibility = match visibility.as_str() {
                "public" => "public",
                "followers" | "friends" => "private",
                _ => "public",
            };

            // Only post if we have text or media to send
            if !status_text.is_empty() || !media_ids.is_empty() {
                match client.post_status(&status_text, media_ids, mastodon_visibility).await {
                    Ok((status_id, status_url)) => {
                        let external_handle = format!("@{}@{}", acct.external_username, instance);
                        match db::cross_posts::CrossPostRow::create(
                            &state.db, post.id, user_id, "mastodon", &status_url,
                            Some(&status_id), Some(&external_handle),
                        ).await {
                            Ok(_) => tracing::info!("[cross_post] Stored mastodon cross_post for post {}", post.id),
                            Err(e) => tracing::error!("[cross_post] Failed to store mastodon cross_post: {}", e),
                        }
                        cross_posts.push(CrossPostResult {
                            platform: "mastodon".into(),
                            ok: true,
                            url: Some(status_url),
                            error: None,
                        });
                    }
                    Err(e) => {
                        let err_msg = format!("Mastodon cross-post failed: {}", e);
                        tracing::error!("[mastodon_crosspost] {}", err_msg);
                        errors.push(err_msg.clone());
                        cross_posts.push(CrossPostResult {
                            platform: "mastodon".into(),
                            ok: false,
                            url: None,
                            error: Some(e),
                        });
                    }
                }
            }
        } else {
            errors.push("No Mastodon account linked".into());
            cross_posts.push(CrossPostResult {
                platform: "mastodon".into(),
                ok: false,
                url: None,
                error: Some("No Mastodon account linked".into()),
            });
        }
    }

    let post_url = Some(format!("/@{}/{}", user.username, post.id));

    Ok(Json(CreatePostResponse {
        ok: true,
        post: PostResult {
            id: post.id.to_string(),
            url: post_url,
            content: req.content,
            visibility,
            created_at: post.created_at.to_rfc3339(),
        },
        cross_posts,
        errors,
    }))
}
