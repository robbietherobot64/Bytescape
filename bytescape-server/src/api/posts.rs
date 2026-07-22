//! API — Post composer routes.
//!
//! POST /api/posts/create    — Create a new post with optional cross-posting
//! POST /api/media/upload    — Upload media file (image or video)

use axum::{
    extract::{DefaultBodyLimit, Multipart, Path, State},
    http::HeaderMap,
    routing::{delete, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db;
use crate::error::AppError;
use crate::{auth, oauth, AppState};
use crate::activitypub::activities;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/posts/create", post(create_post_handler))
        .route("/api/posts/repost", post(repost_handler))
        .route("/api/media/upload", post(media_upload_handler))
        .route("/api/posts/{id}", delete(delete_post_handler))
        .layer(DefaultBodyLimit::max(100 * 1024 * 1024)) // Allow up to 100MB uploads
}

fn extract_user_id(headers: &HeaderMap, secret: &str) -> Result<Uuid, AppError> {
    let auth = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("Missing or invalid Authorization header".into()))?;

    let claims = auth::validate_token(auth, secret)?;
    Uuid::parse_str(&claims.sub).map_err(|_| AppError::Auth("Invalid user ID in token".into()))
}

// ---------------------------------------------------------------------------
// POST /api/posts/create
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct CreatePostRequest {
    content: String,
    visibility: String,
    platforms: Vec<String>,
    media_urls: Vec<String>,
    link_url: Option<String>,
}

#[derive(Serialize)]
struct CreatePostResponse {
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

#[derive(Serialize)]
struct CrossPostResult {
    platform: String,
    ok: bool,
    url: Option<String>,
    error: Option<String>,
}

async fn create_post_handler(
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

    // ── PDS Integration: createRecord triggers firehose → AP bridge → delivery ──
    if visibility == "public" {
        let username = &user.username;
        let domain = &state.config.domain;

        // Find the user's PDS account
        let pds_account = sqlx::query_as::<_, (String,)>(
            "SELECT did FROM pds_accounts WHERE handle = $1"
        )
        .bind(username)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();

        if let Some((did,)) = pds_account {
            // Call PDS createRecord — this triggers the full v2.0 pipeline:
            // MST commit → firehose event → AP bridge → delivery to followers
            let record = serde_json::json!({
                "$type": "app.bsky.feed.post",
                "text": &req.content,
                "createdAt": chrono::Utc::now().to_rfc3339(),
            });

            let rkey = format!("{}", post.id);
            match crate::pds::create_record_internal(
                &state.db, &did, "app.bsky.feed.post", Some(&rkey), &record,
            ).await {
                Ok((uri, cid, _rev)) => {
                    tracing::info!("PDS createRecord: {} (cid={})", uri, cid);
                }
                Err(e) => {
                    tracing::warn!("PDS createRecord failed (post still stored in DB): {}", e);
                }
            }
        } else {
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
    }

    // Get linked accounts for cross-posting
    let accounts = db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id)
        .await
        .map_err(AppError::Database)?;

    // Cross-post results
    let mut cross_posts: Vec<CrossPostResult> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    // Cross-post to Bluesky
    if req.platforms.iter().any(|p| p == "bluesky") {
        tracing::info!("[bluesky_crosspost] attempting Bluesky cross-post");
        if let Some(acct) = accounts.iter().find(|a| a.provider == "bluesky") {
            let pds = crate::oauth::bluesky::get_pds_url(&acct.metadata);
            let did = acct.metadata["did"]
                .as_str()
                .unwrap_or(&acct.external_id);
            tracing::info!("[bluesky_crosspost] found account: did={}, pds={}, external_username={}, dpop_key_present={}", did, pds, acct.external_username, acct.dpop_private_key.is_some());

            // Use DPoP auth via BlueskyApiClient if dpop key is available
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

            match create_result
            {
                Ok(uri) => {
                    // Store cross-post URL + external_id + external_handle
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
    if req.platforms.iter().any(|p| p == "mastodon") {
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
                        // Store cross-post URL + external_id + external_handle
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

// ---------------------------------------------------------------------------
// POST /api/media/upload
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct MediaUploadResponse {
    url: String,
    mime_type: String,
    width: Option<i32>,
    height: Option<i32>,
}

async fn media_upload_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Result<Json<MediaUploadResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let mut file_bytes: Vec<u8> = Vec::new();
    let mut filename: Option<String> = None;
    let mut content_type: Option<String> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Multipart error: {}", e)))?
    {
        let name = field.name().unwrap_or("").to_string();
        if name == "file" {
            filename = field.file_name().map(|s| s.to_string());
            content_type = field.content_type().map(|s| s.to_string());
            file_bytes = field
                .bytes()
                .await
                .map_err(|e| AppError::BadRequest(format!("Read error: {}", e)))?
                .to_vec();
            break;
        }
    }

    if file_bytes.is_empty() {
        return Err(AppError::BadRequest("No file provided".into()));
    }

    let detected_mime = content_type
        .as_deref()
        .or_else(|| {
            filename
                .as_deref()
                .and_then(|f| mime_guess::from_path(f).first_raw())
        })
        .unwrap_or("application/octet-stream")
        .to_string();

    // Determine if image or video + size limits
    let is_video = detected_mime.starts_with("video/");
    let max_bytes = if is_video {
        100 * 1024 * 1024 // 100MB for video
    } else {
        10 * 1024 * 1024 // 10MB for images
    };

    if file_bytes.len() > max_bytes {
        return Err(AppError::BadRequest(format!(
            "File too large: {} bytes (max {} for {})",
            file_bytes.len(),
            max_bytes,
            if is_video { "video" } else { "images" },
        )));
    }

    // Validate content type — accept any image/* or video/*
    if !detected_mime.starts_with("image/") && !detected_mime.starts_with("video/") {
        return Err(AppError::BadRequest(format!(
            "Invalid content type: {}. Only images and videos are allowed",
            detected_mime
        )));
    }

    let ext = if is_video {
        detected_mime
            .strip_prefix("video/")
            .map(|s| match s {
                "mp4" => "mp4",
                "webm" => "webm",
                "quicktime" => "mov",
                "x-matroska" => "mkv",
                "ogg" => "ogg",
                _ => "mp4",
            })
            .unwrap_or("mp4")
            .to_string()
    } else {
        detected_mime
            .strip_prefix("image/")
            .unwrap_or("jpg")
            .replace("jpeg", "jpg")
    };

    let object_key = format!(
        "media/{}/{}.{}",
        state.config.domain,
        Uuid::new_v4(),
        ext
    );

    let url = if state.config.s3_bucket.is_empty() {
        let file_path = format!("./uploads/{}", object_key);
        if let Some(parent) = std::path::Path::new(&file_path).parent() {
            std::fs::create_dir_all(parent).ok();
        }
        std::fs::write(&file_path, &file_bytes)
            .map_err(|e| AppError::Internal(format!("Failed to save file: {}", e)))?;
        if state.config.s3_public_base_url.is_empty() {
            format!("/uploads/{}", object_key)
        } else {
            format!("{}/{}", state.config.s3_public_base_url, object_key)
        }
    } else {
        let credentials = aws_sdk_s3::config::Credentials::new(
            &state.config.s3_access_key,
            &state.config.s3_secret_key,
            None,
            None,
            "static",
        );
        let s3_config = aws_sdk_s3::Config::builder()
            .endpoint_url(&state.config.s3_endpoint)
            .region(aws_sdk_s3::config::Region::new("us-east-1"))
            .credentials_provider(credentials)
            .force_path_style(true)
            .build();
        let client = aws_sdk_s3::Client::from_conf(s3_config);

        let body = aws_sdk_s3::primitives::ByteStream::from(file_bytes.clone());
        client
            .put_object()
            .bucket(&state.config.s3_bucket)
            .key(&object_key)
            .body(body)
            .content_type(&detected_mime)
            .send()
            .await
            .map_err(|e| AppError::Internal(format!("S3 upload failed: {}", e)))?;

        let base = if state.config.s3_public_base_url.is_empty() {
            state.config.s3_endpoint.trim_end_matches('/').to_string()
        } else {
            state.config.s3_public_base_url.trim_end_matches('/').to_string()
        };
        format!("{}/{}/{}", base, state.config.s3_bucket, object_key)
    };

    // Detect dimensions for images
    let (width, height) = if !is_video {
        detect_image_dimensions(&file_bytes, &detected_mime)
    } else {
        (None, None)
    };

    // Store media metadata in DB linked to user
    let _ = db::media::MediaRow::create_for_user(
        &state.db,
        user_id,
        &url,
        None,
        &detected_mime,
        width,
        height,
        None,
        Some(file_bytes.len() as i64),
    )
    .await;

    Ok(Json(MediaUploadResponse {
        url,
        mime_type: detected_mime,
        width,
        height,
    }))
}

/// Resolve the PDS URL from a DID by querying the PLC directory or did:web document.
/// Falls back to `fallback_pds` if resolution fails.
async fn resolve_pds_from_did(http: &reqwest::Client, did: &str, fallback_pds: &str) -> String {
    if did.starts_with("did:plc:") {
        let url = format!("https://plc.directory/{}", did);
        match http.get(&url).send().await {
            Ok(resp) => {
                if let Ok(doc) = resp.json::<serde_json::Value>().await {
                    if let Some(services) = doc["service"].as_array() {
                        for svc in services {
                            if let Some(id) = svc["id"].as_str() {
                                if id.contains("#atproto_pds") {
                                    if let Some(endpoint) = svc["serviceEndpoint"].as_str() {
                                        tracing::info!("[bluesky_delete] Resolved PDS from PLC directory: {}", endpoint);
                                        return endpoint.to_string();
                                    }
                                }
                            }
                        }
                    }
                }
                tracing::warn!("[bluesky_delete] PLC directory returned no PDS for {}, falling back to {}", did, fallback_pds);
            }
            Err(e) => {
                tracing::warn!("[bluesky_delete] Failed to fetch PLC directory for {}: {}, falling back to {}", did, e, fallback_pds);
            }
        }
    } else if did.starts_with("did:web:") {
        let domain = did.strip_prefix("did:web:").unwrap_or("");
        let url = format!("https://{}/.well-known/did.json", domain);
        match http.get(&url).send().await {
            Ok(resp) => {
                if let Ok(doc) = resp.json::<serde_json::Value>().await {
                    if let Some(services) = doc["service"].as_array() {
                        for svc in services {
                            if let Some(id) = svc["id"].as_str() {
                                if id.contains("#atproto_pds") {
                                    if let Some(endpoint) = svc["serviceEndpoint"].as_str() {
                                        tracing::info!("[bluesky_delete] Resolved PDS from did:web: {}", endpoint);
                                        return endpoint.to_string();
                                    }
                                }
                            }
                        }
                    }
                }
                tracing::warn!("[bluesky_delete] did:web: document returned no PDS for {}, falling back to {}", did, fallback_pds);
            }
            Err(e) => {
                tracing::warn!("[bluesky_delete] Failed to fetch did:web: document for {}: {}, falling back to {}", did, e, fallback_pds);
            }
        }
    }
    fallback_pds.to_string()
}

// ---------------------------------------------------------------------------
// DELETE /api/posts/{id} — delete own post
// ---------------------------------------------------------------------------

async fn delete_post_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(post_id): Path<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let http = reqwest::Client::new();

    // ── 1. Local Bytescape post (UUID) ───────────────────────────────────
    if let Ok(uuid) = Uuid::parse_str(&post_id) {
        let row = sqlx::query_as::<_, db::posts::PostRow>("SELECT * FROM posts WHERE id = $1")
            .bind(uuid)
            .fetch_optional(&state.db)
            .await
            .map_err(AppError::Database)?;

        if let Some(post) = row {
            if post.user_id != user_id {
                return Err(AppError::Auth("Cannot delete another user's post".into()));
            }

            let cross_posts = db::cross_posts::CrossPostRow::find_by_post(&state.db, uuid).await.unwrap_or_default();
            let accounts = db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id).await.unwrap_or_default();
            let mut errors: Vec<String> = Vec::new();

            // Federate delete to each external platform
            for cp in &cross_posts {
                match cp.platform.as_str() {
                    "mastodon" => {
                        if let Some(acct) = accounts.iter().find(|a| a.provider == "mastodon") {
                            let instance = acct.metadata["instance"].as_str().unwrap_or("mastodon.social");
                            let status_id = cp.external_id.as_deref()
                                .or_else(|| cp.external_url.rsplit('/').next())
                                .unwrap_or("");
                            tracing::info!("[mastodon_delete] status_id='{}' instance='{}' external_url='{}'", status_id, instance, cp.external_url);
                            if status_id.is_empty() {
                                tracing::error!("[mastodon_delete] Empty status_id for cross_post external_url={}", cp.external_url);
                            } else {
                                let client = oauth::mastodon::MastodonApiClient::new(&acct.access_token, instance);
                                if let Err(e) = client.delete_status(status_id).await {
                                    tracing::error!("[mastodon_delete] Failed to delete Mastodon post {}: {}", cp.external_url, e);
                                    errors.push(format!("Mastodon: {}", e));
                                }
                            }
                        }
                    }
                    "bluesky" => {
                        if let Some(acct) = accounts.iter().find(|a| a.provider == "bluesky") {
                            let did = acct.metadata["did"].as_str().unwrap_or(&acct.external_id);
                            let rkey = cp.external_id.as_deref()
                                .or_else(|| cp.external_url.rsplit('/').next())
                                .unwrap_or("")
                                .trim_start_matches("at://")
                                .split('/')
                                .last()
                                .unwrap_or("");

                            // Resolve PDS from DID
                            let pds_url = match oauth::bluesky::resolve_pds_from_did(&http, did).await {
                                Ok(pds) => pds,
                                Err(e) => {
                                    tracing::warn!("[delete] Cross-post PDS resolution failed: {}", e);
                                    crate::oauth::bluesky::get_pds_url(&acct.metadata)
                                }
                            };

                            if !rkey.is_empty() {
                                if let Err(e) = oauth::bluesky::delete_record(&http, &pds_url, &acct.access_token, did, "app.bsky.feed.post", rkey).await {
                                    tracing::error!("Failed to delete Bluesky post {}: {}", cp.external_url, e);
                                    errors.push(format!("Bluesky: {}", e));
                                }
                            }
                        }
                    }
                    "lemmy" => {
                        if let Some(acct) = accounts.iter().find(|a| a.provider == "lemmy") {
                            let instance = acct.metadata["instance"].as_str().unwrap_or("");
                            let jwt = &acct.access_token;
                            let lemmy_post_id: i64 = cp.external_id.as_deref()
                                .unwrap_or("")
                                .parse()
                                .or_else(|_| cp.external_url.rsplit('/').next().unwrap_or("").parse())
                                .unwrap_or(0);
                            if lemmy_post_id > 0 && !instance.is_empty() {
                                if let Err(e) = oauth::lemmy::delete_post(&http, instance, jwt, lemmy_post_id).await {
                                    tracing::error!("Failed to delete Lemmy post {}: {}", cp.external_url, e);
                                    errors.push(format!("Lemmy: {}", e));
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }

            if !errors.is_empty() {
                return Ok(Json(serde_json::json!({
                    "deleted": false,
                    "errors": errors,
                })));
            }

            // All remote deletes succeeded — enqueue ActivityPub Delete for public posts
            if post.visibility == "public" {
                let domain = &state.config.domain;
                let user_row = db::users::UserRow::find_by_id(&state.db, user_id).await?;
                if let Some(u) = &user_row {
                    let actor_url = format!("https://{}/@{}", domain, u.username);
                    let object_url = format!("{}/notes/{}", actor_url, post.id);
                    let delete_activity = activities::delete(&actor_url, &object_url);
                    let activity_json = serde_json::to_value(&delete_activity).unwrap_or_default();

                    if let Ok(inboxes) = db::followers::FollowerRow::inboxes_for_user(&state.db, user_id).await {
                        for inbox_url in inboxes {
                            if let Err(e) = db::delivery::DeliveryRow::enqueue(&state.db, user_id, &activity_json, &inbox_url).await {
                                tracing::warn!("Failed to enqueue Delete delivery to {}: {}", inbox_url, e);
                            }
                        }
                    }
                }
            }

            let _ = db::cross_posts::CrossPostRow::delete_by_post(&state.db, uuid).await;

            sqlx::query("DELETE FROM posts WHERE id = $1")
                .bind(uuid)
                .execute(&state.db)
                .await
                .map_err(AppError::Database)?;

            return Ok(Json(serde_json::json!({"deleted": true, "id": uuid.to_string()})));
        }
    }

    // ── 2. Bluesky cached post (at:// URI) ───────────────────────────────
    if post_id.starts_with("at://") {
        tracing::info!("[delete] Attempting Bluesky cached post delete: {}", post_id);
        let accounts = db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id).await.unwrap_or_default();
        if let Some(acct) = accounts.iter().find(|a| a.provider == "bluesky") {
            let did = acct.metadata["did"].as_str().unwrap_or(&acct.external_id);
            let rkey = post_id.rsplit('/').next().unwrap_or("");
            tracing::info!("[delete] Bluesky DID={}, rkey={}", did, rkey);

            // Resolve PDS from DID instead of relying on stored instance
            let pds_url = match oauth::bluesky::resolve_pds_from_did(&http, did).await {
                Ok(pds) => {
                    tracing::info!("[delete] Resolved PDS from DID: {}", pds);
                    pds
                }
                Err(e) => {
                    tracing::warn!("[delete] PDS resolution failed ({}), falling back to stored PDS URL", e);
                    crate::oauth::bluesky::get_pds_url(&acct.metadata)
                }
            };

            if !rkey.is_empty() && !did.is_empty() {
                if let Err(e) = oauth::bluesky::delete_record(&http, &pds_url, &acct.access_token, did, "app.bsky.feed.post", rkey).await {
                    tracing::error!("[delete] Bluesky deleteRecord failed for {}: {}", post_id, e);
                    return Ok(Json(serde_json::json!({
                        "deleted": false,
                        "errors": [format!("Bluesky: {}", e)],
                    })));
                }
                tracing::info!("[delete] Bluesky deleteRecord succeeded for {}", post_id);
                // Delete from cached_posts
                let _ = sqlx::query("DELETE FROM cached_posts WHERE user_id = $1 AND source = 'bluesky' AND external_id = $2")
                    .bind(user_id)
                    .bind(&post_id)
                    .execute(&state.db)
                    .await;
                return Ok(Json(serde_json::json!({"deleted": true, "id": post_id})));
            }
            tracing::error!("[delete] Bluesky delete skipped: rkey={} did={}", rkey, did);
        } else {
            tracing::error!("[delete] No Bluesky linked account found for user {}", user_id);
        }
    }

    // ── 3. Mastodon cached post (numeric ID) ─────────────────────────────
    if post_id.chars().all(|c| c.is_ascii_digit()) && !post_id.is_empty() {
        tracing::info!("[delete] Attempting Mastodon cached post delete: {}", post_id);
        let accounts = db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id).await.unwrap_or_default();
        if let Some(acct) = accounts.iter().find(|a| a.provider == "mastodon") {
            let instance = acct.metadata["instance"].as_str().unwrap_or("mastodon.social");
            tracing::info!("[delete] Mastodon instance={}, status_id={}", instance, post_id);
            let client = oauth::mastodon::MastodonApiClient::new(&acct.access_token, instance);
            if let Err(e) = client.delete_status(&post_id).await {
                tracing::error!("[delete] Mastodon delete_status failed for {}: {}", post_id, e);
                return Ok(Json(serde_json::json!({
                    "deleted": false,
                    "errors": [format!("Mastodon: {}", e)],
                })));
            }
            tracing::info!("[delete] Mastodon delete_status succeeded for {}", post_id);
            // Delete from cached_posts
            let _ = sqlx::query("DELETE FROM cached_posts WHERE user_id = $1 AND source = 'mastodon' AND external_id = $2")
                .bind(user_id)
                .bind(&post_id)
                .execute(&state.db)
                .await;
            return Ok(Json(serde_json::json!({"deleted": true, "id": post_id})));
        } else {
            tracing::error!("[delete] No Mastodon linked account found for user {}", user_id);
        }
    }

    // ── 4. Lemmy cached post (lemmy: prefix) ─────────────────────────────
    if let Some(lemmy_id_str) = post_id.strip_prefix("lemmy:") {
        if let Ok(lemmy_post_id) = lemmy_id_str.parse::<i64>() {
            let accounts = db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id).await.unwrap_or_default();
            if let Some(acct) = accounts.iter().find(|a| a.provider == "lemmy") {
                let instance = acct.metadata["instance"].as_str().unwrap_or("");
                if !instance.is_empty() {
                    if let Err(e) = oauth::lemmy::delete_post(&http, instance, &acct.access_token, lemmy_post_id).await {
                        tracing::error!("Failed to delete cached Lemmy post {}: {}", post_id, e);
                        return Ok(Json(serde_json::json!({
                            "deleted": false,
                            "errors": [format!("Lemmy: {}", e)],
                        })));
                    }
                    // Delete from cached_posts
                    let _ = sqlx::query("DELETE FROM cached_posts WHERE user_id = $1 AND source LIKE 'lemmy%' AND external_id = $2")
                        .bind(user_id)
                        .bind(lemmy_id_str)
                        .execute(&state.db)
                        .await;
                    return Ok(Json(serde_json::json!({"deleted": true, "id": post_id})));
                }
            }
        }
    }

    Err(AppError::NotFound("Post not found".into()))
}

/// Rudimentary image dimension detection from file bytes.
fn detect_image_dimensions(data: &[u8], mime: &str) -> (Option<i32>, Option<i32>) {
    match mime {
        "image/png" => {
            if data.len() >= 24 {
                let w = u32::from_be_bytes([data[16], data[17], data[18], data[19]]);
                let h = u32::from_be_bytes([data[20], data[21], data[22], data[23]]);
                (Some(w as i32), Some(h as i32))
            } else {
                (None, None)
            }
        }
        "image/jpeg" => {
            // Skip JPEG markers to find SOF segment
            let mut i = 2;
            while i + 9 < data.len() {
                if data[i] == 0xFF {
                    let marker = data[i + 1];
                    if marker == 0xC0 || marker == 0xC1 || marker == 0xC2 {
                        let h = u16::from_be_bytes([data[i + 5], data[i + 6]]);
                        let w = u16::from_be_bytes([data[i + 7], data[i + 8]]);
                        return (Some(w as i32), Some(h as i32));
                    }
                    let seg_len = u16::from_be_bytes([data[i + 2], data[i + 3]]);
                    i += seg_len as usize + 2;
                } else {
                    i += 1;
                }
            }
            (None, None)
        }
        "image/gif" => {
            if data.len() >= 10 {
                let w = u16::from_le_bytes([data[6], data[7]]);
                let h = u16::from_le_bytes([data[8], data[9]]);
                (Some(w as i32), Some(h as i32))
            } else {
                (None, None)
            }
        }
        "image/webp" => {
            if data.len() >= 32 {
                let w = u32::from_le_bytes([data[24], data[25], data[26], data[27]]) & 0x3FFF;
                let h = u32::from_le_bytes([data[28], data[29], data[30], data[31]]) & 0x3FFF;
                (Some(w as i32), Some(h as i32))
            } else {
                (None, None)
            }
        }
        _ => (None, None),
    }
}

// ---------------------------------------------------------------------------
// POST /api/posts/repost — Reshare an imported post as a new live fediverse post
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct RepostRequest {
    post_id: String,
    #[allow(dead_code)]
    source: Option<String>,
    #[allow(dead_code)]
    url: Option<String>,
    comment: Option<String>,
}

#[derive(Serialize)]
struct RepostResponse {
    ok: bool,
    post_id: String,
    message: String,
}

async fn repost_handler(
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
    .map_err(|e| AppError::Database(e))?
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

    // Federation: enqueue Create activity for all followers
    {
        let domain = &state.config.domain;
        let actor_url = format!("https://{}/@{}", domain, user.username);
        let post_text = content_json.get("text").and_then(|v| v.as_str()).unwrap_or("");
        let note_content = activities::NoteContent {
            id: post.id.to_string(),
            content: post_text.to_string(),
            original_timestamp: post.created_at.timestamp(),
            media_urls: vec![],
        };
        let ap_note = activities::note_content_to_ap_object(&note_content, &actor_url);
        let create_activity = activities::create_note(&actor_url, &ap_note);
        let activity_json = serde_json::to_value(&create_activity).unwrap_or_default();

        if let Ok(inboxes) = db::followers::FollowerRow::inboxes_for_user(&state.db, user_id).await {
            for inbox_url in inboxes {
                if let Err(e) = db::delivery::DeliveryRow::enqueue(&state.db, user_id, &activity_json, &inbox_url).await {
                    tracing::warn!("Failed to enqueue Create delivery to {}: {}", inbox_url, e);
                }
            }
        }
    }

    Ok(Json(RepostResponse {
        ok: true,
        post_id: post.id.to_string(),
        message: format!("Reshared to the fediverse!"),
    }))
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}
