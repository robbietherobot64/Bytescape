use axum::{extract::State, http::HeaderMap, Json};
use serde::{Deserialize, Serialize};

use crate::db;
use crate::error::AppError;
use crate::oauth;
use crate::AppState;

use super::CrossPostResult;
use super::extract_user_id;

// ---------------------------------------------------------------------------
// POST /api/posts/repost — Reshare an imported post as a new live fediverse post
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct RepostRequest {
    post_id: String,
    #[allow(dead_code)]
    source: Option<String>,
    #[allow(dead_code)]
    url: Option<String>,
    comment: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct RepostResponse {
    ok: bool,
    post_id: String,
    message: String,
}

pub(super) async fn repost_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<RepostRequest>,
) -> Result<Json<RepostResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    // Fetch the original post
    let original = sqlx::query_as::<_, db::posts::PostRow>(
        "SELECT * FROM posts WHERE id = $1"
    )
    .bind(uuid::Uuid::parse_str(&req.post_id).map_err(|_| AppError::BadRequest("Invalid post ID".into()))?)
    .fetch_optional(&state.db)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| AppError::NotFound("Post not found".into()))?;

    // Get user info
    let user = db::users::UserRow::find_by_id(&state.db, user_id)
        .await?
        .ok_or_else(|| AppError::NotFound("User not found".into()))?;

    // Build repost content — preserve original content and media
    let original_content = original.content.clone();
    let original_source = original.source.clone();
    let original_date = original.created_at.format("%B %d, %Y").to_string();

    // Build optional user comment
    let user_comment = req.comment.as_deref().unwrap_or("").trim();

    // Add attribution header to the reposted content
    let attribution = format!("Originally posted on {} on {}", capitalize(&original_source), original_date);
    let original_text = original_content["text"].as_str().unwrap_or("");

    let repost_text = if user_comment.is_empty() {
        if original_text.is_empty() {
            attribution
        } else {
            format!("{}\n\n{}", attribution, original_text)
        }
    } else {
        if original_text.is_empty() {
            format!("{}\n\n{}", user_comment, attribution)
        } else {
            format!("{}\n\n{}\n\n{}", user_comment, attribution, original_text)
        }
    };

    // Truncate to fit within 300 chars (Bluesky limit)
    let repost_text = if repost_text.len() > 300 {
        format!("{}...", &repost_text[..297])
    } else {
        repost_text
    };

    // Build content JSON with original media
    let content_json = serde_json::json!({
        "text": repost_text,
        "mentions": [],
        "hashtags": [],
        "links": [],
        "media_urls": original_content["media_urls"].as_array().cloned().unwrap_or_default(),
    });

    // Create the repost as a new Bytescape post
    let post = db::posts::PostRow::create(
        &state.db,
        user_id,
        "bytescape",
        None,
        None,
        &content_json,
        "short",
        None,
        Some(original.id),
        None,
        chrono::Utc::now(),
        false,
        None,
        "public",
    )
    .await?;

    let http = reqwest::Client::new();

    // ── Cross-post/error accumulators ──
    let mut cross_posts: Vec<CrossPostResult> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    // ── A4-T14d: Load posting identities ──
    let posting_identities = db::posting_identities::PostingIdentityRow::find_by_user(&state.db, user_id)
        .await
        .unwrap_or_default();
    let at_identity = posting_identities.iter().find(|pi| pi.protocol == "atproto");

    // ── A4-T14a: AT Protocol path — PDS write or external Bluesky post ──
    let at_is_bytescape = at_identity.map_or(true, |pi| pi.identity_type == "bytescape");

    if at_is_bytescape {
        // identity_type = 'bytescape' → existing PDS write path
        // createRecord triggers firehose → AP bridge → AP delivery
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
                "text": &repost_text,
                "createdAt": chrono::Utc::now().to_rfc3339(),
            });

            let rkey = format!("{}", post.id);
            match crate::pds::create_record_internal(
                &state.db, &did, "app.bsky.feed.post", Some(&rkey), &record, Some(&state.config.domain),
            ).await {
                Ok((uri, cid, _rev)) => {
                    tracing::info!("PDS createRecord (repost): {} (cid={})", uri, cid);
                }
                Err(e) => {
                    tracing::warn!("PDS createRecord failed for repost (still stored in DB): {}", e);
                }
            }
        }
    } else if at_identity.is_some() {
        // A4-T14b: identity_type = 'linked' → post to external PDS via linked account's OAuth+DPoP
        tracing::info!("[bluesky_linked_repost] AT identity is linked, posting repost to external PDS");
        if let Some(linked_id) = at_identity.unwrap().linked_account_id {
            if let Ok(Some(acct)) = db::accounts::LinkedAccountRow::find_by_id(&state.db, linked_id).await {
                let pds = crate::oauth::bluesky::get_pds_url(&acct.metadata);
                let did = acct.metadata["did"].as_str().unwrap_or(&acct.external_id);

                // Validate token freshness before posting
                let access_token = if let Some(expires_at) = acct.token_expires_at {
                    if chrono::Utc::now() >= expires_at {
                        tracing::info!("[bluesky_linked_repost] Token expired at {}, attempting refresh", expires_at);
                        match oauth::bluesky::refresh_session(&http, &state.db, &acct).await {
                            Ok(new_token) => {
                                tracing::info!("[bluesky_linked_repost] Token refreshed successfully");
                                Some(new_token)
                            }
                            Err(e) => {
                                tracing::error!("[bluesky_linked_repost] Token refresh failed: {}", e);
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
                    if acct.refresh_token.is_none() {
                        tracing::warn!("[bluesky_linked_repost] No token_expires_at and no refresh_token — legacy account");
                    }
                    Some(acct.access_token.clone())
                };

                if let Some(access_token) = access_token {
                    let media_urls: Vec<String> = content_json["media_urls"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default()
                        .iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect();

                    let create_result = if let Some(dpop_hex) = &acct.dpop_private_key {
                        if !dpop_hex.is_empty() {
                            match hex::decode(dpop_hex) {
                                Ok(dpop_seed) => {
                                    match oauth::bluesky::BlueskyApiClient::new(&access_token, &dpop_seed, &pds) {
                                        Ok(client) => client.create_record(did, &repost_text, &media_urls, None).await,
                                        Err(e) => Err(format!("Failed to create Bluesky client: {}", e)),
                                    }
                                }
                                Err(e) => Err(format!("Failed to decode DPoP key: {}", e)),
                            }
                        } else {
                            oauth::bluesky::create_post(&http, &pds, &access_token, did, &repost_text, &media_urls, None).await
                        }
                    } else {
                        oauth::bluesky::create_post(&http, &pds, &access_token, did, &repost_text, &media_urls, None).await
                    };

                    match create_result {
                        Ok(uri) => {
                            let external_handle = format!("@{}", acct.external_username);
                            if let Err(e) = db::cross_posts::CrossPostRow::create(&state.db, post.id, user_id, "bluesky", &uri, Some(&uri), Some(&external_handle)).await {
                                tracing::error!("[bluesky_linked_repost] Failed to store cross_post: {}", e);
                            }
                            cross_posts.push(CrossPostResult {
                                platform: "bluesky".into(),
                                ok: true,
                                url: Some(uri),
                                error: None,
                            });
                        }
                        Err(e) => {
                            tracing::error!("[bluesky_linked_repost] External PDS repost failed: {}", e);
                            errors.push(format!("Bluesky: {}", e));
                            cross_posts.push(CrossPostResult {
                                platform: "bluesky".into(),
                                ok: false,
                                url: None,
                                error: Some(e),
                            });
                        }
                    }
                }
            } else {
                tracing::warn!("[bluesky_linked_repost] Linked account {} not found", linked_id);
            }
        }
    }

    // ── Load linked accounts (used for Mastodon reblog) ──
    let accounts = db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id)
        .await
        .map_err(AppError::Database)?;

    // AP federation repost removed — Sprint 1 (AP subtraction)

    // ── Mastodon reblog via REST API ──
    if let Some(acct) = accounts.iter().find(|a| a.provider == "mastodon") {
            let instance = acct.metadata["instance"]
                .as_str()
                .unwrap_or("mastodon.social");
            let client = oauth::mastodon::MastodonApiClient::new(&acct.access_token, instance);

            // Try to reblog the original post if it has a Mastodon external_id
            if let Some(orig_post) = sqlx::query_as::<_, db::posts::PostRow>(
                "SELECT * FROM posts WHERE id = $1"
            )
            .bind(uuid::Uuid::parse_str(&req.post_id).unwrap_or_default())
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten()
            {
                // Check cross_posts for the original post's Mastodon ID
                if let Ok(cross_posts) = db::cross_posts::CrossPostRow::find_by_post(&state.db, orig_post.id).await {
                    for cp in &cross_posts {
                        if cp.platform == "mastodon" {
                            if let Some(ref status_id) = cp.external_id {
                                match client.reblog(status_id).await {
                                    Ok(_) => tracing::info!("[mastodon_reblog] Reblogged {} on Mastodon", status_id),
                                    Err(e) => tracing::warn!("[mastodon_reblog] Failed to reblog {}: {}", status_id, e),
                                }
                            }
                        }
                    }
            }
        }
    }

    Ok(Json(RepostResponse {
        ok: true,
        post_id: post.id.to_string(),
        message: "Reshared to the fediverse!".to_string(),
    }))
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}
